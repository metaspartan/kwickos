package main

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func gpu(vendor, drv, cuda, cc string, vram int64) GPUDevice {
	d := GPUDevice{Vendor: vendor, Name: vendor + " GPU", VRAMMB: vram, DriverVersion: drv, CUDAVersion: cuda, ComputeCap: cc}
	if vendor == "nvidia" {
		d.Driver = "nvidia"
	} else {
		d.Driver = "amdgpu"
	}
	return d
}

func TestEngineRegistryAndCatalog(t *testing.T) {
	testEnv(t)
	c, err := loadCatalog()
	if err != nil {
		t.Fatal(err)
	}
	var ids []string
	for _, d := range engineDefs {
		ids = append(ids, d.ID)
		e, err := engineEntry(c, d)
		if err != nil {
			t.Fatalf("%s: %v", d.ID, err)
		}
		if e.Method != "inference" && e.Method != "inference-engine" {
			t.Fatalf("%s: method %s", d.ID, e.Method)
		}
		if githubRepo(e) == "" {
			t.Fatalf("%s: no GitHub repository for the latest channel", d.ID)
		}
		if d.Kind == "python" && (e.Runtime != "uv" || e.PyPI == "") {
			t.Fatalf("%s: python engines need the uv runtime and a PyPI name", d.ID)
		}
		if d.Kind == "python" {
			for v, pv := range e.Variants {
				if pv.Python == "" || len(pv.Arch) == 0 || pv.DownloadSize <= 0 {
					t.Fatalf("%s/%s: incomplete variant %+v", d.ID, v, pv)
				}
			}
		}
	}
	if strings.Join(ids, " ") != "llama.cpp rad vllm sglang" {
		t.Fatal(ids)
	}
	rad := c.byName["inference-rad"]
	if rad.Version != "0.42.0" || len(rad.Backends) != 3 {
		t.Fatalf("%+v", rad)
	}
	for b, arches := range rad.Backends {
		for a, ba := range arches {
			if !sha256Re.MatchString(ba.SHA256) || ba.Size <= 0 || ba.Strip != 1 || !strings.Contains(ba.URL, "/v0.42.0/rad-0.42.0-linux-") {
				t.Fatalf("rad %s/%s not pinned: %+v", b, a, ba)
			}
		}
	}
	if rad.Backends["universal"]["amd64"].SHA256 != "03080b5f43b098302abb458417224147f76de6716e14ed5ed093bea18882fb24" {
		t.Fatal("universal sha256 differs from SHA256SUMS.txt")
	}
	for _, alias := range []string{"llamacpp", "LLAMA.CPP", "inference-vllm", "rad"} {
		if _, err := findEngine(alias); err != nil {
			t.Fatal(alias, err)
		}
	}
	if _, err := findEngine("ollama"); err == nil {
		t.Fatal("unknown engine accepted")
	}
	cfg := &inferConfig{}
	if activeEngine(cfg).ID != "llama.cpp" || cfg.channel("vllm") != "pinned" {
		t.Fatal("llama.cpp on the pinned channel is not the default")
	}
	cfg.Engine, cfg.Channels = "vLLM", map[string]string{"vllm": "latest"}
	if activeEngine(cfg).ID != "vllm" || cfg.channel("vllm") != "latest" {
		t.Fatal(cfg)
	}
	cfg.Engine = "bogus"
	if activeEngine(cfg).ID != "llama.cpp" {
		t.Fatal("a bad engine name in the config must fall back to llama.cpp")
	}
}

func TestSelectEngineVariant(t *testing.T) {
	testEnv(t)
	c, _ := loadCatalog()
	pick := func(id string, hw Hardware) (string, error) {
		d, _ := findEngine(id)
		e, _ := engineEntry(c, d)
		ch, err := selectVariant(d, e, hw, "")
		return ch.Backend, err
	}
	nvNew := buildHardware([]GPUDevice{gpu("nvidia", "590.48", "13.1", "8.9", 24564)}, 65536, "amd64")
	nvOld := buildHardware([]GPUDevice{gpu("nvidia", "550.10", "12.4", "8.6", 24564)}, 65536, "amd64")
	turing := buildHardware([]GPUDevice{gpu("nvidia", "590.48", "13.1", "7.5", 11264)}, 32768, "amd64")
	amd := buildHardware([]GPUDevice{gpu("amd", "", "", "", 16368)}, 65536, "amd64")
	amdArm := buildHardware([]GPUDevice{gpu("amd", "", "", "", 16368)}, 65536, "arm64")
	cpu := buildHardware(nil, 32768, "amd64")
	cases := []struct {
		id   string
		hw   Hardware
		want string
		err  string
	}{
		{"rad", nvNew, "cuda", ""},
		{"vllm", nvNew, "cuda", ""},
		{"sglang", nvNew, "cuda", ""},
		{"vllm", nvOld, "", "580"},
		{"sglang", nvOld, "", "580"},
		{"rad", nvOld, "cuda", ""},
		{"rad", turing, "", "compute capability 8.0"},
		{"vllm", turing, "cuda", ""},
		{"rad", amd, "rocm", ""},
		{"vllm", amd, "rocm", ""},
		{"sglang", amd, "", "rocm"},
		{"rad", amdArm, "", "no rocm build for arm64"},
		{"rad", cpu, "", "needs an NVIDIA GPU"},
		{"vllm", cpu, "cpu", ""},
		{"sglang", cpu, "", "Docker"},
		{"llama.cpp", cpu, "cpu", ""},
	}
	for _, x := range cases {
		got, err := pick(x.id, x.hw)
		if x.err != "" {
			if err == nil || !strings.Contains(err.Error(), x.err) {
				t.Fatalf("%s on %s: %q %v, want an error with %q", x.id, x.hw.Accelerator, got, err, x.err)
			}
			continue
		}
		if err != nil || got != x.want {
			t.Fatalf("%s on %s: %q %v, want %q", x.id, x.hw.Accelerator, got, err, x.want)
		}
	}
	d, _ := findEngine("rad")
	e, _ := engineEntry(c, d)
	if _, err := selectVariant(d, e, cpu, "universal"); err != nil {
		t.Fatal("an explicit backend must be allowed", err)
	}
	if _, err := selectVariant(d, e, cpu, "metal"); err == nil {
		t.Fatal("unknown backend accepted")
	}
	info := describeEngine(d, c, &inferConfig{}, nvNew, nil)
	if !info.Supported || info.SupportVariant != "cuda" || info.DownloadSize != 6306960 || info.Pinned != "0.42.0" || info.LocalOnly {
		t.Fatalf("%+v", info)
	}
}

