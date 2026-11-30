package main

import (
	"bytes"
	"crypto/ed25519"
	"crypto/mldsa"
	"crypto/sha1"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
)

func newPQKey(t *testing.T) *mldsa.PrivateKey {
	t.Helper()
	k, err := mldsa.GenerateKey(mldsa.MLDSA65())
	if err != nil {
		t.Fatal(err)
	}
	return k
}

func pqPubFile(k *mldsa.PrivateKey) []byte {
	raw := k.PublicKey().Bytes()
	return []byte(fmt.Sprintf("Format: %s\nAlgorithm: %s\nKey-Id: %s\nPublic-Key: %s\n", pqKeyFormat, pqAlgorithm, pqKeyID(raw), base64.StdEncoding.EncodeToString(raw)))
}

func pqSignWith(t *testing.T, k *mldsa.PrivateKey, msg []byte, ctx string) []byte {
	t.Helper()
	sig, err := k.Sign(nil, msg, &mldsa.Options{Context: ctx})
	if err != nil {
		t.Fatal(err)
	}
	return []byte(fmt.Sprintf("Format: %s\nAlgorithm: %s\nKey-Id: %s\nSignature: %s\n", pqSigFormat, pqAlgorithm, pqKeyID(k.PublicKey().Bytes()), base64.StdEncoding.EncodeToString(sig)))
}

func pqSign(t *testing.T, k *mldsa.PrivateKey, msg []byte) []byte {
	return pqSignWith(t, k, msg, pqContext)
}

func ringOf(t *testing.T, kwick bool, ks ...*mldsa.PrivateKey) pqKeyring {
	t.Helper()
	kr := pqKeyring{}
	for _, k := range ks {
		keys, err := parsePQKeys(pqPubFile(k), kwick)
		if err != nil {
			t.Fatal(err)
		}
		kr[keys[0].id] = keys[0]
	}
	return kr
}

func TestPQVerifySignature(t *testing.T) {
	k, other := newPQKey(t), newPQKey(t)
	msg := []byte("-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\nSuite: stable\n")
	kr := ringOf(t, true, k)
	sig := pqSign(t, k, msg)
	if id, err := verifyPQSig(msg, sig, kr); err != nil || id != pqKeyID(k.PublicKey().Bytes()) {
		t.Fatalf("good signature rejected: %v", err)
	}
	tampered := bytes.Replace(msg, []byte("stable"), []byte("stabl3"), 1)
	if _, err := verifyPQSig(tampered, sig, kr); err == nil || !strings.Contains(err.Error(), "BADSIG") {
		t.Fatalf("tampered InRelease accepted: %v", err)
	}
	b := bytes.Split(sig, []byte("Signature: "))
	raw, _ := base64.StdEncoding.DecodeString(strings.TrimSpace(string(b[1])))
	raw[100] ^= 1
	flipped := append(bytes.Clone(b[0]), []byte("Signature: "+base64.StdEncoding.EncodeToString(raw)+"\n")...)
	if _, err := verifyPQSig(msg, flipped, kr); err == nil {
		t.Fatal("bit-flipped signature accepted")
	}
	if _, err := verifyPQSig(msg, pqSignWith(t, k, msg, "other context"), kr); err == nil {
		t.Fatal("signature made for another context accepted")
	}
	if _, err := verifyPQSig(msg, pqSign(t, other, msg), kr); err != errPQUnknownKey {
		t.Fatalf("signature by an unknown key: %v", err)
	}
	forged := bytes.Replace(pqSign(t, other, msg), []byte(pqKeyID(other.PublicKey().Bytes())), []byte(pqKeyID(k.PublicKey().Bytes())), 1)
	if _, err := verifyPQSig(msg, forged, kr); err == nil {
		t.Fatal("signature by another key under a trusted Key-Id accepted")
	}
	both := append(append(pqSign(t, other, msg), '\n'), sig...)
	if _, err := verifyPQSig(msg, both, kr); err != nil {
		t.Fatalf("rotation file with a trusted second stanza rejected: %v", err)
	}
	for _, bad := range []string{"", "garbage", strings.Repeat("Format: x\n\n", 20)} {
		if _, err := verifyPQSig(msg, []byte(bad), kr); err == nil {
			t.Fatalf("malformed signature file %q accepted", bad[:min(len(bad), 20)])
		}
	}
}

