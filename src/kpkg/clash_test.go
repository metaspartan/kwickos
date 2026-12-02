package main

import (
	"bytes"
	"fmt"
	"io"
	"math/rand/v2"
	"os"
	"sort"
	"strings"
	"testing"
)

func clashesRef(pl *Plan, c *Pkg) bool {
	for _, p := range pl.Install {
		if p.Name != c.Name && (clashHits(c, p) || clashHits(p, c)) {
			return true
		}
	}
	for _, in := range pl.db.Installed {
		if in.Name == c.Name || in.Field("X-Kwick-Base") == "yes" || pl.Remove[in.InfoName()] != nil {
			continue
		}
		if in.State() == "installed" && (clashHits(c, in.Pkg) || clashHits(in.Pkg, c)) {
			return true
		}
	}
	return false
}

func providesRef(pl *Plan, d Dep, from string) bool {
	for _, p := range pl.Install {
		if !archFits(d.Arch, from, p) {
			continue
		}
		for _, pv := range p.Provides() {
			if pv.Name == d.Name && (d.Op == "" || (pv.Ver != "" && VersionSatisfies(pv.Ver, d.Op, d.Ver))) {
				return true
			}
		}
	}
	return false
}

func providesNew(pl *Plan, d Dep, from string) bool {
	for _, pr := range pl.plannedIndex().prov[d.Name] {
		if pl.Install[pr.pkg.Key()] == pr.pkg && archFits(d.Arch, from, pr.pkg) && (d.Op == "" || (pr.ver != "" && VersionSatisfies(pr.ver, d.Op, d.Ver))) {
			return true
		}
	}
	return false
}

func randClashDB(r *rand.Rand) []*Pkg {
	names := make([]string, 40)
	for i := range names {
		names[i] = fmt.Sprintf("p%d", i)
	}
	virt := []string{"mta", "editor", "www-browser", "libfoo-abi"}
	rel := func() string {
		var out []string
		for range r.IntN(3) {
			var n string
			if r.IntN(3) == 0 {
				n = virt[r.IntN(len(virt))]
			} else {
				n = names[r.IntN(len(names))]
			}
			switch r.IntN(4) {
			case 0:
				n += fmt.Sprintf(" (<< %d.0)", 1+r.IntN(3))
			case 1:
				n += fmt.Sprintf(" (>= %d.0)", 1+r.IntN(3))
			}
			out = append(out, n)
		}
		return strings.Join(out, ", ")
	}
	var pkgs []*Pkg
	for _, n := range names {
		for v := 1; v <= 1+r.IntN(3); v++ {
			lines := []string{"Package: " + n, fmt.Sprintf("Version: %d.0", v)}
			if s := rel(); s != "" {
				lines = append(lines, "Conflicts: "+s)
			}
			if s := rel(); s != "" {
				lines = append(lines, "Breaks: "+s)
			}
			if r.IntN(3) == 0 {
				pv := virt[r.IntN(len(virt))]
				if r.IntN(2) == 0 {
					pv += fmt.Sprintf(" (= %d.0)", 1+r.IntN(3))
				}
				lines = append(lines, "Provides: "+pv)
			}
			if r.IntN(10) == 0 {
				lines = append(lines, "X-Kwick-Base: yes")
			}
			pkgs = append(pkgs, mkPkg(lines...))
		}
	}
	return pkgs
}

func TestClashIndexMatchesScan(t *testing.T) {
	seen := map[bool]int{}
	for seed := uint64(1); seed <= 60; seed++ {
		setupMA(t)
		r := rand.New(rand.NewPCG(seed, 7))
		pkgs := randClashDB(r)
		db := newTestDB(pkgs...)
		states := []string{"install ok installed", "deinstall ok config-files", "install ok unpacked"}
		for _, p := range pkgs {
			if r.IntN(4) == 0 {
				db.Installed[p.InfoName()] = &Installed{Pkg: p, Status: states[r.IntN(len(states))]}
			}
		}
		pl := db.NewPlan(ResolveOpts{})
		for _, in := range db.Installed {
			if r.IntN(5) == 0 {
				pl.Remove[in.InfoName()] = in
			}
		}
		for round := range 6 {
			for range 1 + r.IntN(6) {
				pl.Add(pkgs[r.IntN(len(pkgs))], r.IntN(2) == 0)
			}
			for _, c := range pkgs {
				got, want := pl.clashes(c), clashesRef(pl, c)
				seen[want]++
				if got != want {
					t.Fatalf("seed %d round %d: clashes(%s %s) = %v, want %v", seed, round, c.Name, c.Version, got, want)
				}
				for _, d := range []Dep{{Name: "mta"}, {Name: "editor", Op: ">=", Ver: "2.0"}, {Name: "libfoo-abi", Op: "=", Ver: "1.0"}, {Name: c.Name}} {
					if got, want := providesNew(pl, d, "amd64"), providesRef(pl, d, "amd64"); got != want {
						t.Fatalf("seed %d: provides %v = %v, want %v", seed, d, got, want)
					}
				}
			}
		}
	}
	if seen[true] == 0 || seen[false] == 0 {
		t.Fatalf("clash outcomes not both exercised: %v", seen)
	}
}

func TestResolveLargeClashIndex(t *testing.T) {
	p := os.Getenv("KPKG_BENCH_PACKAGES")
	if p == "" {
		t.Skip("set KPKG_BENCH_PACKAGES to a Debian Packages.gz")
	}
	data, err := os.ReadFile(p)
	if err != nil {
		t.Skip(err)
	}
	dr, err := decompressor("Packages.gz", bytes.NewReader(data))
	if err != nil {
		t.Fatal(err)
	}
	plain, err := io.ReadAll(dr)
	if err != nil {
		t.Fatal(err)
	}
	setupMA(t)
	db := newTestDB(parseIndexPkgs(string(plain), nil)...)
	pl := db.NewPlan(ResolveOpts{Recommends: true, Upgrade: true})
	for _, r := range benchSolverReq() {
		rp, err := resolveRequest(db, r)
		if err != nil {
			t.Fatal(err)
		}
		pl.Add(rp, true)
	}
	if err := pl.Resolve(); err != nil {
		t.Fatal(err)
	}
	keys := sortedKeys(pl.Install)
	if out := os.Getenv("KPKG_PLAN_OUT"); out != "" {
		os.WriteFile(out, []byte(strings.Join(keys, "\n")+"\n"), 0o644)
	}
	var cands []string
	for k := range db.Avail {
		cands = append(cands, k)
	}
	sort.Strings(cands)
	n := 0
	for i, k := range cands {
		c := db.Avail[k][0]
		if i%7 != 0 && c.Field("Conflicts") == "" && c.Field("Breaks") == "" && len(c.Provides()) == 0 {
			continue
		}
		n++
		if got, want := pl.clashes(c), clashesRef(pl, c); got != want {
			t.Fatalf("clashes(%s) = %v, want %v", k, got, want)
		}
	}
	t.Logf("plan %d packages, %d candidates checked", len(keys), n)
}
