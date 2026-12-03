package main

import (
	"fmt"
	"regexp"
	"sort"
	"strings"
)

const redacted = "[redacted]"

type redactRule struct {
	re   *regexp.Regexp
	repl string
}

var redactRules = []redactRule{
	{regexp.MustCompile(`-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?(-----END [A-Z0-9 ]*PRIVATE KEY-----|$)`), redacted},
	{regexp.MustCompile(`(?i)\b(authorization|proxy-authorization)(\s*[:=]\s*"?)(bearer|basic|token|digest)?\s*[^\s"',;]+`), "${1}${2}${3} " + redacted},
	{regexp.MustCompile(`(?i)\b(bearer)\s+[A-Za-z0-9._~+/=\-]{8,}`), "${1} " + redacted},
	{regexp.MustCompile(`(?i)\b(x-api-key|api-key|x-auth-token|x-goog-api-key|cookie|set-cookie)(\s*:\s*)[^\r\n]+`), "${1}${2}" + redacted},
	{regexp.MustCompile(`\bsk-ant-[A-Za-z0-9_\-]{8,}`), redacted},
	{regexp.MustCompile(`\bsk-(proj-|svcacct-|admin-)?[A-Za-z0-9_\-]{16,}`), redacted},
	{regexp.MustCompile(`\b(ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}`), redacted},
	{regexp.MustCompile(`\bgithub_pat_[A-Za-z0-9_]{20,}`), redacted},
	{regexp.MustCompile(`\bglpat-[A-Za-z0-9_\-]{16,}`), redacted},
	{regexp.MustCompile(`\bhf_[A-Za-z0-9]{20,}`), redacted},
	{regexp.MustCompile(`\bxox[abposr]-[A-Za-z0-9\-]{10,}`), redacted},
	{regexp.MustCompile(`\b(AKIA|ASIA)[A-Z0-9]{16}\b`), redacted},
	{regexp.MustCompile(`\bAIza[0-9A-Za-z_\-]{30,}`), redacted},
	{regexp.MustCompile(`\bgsk_[A-Za-z0-9]{20,}`), redacted},
	{regexp.MustCompile(`\bxai-[A-Za-z0-9]{20,}`), redacted},
	{regexp.MustCompile(`\bpplx-[A-Za-z0-9]{20,}`), redacted},
	{regexp.MustCompile(`\bnpm_[A-Za-z0-9]{30,}`), redacted},
	{regexp.MustCompile(`\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}`), redacted},
	{regexp.MustCompile(`(?i)([a-z][a-z0-9+.\-]*://)([^\s:/@"']+):([^\s@/"']+)@`), "${1}${2}:" + redacted + "@"},
	{regexp.MustCompile(`(?i)([?&](?:access_token|api_key|apikey|key|token|auth|sig|signature|password|secret|client_secret)=)[^&\s"']+`), "${1}" + redacted},
	{regexp.MustCompile(`(?i)\b((?:[A-Z0-9_]*_)?(?:API_?KEY|TOKEN|SECRET|PASSWORD|PASSWD|PASSPHRASE|CREDENTIALS?|ACCESS_KEY|PRIVATE_KEY))(\s*=\s*)("[^"]*"|'[^']*'|[^\s&;,]+)`), "${1}${2}" + redacted},
	{regexp.MustCompile(`(?i)("(?:[a-z0-9_\-.]*)(?:api[_\-.]?key|apikey|secret|token|password|passwd|authorization|credential|private[_\-.]?key|access[_\-.]?key)(?:[a-z0-9_\-.]*)"\s*:\s*)"[^"]*"`), "${1}\"" + redacted + "\""},
	{regexp.MustCompile(`(?i)(--(?:api-key|apikey|token|password|passwd|secret|auth|access-key|private-key)(?:=|\s+))[^\s]+`), "${1}" + redacted},
	{regexp.MustCompile(`(?i)\b(password|passwd|passphrase|pwd)(\s*[:=]\s*)[^\s,;&]+`), "${1}${2}" + redacted},
}

func redactString(s string) string {
	if s == "" {
		return s
	}
	for _, r := range redactRules {
		s = r.re.ReplaceAllString(s, r.repl)
	}
	return s
}

var (
	camelRe     = regexp.MustCompile(`([a-z0-9])([A-Z])`)
	keySplitRe  = regexp.MustCompile(`[^a-z0-9]+`)
	secretWords = map[string]bool{"apikey": true, "secret": true, "password": true, "passwd": true, "passphrase": true, "token": true, "authorization": true, "auth": true, "credential": true, "credentials": true, "cookie": true, "bearer": true, "signature": true, "privatekey": true, "accesskey": true, "sessionid": true, "clientsecret": true, "secretkey": true}
	secretPairs = map[string]bool{"api key": true, "private key": true, "access key": true, "session id": true, "client secret": true, "secret key": true, "access token": true, "refresh token": true}
)

func secretKey(k string) bool {
	k = strings.TrimSpace(k)
	if k == "" {
		return false
	}
	words := keySplitRe.Split(strings.ToLower(camelRe.ReplaceAllString(k, "${1}_${2}")), -1)
	for i, w := range words {
		if secretWords[w] {
			return true
		}
		if i > 0 && secretPairs[words[i-1]+" "+w] {
			return true
		}
	}
	return false
}

func redactValue(v any) any {
	switch x := v.(type) {
	case string:
		return redactString(x)
	case map[string]any:
		out := make(map[string]any, len(x))
		for k, val := range x {
			if secretKey(k) {
				if val == nil || val == "" {
					out[k] = val
				} else {
					out[k] = redacted
				}
				continue
			}
			out[k] = redactValue(val)
		}
		return out
	case []any:
		out := make([]any, len(x))
		for i, val := range x {
			out[i] = redactValue(val)
		}
		return out
	case []string:
		out := make([]any, len(x))
		for i, val := range x {
			out[i] = redactString(val)
		}
		return out
	}
	return v
}

func redactEnv(env []string) []string {
	out := make([]string, 0, len(env))
	for _, kv := range env {
		k, v, ok := strings.Cut(kv, "=")
		if ok && secretKey(k) && v != "" {
			out = append(out, k+"="+redacted)
			continue
		}
		out = append(out, redactString(kv))
	}
	return out
}

func clip(s string, n int) string {
	if len(s) <= n {
		return s
	}
	cut := n
	for cut > 0 && cut < len(s) && s[cut]&0xC0 == 0x80 {
		cut--
	}
	return s[:cut] + "…"
}

func summarizeArgs(args map[string]any, limit int) string {
	if len(args) == 0 {
		return ""
	}
	r, _ := redactValue(args).(map[string]any)
	keys := make([]string, 0, len(r))
	for k := range r {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	var parts []string
	for _, k := range keys {
		parts = append(parts, k+"="+clip(argText(r[k]), 120))
	}
	return clip(strings.Join(parts, " "), limit)
}

func argText(v any) string {
	switch x := v.(type) {
	case nil:
		return "null"
	case string:
		if strings.ContainsAny(x, " \t\n\"") {
			return fmt.Sprintf("%q", x)
		}
		return x
	case []any:
		var p []string
		for _, e := range x {
			p = append(p, argText(e))
		}
		return "[" + strings.Join(p, ",") + "]"
	case map[string]any:
		return fmt.Sprintf("{%d fields}", len(x))
	}
	return fmt.Sprint(v)
}
