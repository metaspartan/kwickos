package main

func (pl *Plan) disfavored(c *Pkg) bool {
	return cfg.Avoid[c.Name] || pl.clashes(c)
}

type pkgIndex struct {
	seen   map[*Pkg]bool
	byName map[string][]*Pkg
	prov   map[string][]provider
	confl  map[string][]*Pkg
}

func newPkgIndex() *pkgIndex {
	return &pkgIndex{seen: map[*Pkg]bool{}, byName: map[string][]*Pkg{}, prov: map[string][]provider{}, confl: map[string][]*Pkg{}}
}

func (x *pkgIndex) add(p *Pkg) {
	if x.seen[p] {
		return
	}
	x.seen[p] = true
	x.byName[p.Name] = append(x.byName[p.Name], p)
	for _, pv := range p.Provides() {
		x.prov[pv.Name] = append(x.prov[pv.Name], provider{p, pv.Ver})
	}
	for _, kind := range []string{"Conflicts", "Breaks"} {
		for _, g := range p.Deps(kind) {
			for _, d := range g {
				x.confl[d.Name] = append(x.confl[d.Name], p)
			}
		}
	}
}

func (x *pkgIndex) related(c *Pkg, visit func(*Pkg) bool) bool {
	for _, kind := range []string{"Conflicts", "Breaks"} {
		for _, g := range c.Deps(kind) {
			for _, d := range g {
				for _, p := range x.byName[d.Name] {
					if visit(p) {
						return true
					}
				}
				for _, pr := range x.prov[d.Name] {
					if visit(pr.pkg) {
						return true
					}
				}
			}
		}
	}
	for _, p := range x.confl[c.Name] {
		if visit(p) {
			return true
		}
	}
	for _, pv := range c.Provides() {
		for _, p := range x.confl[pv.Name] {
			if visit(p) {
				return true
			}
		}
	}
	return false
}

func clashHits(p *Pkg, target *Pkg) bool {
	for _, kind := range []string{"Conflicts", "Breaks"} {
		for _, g := range p.Deps(kind) {
			for _, d := range g {
				if d.Name == target.Name && VersionSatisfies(target.Version, d.Op, d.Ver) {
					return true
				}
				for _, pv := range target.Provides() {
					if pv.Name == d.Name && d.Op == "" && p.Name != target.Name {
						return true
					}
				}
			}
		}
	}
	return false
}

func (pl *Plan) installedIndex() *pkgIndex {
	if pl.instIdx == nil {
		pl.instIdx = newPkgIndex()
		pl.instOf = make(map[*Pkg]*Installed, len(pl.db.Installed))
		for _, in := range pl.db.Installed {
			pl.instOf[in.Pkg] = in
			pl.instIdx.add(in.Pkg)
		}
	}
	return pl.instIdx
}

func (pl *Plan) plannedIndex() *pkgIndex {
	if pl.planIdx == nil {
		pl.planIdx = newPkgIndex()
		for _, p := range pl.Install {
			pl.planIdx.add(p)
		}
	}
	return pl.planIdx
}

func (pl *Plan) clashes(c *Pkg) bool {
	if pl.plannedIndex().related(c, func(p *Pkg) bool {
		return pl.Install[p.Key()] == p && p.Name != c.Name && (clashHits(c, p) || clashHits(p, c))
	}) {
		return true
	}
	return pl.installedIndex().related(c, func(p *Pkg) bool {
		in := pl.instOf[p]
		if in == nil || in.Name == c.Name || in.Field("X-Kwick-Base") == "yes" || pl.Remove[in.InfoName()] != nil {
			return false
		}
		return in.State() == "installed" && (clashHits(c, in.Pkg) || clashHits(in.Pkg, c))
	})
}