func TestPythonInstallPlan(t *testing.T) {
	testEnv(t)
	c, _ := loadCatalog()
	e := c.byName["inference-vllm"]
	plan := pyInstallPlan(e.Variants["cuda"], "vllm", "0.34.0", "/d", "/uv/uv", "")
	if len(plan) != 2 {
		t.Fatal(plan)
	}
	if got := strings.Join(plan[0].Argv, " "); got != "/uv/uv venv --relocatable --python 3.12 /d/venv" {
		t.Fatal(got)
	}
	if got := strings.Join(plan[1].Argv, " "); got != "/uv/uv pip install --python /d/venv/bin/python vllm==0.34.0 --torch-backend auto" {
		t.Fatal(got)
	}
	cpu := strings.Join(pyInstallPlan(e.Variants["cpu"], "vllm", "0.35.1", "/d", "/uv/uv", "")[1].Argv, " ")
	if !strings.Contains(cpu, "vllm==0.35.1 --extra-index-url https://wheels.vllm.ai/0.35.1/cpu --torch-backend cpu") {
		t.Fatal(cpu)
	}
	rocm := strings.Join(pyInstallPlan(e.Variants["rocm"], "vllm", "0.34.0", "/d", "/uv/uv", "")[1].Argv, " ")
	if !strings.Contains(rocm, "--extra-index-url https://wheels.vllm.ai/rocm/") || strings.Contains(rocm, "torch-backend") {
		t.Fatal(rocm)
	}
	sg := strings.Join(pyInstallPlan(c.byName["inference-sglang"].Variants["cuda"], "sglang", "1.0.0", "/d", "/uv/uv", "")[1].Argv, " ")
	if !strings.HasSuffix(sg, "sglang==1.0.0 --prerelease allow") {
		t.Fatal(sg)
	}
	pip := pyInstallPlan(e.Variants["cpu"], "vllm", "0.34.0", "/d", "", "/usr/bin/python3")
	if strings.Join(pip[0].Argv, " ") != "/usr/bin/python3 -m venv /d/venv" {
		t.Fatal(pip[0].Argv)
	}
	if got := strings.Join(pip[1].Argv, " "); got != "/d/venv/bin/python -m pip install --no-input vllm==0.34.0 --extra-index-url https://wheels.vllm.ai/0.34.0/cpu --extra-index-url https://download.pytorch.org/whl/cpu" {
		t.Fatal(got)
	}
}

