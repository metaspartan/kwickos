package main

import (
	"regexp"
	"testing"
)

func TestSearchTermMatchesRegexp(t *testing.T) {
	pats := []string{"zstd", "ZSTD", "Lib", "a b", "x-y", "k", "s", "c++", "^lib", "z.d", "ünï", "", "kelvin"}
	texts := []string{
		"zstd fast lossless compression",
		"libzstd1 Zstandard LIBRARY",
		"a b c", "x-y z", "Kelvin sign", "long ſs", "c++ compiler", "LIBC6 GNU C Library",
		"ünïcode text", "plain", "", "K K k",
	}
	for _, p := range pats {
		st, err := newSearchTerm(p)
		if err != nil {
			if _, rerr := regexp.Compile("(?i)" + p); rerr == nil {
				t.Fatalf("%q: %v", p, err)
			}
			continue
		}
		re := regexp.MustCompile("(?i)" + p)
		for _, text := range texts {
			ascii := isASCII(text)
			var low []byte
			if ascii {
				low = appendLowerASCII(nil, text)
			}
			if got, want := st.match(text, ascii, low), re.MatchString(text); got != want {
				t.Errorf("%q on %q: got %v want %v", p, text, got, want)
			}
		}
	}
}

func TestParagraphPeekMatchesGet(t *testing.T) {
	raw := "Package: a\nDescription: first\n more\nVersion: 1\nDescription: second\n # x\n\n"
	for _, k := range []string{"Package", "Description", "Version", "Missing"} {
		lazy := lazyParagraph(raw)
		peek := lazy.Peek(k)
		if want := lazyParagraph(raw).Get(k); peek != want {
			t.Errorf("%s: peek %q get %q", k, peek, want)
		}
		lazy.Set(k, "changed")
		if got := lazy.Peek(k); got != "changed" {
			t.Errorf("%s: peek after Set = %q", k, got)
		}
	}
	p := NewParagraph()
	p.Set("Description", "d")
	if p.Peek("Description") != "d" {
		t.Error("peek on an eager paragraph")
	}
}
