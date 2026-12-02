package main

import (
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"time"
)

type EngineVariant struct {
	Accelerator   string   `json:"accelerator,omitempty"`
	Arch          []string `json:"arch,omitempty"`
	Python        string   `json:"python,omitempty"`
	Requirement   string   `json:"requirement,omitempty"`
	ExtraIndex    string   `json:"extra_index_url,omitempty"`
	PipIndex      string   `json:"pip_extra_index_url,omitempty"`
	TorchBackend  string   `json:"torch_backend,omitempty"`
	IndexStrategy string   `json:"index_strategy,omitempty"`
	Prerelease    bool     `json:"prerelease,omitempty"`
	MinDriver     int      `json:"min_nvidia_driver,omitempty"`
	MinCompute    string   `json:"min_compute,omitempty"`
	DownloadSize  int64    `json:"download_size,omitempty"`
	Env           []string `json:"env,omitempty"`
	Note          string   `json:"note,omitempty"`
}

type serveParams struct {
	Cfg     *inferConfig
	St      *inferState
	Run     string
	Model   *ModelEntry
	Path    string
	HW      Hardware
	Ctx     int64
	GPUUtil float64
	TP      int
	Key     string
	Variant *EngineVariant
}

type engineDef struct {
	ID         string
	Aliases    []string
	Entry      string
	Title      string
	Kind       string
	Binary     string
	Module     string
	Launch     []string
	Formats    []string
	SingleGGUF bool
	Router     bool
	HostBind   bool
	Anthropic  bool
	TagPrefix  string
	TagPattern *regexp.Regexp
	PreRelease bool
	OverheadMB int64
	StartWait  time.Duration
	Summary    string
	Prefer     map[string][]string
	Parsers    map[string]string
	Check      func(variant string) error
	Args       func(p serveParams) []string
	Env        func(p serveParams) []string
}

var engineDefs []*engineDef

func init() {
	findUV = defaultFindUV
	engineDefs = []*engineDef{
		{
			ID: "llama.cpp", Aliases: []string{"llamacpp", "llama-cpp", "llama"}, Entry: inferEntryName, Title: "llama.cpp", Kind: "archive", Binary: "llama-server",
			Formats: []string{"gguf"}, Router: true, HostBind: true, Anthropic: true, StartWait: 30 * time.Second,
			TagPattern: regexp.MustCompile(`^b[0-9]+$`), PreRelease: true,
			Summary: "Any hardware, GGUF models, lowest memory use",
			Check: func(v string) error {
				if v == "rocm" && !hipRuntime() {
					return fmt.Errorf("the ROCm build needs the ROCm 7 runtime (libamdhip64.so.7, librocblas.so.5, libhipblas.so.3), which Debian 13 does not ship; use --backend vulkan")
				}
				return nil
			},
			Args: func(p serveParams) []string { return serverArgs(p.Cfg, p.St.Dir, p.Run, p.HW) },
			Env:  func(p serveParams) []string { return serverEnv(p.Run) },
		},
		{
			ID: "rad", Entry: "inference-rad", Title: "RAD", Kind: "archive", Binary: "rad",
			Formats: []string{"gguf", "safetensors"}, Anthropic: true, TagPrefix: "v", OverheadMB: 512, StartWait: 5 * time.Minute,
			TagPattern: regexp.MustCompile(`^v[0-9]+\.[0-9]+\.[0-9]+$`),
			Summary:    "Rust engine with custom kernels, fastest single-user and batched speeds on NVIDIA and AMD, GGUF and safetensors",
			Prefer:     map[string][]string{"nvidia": {"cuda", "universal"}, "amd": {"rocm", "universal"}},
			Args:       radArgs,
			Env:        radEnv,
		},
		{
			ID: "vllm", Entry: "inference-vllm", Title: "vLLM", Kind: "python", Binary: "venv/bin/python", Module: "vllm",
			Launch:  []string{"vllm.entrypoints.cli.main", "vllm", "serve"},
			Formats: []string{"safetensors", "gguf"}, SingleGGUF: true, HostBind: true, Anthropic: true, OverheadMB: 1536, StartWait: 15 * time.Minute,
			Summary: "Fastest batching for many requests on NVIDIA and AMD GPUs",
			Prefer:  map[string][]string{"nvidia": {"cuda"}, "amd": {"rocm"}, "*": {"cpu"}},
			Parsers: map[string]string{"qwen3-coder": "qwen3_coder", "qwen": "hermes", "llama": "llama3_json", "mistral": "mistral", "devstral": "mistral", "gpt-oss": "openai"},
			Args:    vllmArgs,
			Env:     pythonEnv,
		},
		{
			ID: "sglang", Entry: "inference-sglang", Title: "SGLang", Kind: "python", Binary: "venv/bin/python", Module: "sglang",
			Launch:  []string{"sglang.launch_server", "sglang"},
			Formats: []string{"safetensors"}, HostBind: true, Anthropic: true, OverheadMB: 1536, StartWait: 15 * time.Minute,
			Summary: "Structured output and RadixAttention prefix caching on NVIDIA and AMD GPUs",
			Prefer:  map[string][]string{"nvidia": {"cuda"}, "amd": {"rocm"}},
			Parsers: map[string]string{"qwen": "qwen25", "llama": "llama3", "mistral": "mistral", "devstral": "mistral", "gpt-oss": "gpt-oss"},
			Args:    sglangArgs,
			Env:     pythonEnv,
		},
	}
}

func findEngine(id string) (*engineDef, error) {
	id = strings.ToLower(strings.TrimSpace(id))
	for _, d := range engineDefs {
		if d.ID == id || d.Entry == id {
			return d, nil
		}
		for _, a := range d.Aliases {
			if a == id {
				return d, nil
			}
		}
	}
	var ids []string
	for _, d := range engineDefs {
		ids = append(ids, d.ID)
	}
	return nil, fmt.Errorf("unknown engine %q (engines: %s)", id, strings.Join(ids, ", "))
}

func engineByEntry(name string) *engineDef {
	for _, d := range engineDefs {
		if d.Entry == name {
			return d
		}
	}
	return nil
}

func llamaEngine() *engineDef { return engineDefs[0] }

func (c *inferConfig) engine() string {
	if c.Engine != "" {
		if d, err := findEngine(c.Engine); err == nil {
			return d.ID
		}
	}
	return llamaEngine().ID
}

func activeEngine(cfg *inferConfig) *engineDef {
	d, _ := findEngine(cfg.engine())
	return d
}

func (c *inferConfig) channel(id string) string {
	if c.Channels[id] == "latest" {
		return "latest"
	}
	return "pinned"
}

func (d *engineDef) supports(format string) bool {
	for _, f := range d.Formats {
		if f == format {
			return true
		}
	}
	return false
}

func (d *engineDef) canRun(m *ModelEntry) bool {
	f := m.format()
	if !d.supports(f) {
		return false
	}
	return !(f == "gguf" && d.SingleGGUF && len(m.Files) > 1)
}

func modelEngines(m *ModelEntry) []string {
	out := []string{}
	for _, d := range engineDefs {
		if d.canRun(m) {
			out = append(out, d.ID)
		}
	}
	return out
}

func engineEntry(c *Catalog, d *engineDef) (*Entry, error) {
	e, ok := c.byName[d.Entry]
	if !ok {
		return nil, fmt.Errorf("the catalog has no %s entry (%s)", d.Title, d.Entry)
	}
	if d.Kind == "archive" && len(e.Backends) == 0 {
		return nil, fmt.Errorf("the catalog entry %s has no builds", d.Entry)
	}
	if d.Kind == "python" && len(e.Variants) == 0 {
		return nil, fmt.Errorf("the catalog entry %s has no variants", d.Entry)
	}
	return e, nil
}

func engineStatePath(sc Scope, d *engineDef) string {
	if d.Entry == inferEntryName {
		return inferStatePath(sc)
	}
	return filepath.Join(sc.State, d.Entry+".json")
}

func loadEngineStateIn(d *engineDef, sc Scope) (*inferState, bool) {
	in, ok := loadState(sc).Agents[d.Entry]
	if !ok {
		return nil, false
	}
	return engineStateFrom(d, sc, in)
}