func TestLatestFromGitHubAndPyPI(t *testing.T) {
	testEnv(t)
	c, _ := loadCatalog()
	var srvURL string
	sums := "478478e7c93f49477cb6ce8523517cc0c82cac6e4eaa72d46473b2836264394f  rad-0.43.0-linux-x86_64-rocm.tar.gz\n"
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		dl := srvURL + "/metaspartan/RAD/releases/download/v0.43.0/"
		switch r.URL.Path {
		case "/repos/metaspartan/RAD/releases":
			json.NewEncoder(w).Encode([]ghRelease{{Tag: "v0.44.0-rc1", Prerelease: true}, {Tag: "v0.43.0", Published: "2026-12-20T10:00:00Z", Assets: []ghAsset{
				{Name: "rad-0.43.0-linux-x86_64-cuda.tar.gz", Size: 7000000, URL: dl + "rad-0.43.0-linux-x86_64-cuda.tar.gz", Digest: "sha256:" + strings.Repeat("a", 64)},
				{Name: "rad-0.43.0-linux-x86_64-rocm.tar.gz", Size: 9000000, URL: dl + "rad-0.43.0-linux-x86_64-rocm.tar.gz"},
				{Name: "rad-0.43.0-linux-x86_64-universal.tar.gz", Size: 12000000, URL: "https://evil.example/rad.tar.gz", Digest: "sha256:" + strings.Repeat("b", 64)},
				{Name: "SHA256SUMS.txt", Size: int64(len(sums)), URL: dl + "SHA256SUMS.txt"},
			}}})
		case "/metaspartan/RAD/releases/download/v0.43.0/SHA256SUMS.txt":
			io.WriteString(w, sums)
		case "/repos/ggml-org/llama.cpp/releases":
			var as []ghAsset
			for _, n := range []string{"llama-b12900-bin-ubuntu-x64.tar.gz", "llama-b12900-bin-ubuntu-cuda-13.5-x64.tar.gz", "cudart-llama-b12900-bin-ubuntu-cuda-13.5-x64.tar.gz"} {
				as = append(as, ghAsset{Name: n, Size: 100, URL: srvURL + "/ggml-org/llama.cpp/releases/download/b12900/" + n, Digest: "sha256:" + strings.Repeat("c", 64)})
			}
			json.NewEncoder(w).Encode([]ghRelease{{Tag: "v1.1.0", Assets: []ghAsset{{Name: "nightly-tag.txt", URL: srvURL + "/x"}}}, {Tag: "b12900", Prerelease: true, Published: "2026-12-21T00:00:00Z", Assets: as}})
		case "/pypi/vllm/json":
			io.WriteString(w, `{"info":{"version":"0.35.0"},"releases":{"0.35.0":[{"filename":"vllm-0.35.0-cp38-abi3-manylinux_2_28_x86_64.whl","size":240000000,"upload_time_iso_8601":"2026-12-18T08:00:00Z"}]}}`)
		default:
			w.WriteHeader(404)
		}
	}))
	defer srv.Close()
	srvURL = srv.URL
	oldGH, oldDL, oldPy := ghAPIBase, ghDownloadBase, pypiBase
	ghAPIBase, ghDownloadBase, pypiBase = srv.URL, srv.URL+"/", srv.URL
	defer func() { ghAPIBase, ghDownloadBase, pypiBase = oldGH, oldDL, oldPy }()

	rad, _ := findEngine("rad")
	r, err := latestRelease(rad, c.byName["inference-rad"])
	if err != nil {
		t.Fatal(err)
	}
	if r.Version != "0.43.0" || r.Released != "2026-12-20" || !r.Latest {
		t.Fatalf("%+v", r)
	}
	if a := r.Backends["cuda"]["amd64"]; a.SHA256 != strings.Repeat("a", 64) || a.Size != 7000000 || a.Strip != 1 || a.Format != "tar.gz" {
		t.Fatalf("cuda from the asset digest: %+v", a)
	}
	if a := r.Backends["rocm"]["amd64"]; a.SHA256 != "478478e7c93f49477cb6ce8523517cc0c82cac6e4eaa72d46473b2836264394f" {
		t.Fatalf("rocm from SHA256SUMS.txt: %+v", a)
	}
	if _, ok := r.Backends["universal"]; ok {
		t.Fatal("an asset hosted outside the release was accepted")
	}
	if _, ok := r.Backends["cuda"]["arm64"]; ok {
		t.Fatal("a build missing from the release was invented")
	}
	llama := llamaEngine()
	lr, err := latestRelease(llama, c.byName["inference"])
	if err != nil {
		t.Fatal(err)
	}
	cu := lr.Backends["cuda13"]["amd64"]
	if lr.Version != "b12900" || cu.Runtime == nil || !strings.HasSuffix(cu.Runtime.URL, "/cudart-llama-b12900-bin-ubuntu-cuda-13.5-x64.tar.gz") || len(lr.Backends) != 2 {
		t.Fatalf("%+v", lr)
	}
	vl, _ := findEngine("vllm")
	pr, err := latestRelease(vl, c.byName["inference-vllm"])
	if err != nil || pr.Version != "0.35.0" || pr.Released != "2026-12-18" {
		t.Fatal(pr, err)
	}
	cfg := &inferConfig{Channels: map[string]string{"vllm": "latest"}}
	info := describeEngine(vl, c, cfg, buildHardware(nil, 32768, "amd64"), loadLatestCache())
	if info.Latest != "0.35.0" || info.Target != "0.35.0" || info.Channel != "latest" || info.Pinned != "0.34.0" {
		t.Fatalf("%+v", info)
	}
	info = describeEngine(vl, c, &inferConfig{}, buildHardware(nil, 32768, "amd64"), loadLatestCache())
	if info.Target != "0.34.0" {
		t.Fatalf("pinned channel targets %s", info.Target)
	}
	if _, err := releaseFromGitHub(rad, c.byName["inference-rad"], "metaspartan/RAD", ghRelease{Tag: "v0.44.0"}); err == nil {
		t.Fatal("a release without assets was accepted")
	}
}

func tarGz(t *testing.T, files map[string]string) []byte {
	t.Helper()
	var buf bytes.Buffer
	gz := gzip.NewWriter(&buf)
	tw := tar.NewWriter(gz)
	for n, body := range files {
		tw.WriteHeader(&tar.Header{Name: n, Mode: 0o755, Size: int64(len(body)), Typeflag: tar.TypeReg})
		tw.Write([]byte(body))
	}
	tw.Close()
	gz.Close()
	return buf.Bytes()
}

func sumHex(b []byte) string {
	h := sha256.Sum256(b)
	return hex.EncodeToString(h[:])
}

func radTestCatalog(t *testing.T, base string, pinned []byte) string {
	t.Helper()
	b, err := os.ReadFile(catalogFile())
	if err != nil {
		t.Fatal(err)
	}
	var raw map[string]any
	json.Unmarshal(b, &raw)
	for _, x := range raw["entries"].([]any) {
		e := x.(map[string]any)
		if e["name"] != "inference-rad" {
			continue
		}
		e["source"] = "https://github.com/metaspartan/RAD"
		e["backends"] = map[string]any{"universal": map[string]any{"amd64": map[string]any{
			"url": base + "/metaspartan/RAD/releases/download/v0.42.0/rad-0.42.0-linux-x86_64-universal.tar.gz", "sha256": sumHex(pinned), "size": len(pinned), "format": "tar.gz", "strip": 1}}}
	}
	out, _ := json.Marshal(raw)
	p := filepath.Join(t.TempDir(), "catalog.json")
	os.WriteFile(p, out, 0o644)
	return p
}

