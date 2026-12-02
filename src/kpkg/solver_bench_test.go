package main

import (
	"os"
	"sort"
	"strings"
	"testing"
)

func benchSolverDB(b *testing.B) *DB {
	plain := benchPlain(b)
	saved := cfg
	cfg = Config{Root: b.TempDir(), Arch: "amd64", Avoid: map[string]bool{}}
	b.Cleanup(func() { cfg = saved; curDB = nil })
	db := &DB{Avail: map[string][]*Pkg{}, Installed: map[string]*Installed{}, Auto: map[string]bool{}, provAvail: map[string][]provider{}}
	for _, p := range parseIndexPkgs(string(plain), nil) {
		db.addAvail(p)
	}
	for _, vs := range db.Avail {
		sort.SliceStable(vs, func(i, j int) bool { return CompareVersions(vs[i].Version, vs[j].Version) > 0 })
	}
	curDB = db
	return db
}

func benchSolverReq() []string {
	if s := os.Getenv("KPKG_BENCH_REQ"); s != "" {
		return strings.Fields(s)
	}
	return []string{"kde-standard"}
}

func benchInstallBase(tb testing.TB, db *DB) {
	base := os.Getenv("KPKG_BENCH_BASE")
	if base == "" {
		return
	}
	pl := db.NewPlan(ResolveOpts{Recommends: true, Upgrade: true})
	for _, r := range strings.Fields(base) {
		p, err := resolveRequest(db, r)
		if err != nil {
			tb.Fatal(err)
		}
		pl.Add(p, true)
	}
	if err := pl.Resolve(); err != nil {
		tb.Fatal(err)
	}
	for _, p := range pl.Install {
		db.markInstalled(p)
	}
}

func BenchmarkResolveLarge(b *testing.B) {
	db := benchSolverDB(b)
	benchInstallBase(b, db)
	req := benchSolverReq()
	n := 0
	for b.Loop() {
		pl := db.NewPlan(ResolveOpts{Recommends: true, Upgrade: true})
		for _, r := range req {
			p, err := resolveRequest(db, r)
			if err != nil {
				b.Fatal(err)
			}
			pl.Add(p, true)
		}
		if err := pl.Resolve(); err != nil {
			b.Fatal(err)
		}
		n = len(pl.Install)
	}
	b.ReportMetric(float64(n), "pkgs")
}
