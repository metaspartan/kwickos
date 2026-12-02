package main

import (
	"crypto/sha256"
	"encoding/hex"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func vendorRoot(t *testing.T) {
	t.Helper()
	saved := cfg
	cfg = Config{Root: t.TempDir(), Arch: "amd64", Avoid: map[string]bool{}}
	cfg.Lists = filepath.Join(cfg.Root, "var/lib/apt/lists")
	t.Cleanup(func() { cfg = saved })
}

func TestVendorSourceAndPackageListAreOneSource(t *testing.T) {
	vendorRoot(t)
	writeRoot(t, "etc/apt/sources.list.d/kwick-vendor-chrome.sources", []byte("# Google repository for KwickOS, pinned in /usr/lib/kwick/vendor/repos.tsv\nTypes: deb\nURIs: https://dl.google.com/linux/chrome/deb\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /etc/apt/keyrings/kwick-vendor-chrome-google.asc\n"))
	writeRoot(t, "etc/apt/sources.list.d/google-chrome.list", []byte("### THIS FILE IS AUTOMATICALLY CONFIGURED ###\ndeb [arch=amd64] https://dl.google.com/linux/chrome/deb/ stable main\n"))
	srcs, err := LoadSources()
	if err != nil {
		t.Fatal(err)
	}
	if len(srcs) != 1 {
		t.Fatalf("want one source for the same repository, got %d: %+v", len(srcs), srcs)
	}
	s := srcs[0]
	if len(s.SignedBy) != 1 || s.SignedBy[0] != "/etc/apt/keyrings/kwick-vendor-chrome-google.asc" {
		t.Fatalf("the pinned Signed-By must win over a line without one: %v", s.SignedBy)
	}
	if strings.Join(s.Arches, ",") != "amd64" || s.Trusted {
		t.Fatalf("arches %v trusted %v", s.Arches, s.Trusted)
	}
}

func TestDedupeSourcesKeepsTheStricterOptions(t *testing.T) {
	a := &Source{URI: "https://example.org/deb/", Suite: "stable", Comp: "main", Arches: []string{"amd64"}, Trusted: true}
	b := &Source{URI: "https://example.org/deb", Suite: "stable", Comp: "main", SignedBy: []string{"/k1.gpg"}, Arches: []string{"arm64"}}
	c := &Source{URI: "https://example.org/deb", Suite: "stable", Comp: "main", SignedBy: []string{"/k2.gpg", "/k1.gpg"}}
	d := &Source{URI: "https://example.org/deb", Suite: "stable", Comp: "contrib"}
	e := &Source{URI: "https://example.org/deb", Suite: "testing", Comp: "main"}
	out := dedupeSources([]*Source{a, b, c, d, e})
	if len(out) != 3 || out[0] != a || out[1] != d || out[2] != e {
		t.Fatalf("got %+v", out)
	}
	if strings.Join(a.SignedBy, " ") != "/k1.gpg /k2.gpg" {
		t.Fatalf("Signed-By should be the union of the duplicates that set one: %v", a.SignedBy)
	}
	if a.Trusted {
		t.Fatal("trusted=yes on one copy must not survive a copy that verifies signatures")
	}
	if a.Arches != nil {
		t.Fatalf("an unrestricted copy lifts the architecture filter: %v", a.Arches)
	}
	if a.ident() != d.ident() || a.ident() == e.ident() {
		t.Fatal("the update group must ignore a trailing slash but not the suite")
	}
}

func TestDedupeSourcesUnionOfArchitectures(t *testing.T) {
	a := &Source{URI: "u", Suite: "s", Comp: "c", Arches: []string{"amd64"}}
	b := &Source{URI: "u", Suite: "s", Comp: "c", Arches: []string{"amd64", "arm64"}}
	dedupeSources([]*Source{a, b})
	if strings.Join(a.Arches, ",") != "amd64,arm64" {
		t.Fatalf("got %v", a.Arches)
	}
}

type vendorRepo struct {
	id, vendor, uri, suite string
	keys, sums, fprs       []string
}

func vendorCatalog(t *testing.T) (string, []vendorRepo) {
	t.Helper()
	dir := filepath.Join("..", "..", "config", "vendor")
	data, err := os.ReadFile(filepath.Join(dir, "repos.tsv"))
	if err != nil {
		t.Skipf("vendor catalog not available: %v", err)
	}
	var out []vendorRepo
	for _, l := range strings.Split(strings.ReplaceAll(string(data), "\r", ""), "\n") {
		if l == "" || strings.HasPrefix(l, "#") {
			continue
		}
		f := strings.Split(l, "\t")
		if len(f) != 10 {
			t.Fatalf("repos.tsv: want 10 columns, got %d: %q", len(f), l)
		}
		out = append(out, vendorRepo{f[0], f[1], f[2], f[3], strings.Split(f[6], ","), strings.Split(f[7], ","), strings.Split(f[8], ",")})
	}
	return dir, out
}

func TestVendorInReleaseVerifiesWithPinnedKeys(t *testing.T) {
	dir, repos := vendorCatalog(t)
	if len(repos) < 9 {
		t.Fatalf("expected the full vendor catalog, got %d repositories", len(repos))
	}
	rings := map[string]Keyring{}
	for _, r := range repos {
		if len(r.keys) != len(r.sums) {
			t.Fatalf("%s: %d keys but %d pins", r.id, len(r.keys), len(r.sums))
		}
		kr := Keyring{}
		for i, k := range r.keys {
			raw, err := os.ReadFile(filepath.Join(dir, "keys", k))
			if err != nil {
				t.Fatal(err)
			}
			sum := sha256.Sum256(raw)
			if hex.EncodeToString(sum[:]) != r.sums[i] {
				t.Fatalf("%s: key %s does not match its pinned sha256", r.id, k)
			}
			if err := kr.Load(filepath.Join(dir, "keys", k)); err != nil {
				t.Fatalf("%s: %s: %v", r.id, k, err)
			}
		}
		for _, fp := range r.fprs {
			if len(fp) != 40 {
				t.Fatalf("%s: fingerprint %q is not a v4 fingerprint", r.id, fp)
			}
			id := strings.ToUpper(fp[24:])
			found := false
			for kid := range kr {
				if strings.EqualFold(strings.ToUpper(hexID(kid)), id) {
					found = true
				}
			}
			if !found {
				t.Fatalf("%s: the pinned fingerprint %s is not in its key file", r.id, fp)
			}
		}
		rings[r.id] = kr
		raw, err := os.ReadFile(filepath.Join("testdata", "vendor", r.id+".InRelease"))
		if err != nil {
			t.Fatalf("%s: %v", r.id, err)
		}
		text, err := VerifyClearsigned(raw, kr)
		if err != nil {
			t.Fatalf("%s: the real InRelease does not verify with the pinned %s key: %v", r.id, r.vendor, err)
		}
		var rel *Paragraph
		ParseParagraphs(strings.NewReader(text), nil, func(p *Paragraph) error { rel = p; return nil })
		if rel == nil || !checkDist(rel, r.suite) {
			t.Fatalf("%s: Release is not for suite %s", r.id, r.suite)
		}
	}
	raw, _ := os.ReadFile(filepath.Join("testdata", "vendor", "chrome.InRelease"))
	if _, err := VerifyClearsigned(raw, rings["docker"]); err == nil || !strings.Contains(err.Error(), "NO_PUBKEY") {
		t.Fatalf("Google's InRelease must not verify with Docker's key: %v", err)
	}
	tampered := strings.Replace(string(raw), "Suite: stable", "Suite: stablf", 1)
	if _, err := VerifyClearsigned([]byte(tampered), rings["chrome"]); err == nil {
		t.Fatal("a modified InRelease must not verify")
	}
}

func hexID(id uint64) string {
	const digits = "0123456789ABCDEF"
	b := make([]byte, 16)
	for i := 15; i >= 0; i-- {
		b[i] = digits[id&15]
		id >>= 4
	}
	return string(b)
}

func TestRemovalIgnoresResidualConfig(t *testing.T) {
	setupMA(t)
	db := newTestDB()
	gone := mkPkg("Package: docker-ce", "Depends: docker-ce-cli, containerd.io")
	db.Installed[gone.InfoName()] = &Installed{Pkg: gone, Status: "deinstall ok config-files"}
	db.markInstalled(mkPkg("Package: tailscale"))
	db.markInstalled(mkPkg("Package: app", "Depends: tailscale"))
	pl, err := db.RemovalPlan([]string{"tailscale"})
	if err != nil {
		t.Fatal(err)
	}
	if strings.Join(sortedKeys(pl.Remove), ",") != "app,tailscale" {
		t.Fatalf("removing tailscale must take its live reverse dependency only, not a package that is already removed: %v", sortedKeys(pl.Remove))
	}
}