func engineStateFrom(d *engineDef, sc Scope, in *Installed) (*inferState, bool) {
	var st inferState
	if readJSONFile(engineStatePath(sc, d), &st) != nil || st.Dir != in.Dir {
		st = inferState{Schema: 1, Build: in.Version, Dir: in.Dir}
		b := filepath.Base(in.Dir)
		if i := strings.LastIndex(b, "-"); i > 0 {
			st.Backend = b[i+1:]
		}
	}
	if !exists(filepath.Join(st.Dir, d.Binary)) {
		return &st, false
	}
	return &st, true
}

func loadEngineState(d *engineDef) (*inferState, bool) {
	if inferSystem {
		return loadEngineStateIn(d, systemScope())
	}
	in, sc, ok := findInstalled(d.Entry)
	if !ok {
		return nil, false
	}
	return engineStateFrom(d, sc, in)
}

func variantAvailable(d *engineDef, e *Entry, v, arch string) bool {
	if e == nil {
		return false
	}
	if d.Kind == "python" {
		pv := e.Variants[v]
		return pv != nil && containsStr(pv.Arch, arch)
	}
	_, ok := e.Backends[v][arch]
	return ok
}

func containsStr(l []string, s string) bool {
	for _, x := range l {
		if x == s {
			return true
		}
	}
	return false
}

func variantList(d *engineDef, e *Entry, arch string) []string {
	if d.Entry == inferEntryName {
		return backendList(e, arch)
	}
	out := []string{}
	if e == nil {
		return out
	}
	seen := map[string]bool{}
	for v := range e.Backends {
		seen[v] = true
	}
	for v := range e.Variants {
		seen[v] = true
	}
	for v := range seen {
		if variantAvailable(d, e, v, arch) {
			out = append(out, v)
		}
	}
	sort.Strings(out)
	return out
}

func computeCap(s string) float64 {
	f, _ := strconv.ParseFloat(strings.TrimSpace(s), 64)
	return f
}

func variantRequirement(d *engineDef, v string, pv *EngineVariant, hw Hardware) error {
	if pv == nil {
		return nil
	}
	if pv.MinDriver > 0 || pv.MinCompute != "" {
		var drv, cuda, cc string
		for _, g := range hw.Devices {
			if g.Vendor == "nvidia" {
				drv, cuda, cc = g.DriverVersion, g.CUDAVersion, g.ComputeCap
				break
			}
		}
		if pv.MinDriver > 0 && drv != "" && driverMajor(drv) < pv.MinDriver && driverMajor(cuda) < 13 {
			return fmt.Errorf("%s %s needs NVIDIA driver %d or newer (CUDA 13); this machine has %s", d.Title, v, pv.MinDriver, drv)
		}
		if pv.MinDriver > 0 && drv == "" {
			return fmt.Errorf("%s %s needs the NVIDIA driver %d or newer (kwick-gpu install)", d.Title, v, pv.MinDriver)
		}
		if pv.MinCompute != "" && cc != "" && computeCap(cc) < computeCap(pv.MinCompute) {
			return fmt.Errorf("%s %s needs an NVIDIA GPU with compute capability %s or newer; this one is %s", d.Title, v, pv.MinCompute, cc)
		}
	}
	return nil
}

func selectVariant(d *engineDef, e *Entry, hw Hardware, override string) (backendChoice, error) {
	if d.Entry == inferEntryName {
		return selectBackend(e, hw, override, vulkanICD())
	}
	arch := hw.Arch
	if override != "" {
		if !variantAvailable(d, e, override, arch) {
			return backendChoice{}, fmt.Errorf("%s has no %q build for %s (available: %s)", d.Title, override, arch, strings.Join(variantList(d, e, arch), ", "))
		}
		return backendChoice{override, "chosen with --backend or KWICK_INFERENCE_BACKEND"}, nil
	}
	prefs, ok := d.Prefer[hw.Accelerator]
	if !ok {
		prefs = d.Prefer["*"]
	}
	var why []string
	for _, v := range prefs {
		if !variantAvailable(d, e, v, arch) {
			why = append(why, fmt.Sprintf("no %s build for %s", v, arch))
			continue
		}
		var pv *EngineVariant
		if e != nil {
			pv = e.Variants[v]
		}
		if err := variantRequirement(d, v, pv, hw); err != nil {
			why = append(why, err.Error())
			continue
		}
		return backendChoice{v, variantReason(d, v, hw)}, nil
	}
	if len(why) > 0 {
		return backendChoice{}, fmt.Errorf("%s cannot run here: %s; %s", d.Title, strings.Join(why, "; "), engineHardwareHint(d))
	}
	return backendChoice{}, fmt.Errorf("%s does not support %s; %s", d.Title, accelName(hw), engineHardwareHint(d))
}

func accelName(hw Hardware) string {
	switch hw.Accelerator {
	case "nvidia":
		return "this NVIDIA GPU"
	case "amd":
		return "this AMD GPU"
	case "intel":
		return "Intel GPUs"
	case "apple":
		return "Apple GPUs"
	}
	return "computers without a supported GPU"
}

func engineHardwareHint(d *engineDef) string {
	switch d.ID {
	case "rad":
		return "it needs an NVIDIA GPU (Ampere or newer) or an AMD GPU with ROCm"
	case "sglang":
		return "it publishes Python wheels only for NVIDIA GPUs with CUDA 13 drivers; on AMD it runs only from Docker images"
	case "vllm":
		return "it needs an NVIDIA GPU, an AMD GPU with ROCm, or an x86-64 CPU"
	}
	return "use llama.cpp, which runs on any hardware"
}

func variantReason(d *engineDef, v string, hw Hardware) string {
	switch v {
	case "cuda":
		return "NVIDIA GPU with CUDA"
	case "rocm":
		return "AMD GPU with ROCm"
	case "universal":
		return "build that finds CUDA or ROCm when it starts"
	case "cpu":
		return "no supported GPU; runs on the CPU (slow)"
	}
	return v
}

func variantDownloadSize(d *engineDef, e *Entry, rel engineRelease, v, arch string) int64 {
	if d.Kind == "python" {
		if pv := e.Variants[v]; pv != nil {
			return pv.DownloadSize
		}
		return 0
	}
	ba, ok := rel.Backends[v][arch]
	if !ok {
		return 0
	}
	n := ba.Size
	if ba.Runtime != nil {
		n += ba.Runtime.Size
	}
	return n
}

type engineRelease struct {
	Version  string                             `json:"version"`
	Tag      string                             `json:"tag,omitempty"`
	Released string                             `json:"released,omitempty"`
	Backends map[string]map[string]BackendAsset `json:"backends,omitempty"`
	Latest   bool                               `json:"latest"`
}

func pinnedRelease(e *Entry) engineRelease {
	return engineRelease{Version: e.Version, Released: e.Released, Backends: e.Backends}
}

var (
	ghAPIBase      = "https://api.github.com"
	ghDownloadBase = "https://github.com/"
	pypiBase       = "https://pypi.org"
)

func githubRepo(e *Entry) string {
	for _, u := range []string{e.Source, e.Homepage} {
		if r := strings.TrimPrefix(u, "https://github.com/"); r != u {
			r = strings.TrimSuffix(strings.Trim(r, "/"), ".git")
			if repoRe.MatchString(r) {
				return r
			}
		}
	}
	return ""
}

type ghAsset struct {
	Name   string `json:"name"`
	Size   int64  `json:"size"`
	URL    string `json:"browser_download_url"`
	Digest string `json:"digest"`
}

type ghRelease struct {
	Tag        string    `json:"tag_name"`
	Draft      bool      `json:"draft"`
	Prerelease bool      `json:"prerelease"`
	Published  string    `json:"published_at"`
	Assets     []ghAsset `json:"assets"`
}

func parseSHA256Sums(s string) map[string]string {
	out := map[string]string{}
	for _, l := range strings.Split(s, "\n") {
		f := strings.Fields(l)
		if len(f) == 2 && sha256Re.MatchString(strings.ToLower(f[0])) {
			out[strings.TrimPrefix(f[1], "*")] = strings.ToLower(f[0])
		}
	}
	return out
}

