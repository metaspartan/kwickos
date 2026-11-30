package main

import (
	"crypto/mldsa"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

const (
	sigFormat = "kwickos-pq-signature-v1"
	keyFormat = "kwickos-pq-public-key-v1"
	algorithm = "ML-DSA-65"
	context   = "kwickos.dev/apt/InRelease/v1"
	seedEnv   = "KWICK_PQ_SIGNING_KEY"
)

func keyID(pub []byte) string {
	s := sha256.Sum256(pub)
	return hex.EncodeToString(s[:8])
}

func pubFile(pk *mldsa.PublicKey) []byte {
	raw := pk.Bytes()
	return []byte(fmt.Sprintf("Format: %s\nAlgorithm: %s\nKey-Id: %s\nPublic-Key: %s\n", keyFormat, algorithm, keyID(raw), base64.StdEncoding.EncodeToString(raw)))
}

func fields(data []byte) []map[string]string {
	var out []map[string]string
	cur := map[string]string{}
	for _, l := range strings.Split(strings.ReplaceAll(string(data), "\r", ""), "\n") {
		if strings.TrimSpace(l) == "" {
			if len(cur) > 0 {
				out = append(out, cur)
				cur = map[string]string{}
			}
			continue
		}
		if k, v, ok := strings.Cut(l, ":"); ok {
			cur[k] = strings.TrimSpace(v)
		}
	}
	if len(cur) > 0 {
		out = append(out, cur)
	}
	return out
}

func loadSeed() (*mldsa.PrivateKey, error) {
	v := strings.TrimSpace(os.Getenv(seedEnv))
	if v == "" {
		return nil, fmt.Errorf("%s is empty", seedEnv)
	}
	seed, err := base64.StdEncoding.DecodeString(v)
	if err != nil {
		return nil, fmt.Errorf("%s is not base64: %v", seedEnv, err)
	}
	return mldsa.NewPrivateKey(mldsa.MLDSA65(), seed)
}

func loadPub(path string) ([]*mldsa.PublicKey, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return nil, err
	}
	var keys []*mldsa.PublicKey
	for _, f := range fields(data) {
		if f["Format"] != keyFormat || f["Algorithm"] != algorithm {
			return nil, errors.New("unsupported public key format")
		}
		raw, err := base64.StdEncoding.DecodeString(f["Public-Key"])
		if err != nil {
			return nil, err
		}
		if id := f["Key-Id"]; id != "" && id != keyID(raw) {
			return nil, errors.New("Key-Id does not match the key")
		}
		pk, err := mldsa.NewPublicKey(mldsa.MLDSA65(), raw)
		if err != nil {
			return nil, err
		}
		keys = append(keys, pk)
	}
	if len(keys) == 0 {
		return nil, errors.New("no public key")
	}
	return keys, nil
}

func verify(keys []*mldsa.PublicKey, msg, sigFile []byte) error {
	for _, f := range fields(sigFile) {
		if f["Format"] != sigFormat || f["Algorithm"] != algorithm {
			continue
		}
		sig, err := base64.StdEncoding.DecodeString(f["Signature"])
		if err != nil {
			continue
		}
		for _, pk := range keys {
			if keyID(pk.Bytes()) == f["Key-Id"] && mldsa.Verify(pk, msg, sig, &mldsa.Options{Context: context}) == nil {
				return nil
			}
		}
	}
	return errors.New("no valid ML-DSA-65 signature by the given key")
}

func writeNew(path string, data []byte, mode os.FileMode) error {
	f, err := os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL, mode)
	if err != nil {
		return err
	}
	if _, err := f.Write(data); err != nil {
		f.Close()
		return err
	}
	return f.Close()
}

func run(args []string) error {
	if len(args) == 0 {
		return errors.New("usage: kwick-pqsign keygen DIR | pub | sign INRELEASE OUT | verify PUBFILE INRELEASE SIGFILE")
	}
	switch args[0] {
	case "keygen":
		if len(args) != 2 {
			return errors.New("usage: kwick-pqsign keygen DIR")
		}
		sk, err := mldsa.GenerateKey(mldsa.MLDSA65())
		if err != nil {
			return err
		}
		if err := os.MkdirAll(args[1], 0o700); err != nil {
			return err
		}
		if err := writeNew(filepath.Join(args[1], "kwickos-archive-pq.seed"), []byte(base64.StdEncoding.EncodeToString(sk.Bytes())+"\n"), 0o600); err != nil {
			return err
		}
		if err := writeNew(filepath.Join(args[1], "kwickos-archive-pq.pub"), pubFile(sk.PublicKey()), 0o644); err != nil {
			return err
		}
		fmt.Printf("ML-DSA-65 key %s written to %s\n", keyID(sk.PublicKey().Bytes()), args[1])
	case "pub":
		sk, err := loadSeed()
		if err != nil {
			return err
		}
		os.Stdout.Write(pubFile(sk.PublicKey()))
	case "sign":
		if len(args) != 3 {
			return errors.New("usage: kwick-pqsign sign INRELEASE OUT")
		}
		sk, err := loadSeed()
		if err != nil {
			return err
		}
		msg, err := os.ReadFile(args[1])
		if err != nil {
			return err
		}
		sig, err := sk.Sign(nil, msg, &mldsa.Options{Context: context})
		if err != nil {
			return err
		}
		out := []byte(fmt.Sprintf("Format: %s\nAlgorithm: %s\nKey-Id: %s\nSignature: %s\n", sigFormat, algorithm, keyID(sk.PublicKey().Bytes()), base64.StdEncoding.EncodeToString(sig)))
		if err := verify([]*mldsa.PublicKey{sk.PublicKey()}, msg, out); err != nil {
			return err
		}
		tmp := args[2] + ".tmp"
		if err := os.WriteFile(tmp, out, 0o644); err != nil {
			return err
		}
		if err := os.Rename(tmp, args[2]); err != nil {
			return err
		}
		fmt.Printf("signed %s with ML-DSA-65 key %s\n", args[1], keyID(sk.PublicKey().Bytes()))
	case "verify":
		if len(args) != 4 {
			return errors.New("usage: kwick-pqsign verify PUBFILE INRELEASE SIGFILE")
		}
		keys, err := loadPub(args[1])
		if err != nil {
			return err
		}
		msg, err := os.ReadFile(args[2])
		if err != nil {
			return err
		}
		sig, err := os.ReadFile(args[3])
		if err != nil {
			return err
		}
		if err := verify(keys, msg, sig); err != nil {
			return err
		}
		fmt.Printf("%s: good ML-DSA-65 signature\n", args[2])
	default:
		return fmt.Errorf("unknown command %q", args[0])
	}
	return nil
}

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "kwick-pqsign:", err)
		os.Exit(1)
	}
}
