package main

import (
	"strings"
	"testing"
)

func TestRedactStringSecrets(t *testing.T) {
	cases := []struct {
		in     string
		secret string
		keep   string
	}{
		{"Authorization: Bearer abcdef0123456789xyz", "abcdef0123456789xyz", "Authorization"},
		{"curl -H 'authorization: token ghp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa' x", "ghp_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "curl"},
		{"key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAA done", "sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAA", "done"},
		{"OPENAI_API_KEY=sk-proj-abcdefghijklmnopqrstuvwxyz012345", "sk-proj-abcdefghijklmnopqrstuvwxyz012345", "OPENAI_API_KEY="},
		{"export GEMINI_API_KEY=AIzaSyA0123456789abcdefghijklmnopqrstu", "AIzaSyA0123456789abcdefghijklmnopqrstu", "GEMINI_API_KEY"},
		{"token hf_abcdefghijklmnopqrstuvwxyz1234", "hf_abcdefghijklmnopqrstuvwxyz1234", "token"},
		{"aws AKIAABCDEFGHIJKLMNOP", "AKIAABCDEFGHIJKLMNOP", "aws"},
		{"slack xoxb-1234567890-abcdefghij", "xoxb-1234567890-abcdefghij", "slack"},
		{"https://user:hunter2@example.com/repo.git", "hunter2", "https://user:"},
		{"https://api.example.com/v1?api_key=s3cr3tvalue&x=1", "s3cr3tvalue", "x=1"},
		{`{"api_key": "abc123secret", "model": "q"}`, "abc123secret", `"model": "q"`},
		{`{"password":"pa55word!"}`, "pa55word!", "password"},
		{"login password=correcthorse user=bob", "correcthorse", "user=bob"},
		{"tool --api-key deadbeefcafe --verbose", "deadbeefcafe", "--verbose"},
		{"jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U", "dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U", "jwt"},
		{"-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\n-----END OPENSSH PRIVATE KEY-----", "b3BlbnNzaC1rZXktdjEAAAAA", ""},
		{"x-api-key: 0123456789abcdef", "0123456789abcdef", "x-api-key"},
		{"Cookie: session=abcdef; other=1", "session=abcdef", "Cookie"},
		{"github_pat_11AAAAAAAAAAAAAAAAAAAAAAAAAAAAA", "github_pat_11AAAAAAAAAAAAAAAAAAAAAAAAAAAAA", ""},
	}
	for _, c := range cases {
		got := redactString(c.in)
		if strings.Contains(got, c.secret) {
			t.Errorf("secret kept in %q -> %q", c.in, got)
		}
		if !strings.Contains(got, redacted) {
			t.Errorf("no marker in %q -> %q", c.in, got)
		}
		if c.keep != "" && !strings.Contains(got, c.keep) {
			t.Errorf("lost context %q in %q", c.keep, got)
		}
	}
}

func TestRedactLeavesOrdinaryText(t *testing.T) {
	for _, s := range []string{
		"read_file path=/home/me/project/main.go",
		"tokens per second: 45.2, prompt eval 123 tokens",
		"the password field is empty",
		"https://example.com/docs?page=2",
		"sk-short",
	} {
		if got := redactString(s); got != s {
			t.Errorf("%q changed to %q", s, got)
		}
	}
}

func TestRedactValueNested(t *testing.T) {
	in := map[string]any{
		"path":    "/tmp/x",
		"apiKey":  "zzz",
		"headers": map[string]any{"Authorization": "Bearer abcdefghijkl", "Accept": "json"},
		"list":    []any{"ok", "Bearer abcdefghijklmnop"},
		"empty":   "",
		"token":   "",
		"count":   3.0,
	}
	out := redactValue(in).(map[string]any)
	if out["apiKey"] != redacted || out["path"] != "/tmp/x" || out["count"] != 3.0 || out["token"] != "" {
		t.Fatalf("%v", out)
	}
	h := out["headers"].(map[string]any)
	if h["Authorization"] != redacted || h["Accept"] != "json" {
		t.Fatalf("%v", h)
	}
	if l := out["list"].([]any); strings.Contains(l[1].(string), "abcdefghijklmnop") {
		t.Fatalf("%v", l)
	}
	if in["apiKey"] != "zzz" {
		t.Fatal("input was modified")
	}
}

func TestRedactEnvAndSummary(t *testing.T) {
	env := redactEnv([]string{"PATH=/usr/bin", "ANTHROPIC_API_KEY=sk-ant-x", "HF_TOKEN=", "OPENAI_BASE_URL=https://u:p4ss@h/v1"})
	if env[0] != "PATH=/usr/bin" || env[1] != "ANTHROPIC_API_KEY="+redacted || env[2] != "HF_TOKEN=" || strings.Contains(env[3], "p4ss") {
		t.Fatalf("%v", env)
	}
	s := summarizeArgs(map[string]any{"path": "/a b", "password": "x", "content": strings.Repeat("y", 500)}, 200)
	if strings.Contains(s, "password=x") || !strings.Contains(s, `path="/a b"`) || len(s) > 210 {
		t.Fatalf("%q", s)
	}
	if summarizeArgs(nil, 10) != "" {
		t.Fatal("nil args")
	}
}

func TestSecretKeyNames(t *testing.T) {
	for _, k := range []string{"api_key", "OPENAI_API_KEY", "apiKey", "token", "x-auth-token", "Authorization", "client_secret", "password", "privateKey", "session_id", "HF_TOKEN", "refreshToken"} {
		if !secretKey(k) {
			t.Errorf("%s not treated as secret", k)
		}
	}
	for _, k := range []string{"path", "model", "prompt_tokens", "gen_tokens", "author", "content", "max_tokens", "tokens_per_second", "keyboard"} {
		if secretKey(k) {
			t.Errorf("%s treated as secret", k)
		}
	}
}