func TestPQKeyParsing(t *testing.T) {
	k := newPQKey(t)
	good := pqPubFile(k)
	if keys, err := parsePQKeys(good, false); err != nil || len(keys) != 1 {
		t.Fatalf("good key: %v", err)
	}
	wrongID := bytes.Replace(good, []byte("Key-Id: "), []byte("Key-Id: 00"), 1)
	if _, err := parsePQKeys(wrongID, false); err == nil {
		t.Fatal("Key-Id that does not match the key accepted")
	}
	if _, err := parsePQKeys(bytes.Replace(good, []byte(pqAlgorithm), []byte("ML-DSA-44"), 1), false); err == nil {
		t.Fatal("wrong algorithm accepted")
	}
	short := []byte(fmt.Sprintf("Format: %s\nAlgorithm: %s\nPublic-Key: %s\n", pqKeyFormat, pqAlgorithm, base64.StdEncoding.EncodeToString(make([]byte, 100))))
	if _, err := parsePQKeys(short, false); err == nil {
		t.Fatal("truncated key accepted")
	}
}

func FuzzPQSigParse(f *testing.F) {
	k, err := mldsa.NewPrivateKey(mldsa.MLDSA65(), make([]byte, mldsa.PrivateKeySize))
	if err != nil {
		f.Fatal(err)
	}
	keys, _ := parsePQKeys(pqPubFile(k), true)
	kr := pqKeyring{keys[0].id: keys[0]}
	msg := []byte("InRelease")
	sig, _ := k.Sign(nil, msg, &mldsa.Options{Context: pqContext})
	f.Add(msg, []byte(fmt.Sprintf("Format: %s\nAlgorithm: %s\nKey-Id: %s\nSignature: %s\n", pqSigFormat, pqAlgorithm, keys[0].id, base64.StdEncoding.EncodeToString(sig))))
	f.Add(msg, pqPubFile(k))
	f.Add([]byte{}, []byte("Format:\n\n\n Signature: \x00"))
	f.Fuzz(func(t *testing.T, m, file []byte) {
		id, err := verifyPQSig(m, file, kr)
		if err == nil && (id != keys[0].id || !anyVerifies(keys[0].pub, m, file)) {
			t.Fatal("accepted a signature that does not verify")
		}
		parsePQKeys(file, false)
	})
}

func anyVerifies(pub *mldsa.PublicKey, m, file []byte) bool {
	st, _ := pqStanzas(file)
	for _, p := range st {
		s, err := base64.StdEncoding.DecodeString(strings.TrimSpace(p.Get("Signature")))
		if err == nil && mldsa.Verify(pub, m, s, &mldsa.Options{Context: pqContext}) == nil {
			return true
		}
	}
	return false
}

type pqRepo struct {
	mu    sync.Mutex
	files map[string][]byte
	hits  map[string]int
}

func (r *pqRepo) set(name string, data []byte) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if data == nil {
		delete(r.files, name)
	} else {
		r.files[name] = data
	}
}

func servePQRepo(t *testing.T) (*pqRepo, string) {
	r := &pqRepo{files: map[string][]byte{}, hits: map[string]int{}}
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, q *http.Request) {
		r.mu.Lock()
		defer r.mu.Unlock()
		name := strings.TrimPrefix(q.URL.Path, "/dists/stable/")
		r.hits[name]++
		if b, ok := r.files[name]; ok {
			w.Write(b)
			return
		}
		http.NotFound(w, q)
	}))
	t.Cleanup(srv.Close)
	return r, srv.URL
}

func setupPQ(t *testing.T) {
	setupMA(t)
	t.Setenv("http_proxy", "")
	t.Setenv("HTTP_PROXY", "")
	cfg.Lists = filepath.Join(cfg.Root, "var/lib/apt/lists")
	os.MkdirAll(cfg.Lists, 0755)
}

func writeRoot(t *testing.T, rel string, data []byte) {
	t.Helper()
	p := filepath.Join(cfg.Root, rel)
	os.MkdirAll(filepath.Dir(p), 0755)
	if err := os.WriteFile(p, data, 0644); err != nil {
		t.Fatal(err)
	}
}