func TestEngineInstallUpdateRollback(t *testing.T) {
	testEnv(t)
	if hostArch() != "amd64" {
		t.Skip("the test release is amd64 only")
	}
	v42 := tarGz(t, map[string]string{"rad-0.42.0/rad": "#!/bin/sh\necho 42\n", "rad-0.42.0/lib/cuda/librad_ops.so": "x"})
	v43 := tarGz(t, map[string]string{"rad-0.43.0/rad": "#!/bin/sh\necho 43\n", "rad-0.43.0/lib/cuda/librad_ops.so": "y"})
	v44 := tarGz(t, map[string]string{"rad-0.44.0/rad": "#!/bin/sh\necho 44\n"})
	latest := "0.43.0"
	var srvURL string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch {
		case r.URL.Path == "/repos/metaspartan/RAD/releases":
			body := map[string][]byte{"0.43.0": v43, "0.44.0": v44}[latest]
			n := "rad-" + latest + "-linux-x86_64-universal.tar.gz"
			json.NewEncoder(w).Encode([]ghRelease{{Tag: "v" + latest, Assets: []ghAsset{{Name: n, Size: int64(len(body)), URL: srvURL + "/metaspartan/RAD/releases/download/v" + latest + "/" + n, Digest: "sha256:" + sumHex(body)}}}})
		case strings.HasSuffix(r.URL.Path, "rad-0.42.0-linux-x86_64-universal.tar.gz"):
			w.Write(v42)
		case strings.HasSuffix(r.URL.Path, "rad-0.43.0-linux-x86_64-universal.tar.gz"):
			w.Write(v43)
		case strings.HasSuffix(r.URL.Path, "rad-0.44.0-linux-x86_64-universal.tar.gz"):
			w.Write(v44)
		default:
			w.WriteHeader(404)
		}
	}))
	defer srv.Close()
	srvURL = srv.URL
	t.Setenv("KWICK_AGENTS_CATALOG", radTestCatalog(t, srv.URL, v42))
	oldGH, oldDL := ghAPIBase, ghDownloadBase
	ghAPIBase, ghDownloadBase = srv.URL, srv.URL+"/"
	defer func() { ghAPIBase, ghDownloadBase = oldGH, oldDL }()
	smokeFail := ""
	engineSmokeHook = func(d *engineDef, sc Scope, dir, variant string) ([]string, error) {
		b, _ := os.ReadFile(filepath.Join(dir, d.Binary))
		if smokeFail != "" && strings.Contains(string(b), smokeFail) {
			return nil, errors.New("rad --help: exit status 1")
		}
		return []string{"nvidia test GPU"}, nil
	}
	defer func() { engineSmokeHook = nil }()
	restarts := 0
	restartErr := error(nil)
	oldRestart := engineServiceRestart
	engineServiceRestart = func(d *engineDef) error { restarts++; return restartErr }
	defer func() { engineServiceRestart = oldRestart }()

	c, err := loadCatalog()
	if err != nil {
		t.Fatal(err)
	}
	d, _ := findEngine("rad")
	e, _ := engineEntry(c, d)
	sc := userScope()
	st, err := engineInstall(d, c, e, sc, "universal", pinnedRelease(e))
	if err != nil {
		t.Fatal(err)
	}
	if st.Build != "0.42.0" || st.Backend != "universal" || !st.SmokeOK || st.Previous != nil || st.Channel != "pinned" {
		t.Fatalf("%+v", st)
	}
	dir42 := st.Dir
	if !exists(filepath.Join(dir42, "rad")) || !exists(filepath.Join(dir42, "lib", "cuda", "librad_ops.so")) || exists(dir42+".new") {
		t.Fatal("archive not extracted atomically")
	}
	if loadDownload("engine-rad") != nil {
		t.Fatal("the progress file outlived the install")
	}
	if got, ok := loadEngineState(d); !ok || got.Build != "0.42.0" {
		t.Fatal("state not recorded")
	}

	from, st, err := engineUpdate(d, c, sc, "universal", true)
	if err != nil {
		t.Fatal(err)
	}
	if from != "0.42.0" || st.Build != "0.43.0" || st.Previous == nil || st.Previous.Build != "0.42.0" || st.Channel != "latest" {
		t.Fatalf("%+v", st)
	}
	if !exists(dir42) {
		t.Fatal("the previous version was deleted; rollback is impossible")
	}
	if restarts != 0 {
		t.Fatal("restarted although rad is not the active engine")
	}
	dir43 := st.Dir

	latest, smokeFail = "0.44.0", "44"
	if _, _, err := engineUpdate(d, c, sc, "universal", true); err == nil || !strings.Contains(err.Error(), "smoke test failed") {
		t.Fatal("a broken release was installed", err)
	}
	if cur, _ := loadEngineState(d); cur.Build != "0.43.0" || cur.Previous.Build != "0.42.0" {
		t.Fatalf("a failed update changed the state: %+v", cur)
	}
	if matches, _ := filepath.Glob(filepath.Join(filepath.Dir(dir42), "0.44.0*")); len(matches) > 0 {
		t.Fatal("leftovers of the failed update:", matches)
	}

	back, err := engineRollback(d, c, sc)
	if err != nil || back.Build != "0.42.0" || back.Previous.Build != "0.43.0" {
		t.Fatal(back, err)
	}
	if in := loadState(sc).Agents["inference-rad"]; in.Dir != dir42 || in.Version != "0.42.0" {
		t.Fatalf("%+v", in)
	}
	if _, err := engineRollback(d, c, sc); err != nil {
		t.Fatal("one-click return failed", err)
	}
	if cur, _ := loadEngineState(d); cur.Build != "0.43.0" || cur.Dir != dir43 {
		t.Fatalf("%+v", cur)
	}

	cfg := loadInferConfig()
	cfg.Engine = "rad"
	saveInferConfig(cfg)
	engineRollback(d, c, sc)
	latest, smokeFail = "0.43.0", ""
	restartErr = errors.New("the service did not come back")
	_, _, err = engineUpdate(d, c, sc, "universal", true)
	if err == nil || !strings.Contains(err.Error(), "rolled back to 0.42.0") {
		t.Fatal("a release that does not serve was kept:", err)
	}
	if restarts != 2 {
		t.Fatalf("restarts %d, want the update and the rollback", restarts)
	}
	if cur, _ := loadEngineState(d); cur.Build != "0.42.0" || cur.Previous == nil || cur.Previous.Build != "0.43.0" {
		t.Fatalf("not rolled back: %+v", cur)
	}

	restartErr = nil
	if err := cmdEngineRemove(iopts{}, d); err != nil {
		t.Fatal(err)
	}
	if exists(dir42) || exists(dir43) || loadInferConfig().engine() != "llama.cpp" {
		t.Fatal("remove left the engine behind or kept it active")
	}
}

