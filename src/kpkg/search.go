package main

import (
	"bytes"
	"regexp"
)

type searchTerm struct {
	re  *regexp.Regexp
	lit []byte
}

func newSearchTerm(a string) (*searchTerm, error) {
	re, err := regexp.Compile("(?i)" + a)
	if err != nil {
		return nil, err
	}
	st := &searchTerm{re: re}
	if a != "" && isASCII(a) && regexp.QuoteMeta(a) == a {
		st.lit = appendLowerASCII(nil, a)
	}
	return st, nil
}

func (st *searchTerm) match(text string, ascii bool, low []byte) bool {
	if st.lit != nil && ascii {
		return bytes.Contains(low, st.lit)
	}
	return st.re.MatchString(text)
}

func isASCII(s string) bool {
	for i := 0; i < len(s); i++ {
		if s[i] >= 0x80 {
			return false
		}
	}
	return true
}

func appendLowerASCII(dst []byte, s string) []byte {
	for i := 0; i < len(s); i++ {
		c := s[i]
		if 'A' <= c && c <= 'Z' {
			c += 'a' - 'A'
		}
		dst = append(dst, c)
	}
	return dst
}
