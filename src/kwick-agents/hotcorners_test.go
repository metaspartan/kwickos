package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestHotCornerSettings(t *testing.T) {
	bin := t.TempDir()
	log := filepath.Join(bin, "calls")
	stub := "#!/bin/sh\necho \"$*\" >> " + log + "\n" +
		"[ \"$1\" = --json ] && echo '{\"desktop\":\"kde\",\"supported\":true,\"corners\":{\"top-left\":\"mission-control\",\"top-right\":\"none\",\"bottom-left\":\"spotlight\",\"bottom-right\":\"lock\"}}'\nexit 0\n"
	if err := os.WriteFile(filepath.Join(bin, "kwick-hotcorners"), []byte(stub), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
	t.Setenv("HYPRLAND_INSTANCE_SIGNATURE", "")
	t.Setenv("SWAYSOCK", "")
	t.Setenv("XDG_CURRENT_DESKTOP", "KDE")

	want := map[string]string{
		"hotcorners.top_left":     "mission-control",
		"hotcorners.top_right":    "none",
		"hotcorners.bottom_left":  "spotlight",
		"hotcorners.bottom_right": "lock",
	}
	for key, v := range want {
		st := settingByKey(key)
		if st == nil {
			t.Fatalf("missing setting %s", key)
		}
		if st.Type != "enum" || st.Group != "hotcorners" || st.Privileged {
			t.Fatalf("%s: type %s group %s privileged %v", key, st.Type, st.Group, st.Privileged)
		}
		if strings.Join(st.Values, " ") != "none mission-control app-windows all-windows desktop launcher lock spotlight" {
			t.Fatalf("%s values %v", key, st.Values)
		}
		if strings.Join(st.Needs, " ") != "kwick-hotcorners" || strings.Join(st.Desktops, " ") != "kde gnome" {
			t.Fatalf("%s needs %v desktops %v", key, st.Needs, st.Desktops)
		}
		if ok, why := st.available(); !ok {
			t.Fatalf("%s should be available on KDE: %s", key, why)
		}
		got, err := st.get(newSetCtx("test"))
		if err != nil || got != v {
			t.Fatalf("%s get = %v %v, want %s", key, got, err, v)
		}
		if _, err := validateSetting(st, "quick-note"); err == nil {
			t.Fatalf("%s accepted quick-note", key)
		}
		if _, err := validateSetting(st, "$(reboot)"); err == nil {
			t.Fatalf("%s accepted a shell string", key)
		}
	}
	st := settingByKey("hotcorners.bottom_right")
	val, err := validateSetting(st, "desktop")
	if err != nil {
		t.Fatal(err)
	}
	if err := st.set(newSetCtx("test"), val); err != nil {
		t.Fatal(err)
	}
	b, _ := os.ReadFile(log)
	if !strings.Contains(string(b), "set bottom-right desktop\n") {
		t.Fatalf("calls: %q", b)
	}

	t.Setenv("XDG_CURRENT_DESKTOP", "GNOME")
	if ok, _ := settingByKey("hotcorners.top_left").available(); !ok {
		t.Fatal("hot corners should be available on GNOME")
	}
	t.Setenv("XDG_CURRENT_DESKTOP", "sway")
	t.Setenv("SWAYSOCK", "/run/sway")
	if ok, why := settingByKey("hotcorners.top_left").available(); ok || !strings.Contains(why, "sway") {
		t.Fatalf("hot corners on sway: %v %s", ok, why)
	}
}