func TestPythonEngineInstallMocked(t *testing.T) {
	testEnv(t)
	c, _ := loadCatalog()
	d, _ := findEngine("vllm")
	e, _ := engineEntry(c, d)
	var steps [][]string
	oldRun, oldUV := engineStepRunner, findUV
	findUV = func(*Catalog, Scope, *Entry) string { return "/opt/uv/uv" }
	engineStepRunner = func(label string, cmd *exec.Cmd) error {
		a := cmd.Args
		for i, x := range a {
			if x == "/opt/uv/uv" {
				a = a[i:]
				break
			}
		}
		steps = append(steps, a)
		if len(a) > 1 && a[1] == "venv" {
			venv := a[len(a)-1]
			os.MkdirAll(filepath.Join(venv, "bin"), 0o755)
			os.WriteFile(filepath.Join(venv, "bin", "python"), []byte("#!/bin/sh\n"), 0o755)
		}
		return nil
	}
	engineSmokeHook = func(*engineDef, Scope, string, string) ([]string, error) { return []string{}, nil }
	defer func() { engineStepRunner, findUV, engineSmokeHook = oldRun, oldUV, nil }()
	st, err := engineInstall(d, c, e, userScope(), "cpu", pinnedRelease(e))
	if err != nil {
		t.Fatal(err)
	}
	if len(steps) != 2 || steps[0][1] != "venv" || !strings.Contains(strings.Join(steps[1], " "), "pip install --python "+filepath.Join(st.Dir+".new", "venv", "bin", "python")+" vllm==0.34.0") {
		t.Fatal(steps)
	}
	if filepath.Base(st.Dir) != "0.34.0-cpu" || !strings.HasPrefix(st.Dir, filepath.Join(userScope().Data, "pkgs", "inference-vllm")) {
		t.Fatal(st.Dir)
	}
	if !exists(filepath.Join(st.Dir, "venv", "bin", "python")) {
		t.Fatal("venv not moved into place")
	}
	if loadDownload("engine-vllm") != nil {
		t.Fatal("progress file left behind")
	}
	engineStepRunner = func(string, *exec.Cmd) error { return errors.New("uv pip install failed: no matching distribution") }
	sg, _ := findEngine("sglang")
	se, _ := engineEntry(c, sg)
	if _, err := engineInstall(sg, c, se, userScope(), "cuda", pinnedRelease(se)); err == nil {
		t.Fatal("a failed pip install succeeded")
	}
	if _, ok := loadEngineState(sg); ok {
		t.Fatal("a failed install was recorded")
	}
	if dl := loadDownload("engine-sglang"); dl == nil || dl.State != "failed" {
		t.Fatalf("the failure is not shown: %+v", dl)
	}

	if err := cmdEngineUse(iopts{}, "sglang"); err == nil {
		t.Fatal("switched to an engine that is not installed")
	}
	if err := cmdEngineUse(iopts{}, "vllm"); err != nil {
		t.Fatal(err)
	}
	cfg := loadInferConfig()
	if cfg.engine() != "vllm" {
		t.Fatal(cfg.Engine)
	}
	if err := writeEndpoint(cfg); err != nil {
		t.Fatal(err)
	}
	var ep endpointInfo
	readJSONFile(endpointPath(), &ep)
	if ep.Engine != "vllm" || ep.URL != "http://127.0.0.1:11435/v1" || ep.Model != "local" || ep.KeyEnv != inferKeyEnv || !ep.Anthropic {
		t.Fatalf("switching engines changed what agents see: %+v", ep)
	}
	s := buildStatus()
	if s.ActiveEngine != "vllm" || s.Engine.Name != "vLLM" || !s.Engine.Installed || s.Engine.Build != "0.34.0" || len(s.Engines) != 4 {
		t.Fatalf("%+v", s.Engine)
	}
}

