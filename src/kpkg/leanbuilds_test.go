package main

import "testing"

var kwickTestSrc = &Source{URI: "https://metaspartan.github.io/kwickos", Suite: "stable", Comp: "main", SignedBy: []string{"/usr/share/keyrings/kwickos-archive-keyring.asc"}}

func leanTestDB(extra ...*Pkg) *DB {
	return newTestDB(append([]*Pkg{
		mkPkg("Package: curl", "Version: 8.14.1-2", "Depends: libcurl4t64"),
		mkPkg("Package: libcurl4t64", "Version: 8.14.1-2"),
		from(kwickTestSrc, "Package: kwick-curl", "Version: 8.23.0-0kwick1", "Provides: curl (= 8.23.0-0kwick1)", "Conflicts: curl", "Replaces: curl", "X-Kwick-Lean: curl"),
		mkPkg("Package: kwick-essentials", "Version: 1"),
		mkPkg("Package: essentials", "Version: 1"),
		mkPkg("Package: python3", "Version: 3.13.5-1", "Depends: python3-minimal"),
		mkPkg("Package: python3-minimal", "Version: 3.13.5-1"),
		mkPkg("Package: python3-yaml", "Version: 6.0-1", "Depends: python3 (>= 3.13~)"),
		from(kwickTestSrc, "Package: kwick-python3", "Version: 3.14.10-0kwick1", "Conflicts: python3, python3-minimal", "X-Kwick-Lean: python3"),
		mkPkg("Package: tool", "Version: 1", "Depends: curl (>= 7.0)"),
	}, extra...)...)
}

func resolveName(t *testing.T, db *DB, req string) string {
	t.Helper()
	p, err := resolveRequest(db, req)
	if err != nil {
		t.Fatalf("%s: %v", req, err)
	}
	return p.Name
}

func TestLeanBuildsSelection(t *testing.T) {
	setupMA(t)
	db := leanTestDB()
	cfg.Lean = false
	if got := resolveName(t, db, "curl"); got != "curl" {
		t.Errorf("lean off: curl -> %s", got)
	}
	cfg.Lean, cfg.Quiet = true, 1
	t.Cleanup(func() { cfg.Lean, cfg.Quiet, cfg.TargetRelease = false, 0, "" })
	cases := map[string]string{"curl": "kwick-curl", "python3": "kwick-python3", "essentials": "essentials",
		"curl=8.14.1-2": "curl", "curl:amd64": "curl", "libcurl4t64": "libcurl4t64"}
	for req, want := range cases {
		if got := resolveName(t, db, req); got != want {
			t.Errorf("lean on: %s -> %s, want %s", req, got, want)
		}
	}
	cfg.TargetRelease = "trixie"
	if got := resolveName(t, db, "curl"); got != "curl" {
		t.Errorf("-t trixie: curl -> %s", got)
	}
}

func TestLeanBuildsKeepDebianInstalled(t *testing.T) {
	setupMA(t)
	db := leanTestDB()
	cfg.Lean, cfg.Quiet = true, 1
	t.Cleanup(func() { cfg.Lean, cfg.Quiet = false, 0 })
	in := &Installed{Pkg: mkPkg("Package: curl", "Version: 8.14.1-2", "Status: install ok installed"), Status: "install ok installed"}
	db.Installed["curl"] = in
	if got := resolveName(t, db, "curl"); got != "curl" {
		t.Errorf("with Debian curl installed: curl -> %s", got)
	}
}

func TestLeanBuildsDependenciesUseDebianOrProvides(t *testing.T) {
	setupMA(t)
	db := leanTestDB()
	cfg.Lean = true
	t.Cleanup(func() { cfg.Lean = false })
	pl := db.NewPlan(ResolveOpts{Upgrade: true})
	pl.Add(db.Candidate("tool"), true)
	if err := pl.Resolve(); err != nil {
		t.Fatal(err)
	}
	if _, ok := pl.Install["kwick-curl"]; ok {
		t.Errorf("a dependency picked the lean build: %v", sortedKeys(pl.Install))
	}

	kc := db.Candidate("kwick-curl")
	db.Installed["kwick-curl"] = &Installed{Pkg: kc, Status: "install ok installed"}
	kc.P.Set("Status", "install ok installed")
	pl = db.NewPlan(ResolveOpts{Upgrade: true})
	pl.Add(db.Candidate("tool"), true)
	if err := pl.Resolve(); err != nil {
		t.Fatal(err)
	}
	if _, ok := pl.Install["curl"]; ok {
		t.Errorf("installed kwick-curl did not satisfy curl (>= 7.0): %v", sortedKeys(pl.Install))
	}

	kp := db.Candidate("kwick-python3")
	db.Installed["kwick-python3"] = &Installed{Pkg: kp, Status: "install ok installed"}
	kp.P.Set("Status", "install ok installed")
	pl = db.NewPlan(ResolveOpts{Upgrade: true})
	pl.Add(db.Candidate("python3-yaml"), true)
	if err := pl.Resolve(); err != nil {
		t.Fatal(err)
	}
	if _, ok := pl.Install["python3"]; !ok {
		t.Errorf("python3-yaml did not pull Debian's python3: %v", sortedKeys(pl.Install))
	}
	if pl.Remove["kwick-python3"] == nil {
		t.Errorf("kwick-python3 not replaced by Debian's python3")
	}
}

