package main

import (
	"crypto/tls"
	"net/http"
)

var pqCurves = []tls.CurveID{tls.X25519MLKEM768, tls.X25519, tls.CurveP256, tls.CurveP384}

func pqTLSConfig() *tls.Config {
	return &tls.Config{MinVersion: tls.VersionTLS12, CurvePreferences: pqCurves}
}

func init() {
	if t, ok := http.DefaultTransport.(*http.Transport); ok {
		t.TLSClientConfig = pqTLSConfig()
	}
}
