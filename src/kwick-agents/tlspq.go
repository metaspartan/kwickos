package main

import (
	"crypto/tls"
	"net/http"
)

const (
	curveSecP256r1MLKEM768  tls.CurveID = 4587
	curveSecP384r1MLKEM1024 tls.CurveID = 4589
	curveMLKEM1024          tls.CurveID = 514
)

var pqCurves = []tls.CurveID{
	tls.X25519MLKEM768,
	curveSecP384r1MLKEM1024,
	curveSecP256r1MLKEM768,
	curveMLKEM1024,
	tls.X25519,
	tls.CurveP384,
	tls.CurveP256,
}

var pqCipherSuites = []uint16{
	tls.TLS_ECDHE_ECDSA_WITH_AES_256_GCM_SHA384,
	tls.TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384,
	tls.TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256,
	tls.TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256,
	tls.TLS_ECDHE_ECDSA_WITH_AES_128_GCM_SHA256,
	tls.TLS_ECDHE_RSA_WITH_AES_128_GCM_SHA256,
}

func pqTLSConfig() *tls.Config {
	return &tls.Config{
		MinVersion:       tls.VersionTLS12,
		CurvePreferences: pqCurves,
		CipherSuites:     pqCipherSuites,
	}
}

func init() {
	if t, ok := http.DefaultTransport.(*http.Transport); ok {
		t.TLSClientConfig = pqTLSConfig()
	}
}