func githubLatest(d *engineDef, e *Entry) (engineRelease, error) {
	repo := githubRepo(e)
	if repo == "" {
		return engineRelease{}, fmt.Errorf("%s has no GitHub repository in the catalog", d.Title)
	}
	body, err := fetchText(ghAPIBase+"/repos/"+repo+"/releases?per_page=30", 32<<20)
	if err != nil {
		return engineRelease{}, fmt.Errorf("GitHub: %v", err)
	}
	var rels []ghRelease
	if err := json.Unmarshal([]byte(body), &rels); err != nil {
		return engineRelease{}, fmt.Errorf("GitHub returned an unexpected answer for %s: %v", repo, err)
	}
	lastErr := fmt.Errorf("GitHub lists no release of %s", repo)
	for _, rel := range rels {
		if rel.Draft || rel.Tag == "" || (rel.Prerelease && !d.PreRelease) || (d.TagPattern != nil && !d.TagPattern.MatchString(rel.Tag)) {
			continue
		}
		r, err := releaseFromGitHub(d, e, repo, rel)
		if err == nil {
			return r, nil
		}
		lastErr = err
	}
	return engineRelease{}, lastErr
}

func releaseFromGitHub(d *engineDef, e *Entry, repo string, rel ghRelease) (engineRelease, error) {
	ver := strings.TrimPrefix(rel.Tag, d.TagPrefix)
	if ver == "" || strings.ContainsAny(ver, "/\\ ") {
		return engineRelease{}, fmt.Errorf("unexpected release tag %q", rel.Tag)
	}
	out := engineRelease{Version: ver, Tag: rel.Tag, Released: strings.SplitN(rel.Published, "T", 2)[0], Latest: true, Backends: map[string]map[string]BackendAsset{}}
	byName := map[string]ghAsset{}
	for _, a := range rel.Assets {
		byName[a.Name] = a
	}
	var sums map[string]string
	loadSums := func() {
		if sums != nil {
			return
		}
		sums = map[string]string{}
		for _, n := range []string{"SHA256SUMS.txt", "SHA256SUMS", "sha256sums.txt"} {
			if a, ok := byName[n]; ok && strings.HasPrefix(a.URL, ghDownloadBase) {
				if s, err := fetchText(a.URL, 1<<20); err == nil {
					sums = parseSHA256Sums(s)
				}
				return
			}
		}
	}
	resolve := func(pinned Asset) (Asset, bool) {
		name := strings.ReplaceAll(path.Base(pinned.URL), e.Version, ver)
		a, ok := byName[name]
		if !ok || !strings.HasPrefix(a.URL, ghDownloadBase) {
			return Asset{}, false
		}
		sum := strings.ToLower(strings.TrimPrefix(a.Digest, "sha256:"))
		if !sha256Re.MatchString(sum) {
			loadSums()
			sum = sums[name]
		}
		if !sha256Re.MatchString(sum) {
			return Asset{}, false
		}
		n := pinned
		n.URL, n.SHA256, n.Size = a.URL, sum, a.Size
		return n, true
	}
	for b, arches := range e.Backends {
		for arch, ba := range arches {
			main, ok := resolve(ba.Asset)
			if !ok {
				continue
			}
			nb := BackendAsset{Asset: main}
			if ba.Runtime != nil {
				rt, ok := resolve(*ba.Runtime)
				if !ok {
					continue
				}
				nb.Runtime = &rt
			}
			if out.Backends[b] == nil {
				out.Backends[b] = map[string]BackendAsset{}
			}
			out.Backends[b][arch] = nb
		}
	}
	if len(out.Backends) == 0 {
		return out, fmt.Errorf("%s %s publishes none of the builds KwickOS knows (asset names changed?)", d.Title, rel.Tag)
	}
	return out, nil
}

type pypiInfo struct {
	Info struct {
		Version string `json:"version"`
		Yanked  bool   `json:"yanked"`
	} `json:"info"`
	Releases map[string][]struct {
		Filename string `json:"filename"`
		Size     int64  `json:"size"`
		Upload   string `json:"upload_time_iso_8601"`
		Yanked   bool   `json:"yanked"`
	} `json:"releases"`
}

func pypiLatest(d *engineDef, e *Entry) (engineRelease, error) {
	pkg := e.PyPI
	if pkg == "" {
		pkg = d.Module
	}
	body, err := fetchText(pypiBase+"/pypi/"+pkg+"/json", 64<<20)
	if err != nil {
		return engineRelease{}, fmt.Errorf("PyPI: %v", err)
	}
	var p pypiInfo
	if err := json.Unmarshal([]byte(body), &p); err != nil || p.Info.Version == "" {
		return engineRelease{}, fmt.Errorf("PyPI returned no version for %s", pkg)
	}
	v := p.Info.Version
	if strings.ContainsAny(v, " /\\'\"") {
		return engineRelease{}, fmt.Errorf("unexpected PyPI version %q", v)
	}
	r := engineRelease{Version: v, Latest: true}
	if fs := p.Releases[v]; len(fs) > 0 {
		r.Released = strings.SplitN(fs[0].Upload, "T", 2)[0]
	}
	return r, nil
}

func latestRelease(d *engineDef, e *Entry) (engineRelease, error) {
	var r engineRelease
	var err error
	if d.Kind == "python" {
		r, err = pypiLatest(d, e)
	} else {
		r, err = githubLatest(d, e)
	}
	if err == nil {
		saveLatestCache(d.ID, r)
	}
	return r, err
}

type latestCache struct {
	Version  string `json:"version"`
	Released string `json:"released,omitempty"`
	Checked  string `json:"checked"`
}

func latestCachePath() string {
	return filepath.Join(userScope().State, "inference-engines-latest.json")
}

func loadLatestCache() map[string]latestCache {
	m := map[string]latestCache{}
	readJSONFile(latestCachePath(), &m)
	return m
}

func saveLatestCache(id string, r engineRelease) {
	m := loadLatestCache()
	m[id] = latestCache{Version: r.Version, Released: r.Released, Checked: nowStamp()}
	os.MkdirAll(filepath.Dir(latestCachePath()), 0o755)
	writeJSONFile(latestCachePath(), m, 0o644)
}

var engineStepRunner = func(label string, c *exec.Cmd) error { return runStep(label, c) }

var engineSmokeHook func(d *engineDef, sc Scope, dir, variant string) ([]string, error)

var findUV func(c *Catalog, sc Scope, e *Entry) string

func defaultFindUV(c *Catalog, sc Scope, e *Entry) string {
	if e.Runtime == "" || c.byName[e.Runtime] == nil {
		return ""
	}
	rt, err := ensureRuntime(c, sc, e, opts{})
	if err != nil {
		warnf("uv: %v; falling back to python3 -m venv and pip", err)
		return ""
	}
	return runtimeBin(rt, "uv")
}

type planStep struct {
	Label string
	Argv  []string
}

func expandVer(s, pkg, ver string) string {
	return strings.NewReplacer("{version}", ver, "{package}", pkg).Replace(s)
}

func pyInstallPlan(pv *EngineVariant, pkg, ver, dir, uv, python3 string) []planStep {
	venv := filepath.Join(dir, "venv")
	py := filepath.Join(venv, "bin", "python")
	req := pkg + "==" + ver
	if pv.Requirement != "" {
		req = expandVer(pv.Requirement, pkg, ver)
	}
	if uv != "" {
		pyv := pv.Python
		if pyv == "" {
			pyv = "3.12"
		}
		inst := []string{uv, "pip", "install", "--python", py, req}
		if pv.ExtraIndex != "" {
			inst = append(inst, "--extra-index-url", expandVer(pv.ExtraIndex, pkg, ver))
		}
		if pv.TorchBackend != "" {
			inst = append(inst, "--torch-backend", pv.TorchBackend)
		}
		if pv.IndexStrategy != "" {
			inst = append(inst, "--index-strategy", pv.IndexStrategy)
		}
		if pv.Prerelease {
			inst = append(inst, "--prerelease", "allow")
		}
		return []planStep{
			{"uv venv (Python " + pyv + ", sha256 checked by uv)", []string{uv, "venv", "--relocatable", "--python", pyv, venv}},
			{"uv pip install " + req, inst},
		}
	}
	inst := []string{py, "-m", "pip", "install", "--no-input", req}
	idx := pv.PipIndex
	if idx == "" {
		idx = pv.ExtraIndex
	}
	if idx != "" {
		inst = append(inst, "--extra-index-url", expandVer(idx, pkg, ver))
	}
	if tb := pv.TorchBackend; tb == "cpu" || strings.HasPrefix(tb, "cu") || strings.HasPrefix(tb, "rocm") {
		inst = append(inst, "--extra-index-url", "https://download.pytorch.org/whl/"+tb)
	}
	return []planStep{
		{"python3 -m venv", []string{python3, "-m", "venv", venv}},
		{"pip install " + req, inst},
	}
}

