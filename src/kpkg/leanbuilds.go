package main

import (
	"fmt"
	"path"
	"strings"
)

const leanField = "X-Kwick-Lean"

const kwickKeyringPrefix = "/usr/share/keyrings/kwickos-archive-keyring."

var leanFlag int

var leanSkip = map[string]bool{}

func applyLeanFlag() {
	if leanFlag != 0 {
		cfg.Lean = leanFlag > 0
	}
}

func kwickRepo(s *Source) bool {
	if s == nil || s.Trusted || len(s.SignedBy) != 1 {
		return false
	}
	k := path.Clean(s.SignedBy[0])
	return strings.HasPrefix(k, kwickKeyringPrefix) && path.Dir(k) == path.Dir(kwickKeyringPrefix)
}

func leanFor(db *DB, name string) *Pkg {
	if !cfg.Lean || cfg.TargetRelease != "" || name == "" || leanSkip[name] {
		return nil
	}
	if in := db.lookupInstalled(name); in != nil && in.Key() == name {
		return nil
	}
	c := db.Candidate("kwick-" + name)
	if c == nil || c.Field(leanField) != name || !kwickRepo(c.Src) {
		return nil
	}
	if cfg.Quiet == 0 {
		fmt.Printf("Note, selecting '%s' (KwickOS lean build) for '%s'; use 'apt install --no-lean %s' for Debian's build\n", c.Name, name, name)
	}
	return c
}
