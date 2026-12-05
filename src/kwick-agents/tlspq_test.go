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

func TestClientsNegotiateCNSAPQ(t *testing.T) {
	got := make(chan tls.CurveID, 1)
	srv := httptest.NewUnstartedServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		got <- r.TLS.CurveID
		io.WriteString(w, "ok")
	}))
	srv.TLS = &tls.Config{MinVersion: tls.VersionTLS13, CurvePreferences: []tls.CurveID{curveSecP384r1MLKEM1024}}
	srv.StartTLS()
	defer srv.Close()
	roots := x509.NewCertPool()
	roots.AddCert(srv.Certificate())

	tr := http.DefaultTransport.(*http.Transport).Clone()
	tr.TLSClientConfig.RootCAs = roots
	resp, err := (&http.Client{Transport: tr}).Get(srv.URL)
	if err != nil {
		t.Fatalf("client cannot reach SecP384r1MLKEM1024 server: %v", err)
	}
	resp.Body.Close()
	if c := <-got; c != curveSecP384r1MLKEM1024 {
		t.Fatalf("negotiated %v, want SecP384r1MLKEM1024", c)
	}
}

func TestTLS12ExcludesStaticRSA(t *testing.T) {
	cfg := pqTLSConfig()
	if cfg.MinVersion != tls.VersionTLS12 {
		t.Fatalf("MinVersion = %x, want TLS 1.2", cfg.MinVersion)
	}
	for _, id := range cfg.CipherSuites {
		switch id {
		case tls.TLS_RSA_WITH_AES_128_GCM_SHA256,
			tls.TLS_RSA_WITH_AES_256_GCM_SHA384,
			tls.TLS_RSA_WITH_AES_128_CBC_SHA,
			tls.TLS_RSA_WITH_AES_256_CBC_SHA,
			tls.TLS_RSA_WITH_3DES_EDE_CBC_SHA:
			t.Fatalf("static RSA cipher suite %x must not be enabled", id)
		}
	}
}
