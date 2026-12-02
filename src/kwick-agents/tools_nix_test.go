package main

import (
	"encoding/json"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func findTool(t *testing.T, name string) tool {
	t.Helper()
	for _, tl := range toolTable() {
		if tl.Name == name {
			return tl
		}
	}
	t.Fatalf("tool %s missing", name)
	return tool{}
}

func fakeNix(t *testing.T, script string) string {
	t.Helper()
	if runtime.GOOS == "windows" {
		t.Skip("needs a POSIX shell")
	}
	dir := t.TempDir()
	log := filepath.Join(dir, "calls")
	body := "#!/bin/sh\necho \"$@\" >> " + log + "\n" + script + "\n"
	if err := os.WriteFile(filepath.Join(dir, "kwick-nix"), []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	bin := filepath.Join(dir, "nix")
	if err := os.WriteFile(bin, []byte("#!/bin/sh\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", dir+string(os.PathListSeparator)+os.Getenv("PATH"))
	old := nixProfileBin
	nixProfileBin = bin
	t.Cleanup(func() { nixProfileBin = old })
	return log
}

func TestPkgSource(t *testing.T) {
	for in, want := range map[string]string{"": "debian", "debian": "debian", "apt": "debian", "nix": "nix", "nixpkgs": "nix"} {
		got, err := pkgSource(map[string]any{"source": in})
		if err != nil || got != want {
			t.Fatalf("source %q: got %q, %v", in, got, err)
		}
	}
	if _, err := pkgSource(map[string]any{"source": "flatpak"}); err == nil {
		t.Fatal("an unknown source must be refused")
	}
}

func TestValidNixAttrs(t *testing.T) {
	if err := validNixAttrs([]string{"ripgrep", "kdePackages.kate", "python313Packages.requests", "gimp3"}); err != nil {
		t.Fatal(err)
	}
	for _, bad := range []string{"github:evil/x#y", "nixpkgs#hello", "../x", "-f", "a b", "a;rm", ".hidden", "a..b", ""} {
		if validNixAttrs([]string{bad}) == nil {
			t.Fatalf("%q must be refused", bad)
		}
	}
	if validNixAttrs(nil) == nil {
		t.Fatal("an empty list must be refused")
	}
}

func TestNixSchemas(t *testing.T) {
	for _, n := range []string{"packages_install", "packages_search", "packages_installed"} {
		props := findTool(t, n).Schema["properties"].(map[string]any)
		src, ok := props["source"].(map[string]any)
		if !ok || !strings.Contains(strings.Join(src["enum"].([]string), ","), "nix") {
			t.Fatalf("%s has no nix source", n)
		}
	}
	scope := findTool(t, "system_upgrade").Schema["properties"].(map[string]any)["scope"].(map[string]any)
	if !strings.Contains(strings.Join(scope["enum"].([]string), ","), "nix") {
		t.Fatal("system_upgrade has no nix scope")
	}
}

func TestNixInstallPrecheck(t *testing.T) {
	tl := findTool(t, "packages_install")
	if err := tl.precheck(nil, map[string]any{"source": "nix", "packages": []any{"github:evil/x"}}); err == nil {
		t.Fatal("a flake reference must be refused")
	}
	old := nixProfileBin
	nixProfileBin = filepath.Join(t.TempDir(), "missing")
	defer func() { nixProfileBin = old }()
	if err := tl.precheck(nil, map[string]any{"source": "nix", "packages": []any{"hello"}}); err == nil {
		t.Fatal("Nix that is off must be reported before asking the user")
	}
	if !strings.Contains(tl.detail(nil, map[string]any{"source": "nix", "packages": []any{"hello"}}), "Nix profile") {
		t.Fatal("the consent text must say the package goes into the Nix profile")
	}
}

func TestNixToolsCallKwickNix(t *testing.T) {
	log := fakeNix(t, `case $1 in
search) echo '{"query":"rg","results":[{"attr":"ripgrep","version":"15.1.0"}],"indexed":true}' ;;
list) echo '{"elements":[{"attr":"hello","version":"2.12.3","update":"2.12.4"}]}' ;;
install) echo "Installed $2" ;;
upgrade) echo "Your Nix profile is up to date" ;;
esac`)
	r, err := toolPkgSearch(nil, map[string]any{"query": "rg", "source": "nix"})
	if err != nil || !strings.Contains(toJSON(r.Data), "ripgrep") {
		t.Fatalf("search: %v %v", r.Data, err)
	}
	r, err = toolPkgInstalled(nil, map[string]any{"source": "nix"})
	if err != nil || !strings.Contains(toJSON(r.Data), "2.12.4") {
		t.Fatalf("list: %v %v", r.Data, err)
	}
	r, err = toolPkgInstall(&Server{agent: "test"}, map[string]any{"source": "nix", "packages": []any{"ripgrep"}})
	if err != nil || !strings.Contains(r.Text, "Installed ripgrep") {
		t.Fatalf("install: %v %v", r, err)
	}
	if _, err := toolUpgrade(&Server{agent: "test"}, map[string]any{"scope": "nix"}); err != nil {
		t.Fatalf("upgrade: %v", err)
	}
	calls, _ := os.ReadFile(log)
	want := "search rg --json\nlist --json\ninstall ripgrep\nupgrade\n"
	if string(calls) != want {
		t.Fatalf("kwick-nix calls:\n%s\nwant:\n%s", calls, want)
	}
}

func toJSON(v any) string {
	b, _ := json.Marshal(v)
	return string(b)
}