func dirBytes(p string) int64 {
	var n int64
	filepath.WalkDir(p, func(_ string, de os.DirEntry, err error) error {
		if err == nil && de.Type().IsRegular() {
			if fi, err := de.Info(); err == nil {
				n += fi.Size()
			}
		}
		return nil
	})
	return n
}

func installPython(d *engineDef, c *Catalog, e *Entry, sc Scope, variant, ver, tmp string) error {
	pv := e.Variants[variant]
	if pv == nil {
		return fmt.Errorf("%s has no %s variant", d.Title, variant)
	}
	pkg := e.PyPI
	if pkg == "" {
		pkg = d.Module
	}
	uv := findUV(c, sc, e)
	py3 := ""
	if uv == "" {
		if py3 = lookPath("python3"); py3 == "" {
			return fmt.Errorf("%s needs uv or python3 with venv (sudo apt install python3-venv)", d.Title)
		}
	}
	cache := filepath.Join(sc.Data, "cache", "uv")
	pyDir := filepath.Join(sc.Data, "python")
	env := helperEnv(sc, append(uvEnv(sc), "PIP_CACHE_DIR="+filepath.Join(sc.Data, "cache", "pip"), "PIP_DISABLE_PIP_VERSION_CHECK=1")...)
	w := []string{tmp, pyDir, cache, filepath.Join(sc.Data, "cache", "pip")}
	if pv.DownloadSize > 0 {
		say("%s %s (%s) downloads about %s of Python packages (PyTorch and GPU libraries included)", d.Title, ver, variant, humanBytes(pv.DownloadSize))
	}
	if pv.Note != "" {
		say("Note: %s", pv.Note)
	}
	total := pv.DownloadSize
	if total <= 0 {
		total = 1 << 30
	}
	tr := newPullTracker(&ModelEntry{ID: "engine-" + d.ID, Files: []ModelFile{{Size: total}}})
	base := dirBytes(cache) + dirBytes(pyDir)
	stop := make(chan struct{})
	done := make(chan struct{})
	go func() {
		defer close(done)
		t := time.NewTicker(2 * time.Second)
		defer t.Stop()
		for {
			select {
			case <-stop:
				return
			case <-t.C:
				n := dirBytes(cache) + dirBytes(pyDir) - base
				if n < 0 {
					n = 0
				}
				if n >= total {
					n = total - 1
				}
				tr.bytes(n)
			}
		}
	}()
	var err error
	for _, s := range pyInstallPlan(pv, pkg, ver, tmp, uv, py3) {
		if err = engineStepRunner(s.Label, confined(w, true, s.Argv, env, tmp)); err != nil {
			break
		}
	}
	close(stop)
	<-done
	if err != nil {
		tr.fail(err)
		return err
	}
	tr.clear()
	return nil
}

func installArchive(d *engineDef, sc Scope, rel engineRelease, variant, arch, tmp string) error {
	ba, ok := rel.Backends[variant][arch]
	if !ok {
		return fmt.Errorf("%s %s has no %s build for %s", d.Title, rel.Version, variant, arch)
	}
	assets := []Asset{ba.Asset}
	if ba.Runtime != nil {
		assets = append(assets, *ba.Runtime)
	}
	var total int64
	for _, a := range assets {
		total += a.Size
	}
	tr := newPullTracker(&ModelEntry{ID: "engine-" + d.ID, Files: []ModelFile{{Size: total}}})
	dl := filepath.Join(sc.Data, "downloads")
	for _, a := range assets {
		say("Downloading %s (%s)", a.URL, humanBytes(a.Size))
		say("Expected sha256 %s", a.SHA256)
		file := filepath.Join(dl, a.SHA256)
		if err := resumeDownload(a.URL, a.SHA256, a.Size, file, tr); err != nil {
			tr.fail(err)
			return err
		}
		tr.finishFile(a.Size)
		say("sha256 verified")
		if err := extract(file, a.Format, tmp, a.Strip, a.Rename); err != nil {
			tr.fail(err)
			return err
		}
		os.Remove(file)
	}
	tr.clear()
	return nil
}

func engineSmoke(d *engineDef, sc Scope, dir, variant string) ([]string, error) {
	if engineSmokeHook != nil {
		return engineSmokeHook(d, sc, dir, variant)
	}
	switch {
	case d.Entry == inferEntryName:
		return smokeTest(dir, variant)
	case d.Kind == "python":
		return pythonSmoke(d, sc, dir, variant)
	}
	return radSmoke(d, dir, variant)
}

func radSmoke(d *engineDef, dir, variant string) ([]string, error) {
	cfg := loadInferConfig()
	targets := []string{filepath.Join(dir, d.Binary)}
	if lib := filepath.Join(dir, "lib", "librad_ops.so"); exists(lib) {
		targets = append(targets, lib)
	}
	for _, t := range targets {
		out, _ := sandboxCmd(cfg, dir, "", variant, []string{"/usr/bin/ldd", t}).CombinedOutput()
		var missing []string
		for _, l := range strings.Split(string(out), "\n") {
			if strings.Contains(l, "not found") {
				missing = append(missing, strings.TrimSpace(strings.Split(l, "=>")[0]))
			}
		}
		if len(missing) > 0 {
			return nil, fmt.Errorf("%s needs %s%s", filepath.Base(t), strings.Join(missing, ", "), missingHint(missing))
		}
	}
	out, err := sandboxCmd(cfg, dir, "", variant, []string{filepath.Join(dir, d.Binary), "--help"}).CombinedOutput()
	if err != nil && !strings.Contains(string(out), "serve") {
		return nil, fmt.Errorf("%s --help: %v: %s", d.Binary, err, lastLines(string(out), 6))
	}
	devs := []string{}
	for _, g := range detectHardware().Devices {
		if (variant != "rocm" && g.Vendor == "nvidia") || (variant != "cuda" && g.Vendor == "amd") {
			devs = append(devs, g.Vendor+" "+g.Name)
		}
	}
	return devs, nil
}

const pySmokeScript = `import json,sys,importlib,importlib.metadata as m
r={"version":m.version(sys.argv[1]),"devices":[]}
try:
    import torch
    if torch.cuda.is_available():
        r["devices"]=[torch.cuda.get_device_name(i) for i in range(torch.cuda.device_count())]
except Exception as e:
    r["torch_error"]=str(e)[:300]
importlib.import_module(sys.argv[1])
print(json.dumps(r))`

func pythonExtraBinds(data string) []string {
	var a []string
	if p := filepath.Join(data, "python"); exists(p) {
		a = append(a, "--ro-bind", p, p)
	}
	return append(a, "--tmpfs", "/dev/shm")
}

func pythonSmoke(d *engineDef, sc Scope, dir, variant string) ([]string, error) {
	cfg := loadInferConfig()
	argv := []string{filepath.Join(dir, d.Binary), "-c", pySmokeScript, d.Module}
	c := sandboxCmdExtra(cfg, dir, "", variant, argv, pythonExtraBinds(sc.Data))
	out, err := c.Output()
	if err != nil {
		var stderr string
		if ee, ok := err.(*exec.ExitError); ok {
			stderr = string(ee.Stderr)
		}
		return nil, fmt.Errorf("import %s: %v: %s", d.Module, err, lastLines(stderr, 6))
	}
	return parsePySmoke(out)
}