func TestLeanBuildsOnlyFromKwickRepo(t *testing.T) {
	setupMA(t)
	third := &Source{URI: "https://vendor.example", Suite: "stable", Comp: "main", SignedBy: []string{"/etc/apt/keyrings/vendor.asc"}}
	spoof := &Source{URI: "https://mirror.example", Suite: "stable", Comp: "main", SignedBy: []string{"/etc/apt/keyrings/kwickos-archive-keyring.asc"}}
	trusted := &Source{URI: "http://local.example", Suite: "stable", Comp: "main", Trusted: true, SignedBy: kwickTestSrc.SignedBy}
	db := leanTestDB(
		mkPkg("Package: sudo", "Version: 1.9.16p2-3"),
		from(third, "Package: kwick-sudo", "Version: 99", "Provides: sudo", "X-Kwick-Lean: sudo"),
		mkPkg("Package: git", "Version: 1:2.47.3-0+deb13u1"),
		from(spoof, "Package: kwick-git", "Version: 99", "X-Kwick-Lean: git"),
		mkPkg("Package: wget", "Version: 1.25.0-2"),
		from(trusted, "Package: kwick-wget", "Version: 99", "X-Kwick-Lean: wget"),
		mkPkg("Package: nginx", "Version: 1.26.3-3"),
		mkPkg("Package: kwick-nginx", "Version: 99", "X-Kwick-Lean: nginx"),
	)
	cfg.Lean, cfg.Quiet = true, 1
	t.Cleanup(func() { cfg.Lean, cfg.Quiet = false, 0 })
	for _, n := range []string{"sudo", "git", "wget", "nginx"} {
		if got := resolveName(t, db, n); got != n {
			t.Errorf("%s resolved to %s from an index not signed by the KwickOS archive key", n, got)
		}
	}
	db = leanTestDB(from(third, "Package: kwick-curl", "Version: 9.0-evil", "X-Kwick-Lean: curl"))
	if got := resolveName(t, db, "curl"); got != "curl" {
		t.Errorf("a third-party kwick-curl that outranks KwickOS's was selected: %s", got)
	}
	if got := resolveName(t, db, "python3"); got != "kwick-python3" {
		t.Errorf("python3 -> %s, want kwick-python3", got)
	}
}

func TestLeanBuildsFallBackWhenTheRequestConflicts(t *testing.T) {
	setupMA(t)
	db := leanTestDB()
	cfg.Lean, cfg.Quiet = true, 1
	t.Cleanup(func() { cfg.Lean, cfg.Quiet = false, 0; leanSkip = map[string]bool{} })
	pl, _, lean, err := planInstall(db, []string{"python3", "python3-yaml"})
	if err != nil {
		t.Fatal(err)
	}
	if len(lean) != 1 || lean[0] != "python3" {
		t.Fatalf("lean substitutions %v, want [python3]", lean)
	}
	if err := pl.Resolve(); err == nil {
		t.Fatal("kwick-python3 with python3-yaml resolved; the test no longer exercises the conflict")
	}
	leanSkip["python3"] = true
	pl, _, lean, err = planInstall(db, []string{"python3", "python3-yaml"})
	if err != nil || len(lean) != 0 {
		t.Fatalf("retry: %v, lean %v", err, lean)
	}
	if err := pl.Resolve(); err != nil {
		t.Fatalf("Debian's python3 with python3-yaml: %v", err)
	}
	if pl.Install["python3"] == nil || pl.Install["kwick-python3"] != nil {
		t.Fatalf("plan installs %v", sortedKeys(pl.Install))
	}
	pl, _, lean, _ = planInstall(db, []string{"curl"})
	if len(lean) != 1 || pl.Resolve() != nil || pl.Install["kwick-curl"] == nil {
		t.Fatal("a request without conflicts still uses the lean build")
	}
}