func TestPQCheckPolicy(t *testing.T) {
	setupPQ(t)
	k := newPQKey(t)
	repo, url := servePQRepo(t)
	base := url + "/dists/stable/"
	inrel := []byte("signed InRelease bytes\n")
	kwick := &Source{URI: url, Suite: "stable", Comp: "main", SignedBy: []string{"/usr/share/keyrings/kwickos-archive-keyring.asc"}}
	other := &Source{URI: url + "/debian", Suite: "stable", Comp: "main"}

	if err := pqCheck(kwick, base, inrel, true); err != nil || repo.hits[pqSigName] != 0 {
		t.Fatalf("no PQ key installed: err %v, fetched %d times", err, repo.hits[pqSigName])
	}

	writeRoot(t, pqKwickKeyFile, pqPubFile(k))
	if err := pqCheck(kwick, base, inrel, false); err != nil {
		t.Fatalf("KwickOS repo published before its first ML-DSA signature must keep working: %v", err)
	}
	if _, err := os.Stat(pqPinPath(kwick)); err == nil {
		t.Fatal("pinned without a signature")
	}
	if err := pqCheck(kwick, base, inrel, true); err == nil || !strings.Contains(err.Error(), "not signed") {
		t.Fatalf("KwickOS repo whose Release declares %s accepted without it: %v", pqSigName, err)
	}
	if err := pqCheck(other, base, inrel, false); err != nil || repo.hits[pqSigName] != 2 {
		t.Fatalf("a non-KwickOS source must not need or fetch %s: %v (%d fetches)", pqSigName, err, repo.hits[pqSigName])
	}

	repo.set(pqSigName, pqSign(t, k, inrel))
	if err := pqCheck(kwick, base, inrel, true); err != nil {
		t.Fatalf("good signature rejected: %v", err)
	}
	if pin, _ := os.ReadFile(pqPinPath(kwick)); strings.TrimSpace(string(pin)) != pqKeyID(k.PublicKey().Bytes()) {
		t.Fatalf("pin not recorded: %q", pin)
	}
	if err := pqCheck(kwick, base, append(inrel, 'x'), true); err == nil || !strings.Contains(err.Error(), "BADSIG") {
		t.Fatalf("tampered InRelease accepted: %v", err)
	}
	if err := pqCheck(&Source{URI: url, Suite: "stable", Comp: "main", Trusted: true}, base, []byte("anything"), true); err != nil {
		t.Fatalf("trusted=yes source: %v", err)
	}
}

func TestPQDowngradeAfterFirstSignature(t *testing.T) {
	setupPQ(t)
	k := newPQKey(t)
	repo, url := servePQRepo(t)
	base := url + "/dists/stable/"
	inrel := []byte("third-party InRelease\n")
	src := &Source{URI: url, Suite: "stable", Comp: "main", SignedBy: []string{"/etc/apt/keyrings/vendor.gpg"}}

	if err := pqCheck(src, base, inrel, false); err != nil || repo.hits[pqSigName] != 0 {
		t.Fatalf("no keys and no pin: %v", err)
	}
	writeRoot(t, filepath.Join(pqKeyDir, "vendor.pub"), pqPubFile(k))
	if err := pqCheck(src, base, inrel, false); err != nil {
		t.Fatalf("a repo that never published %s must keep working: %v", pqSigName, err)
	}
	if _, err := os.Stat(pqPinPath(src)); err == nil {
		t.Fatal("pinned without a signature")
	}
	repo.set(pqSigName, pqSign(t, newPQKey(t), inrel))
	if err := pqCheck(src, base, inrel, false); err != nil {
		t.Fatalf("signature by a key that is not installed should only warn: %v", err)
	}
	if _, err := os.Stat(pqPinPath(src)); err == nil {
		t.Fatal("pinned on an unverifiable signature")
	}
	repo.set(pqSigName, pqSign(t, k, inrel))
	if err := pqCheck(src, base, inrel, false); err != nil {
		t.Fatal(err)
	}
	repo.set(pqSigName, nil)
	if err := pqCheck(src, base, inrel, false); err == nil || !strings.Contains(err.Error(), "downgrade") {
		t.Fatalf("stripping %s after the repo published one was accepted: %v", pqSigName, err)
	}
	repo.set(pqSigName, pqSign(t, newPQKey(t), inrel))
	if err := pqCheck(src, base, inrel, false); err == nil {
		t.Fatal("pinned repo accepted a signature by an unknown key")
	}
	os.Remove(filepath.Join(cfg.Root, pqKeyDir, "vendor.pub"))
	repo.set(pqSigName, pqSign(t, k, inrel))
	if err := pqCheck(src, base, inrel, false); err == nil {
		t.Fatal("pinned repo accepted after its key was removed")
	}
}

func pgpPacket(tag int, body []byte) []byte {
	if len(body) >= 8384 {
		panic("packet too large")
	}
	h := []byte{0xC0 | byte(tag)}
	if len(body) < 192 {
		h = append(h, byte(len(body)))
	} else {
		n := len(body) - 192
		h = append(h, byte(n>>8)+192, byte(n))
	}
	return append(h, body...)
}

type testPGPKey struct {
	priv ed25519.PrivateKey
	pkt  []byte
	fp   []byte
}

func newTestPGPKey(t *testing.T) *testPGPKey {
	pub, priv, err := ed25519.GenerateKey(nil)
	if err != nil {
		t.Fatal(err)
	}
	body := []byte{4, 0x60, 0, 0, 0, 22, byte(len(oidEd25519))}
	body = append(body, oidEd25519...)
	body = append(body, 0x01, 0x07, 0x40)
	body = append(body, pub...)
	h := sha1.New()
	h.Write([]byte{0x99, byte(len(body) >> 8), byte(len(body))})
	h.Write(body)
	return &testPGPKey{priv: priv, pkt: pgpPacket(6, body), fp: h.Sum(nil)}
}