func parsePySmoke(out []byte) ([]string, error) {
	lines := strings.Split(strings.TrimSpace(string(out)), "\n")
	var r struct {
		Version    string   `json:"version"`
		Devices    []string `json:"devices"`
		TorchError string   `json:"torch_error"`
	}
	if len(lines) == 0 || json.Unmarshal([]byte(lines[len(lines)-1]), &r) != nil || r.Version == "" {
		return nil, fmt.Errorf("the smoke test printed no version: %s", lastLines(string(out), 4))
	}
	if r.TorchError != "" {
		return nil, fmt.Errorf("PyTorch does not load: %s", r.TorchError)
	}
	if r.Devices == nil {
		r.Devices = []string{}
	}
	return r.Devices, nil
}

func engineInstall(d *engineDef, c *Catalog, e *Entry, sc Scope, override string, rel engineRelease) (*inferState, error) {
	arch := hostArch()
	if ok, why := c.supported(e, arch); !ok {
		return nil, fmt.Errorf("%s is not available here: %s", d.Title, why)
	}
	hw := detectHardware()
	sel := *e
	if rel.Backends != nil {
		sel.Backends = rel.Backends
	}
	ch, err := selectVariant(d, &sel, hw, override)
	if err != nil {
		return nil, err
	}
	say("== %s %s, backend %s (%s)", d.Title, rel.Version, ch.Backend, ch.Reason)
	if d.Check != nil {
		if err := d.Check(ch.Backend); err != nil {
			return nil, err
		}
	}
	dir := filepath.Join(sc.Data, "pkgs", d.Entry, rel.Version+"-"+ch.Backend)
	cur, curOK := loadEngineStateIn(d, sc)
	if curOK && cur.Dir == dir && cur.SmokeOK {
		say("%s %s (%s) is already installed in %s", d.Title, rel.Version, ch.Backend, shortPath(dir))
		return cur, nil
	}
	tmp := dir + ".new"
	os.RemoveAll(tmp)
	if err := os.MkdirAll(tmp, 0o755); err != nil {
		return nil, err
	}
	ok := false
	defer func() {
		if !ok {
			os.RemoveAll(tmp)
		}
	}()
	if d.Kind == "python" {
		err = installPython(d, c, e, sc, ch.Backend, rel.Version, tmp)
	} else {
		err = installArchive(d, sc, rel, ch.Backend, arch, tmp)
	}
	if err != nil {
		return nil, err
	}
	if !exists(filepath.Join(tmp, d.Binary)) {
		return nil, fmt.Errorf("%s is missing from the %s install", d.Binary, d.Title)
	}
	os.RemoveAll(dir)
	if err := os.Rename(tmp, dir); err != nil {
		return nil, err
	}
	st := &inferState{Schema: 1, Build: rel.Version, Backend: ch.Backend, Dir: dir, InstalledAt: nowStamp(), Channel: map[bool]string{true: "latest", false: "pinned"}[rel.Latest]}
	say("-> smoke test in the sandbox")
	devs, serr := engineSmoke(d, sc, dir, ch.Backend)
	st.Devices = devs
	if serr != nil {
		st.SmokeError = serr.Error()
		os.RemoveAll(dir)
		return st, fmt.Errorf("smoke test failed, %s was not changed: %v", d.Title, serr)
	}
	st.SmokeOK = true
	if st.Devices == nil {
		st.Devices = []string{}
	}
	if ch.Backend != "cpu" && len(devs) == 0 {
		warnf("%s sees no %s device; check the GPU driver (kwick-agents inference doctor)", d.Title, ch.Backend)
	}
	for _, dv := range devs {
		say("   device %s", dv)
	}
	if err := commitEngineState(d, sc, e, st, cur); err != nil {
		return st, err
	}
	ok = true
	say("%s %s (%s) installed in %s", d.Title, rel.Version, ch.Backend, shortPath(dir))
	return st, nil
}

func inData(sc Scope, p string) bool { return p != "" && strings.HasPrefix(p, sc.Data+"/") }

func commitEngineState(d *engineDef, sc Scope, e *Entry, st, cur *inferState) error {
	if cur != nil && cur.Dir != st.Dir && cur.SmokeOK && exists(filepath.Join(cur.Dir, d.Binary)) {
		p := *cur
		p.Previous = nil
		st.Previous = &p
	}
	var drop []string
	if cur != nil {
		if cur.Dir != st.Dir && st.Previous == nil {
			drop = append(drop, cur.Dir)
		}
		if cur.Previous != nil && cur.Previous.Dir != st.Dir && (st.Previous == nil || cur.Previous.Dir != st.Previous.Dir) {
			drop = append(drop, cur.Previous.Dir)
		}
	}
	state := loadState(sc)
	state.Agents[d.Entry] = &Installed{Name: d.Entry, Version: st.Build, Method: e.Method, Dir: st.Dir, Commands: []string{}, InstalledAt: nowStamp(), Scope: sc.Name()}
	if err := saveState(sc, state); err != nil {
		return err
	}
	if err := writeJSONFile(engineStatePath(sc, d), st, 0o644); err != nil {
		return err
	}
	for _, p := range drop {
		if inData(sc, p) {
			os.RemoveAll(p)
		}
	}
	return nil
}

func engineRollback(d *engineDef, c *Catalog, sc Scope) (*inferState, error) {
	cur, ok := loadEngineStateIn(d, sc)
	if !ok || cur == nil {
		return nil, fmt.Errorf("%s is not installed", d.Title)
	}
	if cur.Previous == nil || !exists(filepath.Join(cur.Previous.Dir, d.Binary)) {
		return nil, fmt.Errorf("there is no earlier %s version to go back to", d.Title)
	}
	e, err := engineEntry(c, d)
	if err != nil {
		return nil, err
	}
	back := *cur.Previous
	now := *cur
	now.Previous = nil
	back.Previous = &now
	state := loadState(sc)
	state.Agents[d.Entry] = &Installed{Name: d.Entry, Version: back.Build, Method: e.Method, Dir: back.Dir, Commands: []string{}, InstalledAt: nowStamp(), Scope: sc.Name()}
	if err := saveState(sc, state); err != nil {
		return nil, err
	}
	if err := writeJSONFile(engineStatePath(sc, d), back, 0o644); err != nil {
		return nil, err
	}
	say("%s is back at %s (%s); %s is kept for one-click return", d.Title, back.Build, back.Backend, now.Build)
	return &back, nil
}

func wantedRelease(d *engineDef, e *Entry, latest bool) (engineRelease, error) {
	if !latest {
		return pinnedRelease(e), nil
	}
	r, err := latestRelease(d, e)
	if err != nil {
		return r, err
	}
	say("Latest %s release: %s%s. Its checksums come from %s, not from KwickOS testing.", d.Title, r.Version, map[bool]string{true: " (" + r.Released + ")", false: ""}[r.Released != ""], map[bool]string{true: "PyPI and uv", false: "GitHub"}[d.Kind == "python"])
	return r, nil
}

var engineServiceRestart = func(d *engineDef) error {
	if !serviceRunning() && !inferSystem {
		return nil
	}
	return restartService()
}

func engineUpdate(d *engineDef, c *Catalog, sc Scope, override string, latest bool) (from string, st *inferState, err error) {
	e, err := engineEntry(c, d)
	if err != nil {
		return "", nil, err
	}
	cur, ok := loadEngineStateIn(d, sc)
	if !ok {
		return "", nil, fmt.Errorf("%s is not installed (kwick-agents inference engine install %s)", d.Title, d.ID)
	}
	from = cur.Build
	rel, err := wantedRelease(d, e, latest)
	if err != nil {
		return from, nil, err
	}
	b := override
	if b == "" {
		b = cur.Backend
	}
	if cur.Build == rel.Version && cur.Backend == b && cur.SmokeOK {
		say("%s %s (%s) is already the %s version", d.Title, cur.Build, cur.Backend, map[bool]string{true: "latest", false: "pinned"}[latest])
		return from, cur, nil
	}
	st, err = engineInstall(d, c, e, sc, b, rel)
	if err != nil {
		return from, st, err
	}
	cfg := loadInferConfig()
	if activeEngine(cfg).ID != d.ID || from == st.Build && cur.Backend == st.Backend {
		return from, st, nil
	}
	if rerr := engineServiceRestart(d); rerr != nil {
		warnf("%s %s did not come up: %v; rolling back to %s", d.Title, st.Build, rerr, from)
		if _, berr := engineRollback(d, c, sc); berr != nil {
			return from, st, fmt.Errorf("%v; the rollback failed too: %v", rerr, berr)
		}
		engineServiceRestart(d)
		return from, st, fmt.Errorf("%s %s failed to serve and was rolled back to %s: %v", d.Title, st.Build, from, rerr)
	}
	return from, st, nil
}

