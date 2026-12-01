package main

import (
	"bytes"
	"io"
	"io/fs"
	"math/rand/v2"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func benchPackagesGz(b *testing.B) []byte {
	p := os.Getenv("KPKG_BENCH_PACKAGES")
	if p == "" {
		b.Skip("set KPKG_BENCH_PACKAGES to a Debian Packages.gz")
	}
	data, err := os.ReadFile(p)
	if err != nil {
		b.Skip(err)
	}
	return data
}

func benchPlain(b *testing.B) []byte {
	gz := benchPackagesGz(b)
	dr, err := decompressor("Packages.gz", bytes.NewReader(gz))
	if err != nil {
		b.Fatal(err)
	}
	plain, err := io.ReadAll(dr)
	if err != nil {
		b.Fatal(err)
	}
	return plain
}

func benchKidx(b *testing.B) ([]byte, int) {
	plain := benchPlain(b)
	enc, err := buildKidx(bytes.NewReader(plain), int64(len(plain)))
	if err != nil {
		b.Fatal(err)
	}
	s, err := decodeZstdIndex(enc)
	if err != nil {
		b.Fatal(err)
	}
	return enc, len(s)
}

func BenchmarkIndexGunzip(b *testing.B) {
	gz := benchPackagesGz(b)
	b.SetBytes(int64(len(gz)))
	for b.Loop() {
		dr, _ := decompressor("Packages.gz", bytes.NewReader(gz))
		io.Copy(io.Discard, dr)
	}
}

func BenchmarkIndexFilterEncode(b *testing.B) {
	plain := benchPlain(b)
	b.SetBytes(int64(len(plain)))
	b.ReportAllocs()
	for b.Loop() {
		if _, err := buildKidx(bytes.NewReader(plain), int64(len(plain))); err != nil {
			b.Fatal(err)
		}
	}
}

func BenchmarkIndexBuild(b *testing.B) {
	gz := benchPackagesGz(b)
	b.SetBytes(int64(len(gz)))
	b.ReportAllocs()
	for b.Loop() {
		dr, _ := decompressor("Packages.gz", bytes.NewReader(gz))
		if _, err := buildKidx(dr, 0); err != nil {
			b.Fatal(err)
		}
	}
}

func BenchmarkIndexDecode(b *testing.B) {
	enc, n := benchKidx(b)
	b.SetBytes(int64(n))
	b.ReportAllocs()
	for b.Loop() {
		if _, err := decodeZstdIndex(enc); err != nil {
			b.Fatal(err)
		}
	}
	b.ReportMetric(float64(len(enc)), "kidx-bytes")
}

func BenchmarkLoadAvailable(b *testing.B) {
	enc, _ := benchKidx(b)
	saved := cfg
	defer func() { cfg = saved }()
	cfg.Root = b.TempDir()
	cfg.Lists = filepath.Join(cfg.Root, "var/lib/apt/lists")
	cfg.Arch, cfg.Foreign = "amd64", nil
	os.MkdirAll(filepath.Join(cfg.Root, "etc/apt"), 0755)
	os.WriteFile(filepath.Join(cfg.Root, "etc/apt/sources.list"), []byte("deb [trusted=yes] http://mirror/debian trixie main\n"), 0644)
	s := &Source{URI: "http://mirror/debian", Suite: "trixie", Comp: "main"}
	os.MkdirAll(cfg.Lists, 0755)
	if err := os.WriteFile(s.indexPath("amd64"), enc, 0644); err != nil {
		b.Fatal(err)
	}
	b.ReportAllocs()
	for b.Loop() {
		db := &DB{Avail: map[string][]*Pkg{}, Installed: map[string]*Installed{}, Auto: map[string]bool{}}
		if err := db.LoadAvailable(); err != nil || len(db.Avail) < 1000 {
			b.Fatal(err, len(db.Avail))
		}
	}
}

func BenchmarkPredecompress(b *testing.B) {
	dir := os.Getenv("KPKG_BENCH_DEBS")
	if dir == "" {
		b.Skip("set KPKG_BENCH_DEBS to a directory of .deb files")
	}
	var debs []string
	filepath.WalkDir(dir, func(p string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() && strings.HasSuffix(p, ".deb") && !strings.Contains(p, "%2b") {
			debs = append(debs, p)
		}
		return nil
	})
	saved := cfg.Cache
	defer func() { cfg.Cache = saved }()
	cfg.Cache = b.TempDir()
	rng := rand.New(rand.NewPCG(1, 2))
	for b.Loop() {
		rng.Shuffle(len(debs), func(i, j int) { debs[i], debs[j] = debs[j], debs[i] })
		predecompress(debs)
		for _, d := range debs {
			if pt := takePreTar(d); pt != "" {
				os.Remove(pt)
			}
		}
	}
}

func BenchmarkIndexLoad(b *testing.B) {
	enc, n := benchKidx(b)
	b.SetBytes(int64(n))
	b.ReportAllocs()
	for b.Loop() {
		s, err := decodeZstdIndex(enc)
		if err != nil {
			b.Fatal(err)
		}
		parseIndexPkgs(s, nil)
	}
}