func (k *testPGPKey) clearsign(msg string) []byte {
	lines := strings.Split(msg, "\n")
	canon := make([]string, len(lines))
	for i, l := range lines {
		canon[i] = strings.TrimRight(l, " \t")
	}
	hashed := []byte{5, 2, 0x65, 0, 0, 0, 22, 33, 4}
	hashed = append(hashed, k.fp...)
	body := []byte{4, 0x01, 22, 8, 0, byte(len(hashed))}
	body = append(body, hashed...)
	hd := sha256.New()
	hd.Write([]byte(strings.Join(canon, "\r\n")))
	hd.Write(body)
	var tr [6]byte
	tr[0], tr[1] = 4, 0xff
	binary.BigEndian.PutUint32(tr[2:], uint32(len(body)))
	hd.Write(tr[:])
	digest := hd.Sum(nil)
	sig := ed25519.Sign(k.priv, digest)
	body = append(body, 0, 0, digest[0], digest[1], 1, 0)
	body = append(body, sig[:32]...)
	body = append(body, 1, 0)
	body = append(body, sig[32:]...)
	var b strings.Builder
	b.WriteString("-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA256\n\n")
	for _, l := range lines {
		if strings.HasPrefix(l, "-") {
			b.WriteString("- ")
		}
		b.WriteString(l + "\n")
	}
	b.WriteString("-----BEGIN PGP SIGNATURE-----\n\n")
	b.WriteString(base64.StdEncoding.EncodeToString(pgpPacket(2, body)))
	b.WriteString("\n-----END PGP SIGNATURE-----\n")
	return []byte(b.String())
}

func TestUpdateSuiteHybridSignature(t *testing.T) {
	setupPQ(t)
	pgp := newTestPGPKey(t)
	pq := newPQKey(t)
	writeRoot(t, "usr/share/keyrings/kwickos-archive-keyring.gpg", pgp.pkt)
	repo, url := servePQRepo(t)
	src := &Source{URI: url, Suite: "stable", Comp: "main", SignedBy: []string{"/usr/share/keyrings/kwickos-archive-keyring.gpg"}}
	plain := pgp.clearsign("Origin: KwickOS\nSuite: stable\nCodename: stable\nComponents: main")
	inrel := pgp.clearsign("Origin: KwickOS\nSuite: stable\nCodename: stable\nComponents: main\nKwick-PQ-Signature: ML-DSA-65")
	if _, err := VerifyClearsigned(inrel, loadKeyring(src.SignedBy)); err != nil {
		t.Fatalf("test OpenPGP signer: %v", err)
	}
	repo.set("InRelease", inrel)
	run := func() error {
		_, err := updateSuite([]*Source{src}, &progress{})
		return err
	}
	if err := run(); err != nil {
		t.Fatalf("OpenPGP only, no PQ key installed: %v", err)
	}
	writeRoot(t, pqKwickKeyFile, pqPubFile(pq))
	repo.set("InRelease", plain)
	if err := run(); err != nil {
		t.Fatalf("PQ key installed, Release from before the first ML-DSA signature: %v", err)
	}
	repo.set("InRelease", inrel)
	if err := run(); err == nil || !strings.Contains(err.Error(), "not signed") {
		t.Fatalf("PQ key installed, Release declares a signature that is missing: %v", err)
	}
	repo.set(pqSigName, pqSign(t, pq, inrel))
	if err := run(); err != nil {
		t.Fatalf("hybrid-signed repo rejected: %v", err)
	}
	evil := bytes.Replace(inrel, []byte("Codename: stable"), []byte("Codename: stablX"), 1)
	repo.set("InRelease", evil)
	if err := run(); err == nil || !strings.Contains(err.Error(), "not signed") {
		t.Fatalf("modified InRelease accepted: %v", err)
	}
	other := newTestPGPKey(t)
	writeRoot(t, "usr/share/keyrings/kwickos-archive-keyring.gpg", append(append([]byte{}, pgp.pkt...), other.pkt...))
	resigned := other.clearsign("Origin: KwickOS\nSuite: stable\nCodename: stable\nComponents: main\nKwick-PQ-Signature: ML-DSA-65\nX: new")
	repo.set("InRelease", resigned)
	if err := run(); err == nil || !strings.Contains(err.Error(), "BADSIG") {
		t.Fatalf("InRelease valid under OpenPGP but not covered by the ML-DSA signature accepted: %v", err)
	}
	repo.set(pqSigName, pqSign(t, pq, resigned))
	if err := run(); err != nil {
		t.Fatalf("both signatures valid: %v", err)
	}
}