type engineInfo struct {
	ID              string        `json:"id"`
	Title           string        `json:"title"`
	Summary         string        `json:"summary"`
	Kind            string        `json:"kind"`
	Active          bool          `json:"active"`
	Installed       bool          `json:"installed"`
	Version         string        `json:"version,omitempty"`
	Variant         string        `json:"variant,omitempty"`
	Dir             string        `json:"dir,omitempty"`
	SmokeOK         bool          `json:"smoke_ok"`
	SmokeError      string        `json:"smoke_error,omitempty"`
	Channel         string        `json:"channel"`
	Pinned          string        `json:"pinned"`
	Latest          string        `json:"latest,omitempty"`
	LatestChecked   string        `json:"latest_checked,omitempty"`
	Target          string        `json:"target,omitempty"`
	UpdateAvailable bool          `json:"update_available"`
	Previous        string        `json:"previous,omitempty"`
	Supported       bool          `json:"supported"`
	SupportVariant  string        `json:"support_variant,omitempty"`
	SupportReason   string        `json:"support_reason"`
	DownloadSize    int64         `json:"download_size"`
	Formats         []string      `json:"formats"`
	Anthropic       bool          `json:"anthropic"`
	LocalOnly       bool          `json:"local_only"`
	Installing      *DownloadInfo `json:"installing"`
}

func describeEngine(d *engineDef, c *Catalog, cfg *inferConfig, hw Hardware, cache map[string]latestCache) engineInfo {
	in := engineInfo{ID: d.ID, Title: d.Title, Summary: d.Summary, Kind: d.Kind, Active: cfg.engine() == d.ID, Channel: cfg.channel(d.ID), Formats: d.Formats, Anthropic: d.Anthropic, LocalOnly: d.HostBind}
	var e *Entry
	if c != nil {
		e, _ = engineEntry(c, d)
	}
	if e != nil {
		in.Pinned = e.Version
		if ok, why := c.supported(e, hw.Arch); !ok {
			in.SupportReason = why
		} else if ch, err := selectVariant(d, e, hw, ""); err != nil {
			in.SupportReason = err.Error()
		} else {
			in.Supported, in.SupportVariant, in.SupportReason = true, ch.Backend, ch.Reason
			in.DownloadSize = variantDownloadSize(d, e, pinnedRelease(e), ch.Backend, hw.Arch)
		}
	} else {
		in.SupportReason = "not in the catalog of this kwick-agents version"
	}
	if lc, ok := cache[d.ID]; ok {
		in.Latest, in.LatestChecked = lc.Version, lc.Checked
	}
	in.Target = in.Pinned
	if in.Channel == "latest" && in.Latest != "" {
		in.Target = in.Latest
	}
	if st, ok := loadEngineState(d); ok {
		in.Installed = true
		in.Version, in.Variant, in.Dir, in.SmokeOK, in.SmokeError = st.Build, st.Backend, st.Dir, st.SmokeOK, st.SmokeError
		if st.Previous != nil && exists(filepath.Join(st.Previous.Dir, d.Binary)) {
			in.Previous = st.Previous.Build
		}
		in.UpdateAvailable = in.Target != "" && in.Target != st.Build
	}
	in.Installing = loadDownload("engine-" + d.ID)
	if in.Formats == nil {
		in.Formats = []string{}
	}
	return in
}

func allEngines(c *Catalog, cfg *inferConfig, hw Hardware) []engineInfo {
	cache := loadLatestCache()
	out := []engineInfo{}
	for _, d := range engineDefs {
		out = append(out, describeEngine(d, c, cfg, hw, cache))
	}
	return out
}

func engineArg(o iopts, pos []string) (*engineDef, []string, error) {
	if o.engine != "" {
		d, err := findEngine(o.engine)
		return d, pos, err
	}
	if len(pos) > 0 {
		d, err := findEngine(pos[0])
		return d, pos[1:], err
	}
	return activeEngine(loadInferConfig()), pos, nil
}

func engineUsage() error {
	return fmt.Errorf(`usage: kwick-agents inference engine [list] [--json]
       kwick-agents inference engine use ID
       kwick-agents inference engine install ID [--latest] [--backend B]
       kwick-agents inference engine update [ID] [--latest|--pinned]
       kwick-agents inference engine rollback [ID]
       kwick-agents inference engine remove ID
       kwick-agents inference engine versions [ID] [--json]
       kwick-agents inference engine channel ID pinned|latest
engines: llama.cpp, rad, vllm, sglang`)
}

func cmdInferEngine(o iopts, pos []string) error {
	sub := "list"
	if len(pos) > 0 {
		sub, pos = pos[0], pos[1:]
	}
	switch sub {
	case "list", "ls", "status":
		return cmdEngineList(o)
	case "use", "switch":
		if len(pos) != 1 {
			return engineUsage()
		}
		return cmdEngineUse(o, pos[0])
	case "install":
		d, _, err := engineArg(o, pos)
		if err != nil {
			return err
		}
		return cmdEngineInstall(o, d)
	case "update", "upgrade":
		d, _, err := engineArg(o, pos)
		if err != nil {
			return err
		}
		return cmdEngineUpdate(o, d)
	case "rollback":
		d, _, err := engineArg(o, pos)
		if err != nil {
			return err
		}
		return cmdEngineRollback(o, d)
	case "remove", "uninstall":
		d, _, err := engineArg(o, pos)
		if err != nil {
			return err
		}
		return cmdEngineRemove(o, d)
	case "versions":
		if len(pos) == 0 && o.engine == "" {
			return cmdEngineVersions(o, engineDefs)
		}
		d, _, err := engineArg(o, pos)
		if err != nil {
			return err
		}
		return cmdEngineVersions(o, []*engineDef{d})
	case "channel":
		if len(pos) != 2 {
			return engineUsage()
		}
		d, err := findEngine(pos[0])
		if err != nil {
			return err
		}
		return setEngineChannel(o, d, pos[1])
	}
	return engineUsage()
}

func cmdEngineList(o iopts) error {
	c, _ := loadCatalog()
	cfg := loadInferConfig()
	list := allEngines(c, cfg, detectHardware())
	if o.json {
		emitJSON(map[string]any{"schema": 1, "active": cfg.engine(), "engines": list})
		return nil
	}
	for _, x := range list {
		mark := " "
		if x.Active {
			mark = "*"
		}
		state := "not installed"
		if x.Installed {
			state = x.Version + " (" + x.Variant + ")"
			if x.UpdateAvailable {
				state += ", update to " + x.Target
			}
		}
		sup := "supported: " + x.SupportVariant
		if !x.Supported {
			sup = "not here: " + x.SupportReason
		}
		fmt.Printf("%s %-10s %-28s %-6s channel  tested %-10s %s\n", mark, x.ID, state, x.Channel, x.Pinned, sup)
		fmt.Printf("  %s\n", x.Summary)
	}
	return nil
}

func cmdEngineUse(o iopts, id string) error {
	d, err := findEngine(id)
	if err != nil {
		return err
	}
	if _, ok := loadEngineState(d); !ok {
		return fmt.Errorf("%s is not installed (kwick-agents inference engine install %s)", d.Title, d.ID)
	}
	cfg := loadInferConfig()
	prev := cfg.engine()
	cfg.Engine = d.ID
	if err := saveInferConfig(cfg); err != nil {
		return err
	}
	if err := writeEndpoint(cfg); err != nil {
		warnf("cannot write %s: %v", endpointPath(), err)
	}
	if cfg.Model != "" {
		if mc, err := loadModelCatalog(); err == nil {
			if m, err := mc.find(cfg.Model); err == nil && !d.canRun(m) {
				warnf("%s cannot serve %s (%s); pick a model it can run: kwick-agents inference models", d.Title, m.ID, m.format())
			}
		}
	}
	auditLog(auditEntry{Agent: "inference", Tool: "cli", Capability: "inference.manage", Decision: "engine", OK: true, Summary: "engine " + prev + " -> " + d.ID})
	if o.json {
		emitJSON(map[string]any{"schema": 1, "ok": true, "engine": d.ID, "previous": prev})
	} else {
		say("%s now serves the endpoint %s/v1 (same key and model name %q; agents need no change)", d.Title, cfg.baseURL(), inferAlias)
		if !d.HostBind {
			say("Note: %s listens on every network interface; the API key is still required for every request", d.Title)
		}
	}
	if prev != d.ID && (serviceRunning() || inferSystem && getServiceStatus(cfg).Running) {
		return restartService()
	}
	return nil
}

