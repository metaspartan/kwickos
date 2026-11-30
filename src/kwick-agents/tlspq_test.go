package main

import (
	"crypto/tls"
	"crypto/x509"
	"io"
	"net/http"
	"net/http/httptest"
	"testing"
)

func TestClientsNegotiateHybridPQ(t *testing.T) {
	got := make(chan tls.CurveID, 1)
	srv := httptest.NewUnstartedServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		got <- r.TLS.CurveID
		io.WriteString(w, "ok")
	}))
	srv.TLS = &tls.Config{MinVersion: tls.VersionTLS13, CurvePreferences: []tls.CurveID{tls.X25519MLKEM768}}
	srv.StartTLS()
	defer srv.Close()
	roots := x509.NewCertPool()
	roots.AddCert(srv.Certificate())

	cases := map[string]*http.Transport{
		"http.DefaultTransport": http.DefaultTransport.(*http.Transport),
		"httpClient":            httpClient.Transport.(*http.Transport),
		"modelHTTP":             modelHTTP.Transport.(*http.Transport),
	}
	for name, base := range cases {
		if base.TLSClientConfig == nil {
			t.Fatalf("%s has no explicit TLS config", name)
		}
		tr := base.Clone()
		tr.TLSClientConfig.RootCAs = roots
		resp, err := (&http.Client{Transport: tr}).Get(srv.URL)
		if err != nil {
			t.Fatalf("%s cannot reach an ML-KEM-only server: %v", name, err)
		}
		resp.Body.Close()
		if c := <-got; c != tls.X25519MLKEM768 {
			t.Fatalf("%s negotiated %v, want X25519MLKEM768", name, c)
		}
	}

	classic := &http.Transport{TLSClientConfig: &tls.Config{RootCAs: roots, CurvePreferences: []tls.CurveID{tls.X25519}}}
	if resp, err := (&http.Client{Transport: classic}).Get(srv.URL); err == nil {
		resp.Body.Close()
		t.Fatal("a classical-only client reached the ML-KEM-only test server; the test proves nothing")
	}
}
