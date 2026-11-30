package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestKeygenSignVerify(t *testing.T) {
	d := t.TempDir()
	if err := run([]string{"keygen", d}); err != nil {
		t.Fatal(err)
	}
	if err := run([]string{"keygen", d}); err == nil {
		t.Fatal("keygen overwrote an existing key")
	}
	st, _ := os.Stat(filepath.Join(d, "kwickos-archive-pq.seed"))
	if st.Mode().Perm() != 0o600 {
		t.Fatalf("seed mode %v", st.Mode())
	}
	seed, _ := os.ReadFile(filepath.Join(d, "kwickos-archive-pq.seed"))
	t.Setenv(seedEnv, strings.TrimSpace(string(seed)))
	in := filepath.Join(d, "InRelease")
	os.WriteFile(in, []byte("-----BEGIN PGP SIGNED MESSAGE-----\nSuite: stable\n"), 0o644)
	sig := in + ".mldsa"
	if err := run([]string{"sign", in, sig}); err != nil {
		t.Fatal(err)
	}
	pub := filepath.Join(d, "kwickos-archive-pq.pub")
	if err := run([]string{"verify", pub, in, sig}); err != nil {
		t.Fatal(err)
	}
	os.WriteFile(in, []byte("-----BEGIN PGP SIGNED MESSAGE-----\nSuite: stab1e\n"), 0o644)
	if err := run([]string{"verify", pub, in, sig}); err == nil {
		t.Fatal("tampered InRelease verified")
	}
	k2 := t.TempDir()
	run([]string{"keygen", k2})
	os.WriteFile(in, []byte("-----BEGIN PGP SIGNED MESSAGE-----\nSuite: stable\n"), 0o644)
	if err := run([]string{"verify", filepath.Join(k2, "kwickos-archive-pq.pub"), in, sig}); err == nil {
		t.Fatal("verified with the wrong public key")
	}
	t.Setenv(seedEnv, "")
	if err := run([]string{"sign", in, sig}); err == nil {
		t.Fatal("signed without a key")
	}
}