func cmdEngineInstall(o iopts, d *engineDef) error {
	c, err := loadCatalog()
	if err != nil {
		return err
	}
	e, err := engineEntry(c, d)
	if err != nil {
		return err
	}
	if inferSystem && !isRoot() {
		return reexecRoot(append([]string{"inference"}, inferRawArgs...))
	}
	cfg := loadInferConfig()
	latest := o.latest || (!o.pinned && cfg.channel(d.ID) == "latest")
	rel, err := wantedRelease(d, e, latest)
	if err != nil {
		return err
	}
	sc := inferScope()
	unlock, err := lockScope(sc)
	if err != nil {
		return err
	}
	b := wantedBackendFor(o, d)
	if b == "" && d.Entry != inferEntryName {
		b = os.Getenv("KWICK_INFERENCE_BACKEND")
	}
	st, err := engineInstall(d, c, e, sc, b, rel)
	unlock()
	if err == nil && (o.latest || o.pinned) {
		setChannel(cfg, d, latest)
	}
	if o.json {
		res := map[string]any{"schema": 1, "ok": err == nil, "engine": d.ID, "state": st}
		if err != nil {
			res["error"] = err.Error()
		}
		emitJSON(res)
	}
	return err
}

func setChannel(cfg *inferConfig, d *engineDef, latest bool) {
	if cfg.Channels == nil {
		cfg.Channels = map[string]string{}
	}
	if latest {
		cfg.Channels[d.ID] = "latest"
	} else {
		delete(cfg.Channels, d.ID)
	}
	saveInferConfig(cfg)
}

func setEngineChannel(o iopts, d *engineDef, ch string) error {
	if ch != "pinned" && ch != "latest" {
		return fmt.Errorf("the channel is pinned or latest")
	}
	cfg := loadInferConfig()
	setChannel(cfg, d, ch == "latest")
	if o.json {
		emitJSON(map[string]any{"schema": 1, "ok": true, "engine": d.ID, "channel": ch})
	} else {
		say("%s follows the %s channel; apply it with: kwick-agents inference engine update %s", d.Title, ch, d.ID)
	}
	return nil
}

func cmdEngineUpdate(o iopts, d *engineDef) error {
	c, err := loadCatalog()
	if err != nil {
		return err
	}
	if inferSystem && !isRoot() {
		return reexecRoot(append([]string{"inference"}, inferRawArgs...))
	}
	cfg := loadInferConfig()
	latest := o.latest || (!o.pinned && cfg.channel(d.ID) == "latest")
	sc := inferScope()
	unlock, err := lockScope(sc)
	if err != nil {
		return err
	}
	from, st, err := engineUpdate(d, c, sc, wantedBackendFor(o, d), latest)
	unlock()
	if err == nil && (o.latest || o.pinned) {
		setChannel(cfg, d, latest)
	}
	if o.json {
		r := map[string]any{"name": d.Entry, "engine": d.ID, "from": from, "scope": sc.Name(), "ok": err == nil}
		if err != nil {
			r["error"] = err.Error()
		}
		if st != nil {
			r["to"], r["backend"] = st.Build, st.Backend
		}
		emitJSON(map[string]any{"schema": 1, "updated": []any{r}})
	}
	return err
}

func wantedBackendFor(o iopts, d *engineDef) string {
	if o.backend != "" {
		return o.backend
	}
	if v := os.Getenv("KWICK_INFERENCE_BACKEND"); v != "" && d.Entry == inferEntryName {
		return v
	}
	if d.Entry == inferEntryName {
		return loadInferConfig().Backend
	}
	return ""
}

func cmdEngineRollback(o iopts, d *engineDef) error {
	c, err := loadCatalog()
	if err != nil {
		return err
	}
	if inferSystem && !isRoot() {
		return reexecRoot(append([]string{"inference"}, inferRawArgs...))
	}
	sc := inferScope()
	unlock, err := lockScope(sc)
	if err != nil {
		return err
	}
	st, err := engineRollback(d, c, sc)
	unlock()
	if err == nil && activeEngine(loadInferConfig()).ID == d.ID {
		err = engineServiceRestart(d)
	}
	if o.json {
		r := map[string]any{"schema": 1, "ok": err == nil, "engine": d.ID}
		if st != nil {
			r["version"] = st.Build
		}
		if err != nil {
			r["error"] = err.Error()
		}
		emitJSON(r)
	}
	return err
}

func cmdEngineRemove(o iopts, d *engineDef) error {
	if inferSystem && !isRoot() {
		return reexecRoot(append([]string{"inference"}, inferRawArgs...))
	}
	c, err := loadCatalog()
	if err != nil {
		return err
	}
	cfg := loadInferConfig()
	active := cfg.engine() == d.ID
	if active && serviceRunning() {
		stopService()
	}
	sc := inferScope()
	unlock, err := lockScope(sc)
	if err != nil {
		return err
	}
	defer unlock()
	if err := removeEntry(c, sc, d.Entry); err != nil {
		return err
	}
	os.Remove(engineStatePath(sc, d))
	if active && d.ID != llamaEngine().ID {
		cfg.Engine = ""
		saveInferConfig(cfg)
		writeEndpoint(cfg)
		say("%s removed; llama.cpp serves the endpoint again once it is installed", d.Title)
		return nil
	}
	say("%s removed; models in %s and settings in %s are kept", d.Title, shortPath(inferModelsDir()), shortPath(inferConfigDir()))
	return nil
}

type versionsRow struct {
	ID        string `json:"id"`
	Title     string `json:"title"`
	Channel   string `json:"channel"`
	Pinned    string `json:"pinned"`
	Installed string `json:"installed,omitempty"`
	Previous  string `json:"previous,omitempty"`
	Latest    string `json:"latest,omitempty"`
	Released  string `json:"latest_released,omitempty"`
	Error     string `json:"error,omitempty"`
}

func cmdEngineVersions(o iopts, defs []*engineDef) error {
	c, err := loadCatalog()
	if err != nil {
		return err
	}
	cfg := loadInferConfig()
	rows := []versionsRow{}
	for _, d := range defs {
		r := versionsRow{ID: d.ID, Title: d.Title, Channel: cfg.channel(d.ID)}
		e, err := engineEntry(c, d)
		if err != nil {
			r.Error = err.Error()
			rows = append(rows, r)
			continue
		}
		r.Pinned = e.Version
		if st, ok := loadEngineState(d); ok {
			r.Installed = st.Build
			if st.Previous != nil {
				r.Previous = st.Previous.Build
			}
		}
		if lr, err := latestRelease(d, e); err != nil {
			r.Error = err.Error()
		} else {
			r.Latest, r.Released = lr.Version, lr.Released
		}
		rows = append(rows, r)
	}
	if o.json {
		emitJSON(map[string]any{"schema": 1, "engines": rows})
		return nil
	}
	for _, r := range rows {
		fmt.Printf("%-10s %-6s channel  tested %-10s installed %-10s previous %-10s latest %s %s\n", r.ID, r.Channel, r.Pinned, dash(r.Installed), dash(r.Previous), dash(r.Latest), r.Error)
	}
	return nil
}

func dash(s string) string {
	if s == "" {
		return "-"
	}
	return s
}

func engineInstallEntry(c *Catalog, sc Scope, e *Entry, o opts) error {
	d := engineByEntry(e.Name)
	if d == nil {
		return fmt.Errorf("%s is not a known inference engine", e.Name)
	}
	rel := pinnedRelease(e)
	if o.latest {
		r, err := latestRelease(d, e)
		if err != nil {
			return err
		}
		rel = r
	}
	b := ""
	if cur, ok := loadEngineStateIn(d, sc); ok {
		b = cur.Backend
	}
	_, err := engineInstall(d, c, e, sc, b, rel)
	return err
}

