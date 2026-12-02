package main

import (
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
)

func fakeVendor(t *testing.T) string {
	t.Helper()
	if runtime.GOOS == "windows" {
		t.Skip("needs a POSIX shell")
	}
	dir := t.TempDir()
	log := filepath.Join(dir, "calls")
	body := "#!/bin/sh\necho \"$@\" >> " + log + `
case $1 in
list) echo '{"arch":"amd64","apps":[{"app":"chrome","vendor":"Google","name":"Google Chrome","summary":"Web browser from Google","packages":["google-chrome-stable"],"installed":false},{"app":"docker","vendor":"Docker","name":"Docker Engine","summary":"The latest Docker Engine","packages":["docker-ce","docker-compose-plugin"],"installed":true}]}' ;;
status) echo '{"repos":["docker"],"installed":[{"app":"docker","package":"docker-ce","version":"5:29.10.1"}]}' ;;
esac
`
	if err := os.WriteFile(filepath.Join(dir, "kwick-vendor"), []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", dir+string(os.PathListSeparator)+os.Getenv("PATH"))
	return log
}

func TestPkgSourceVendor(t *testing.T) {
	for in, want := range map[string]string{"vendor": "vendor", "official": "vendor", "debian": "debian", "nix": "nix"} {
		got, err := pkgSource(map[string]any{"source": in})
		if err != nil || got != want {
			t.Fatalf("source %q: got %q, %v", in, got, err)
		}
	}
	if _, err := pkgSource(map[string]any{"source": "snap"}); err == nil || !strings.Contains(err.Error(), "vendor") {
		t.Fatalf("an unknown source must be refused and name vendor: %v", err)
	}
}

func TestVendorSourceInSchemas(t *testing.T) {
	for _, n := range []string{"packages_installed", "packages_search", "packages_install"} {
		props := findTool(t, n).Schema["properties"].(map[string]any)
		src := props["source"].(map[string]any)
		if !strings.Contains(strings.Join(src["enum"].([]string), ","), "vendor") {
			t.Fatalf("%s has no vendor source", n)
		}
	}
}

func TestVendorInstallPrecheck(t *testing.T) {
	tl := findTool(t, "packages_install")
	for _, bad := range []string{"Chrome", "-x", "a b", "a;rm", "google-chrome-stable/x", "", strings.Repeat("a", 40)} {
		if err := tl.precheck(nil, map[string]any{"source": "vendor", "packages": []any{bad}}); err == nil {
			t.Fatalf("%q must be refused", bad)
		}
	}
	t.Setenv("PATH", t.TempDir())
	if err := tl.precheck(nil, map[string]any{"source": "vendor", "packages": []any{"chrome"}}); err == nil || !strings.Contains(err.Error(), "kwick-vendor") {
		t.Fatalf("a missing kwick-vendor must be reported: %v", err)
	}
	fakeVendor(t)
	if err := tl.precheck(nil, map[string]any{"source": "vendor", "packages": []any{"chrome", "docker"}}); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(tl.detail(nil, map[string]any{"source": "vendor", "packages": []any{"chrome"}}), "official apt repository") {
		t.Fatal("the consent text must say a vendor repository is added")
	}
}

func TestVendorToolsCallKwickVendor(t *testing.T) {
	log := fakeVendor(t)
	r, err := toolPkgSearch(nil, map[string]any{"query": "docker compose", "source": "vendor"})
	if err != nil {
		t.Fatal(err)
	}
	d := toJSON(r.Data)
	if !strings.Contains(d, `"count":1`) || !strings.Contains(d, "docker-ce") || strings.Contains(d, "google-chrome-stable") {
		t.Fatalf("search: %s", d)
	}
	r, err = toolPkgSearch(nil, map[string]any{"query": "google", "source": "official"})
	if err != nil || !strings.Contains(toJSON(r.Data), "google-chrome-stable") {
		t.Fatalf("search by vendor name: %v %v", r.Data, err)
	}
	r, err = toolPkgInstalled(nil, map[string]any{"source": "vendor"})
	if err != nil || !strings.Contains(toJSON(r.Data), "5:29.10.1") {
		t.Fatalf("installed: %v %v", r.Data, err)
	}
	var got []string
	old := runPriv
	runPriv = func(agent string, args ...string) (string, error) {
		got = append([]string{agent}, args...)
		return "Installed Google Chrome from Google", nil
	}
	t.Cleanup(func() { runPriv = old })
	r, err = toolPkgInstall(&Server{agent: "test"}, map[string]any{"source": "vendor", "packages": []any{"chrome"}})
	if err != nil || !strings.Contains(r.Text, "Installed Google Chrome") {
		t.Fatalf("install: %v %v", r, err)
	}
	if strings.Join(got, " ") != "test vendor-install chrome" {
		t.Fatalf("privileged call: %v", got)
	}
	if _, err := toolPkgInstall(&Server{agent: "test"}, map[string]any{"source": "vendor", "packages": []any{"bad name"}}); err == nil {
		t.Fatal("an invalid app name must not reach the privileged helper")
	}
	calls, _ := os.ReadFile(log)
	if string(calls) != "list --json\nlist --json\nstatus --json\n" {
		t.Fatalf("kwick-vendor calls:\n%s", calls)
	}
	if c := userCommand([]string{"vendor-install", "docker"}); c != "kwick-vendor install docker" {
		t.Fatalf("user command: %q", c)
	}
}
