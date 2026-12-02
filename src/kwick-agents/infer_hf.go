package main

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"net/url"
	"path"
	"sort"
	"strings"
)

var hfSideFiles = map[string]bool{
	"config.json": true, "generation_config.json": true, "tokenizer.json": true, "tokenizer_config.json": true,
	"special_tokens_map.json": true, "tokenizer.model": true, "vocab.json": true, "merges.txt": true,
	"chat_template.jinja": true, "chat_template.json": true, "preprocessor_config.json": true, "processor_config.json": true,
	"model.safetensors.index.json": true, "added_tokens.json": true, "tiktoken.model": true,
}

func isGGUFSibling(s hfSibling) bool {
	low := strings.ToLower(path.Base(s.Name))
	return strings.HasSuffix(low, ".gguf") && !strings.HasPrefix(low, "mmproj") && s.LFS != nil
}

func wantSafetensors(sibs []hfSibling, quant string) bool {
	if strings.EqualFold(quant, "safetensors") {
		return true
	}
	if quant != "" {
		return false
	}
	gguf, st := false, false
	for _, s := range sibs {
		if isGGUFSibling(s) {
			gguf = true
		}
		if strings.HasSuffix(s.Name, ".safetensors") && !strings.Contains(s.Name, "/") && s.LFS != nil {
			st = true
		}
	}
	return st && !gguf
}

var hfSmallFile = func(repo, sha, name string) ([]byte, error) {
	u := hfAPIBase + "/" + repo + "/resolve/" + sha + "/" + url.PathEscape(name)
	s, err := fetchText(u, 64<<20)
	return []byte(s), err
}

func hfQuantLabel(cfg []byte) string {
	var c struct {
		Quant *struct {
			Method string `json:"quant_method"`
			Format string `json:"format"`
		} `json:"quantization_config"`
		TorchDtype string `json:"torch_dtype"`
		Dtype      string `json:"dtype"`
	}
	json.Unmarshal(cfg, &c)
	if c.Quant != nil && c.Quant.Method != "" {
		m := strings.ToUpper(strings.ReplaceAll(c.Quant.Method, "_", "-"))
		if m == "COMPRESSED-TENSORS" && c.Quant.Format != "" {
			m = strings.ToUpper(strings.ReplaceAll(c.Quant.Format, "_", "-"))
		}
		return m
	}
	dt := c.TorchDtype
	if dt == "" {
		dt = c.Dtype
	}
	switch dt {
	case "bfloat16":
		return "BF16"
	case "float16":
		return "F16"
	case "float32":
		return "F32"
	}
	return "SAFETENSORS"
}

func hfPickSafetensors(repo, sha string, sibs []hfSibling) (string, []ModelFile, error) {
	var weights, side []hfSibling
	for _, s := range sibs {
		if strings.Contains(s.Name, "/") {
			continue
		}
		switch {
		case strings.HasSuffix(s.Name, ".safetensors"):
			if s.LFS != nil {
				weights = append(weights, s)
			}
		case hfSideFiles[s.Name]:
			side = append(side, s)
		}
	}
	if len(weights) > 1 {
		var kept []hfSibling
		for _, s := range weights {
			if !strings.HasPrefix(s.Name, "consolidated") {
				kept = append(kept, s)
			}
		}
		if len(kept) > 0 {
			weights = kept
		}
	}
	if len(weights) == 0 {
		return "", nil, fmt.Errorf("no .safetensors weights in the top folder of the repository")
	}
	var files []ModelFile
	for _, s := range weights {
		files = append(files, ModelFile{Name: s.Name, Size: s.LFS.Size, SHA256: strings.ToLower(s.LFS.SHA256)})
	}
	var cfg []byte
	for _, s := range side {
		if s.LFS != nil {
			files = append(files, ModelFile{Name: s.Name, Size: s.LFS.Size, SHA256: strings.ToLower(s.LFS.SHA256)})
			continue
		}
		b, err := hfSmallFile(repo, sha, s.Name)
		if err != nil {
			return "", nil, fmt.Errorf("%s: %v", s.Name, err)
		}
		if len(b) == 0 {
			continue
		}
		h := sha256.Sum256(b)
		files = append(files, ModelFile{Name: s.Name, Size: int64(len(b)), SHA256: hex.EncodeToString(h[:])})
		if s.Name == "config.json" {
			cfg = b
		}
	}
	if cfg == nil {
		return "", nil, fmt.Errorf("the repository has no config.json")
	}
	sort.Slice(files, func(i, j int) bool { return files[i].Name < files[j].Name })
	return hfQuantLabel(cfg), files, nil
}

func shapeFromHFConfig(b []byte, weights int64) (ModelShape, error) {
	var raw map[string]any
	if err := json.Unmarshal(b, &raw); err != nil {
		return ModelShape{}, fmt.Errorf("config.json: %v", err)
	}
	c := map[string]any{}
	for k, v := range raw {
		c[k] = v
	}
	if tc, ok := raw["text_config"].(map[string]any); ok {
		for k, v := range tc {
			c[k] = v
		}
	}
	num := func(keys ...string) int64 {
		for _, k := range keys {
			if v, ok := c[k].(float64); ok && v > 0 {
				return int64(v)
			}
		}
		return 0
	}
	layers := num("num_hidden_layers", "n_layer", "num_layers")
	if layers <= 0 {
		return ModelShape{}, fmt.Errorf("config.json has no layer count")
	}
	heads := num("num_attention_heads", "n_head")
	kv := num("num_key_value_heads", "num_kv_heads")
	if kv <= 0 {
		kv = heads
	}
	hd := num("head_dim")
	if hd <= 0 && heads > 0 {
		hd = num("hidden_size", "d_model") / heads
	}
	full, swa := layers, int64(0)
	if lt, ok := c["layer_types"].([]any); ok && len(lt) > 0 {
		full = 0
		for _, x := range lt {
			switch x {
			case "full_attention", "attention":
				full++
			case "sliding_attention":
				swa++
			}
		}
	} else if fi := num("full_attention_interval"); fi > 0 {
		full = layers / fi
	}
	per := 4 * kv * hd
	arch, _ := c["model_type"].(string)
	sh := ModelShape{Arch: arch, Layers: int(layers), ContextMax: num("max_position_embeddings", "max_sequence_length", "seq_length"), WeightsB: weights}
	if r := num("kv_lora_rank"); r > 0 {
		sh.KVPerTokenB = full * (r + num("qk_rope_head_dim")) * 2
	} else {
		sh.KVPerTokenB = full * per
	}
	if swa > 0 {
		sh.SWAPerTokenB = swa * per
		sh.SlidingWindow = num("sliding_window")
	}
	sh.Experts = num("num_local_experts", "num_experts", "n_routed_experts")
	sh.ExpertsUsed = num("num_experts_per_tok")
	return sh, nil
}