func TestServeCommandLines(t *testing.T) {
	testEnv(t)
	hw := buildHardware([]GPUDevice{gpu("nvidia", "590.48", "13.1", "8.9", 24564), gpu("nvidia", "590.48", "13.1", "8.9", 24564), gpu("nvidia", "590.48", "13.1", "8.9", 24564)}, 131072, "amd64")
	if tensorParallel(hw) != 2 {
		t.Fatal("three GPUs give tensor parallel 2", tensorParallel(hw))
	}
	if u := gpuUtilization(hw); u < 0.5 || u > 0.92 {
		t.Fatal(u)
	}
	disp := hw
	disp.Devices = []GPUDevice{gpu("nvidia", "590.48", "13.1", "8.9", 8192)}
	disp.Devices[0].Display = true
	if gpuUtilization(disp) >= gpuUtilization(buildHardware([]GPUDevice{gpu("nvidia", "590.48", "13.1", "8.9", 8192)}, 65536, "amd64")) {
		t.Fatal("a GPU that drives the display must leave room for the desktop")
	}
	cfg := &inferConfig{Model: "qwen3-4b-bf16"}
	m := &ModelEntry{ID: "qwen3-4b-bf16", Repo: "Qwen/Qwen3-4B", Family: "qwen3", Format: "safetensors"}
	p := serveParams{Cfg: cfg, St: &inferState{Dir: "/e", Backend: "cuda"}, Run: "/r", Model: m, Path: "/models/qwen3-4b-bf16", HW: hw, Ctx: 32768, GPUUtil: 0.9, TP: 2, Key: "kwi-secret"}
	vl, _ := findEngine("vllm")
	a := strings.Join(vl.Args(p), " ")
	for _, want := range []string{"/e/venv/bin/python -c " + pyLauncher + " /r/api-key vllm.entrypoints.cli.main vllm serve /models/qwen3-4b-bf16",
		"--host 127.0.0.1 --port 11435", "--served-model-name local", "--max-model-len 32768", "--gpu-memory-utilization 0.90",
		"--tensor-parallel-size 2", "--enable-auto-tool-choice --tool-call-parser hermes"} {
		if !strings.Contains(a, want) {
			t.Fatalf("vllm lacks %q: %s", want, a)
		}
	}
	if strings.Contains(a, "kwi-secret") || strings.Contains(strings.Join(vl.Env(p), " "), "kwi-secret") {
		t.Fatal("the key is on the command line or in the environment of vLLM")
	}
	if env := strings.Join(vl.Env(p), " "); !strings.Contains(env, "HF_HUB_OFFLINE=1") || !strings.Contains(env, "PATH=/e/venv/bin:") {
		t.Fatal(env)
	}
	cfg.LAN = true
	sg, _ := findEngine("sglang")
	a = strings.Join(sg.Args(p), " ")
	for _, want := range []string{"/r/api-key sglang.launch_server sglang --model-path /models/qwen3-4b-bf16", "--host 0.0.0.0", "--served-model-name local", "--context-length 32768", "--mem-fraction-static 0.85", "--tp-size 2", "--tool-call-parser qwen25"} {
		if !strings.Contains(a, want) {
			t.Fatalf("sglang lacks %q: %s", want, a)
		}
	}
	cfg.LAN = false
	p.St.Backend = "cpu"
	if a := strings.Join(vl.Args(p), " "); strings.Contains(a, "gpu-memory") || strings.Contains(a, "tensor-parallel") {
		t.Fatal(a)
	}
	rad, _ := findEngine("rad")
	p.St = &inferState{Dir: "/e", Backend: "cuda"}
	p.Path = "/models/x/x.gguf"
	if a := strings.Join(rad.Args(p), " "); a != "/e/rad serve -m /models/x/x.gguf --port 11435 --ctx 32768 --tp 2" {
		t.Fatal(a)
	}
	if env := strings.Join(rad.Env(p), " "); !strings.Contains(env, "RAD_API_KEY=kwi-secret") || !strings.Contains(env, "RAD_BACKEND=cuda") {
		t.Fatal(env)
	}
	gm := &ModelEntry{ID: "gpt-oss-20b", Family: "gpt-oss"}
	if toolParser(vl, gm) != "openai" || toolParser(sg, gm) != "gpt-oss" {
		t.Fatal("gpt-oss parsers")
	}
	if toolParser(vl, &ModelEntry{ID: "qwen3-coder-next", Family: "qwen3-coder"}) != "qwen3_coder" {
		t.Fatal("the longest family match must win")
	}
	if toolParser(vl, &ModelEntry{ID: "x", ToolParser: map[string]string{"vllm": "pythonic"}}) != "pythonic" {
		t.Fatal("catalog override ignored")
	}
	bw := strings.Join(inferBwrapArgs("/eng", "/mod", "", "universal", pythonExtraBinds("/nonexistent")...), " ")
	if !strings.Contains(bw, "--tmpfs /dev/shm --chdir /tmp --") {
		t.Fatal(bw)
	}
}

