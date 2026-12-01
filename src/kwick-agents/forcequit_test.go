package main

import (
	"os"
	"path/filepath"
	"testing"
)

func TestStaticStopKeyFollowsGeneratedBindings(t *testing.T) {
	cfg := t.TempDir()
	bin := t.TempDir()
	t.Setenv("XDG_CONFIG_HOME", cfg)
	t.Setenv("PATH", bin)
	write := func(rel, text string) {
		p := filepath.Join(cfg, rel)
		os.MkdirAll(filepath.Dir(p), 0o755)
		if err := os.WriteFile(p, []byte(text), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	write("sway/kwick-keys.conf", "bindsym Mod4+space exec kwick-search\nbindsym Mod4+Mod1+Escape exec kwick-force-quit --hotkey\n")
	write("hypr/kwick-keys.conf", "bind = SUPER, space, exec, kwick-search\nbind = SUPER ALT, Escape, exec, kwick-force-quit --hotkey\n")
	if staticStopKey("sway") || staticStopKey("hyprland") {
		t.Fatal("a binding to a missing kwick-force-quit must not replace the agent hotkey")
	}
	if err := os.WriteFile(filepath.Join(bin, "kwick-force-quit"), []byte("#!/bin/sh\n"), 0o755); err != nil {
		t.Fatal(err)
	}
	if !staticStopKey("sway") || !staticStopKey("hyprland") {
		t.Fatal("the generated Meta+Alt+Escape dispatcher binding was not recognised")
	}
	if staticStopKey("kde") || staticStopKey("gnome") {
		t.Fatal("only sway and Hyprland read generated bindings")
	}
	write("sway/kwick-keys.conf", "bindsym Mod4+Shift+Escape exec kwick-force-quit --hotkey\n")
	write("hypr/kwick-keys.conf", "bind = SUPER ALT, Escape, exec, kwick-force-quit\n")
	if staticStopKey("sway") || staticStopKey("hyprland") {
		t.Fatal("a rebound or non-dispatching Force Quit must leave the agent hotkey to kwick-agents")
	}
	os.Remove(filepath.Join(cfg, "sway", "kwick-keys.conf"))
	if staticStopKey("sway") {
		t.Fatal("no generated file means no static binding")
	}
}
