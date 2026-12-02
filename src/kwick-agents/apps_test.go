package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestAppsStyleSetting(t *testing.T) {
	bin := t.TempDir()
	conf := filepath.Join(bin, "style")
	stub := "#!/bin/sh\n[ \"$1\" = style ] || exit 2\nif [ $# -eq 2 ]; then echo \"$2\" > " + conf + "; exit 0; fi\ncat " + conf + " 2>/dev/null || echo window\n"
	if err := os.WriteFile(filepath.Join(bin, "kwick-apps"), []byte(stub), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
	t.Setenv("HYPRLAND_INSTANCE_SIGNATURE", "")
	t.Setenv("SWAYSOCK", "")
	t.Setenv("XDG_CURRENT_DESKTOP", "KDE")

	st := settingByKey("apps.style")
	if st == nil {
		t.Fatal("missing setting apps.style")
	}
	if st.Type != "enum" || st.Group != "apps" || st.Privileged || strings.Join(st.Values, " ") != "window fullscreen" {
		t.Fatalf("apps.style: type %s group %s privileged %v values %v", st.Type, st.Group, st.Privileged, st.Values)
	}
	if strings.Join(st.Needs, " ") != "kwick-apps" || strings.Join(st.Desktops, " ") != "kde" {
		t.Fatalf("apps.style needs %v desktops %v", st.Needs, st.Desktops)
	}
	if ok, why := st.available(); !ok {
		t.Fatalf("apps.style should be available on KDE: %s", why)
	}
	if got, err := st.get(newSetCtx("test")); err != nil || got != "window" {
		t.Fatalf("get = %v %v", got, err)
	}
	for _, bad := range []string{"drawer", "$(reboot)", ""} {
		if _, err := validateSetting(st, bad); err == nil {
			t.Fatalf("accepted %q", bad)
		}
	}
	val, err := validateSetting(st, "fullscreen")
	if err != nil {
		t.Fatal(err)
	}
	if err := st.set(newSetCtx("test"), val); err != nil {
		t.Fatal(err)
	}
	if got, err := st.get(newSetCtx("test")); err != nil || got != "fullscreen" {
		t.Fatalf("after set: %v %v", got, err)
	}
	t.Setenv("XDG_CURRENT_DESKTOP", "sway")
	t.Setenv("SWAYSOCK", "/run/sway")
	if ok, _ := st.available(); ok {
		t.Fatal("apps.style should not be available on sway")
	}
}