func TestModelEnginesAndEngineFit(t *testing.T) {
	testEnv(t)
	st := &ModelEntry{ID: "a", Format: "safetensors", Files: []ModelFile{{Name: "model.safetensors", Size: 8 << 30}, {Name: "config.json", Size: 1000}}}
	gg := &ModelEntry{ID: "b", Files: []ModelFile{{Name: "b.gguf", Size: 1}}}
	shard := &ModelEntry{ID: "c", Files: []ModelFile{{Name: "c-00001-of-00002.gguf", Size: 1}, {Name: "c-00002-of-00002.gguf", Size: 1}}}
	for _, x := range []struct {
		m    *ModelEntry
		want string
	}{{st, "rad vllm sglang"}, {gg, "llama.cpp rad vllm"}, {shard, "llama.cpp rad"}} {
		if got := strings.Join(modelEngines(x.m), " "); got != x.want {
			t.Fatalf("%s: %s, want %s", x.m.ID, got, x.want)
		}
	}
	if st.weightBytes() != 8<<30 || modelPath(st) != modelDir("a") || modelPath(gg) != filepath.Join(modelDir("b"), "b.gguf") {
		t.Fatal("paths")
	}
	sh := ModelShape{Layers: 36, ContextMax: 262144, KVPerTokenB: 147456, WeightsB: 20 << 30}
	hw := buildHardware([]GPUDevice{gpu("nvidia", "590.48", "13.1", "8.9", 16384)}, 65536, "amd64")
	if f := computeFit(sh, hw, 32768); f.Verdict != "cpu-split" {
		t.Fatal("fixture should need RAM offload with llama.cpp", f.Verdict)
	}
	vl, _ := findEngine("vllm")
	f := computeFitFor(vl, sh, hw, 32768)
	if f.Verdict != "no" || !strings.Contains(f.Reason, "vLLM keeps the whole model in GPU memory") || f.OverheadMB <= fitOverheadMB {
		t.Fatalf("%+v", f)
	}
	small := ModelShape{Layers: 36, ContextMax: 40960, KVPerTokenB: 147456, WeightsB: 6 << 30}
	if f := computeFitFor(vl, small, hw, 32768); f.Verdict != "gpu" {
		t.Fatalf("%+v", f)
	}
	if f, g := computeFitFor(llamaEngine(), sh, hw, 32768), computeFit(sh, hw, 32768); f != g {
		t.Fatal("llama.cpp fit changed")
	}
	cfg := &inferConfig{Ctx: 262144}
	m := &ModelEntry{ID: "a", Shape: &small}
	if got := serveContext(cfg, vl, m, hw); got != 40960 {
		t.Fatalf("max-model-len %d is not capped by the model", got)
	}
	big := ModelShape{Layers: 36, ContextMax: 1 << 20, KVPerTokenB: 147456, WeightsB: 8 << 30}
	m.Shape = &big
	if got := serveContext(cfg, vl, m, hw); got >= 262144 || got < 2048 {
		t.Fatalf("max-model-len %d is not capped by free memory", got)
	}
	mc, _ := loadModelCatalog()
	mc.Models = append(mc.Models, &ModelEntry{ID: "st", Format: "safetensors", Shape: &small, Source: "catalog", Rank: 999, CPUOK: true, Files: st.Files})
	items := modelItems(mc, hw, 0, &inferConfig{Engine: "vllm"}, false)
	for _, it := range items {
		if it.ID == "st" && (!it.EngineOK || it.Format != "safetensors" || !it.Recommended) {
			t.Fatalf("%+v", it)
		}
		if it.ID == "qwen3.5-4b" && (it.EngineOK != true || it.Recommended) {
			t.Fatalf("vLLM should prefer safetensors: %+v", it)
		}
	}
	items = modelItems(mc, hw, 0, &inferConfig{}, false)
	for _, it := range items {
		if it.ID == "st" && (it.EngineOK || it.Recommended) {
			t.Fatal("llama.cpp offered a safetensors model")
		}
	}
	txt, err := presetText(&inferConfig{Model: "st"}, mc, hw, "/models")
	if err == nil || !strings.Contains(err.Error(), "GGUF only") || strings.Contains(txt, "[st]") {
		t.Fatal(err)
	}
}

func TestShapeFromHFConfig(t *testing.T) {
	qwen := `{"model_type":"qwen3","num_hidden_layers":36,"num_attention_heads":32,"num_key_value_heads":8,"head_dim":128,"hidden_size":2560,"max_position_embeddings":40960,"torch_dtype":"bfloat16"}`
	sh, err := shapeFromHFConfig([]byte(qwen), 8<<30)
	if err != nil || sh.Arch != "qwen3" || sh.Layers != 36 || sh.KVPerTokenB != 36*8*128*4 || sh.ContextMax != 40960 || sh.WeightsB != 8<<30 {
		t.Fatalf("%+v %v", sh, err)
	}
	gemma := `{"model_type":"gemma3","text_config":{"num_hidden_layers":4,"num_attention_heads":8,"num_key_value_heads":4,"head_dim":256,"sliding_window":1024,"layer_types":["sliding_attention","sliding_attention","sliding_attention","full_attention"],"max_position_embeddings":131072}}`
	sh, err = shapeFromHFConfig([]byte(gemma), 1)
	if err != nil || sh.KVPerTokenB != 1*4*256*4 || sh.SWAPerTokenB != 3*4*256*4 || sh.SlidingWindow != 1024 || sh.ContextMax != 131072 {
		t.Fatalf("%+v %v", sh, err)
	}
	mla := `{"model_type":"deepseek_v3","num_hidden_layers":61,"num_attention_heads":128,"kv_lora_rank":512,"qk_rope_head_dim":64,"n_routed_experts":256,"num_experts_per_tok":8}`
	sh, err = shapeFromHFConfig([]byte(mla), 1)
	if err != nil || sh.KVPerTokenB != 61*(512+64)*2 || sh.Experts != 256 || sh.ExpertsUsed != 8 {
		t.Fatalf("%+v %v", sh, err)
	}
	hybrid := `{"num_hidden_layers":24,"num_attention_heads":8,"num_key_value_heads":2,"head_dim":256,"full_attention_interval":4}`
	if sh, _ := shapeFromHFConfig([]byte(hybrid), 1); sh.KVPerTokenB != 6*2*256*4 {
		t.Fatalf("%+v", sh)
	}
	if _, err := shapeFromHFConfig([]byte(`{"hidden_size":1}`), 1); err == nil {
		t.Fatal("config without layers accepted")
	}
	if hfQuantLabel([]byte(`{"quantization_config":{"quant_method":"awq"}}`)) != "AWQ" || hfQuantLabel([]byte(`{"dtype":"float16"}`)) != "F16" {
		t.Fatal("quant labels")
	}
}

