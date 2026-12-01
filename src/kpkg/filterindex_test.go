package main

import (
	"bytes"
	"fmt"
	"io"
	"os"
	"strings"
	"testing"
	"testing/iotest"

	"github.com/klauspost/compress/zstd"
)

func TestKidxFramesRoundTrip(t *testing.T) {
	var b strings.Builder
	for i := 0; b.Len() < 3*kidxChunk+12345; i++ {
		fmt.Fprintf(&b, "Package: p%d\nVersion: %d.%d\nDescription: package number %d\n\n", i, i%7, i, i*31)
	}
	data := []byte(b.String())
	enc, err := buildKidx(iotest.HalfReader(bytes.NewReader(data)), 0)
	if err != nil {
		t.Fatal(err)
	}
	frames, total, ok := kidxFrames(enc)
	if !ok || len(frames) < 3 || total != len(data) {
		t.Fatalf("frames=%d total=%d ok=%v", len(frames), total, ok)
	}
	got, err := decodeZstdIndex(enc)
	if err != nil || got != string(data) {
		t.Fatalf("parallel decode mismatch: %v", err)
	}
	dec, _ := zstd.NewReader(nil)
	defer dec.Close()
	seq, err := dec.DecodeAll(enc, nil)
	if err != nil || !bytes.Equal(seq, data) {
		t.Fatalf("sequential decode of a multi-frame index failed: %v", err)
	}
	old, _ := zstd.NewWriter(nil, zstd.WithEncoderCRC(true))
	single := old.EncodeAll(data, nil)
	old.Close()
	if got, err := decodeZstdIndex(single); err != nil || got != string(data) {
		t.Fatalf("single-frame index: %v", err)
	}
	for _, cut := range []int{len(enc) - 1, len(enc) - 5, len(frames[0].data) + 7} {
		if s, err := decodeZstdIndex(enc[:cut]); err == nil && s == string(data) {
			t.Fatalf("truncated index at %d decoded", cut)
		}
	}
	bad := bytes.Clone(enc)
	bad[len(frames[0].data)+len(frames[1].data)/2] ^= 0x55
	if s, err := decodeZstdIndex(bad); err == nil && s == string(data) {
		t.Fatal("corrupted frame decoded to the original")
	}
	if s := kidxText(t, strings.NewReader("Package: a\n\n"), 0); s != "Package: a\n\n" {
		t.Fatalf("small index: %q", s)
	}
}

func kidxText(t *testing.T, r io.Reader, hint int64) string {
	t.Helper()
	enc, err := buildKidx(r, hint)
	if err != nil {
		t.Fatal(err)
	}
	s, err := decodeZstdIndex(enc)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

func TestBuildKidxLongCRLFParagraphs(t *testing.T) {
	var b strings.Builder
	for i := 0; b.Len() < kidxChunk+(1<<20); i++ {
		fmt.Fprintf(&b, "Package: p%d\r\nVersion: 1\r\nTag: t\r\n\r\n", i)
	}
	if got, want := kidxText(t, iotest.OneByteReader(strings.NewReader(b.String()[:1<<20])), 0), string(filterIndexReference(b.String()[:1<<20])); got != want {
		t.Fatal("one-byte reads differ")
	}
	if got, want := kidxText(t, strings.NewReader(b.String()), 0), string(filterIndexReference(b.String())); got != want {
		t.Fatal("CRLF index differs")
	}
}

func filterIndexReference(s string) []byte {
	var buf bytes.Buffer
	ParseParagraphs(strings.NewReader(s), indexKeep, func(p *Paragraph) error {
		p.Write822(&buf)
		buf.WriteString("\n")
		return nil
	})
	return buf.Bytes()
}

func TestFilterIndexMatchesParagraphWriter(t *testing.T) {
	cases := []string{
		"",
		"\n\n\n",
		"Package: a\nVersion: 1\nArchitecture: amd64\nTag: x, y\nDescription: short\n long line\n .\n more\n\n",
		"Package: a\r\nVersion: 1\r\nDescription: d\r\n cont\r\n\r\nPackage: b\r\nVersion: 2\r\n",
		"Package: a\nVersion: 1\nVersion: 2\nDepends: x\nPackage: a2\n\n",
		"Package: a\n# comment\nDescription: one\n# c\n two\n three\n\nPackage: b\n",
		"Tag: only\nMD5sum: 00\n\nPackage: c\nDepends:\nProvides:   \t\nSize: 10   \n\n",
		"Package: d\nDescription:\n first\n second\n\n\n\nPackage: e\nFilename: pool/e.deb\n",
		" leading continuation\nPackage: f\n\t tab cont\nnocolon line\nVersion: 3\n",
		"Package: g\nKwick-Lean: yes\nVersion: 1\nX-Unknown: z\nSHA256: ab\nHomepage: h\n\n",
	}
	for i, c := range cases {
		want := filterIndexReference(c)
		if got := filterIndexString(c); !bytes.Equal(got, want) {
			t.Errorf("case %d:\ngot  %q\nwant %q", i, got, want)
		}
		if got := kidxText(t, strings.NewReader(c), int64(len(c))); got != string(want) {
			t.Errorf("case %d kidx:\ngot  %q\nwant %q", i, got, want)
		}
	}
}

func TestFilterIndexRealPackages(t *testing.T) {
	p := os.Getenv("KPKG_BENCH_PACKAGES")
	if p == "" {
		t.Skip("set KPKG_BENCH_PACKAGES to a Debian Packages.gz")
	}
	f, err := os.Open(p)
	if err != nil {
		t.Skip(err)
	}
	defer f.Close()
	dr, err := decompressor(p, f)
	if err != nil {
		t.Fatal(err)
	}
	plain, err := io.ReadAll(dr)
	if err != nil {
		t.Fatal(err)
	}
	want := string(filterIndexReference(string(plain)))
	for _, hint := range []int64{0, int64(len(plain)), int64(len(plain)) / 3} {
		if got := kidxText(t, bytes.NewReader(plain), hint); got != want {
			t.Fatalf("filtered index differs with hint %d: %d vs %d bytes", hint, len(got), len(want))
		}
	}
}
