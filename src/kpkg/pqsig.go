package main

import (
	"bytes"
	"crypto/mldsa"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
)

const (
	pqSigName      = "InRelease.mldsa"
	pqSigFormat    = "kwickos-pq-signature-v1"
	pqKeyFormat    = "kwickos-pq-public-key-v1"
	pqAlgorithm    = "ML-DSA-65"
	pqContext      = "kwickos.dev/apt/InRelease/v1"
	pqKwickKeyFile = "usr/share/keyrings/kwickos-archive-pq.pub"
	pqKeyDir       = "etc/apt/trusted.pq.d"
	pqPinDir       = "var/lib/apt/pq-pins"
	pqMaxFile      = 64 << 10
	pqMaxStanzas   = 8
)

type pqKey struct {
	id    string
	pub   *mldsa.PublicKey
	kwick bool
}

type pqKeyring map[string]*pqKey

func pqKeyID(pub []byte) string {
	s := sha256.Sum256(pub)
	return hex.EncodeToString(s[:8])
}

func pqStanzas(data []byte) ([]*Paragraph, error) {
	if len(data) > pqMaxFile {
		return nil, errors.New("file too large")
	}
	var out []*Paragraph
	err := ParseParagraphs(bytes.NewReader(data), nil, func(p *Paragraph) error {
		if len(out) >= pqMaxStanzas {
			return errors.New("too many stanzas")
		}
		out = append(out, p)
		return nil
	})
	return out, err
}

func parsePQKeys(data []byte, kwick bool) ([]*pqKey, error) {
	st, err := pqStanzas(data)
	if err != nil {
		return nil, err
	}
	var keys []*pqKey
	for _, p := range st {
		if p.Get("Format") != pqKeyFormat || p.Get("Algorithm") != pqAlgorithm {
			return nil, fmt.Errorf("unsupported key format %q / algorithm %q", p.Get("Format"), p.Get("Algorithm"))
		}
		raw, err := base64.StdEncoding.DecodeString(strings.TrimSpace(p.Get("Public-Key")))
		if err != nil {
			return nil, fmt.Errorf("bad Public-Key: %v", err)
		}
		pub, err := mldsa.NewPublicKey(mldsa.MLDSA65(), raw)
		if err != nil {
			return nil, err
		}
		id := pqKeyID(raw)
		if want := p.Get("Key-Id"); want != "" && want != id {
			return nil, fmt.Errorf("Key-Id %s does not match the key (%s)", want, id)
		}
		keys = append(keys, &pqKey{id: id, pub: pub, kwick: kwick})
	}
	if len(keys) == 0 {
		return nil, errors.New("no keys")
	}
	return keys, nil
}

func loadPQKeys() (pqKeyring, []string) {
	kr := pqKeyring{}
	var warns []string
	add := func(path string, kwick bool) {
		data, err := os.ReadFile(path)
		if err != nil {
			if !errors.Is(err, os.ErrNotExist) {
				warns = append(warns, fmt.Sprintf("%s: %v", path, err))
			}
			return
		}
		keys, err := parsePQKeys(data, kwick)
		if err != nil {
			warns = append(warns, fmt.Sprintf("%s: %v", path, err))
			return
		}
		for _, k := range keys {
			if old := kr[k.id]; old != nil {
				k.kwick = k.kwick || old.kwick
			}
			kr[k.id] = k
		}
	}
	add(filepath.Join(cfg.Root, pqKwickKeyFile), true)
	m, _ := filepath.Glob(filepath.Join(cfg.Root, pqKeyDir, "*.pub"))
	for _, f := range m {
		add(f, false)
	}
	return kr, warns
}

func (kr pqKeyring) hasKwick() bool {
	for _, k := range kr {
		if k.kwick {
			return true
		}
	}
	return false
}

func (kr pqKeyring) hasExtra() bool {
	for _, k := range kr {
		if !k.kwick {
			return true
		}
	}
	return false
}

var errPQUnknownKey = errors.New("signed only by unknown ML-DSA keys")

func verifyPQSig(signed, sigFile []byte, kr pqKeyring) (string, error) {
	st, err := pqStanzas(sigFile)
	if err != nil {
		return "", fmt.Errorf("malformed %s: %v", pqSigName, err)
	}
	if len(st) == 0 {
		return "", fmt.Errorf("empty %s", pqSigName)
	}
	known := false
	for _, p := range st {
		if p.Get("Format") != pqSigFormat || p.Get("Algorithm") != pqAlgorithm {
			continue
		}
		k := kr[p.Get("Key-Id")]
		if k == nil {
			continue
		}
		known = true
		sig, err := base64.StdEncoding.DecodeString(strings.TrimSpace(p.Get("Signature")))
		if err != nil || len(sig) != mldsa.MLDSA65SignatureSize {
			continue
		}
		if mldsa.Verify(k.pub, signed, sig, &mldsa.Options{Context: pqContext}) == nil {
			return k.id, nil
		}
	}
	if !known {
		return "", errPQUnknownKey
	}
	return "", errors.New("BADSIG (ML-DSA-65 signature does not match InRelease)")
}

func pqPinPath(s *Source) string {
	return filepath.Join(cfg.Root, pqPinDir, s.base())
}

const pqDeclareField = "Kwick-PQ-Signature"

func pqDeclared(release string) bool {
	for _, l := range strings.Split(release, "\n") {
		l = strings.TrimRight(l, "\r")
		if l == "" {
			return false
		}
		if k, v, ok := strings.Cut(l, ":"); ok && strings.EqualFold(k, pqDeclareField) {
			return strings.TrimSpace(v) != ""
		}
	}
	return false
}

func pqCheck(s *Source, base string, raw []byte, declared bool) error {
	if s.Trusted {
		return nil
	}
	kr, warns := loadPQKeys()
	for _, w := range warns {
		fmt.Fprintln(os.Stderr, "W: ignoring post-quantum key", w)
	}
	pin, _ := os.ReadFile(pqPinPath(s))
	pinned := strings.TrimSpace(string(pin)) != ""
	kwick := kwickRepo(s) && kr.hasKwick()
	required := pinned || (kwick && declared)
	if !required && !kwick && !kr.hasExtra() {
		return nil
	}
	fail := func(why string) error {
		return fmt.Errorf("the repository '%s' is not signed with its post-quantum (ML-DSA-65) key: %s", s.label(), why)
	}
	resp, err := httpGet(base + pqSigName)
	if err != nil {
		if required {
			reason := "it published one before"
			if !pinned {
				reason = "the OpenPGP-signed Release declares one"
			}
			return fail(fmt.Sprintf("%s could not be fetched (%v) and is required because %s; refusing a possible downgrade (to reset after a deliberate key change: rm %s)", pqSigName, err, reason, pqPinPath(s)))
		}
		return nil
	}
	sigFile, err := io.ReadAll(io.LimitReader(resp.Body, pqMaxFile+1))
	resp.Body.Close()
	if err != nil {
		return fail(err.Error())
	}
	id, err := verifyPQSig(raw, sigFile, kr)
	if errors.Is(err, errPQUnknownKey) && !required {
		fmt.Fprintf(os.Stderr, "W: %s for %s is %v; it is checked once its key is in /%s\n", pqSigName, s.label(), err, pqKeyDir)
		return nil
	}
	if err != nil {
		return fail(err.Error())
	}
	if strings.TrimSpace(string(pin)) != id {
		os.MkdirAll(filepath.Dir(pqPinPath(s)), 0755)
		if err := writeFileAtomic(pqPinPath(s), []byte(id+"\n"), 0644, true); err != nil {
			return err
		}
	}
	return nil
}