func TestAddHFSafetensorsModel(t *testing.T) {
	testEnv(t)
	cfgJSON := `{"model_type":"qwen3","num_hidden_layers":2,"num_attention_heads":4,"num_key_value_heads":2,"head_dim":64,"torch_dtype":"bfloat16"}`
	sha := strings.Repeat("c", 40)
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/models/Qwen/Tiny":
			io.WriteString(w, `{"id":"Qwen/Tiny","sha":"`+sha+`","gated":false,"cardData":{"license":"apache-2.0"},"siblings":[
			{"rfilename":"model-00001-of-00002.safetensors","size":5,"lfs":{"sha256":"`+strings.Repeat("d", 64)+`","size":5}},
			{"rfilename":"model-00002-of-00002.safetensors","size":6,"lfs":{"sha256":"`+strings.Repeat("e", 64)+`","size":6}},
			{"rfilename":"consolidated.safetensors","size":11,"lfs":{"sha256":"`+strings.Repeat("f", 64)+`","size":11}},
			{"rfilename":"original/model.pth","size":9,"lfs":{"sha256":"`+strings.Repeat("a", 64)+`","size":9}},
			{"rfilename":"config.json","size":`+fmt.Sprint(len(cfgJSON))+`},
			{"rfilename":"modeling_evil.py","size":3},
			{"rfilename":"README.md","size":3}]}`)
		case "/Qwen/Tiny/resolve/" + sha + "/config.json":
			io.WriteString(w, cfgJSON)
		default:
			w.WriteHeader(404)
		}
	}))
	defer srv.Close()
	old := hfAPIBase
	hfAPIBase = srv.URL
	defer func() { hfAPIBase = old }()
	m, err := addHFModel("hf://Qwen/Tiny")
	if err != nil {
		t.Fatal(err)
	}
	var names []string
	for _, f := range m.Files {
		names = append(names, f.Name)
	}
	if m.ID != "tiny-bf16" || m.Format != "safetensors" || m.Quant != "BF16" || strings.Join(names, " ") != "config.json model-00001-of-00002.safetensors model-00002-of-00002.safetensors" {
		t.Fatalf("%+v %v", m, names)
	}
	if m.Files[0].SHA256 != sumHex([]byte(cfgJSON)) || m.Files[0].Size != int64(len(cfgJSON)) || m.weightBytes() != 11 {
		t.Fatalf("%+v", m.Files)
	}
	mc, _ := loadModelCatalog()
	if x, err := mc.find("tiny-bf16"); err != nil || x.format() != "safetensors" {
		t.Fatal("safetensors model not kept in the user catalog", err)
	}
	bad := *m
	bad.Files = append([]ModelFile{}, m.Files...)
	bad.Files[0].Name = "evil.py"
	if bad.validate() == nil {
		t.Fatal("a Python file was accepted as model data")
	}
	if _, ver := installedModel(m); ver {
		t.Fatal("not downloaded yet")
	}
}

func TestParsePySmoke(t *testing.T) {
	devs, err := parsePySmoke([]byte("WARNING something\n{\"version\":\"0.34.0\",\"devices\":[\"NVIDIA GeForce RTX 4090\"]}\n"))
	if err != nil || len(devs) != 1 {
		t.Fatal(devs, err)
	}
	if _, err := parsePySmoke([]byte(`{"version":"0.34.0","devices":[],"torch_error":"libcudart.so.13: cannot open shared object file"}`)); err == nil || !strings.Contains(err.Error(), "libcudart") {
		t.Fatal(err)
	}
	if _, err := parsePySmoke([]byte("Traceback")); err == nil {
		t.Fatal("garbage accepted")
	}
}

func TestEngineCLIParsing(t *testing.T) {
	o, err := parseIopts([]string{"engine", "update", "vllm", "--latest", "--json"})
	if err != nil || !o.latest || !o.json || strings.Join(o.args, " ") != "engine update vllm" {
		t.Fatalf("%+v %v", o, err)
	}
	o, err = parseIopts([]string{"install", "--engine=rad", "--pinned"})
	if err != nil || o.engine != "rad" || !o.pinned {
		t.Fatalf("%+v %v", o, err)
	}
	testEnv(t)
	if err := cmdInferEngine(iopts{}, []string{"channel", "rad", "nightly"}); err == nil {
		t.Fatal("unknown channel accepted")
	}
	if err := cmdInferEngine(iopts{}, []string{"channel", "rad", "latest"}); err != nil || loadInferConfig().channel("rad") != "latest" {
		t.Fatal(err)
	}
	if err := cmdInferEngine(iopts{}, []string{"channel", "rad", "pinned"}); err != nil || loadInferConfig().Channels["rad"] != "" {
		t.Fatal(err)
	}
	if err := cmdInferEngine(iopts{}, []string{"use", "ollama"}); err == nil {
		t.Fatal("unknown engine accepted")
	}
	if err := cmdInferEngine(iopts{}, []string{"frobnicate"}); err == nil {
		t.Fatal("unknown subcommand accepted")
	}
}