func gpuUtilization(hw Hardware) float64 {
	f := 0.9
	if hw.Unified && hw.RAMMB > 0 {
		f = float64(hw.MemoryBudgetMB) / float64(hw.RAMMB)
	} else {
		for _, g := range hw.Devices {
			if g.Vendor != hw.Accelerator || g.VRAMMB <= 0 || g.Unified {
				continue
			}
			x := float64(g.VRAMMB-displayHeadroomMB(g)) / float64(g.VRAMMB)
			if x < f {
				f = x
			}
		}
	}
	if f > 0.92 {
		f = 0.92
	}
	if f < 0.5 {
		f = 0.5
	}
	return float64(int(f*100)) / 100
}

func tensorParallel(hw Hardware) int {
	if hw.Unified {
		return 1
	}
	n := 0
	for _, g := range hw.Devices {
		if g.Vendor == hw.Accelerator && g.VRAMMB > 0 && !g.Unified {
			n++
		}
	}
	tp := 1
	for tp*2 <= n {
		tp *= 2
	}
	return tp
}

func toolParser(d *engineDef, m *ModelEntry) string {
	if m == nil {
		return ""
	}
	if p, ok := m.ToolParser[d.ID]; ok {
		return p
	}
	name := strings.ToLower(m.Family + " " + m.Repo + " " + m.ID)
	keys := make([]string, 0, len(d.Parsers))
	for k := range d.Parsers {
		keys = append(keys, k)
	}
	sort.Slice(keys, func(i, j int) bool {
		return len(keys[i]) > len(keys[j]) || len(keys[i]) == len(keys[j]) && keys[i] < keys[j]
	})
	for _, k := range keys {
		if strings.Contains(name, k) {
			return d.Parsers[k]
		}
	}
	return ""
}

const pyLauncher = "import runpy,sys;k=open(sys.argv[1]).read().strip();m=sys.argv[2];sys.argv=sys.argv[3:]+['--api-key',k];runpy.run_module(m,run_name='__main__',alter_sys=True)"

func pythonLaunch(d *engineDef, p serveParams) []string {
	a := []string{filepath.Join(p.St.Dir, d.Binary), "-c", pyLauncher, filepath.Join(p.Run, "api-key")}
	return append(a, d.Launch...)
}

func vllmArgs(p serveParams) []string {
	d, _ := findEngine("vllm")
	a := append(pythonLaunch(d, p), p.Path, "--host", p.Cfg.host(), "--port", strconv.Itoa(p.Cfg.port()),
		"--served-model-name", inferAlias, "--max-model-len", strconv.FormatInt(p.Ctx, 10))
	if p.St.Backend != "cpu" {
		a = append(a, "--gpu-memory-utilization", strconv.FormatFloat(p.GPUUtil, 'f', 2, 64))
		if p.TP > 1 {
			a = append(a, "--tensor-parallel-size", strconv.Itoa(p.TP))
		}
	}
	if tp := toolParser(d, p.Model); tp != "" {
		a = append(a, "--enable-auto-tool-choice", "--tool-call-parser", tp)
	}
	return a
}

func sglangArgs(p serveParams) []string {
	d, _ := findEngine("sglang")
	frac := p.GPUUtil - 0.05
	a := append(pythonLaunch(d, p), "--model-path", p.Path, "--host", p.Cfg.host(), "--port", strconv.Itoa(p.Cfg.port()),
		"--served-model-name", inferAlias, "--context-length", strconv.FormatInt(p.Ctx, 10),
		"--mem-fraction-static", strconv.FormatFloat(frac, 'f', 2, 64))
	if p.TP > 1 {
		a = append(a, "--tp-size", strconv.Itoa(p.TP))
	}
	if tp := toolParser(d, p.Model); tp != "" {
		a = append(a, "--tool-call-parser", tp)
	}
	return a
}

func radArgs(p serveParams) []string {
	a := []string{filepath.Join(p.St.Dir, "rad"), "serve", "-m", p.Path, "--port", strconv.Itoa(p.Cfg.port()), "--ctx", strconv.FormatInt(p.Ctx, 10)}
	if p.TP > 1 {
		a = append(a, "--tp", strconv.Itoa(p.TP))
	}
	return a
}

func radEnv(p serveParams) []string {
	env := append(sandboxEnv(), "RAD_API_KEY="+p.Key)
	if p.St.Backend == "cuda" || p.St.Backend == "rocm" {
		env = append(env, "RAD_BACKEND="+p.St.Backend)
	}
	return env
}

func pythonEnv(p serveParams) []string {
	env := []string{"PATH=" + filepath.Join(p.St.Dir, "venv", "bin") + ":/usr/bin:/bin", "HOME=/tmp", "LANG=C.UTF-8", "TMPDIR=/tmp", "XDG_CACHE_HOME=/tmp/cache",
		"HF_HOME=/tmp/hf", "HF_HUB_OFFLINE=1", "TRANSFORMERS_OFFLINE=1", "HF_HUB_DISABLE_TELEMETRY=1", "VLLM_NO_USAGE_STATS=1", "DO_NOT_TRACK=1", "PYTHONNOUSERSITE=1", "PYTHONUNBUFFERED=1"}
	if p.St.Backend == "cpu" && p.Model != nil {
		var gb int64
		if sh, err := modelShape(p.Model); err == nil {
			gb = (kvBytes(sh, p.Ctx) >> 30) + 1
		}
		if gb > 0 {
			env = append(env, "VLLM_CPU_KVCACHE_SPACE="+strconv.FormatInt(gb, 10))
		}
	}
	if p.Variant != nil {
		env = append(env, p.Variant.Env...)
	}
	return env
}

func computeFitFor(d *engineDef, sh ModelShape, hw Hardware, ctx int64) Fit {
	if d == nil || d.Entry == inferEntryName {
		return computeFit(sh, hw, ctx)
	}
	s := sh
	s.WeightsB += d.OverheadMB << 20
	s.ExpertB = 0
	h := hw
	f := computeFit(s, h, ctx)
	f.WeightsMB -= d.OverheadMB
	f.OverheadMB += d.OverheadMB
	if f.Verdict == "moe-offload" || f.Verdict == "cpu-split" {
		f.Verdict = "no"
		f.MaxCtx = 0
		f.Reason = fmt.Sprintf("%s keeps the whole model in GPU memory: it needs %s with %s context, the GPU has %s", d.Title, gbLabel(f.NeedMB), ctxLabel(f.Ctx), gbLabel(hw.MemoryBudgetMB))
	}
	return f
}

func serveContext(cfg *inferConfig, d *engineDef, m *ModelEntry, hw Hardware) int64 {
	ctx := int64(cfg.ctx())
	if sh, err := modelShape(m); err == nil {
		if sh.ContextMax > 0 && ctx > sh.ContextMax {
			ctx = sh.ContextMax
		}
		f := computeFitFor(d, sh, hw, 4096)
		if f.Verdict != "no" && f.MaxCtx > 0 && f.MaxCtx < ctx {
			ctx = f.MaxCtx
		}
	}
	if ctx < 2048 {
		ctx = 2048
	}
	return ctx
}

func engineServe(d *engineDef, st *inferState, cfg *inferConfig, hw Hardware, m *ModelEntry, key string) (argv, env, extra []string) {
	p := serveParams{Cfg: cfg, St: st, Run: inferRunDir(), HW: hw, Model: m, Key: key, GPUUtil: gpuUtilization(hw), TP: tensorParallel(hw)}
	if d.Entry == inferEntryName {
		return d.Args(p), d.Env(p), nil
	}
	p.Path = modelServePath(m)
	p.Ctx = serveContext(cfg, d, m, hw)
	if c, err := loadCatalog(); err == nil {
		if e, err := engineEntry(c, d); err == nil {
			p.Variant = e.Variants[st.Backend]
		}
	}
	if d.Kind == "python" {
		extra = pythonExtraBinds(filepath.Dir(filepath.Dir(filepath.Dir(st.Dir))))
	}
	return d.Args(p), d.Env(p), extra
}
