package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func deviceStubs(t *testing.T, status map[string]string) string {
	t.Helper()
	bin := t.TempDir()
	log := filepath.Join(bin, "calls")
	for tool, js := range status {
		stub := "#!/bin/sh\necho \"" + tool + " $*\" >> " + log + "\n" +
			"[ \"$1 $2\" = \"status --json\" ] && cat <<'EOF'\n" + js + "\nEOF\nexit 0\n"
		if err := os.WriteFile(filepath.Join(bin, tool), []byte(stub), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
	t.Setenv("XDG_CURRENT_DESKTOP", "KDE")
	t.Setenv("HYPRLAND_INSTANCE_SIGNATURE", "")
	t.Setenv("SWAYSOCK", "")
	return log
}

const (
	a11yKDE  = `{"session":"kde","zoom":true,"filter":"protanopia","reduce_motion":false,"pointer":"large","pointer_px":36,"text":"default","text_percent":100,"sticky_keys":false,"supported":{"zoom":true,"filters":["none","invert","protanopia","deuteranopia","tritanopia"],"reduce_motion":true,"pointer":true,"text":true,"sticky_keys":true}}`
	a11ySway = `{"session":"sway","zoom":false,"filter":"none","reduce_motion":false,"pointer":"default","pointer_px":24,"text":"default","text_percent":100,"sticky_keys":false,"supported":{"zoom":false,"filters":["none"],"reduce_motion":true,"pointer":true,"text":true,"sticky_keys":false}}`
	nightOff = `{"schedule":"off","from":"22:00","to":"07:00","warmth":50,"kelvin":4250,"active":false,"session":"kde","supported":true}`
	nightSun = `{"schedule":"sunset","from":"21:30","to":"06:30","warmth":70,"kelvin":3550,"active":true,"session":"kde","supported":true}`
	focusOn  = `{"on":true,"until":0,"until_text":"","schedule":true,"from":"22:00","to":"07:00","days":["mon","tue"],"in_schedule":false,"session":"kde"}`
	awakeOn  = `{"on":true,"until":0,"until_text":"","display":true,"reason":"Keep Awake is on","session":"kde"}`
	awakeOff = `{"on":false,"until":0,"until_text":"","display":true,"reason":"","session":"kde"}`
)

func calls(t *testing.T, log string) string {
	b, _ := os.ReadFile(log)
	return string(b)
}

func setVia(t *testing.T, key string, in any) error {
	t.Helper()
	st := settingByKey(key)
	if st == nil {
		t.Fatalf("missing setting %s", key)
	}
	if ok, why := st.available(); !ok {
		t.Fatalf("%s not available: %s", key, why)
	}
	v, err := validateSetting(st, in)
	if err != nil {
		t.Fatalf("%s: %v", key, err)
	}
	return st.set(newSetCtx("test"), v)
}

func getVia(t *testing.T, key string) any {
	t.Helper()
	v, err := settingByKey(key).get(newSetCtx("test"))
	if err != nil {
		t.Fatalf("%s get: %v", key, err)
	}
	return v
}

func TestAccessibilitySettings(t *testing.T) {
	log := deviceStubs(t, map[string]string{"kwick-a11y": a11yKDE})
	want := map[string]any{
		"accessibility.zoom":          true,
		"accessibility.color_filter":  "protanopia",
		"accessibility.reduce_motion": false,
		"accessibility.pointer_size":  "large",
		"accessibility.text_size":     "default",
		"accessibility.sticky_keys":   false,
	}
	for k, v := range want {
		if got := getVia(t, k); got != v {
			t.Fatalf("%s = %v, want %v", k, got, v)
		}
		if st := settingByKey(k); st.Group != "accessibility" || st.Privileged {
			t.Fatalf("%s: group %s privileged %v", k, st.Group, st.Privileged)
		}
	}
	for k, bad := range map[string]any{"accessibility.color_filter": "sepia", "accessibility.text_size": "200", "accessibility.pointer_size": "$(id)", "accessibility.zoom": "maybe"} {
		if _, err := validateSetting(settingByKey(k), bad); err == nil {
			t.Fatalf("%s accepted %v", k, bad)
		}
	}
	if err := setVia(t, "accessibility.color_filter", "grayscale"); err == nil || !strings.Contains(err.Error(), "invert") {
		t.Fatalf("grayscale on KDE: %v", err)
	}
	for _, s := range []struct {
		key  string
		in   any
		call string
	}{
		{"accessibility.color_filter", "tritanopia", "kwick-a11y filter tritanopia"},
		{"accessibility.color_filter", "none", "kwick-a11y filter none"},
		{"accessibility.reduce_motion", true, "kwick-a11y motion reduced"},
		{"accessibility.text_size", "larger", "kwick-a11y text larger"},
		{"accessibility.pointer_size", "largest", "kwick-a11y pointer largest"},
		{"accessibility.sticky_keys", "on", "kwick-a11y sticky on"},
		{"accessibility.zoom", false, "kwick-a11y zoom off"},
	} {
		if err := setVia(t, s.key, s.in); err != nil {
			t.Fatalf("%s: %v", s.key, err)
		}
		if !strings.Contains(calls(t, log), s.call+"\n") {
			t.Fatalf("%s: no call %q in %s", s.key, s.call, calls(t, log))
		}
	}
}

func TestAccessibilityOnSway(t *testing.T) {
	deviceStubs(t, map[string]string{"kwick-a11y": a11ySway})
	if err := setVia(t, "accessibility.zoom", true); err == nil {
		t.Fatal("zoom accepted on sway")
	}
	if err := setVia(t, "accessibility.sticky_keys", true); err == nil {
		t.Fatal("sticky keys accepted on sway")
	}
	if err := setVia(t, "accessibility.pointer_size", "large"); err != nil {
		t.Fatal(err)
	}
}

func TestNightShiftSettings(t *testing.T) {
	log := deviceStubs(t, map[string]string{"kwick-night": nightOff})
	if getVia(t, "display.night_light") != false || getVia(t, "display.night_shift") != "off" || getVia(t, "display.night_shift_warmth") != 50 {
		t.Fatal("night shift status not read")
	}
	if err := setVia(t, "display.night_light", true); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(calls(t, log), "kwick-night schedule always\n") {
		t.Fatal(calls(t, log))
	}
	if err := setVia(t, "display.night_shift_from", "07:30"); err != nil {
		t.Fatal(err)
	}
	if err := setVia(t, "display.night_shift_warmth", 80.0); err != nil {
		t.Fatal(err)
	}
	c := calls(t, log)
	if !strings.Contains(c, "kwick-night from 07:30\n") || !strings.Contains(c, "kwick-night warmth 80\n") {
		t.Fatal(c)
	}
	for k, bad := range map[string]any{"display.night_shift_from": "7pm", "display.night_shift_to": "24:00", "display.night_shift": "dusk", "display.night_shift_warmth": 101.0} {
		if _, err := validateSetting(settingByKey(k), bad); err == nil {
			t.Fatalf("%s accepted %v", k, bad)
		}
	}

	log = deviceStubs(t, map[string]string{"kwick-night": nightSun})
	if getVia(t, "display.night_light") != true || getVia(t, "display.night_shift_from") != "21:30" {
		t.Fatal("scheduled night shift not read")
	}
	if err := setVia(t, "display.night_light", true); err != nil {
		t.Fatal(err)
	}
	if strings.Contains(calls(t, log), "schedule") {
		t.Fatalf("turning on a scheduled Night Shift changed the schedule: %s", calls(t, log))
	}
	if err := setVia(t, "display.night_light", false); err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(calls(t, log), "kwick-night schedule off\n") {
		t.Fatal(calls(t, log))
	}
}

func TestFocusAndKeepAwakeSettings(t *testing.T) {
	log := deviceStubs(t, map[string]string{"kwick-focus": focusOn, "kwick-awake": awakeOn})
	if getVia(t, "notifications.do_not_disturb") != true || getVia(t, "notifications.focus_schedule") != true || getVia(t, "display.keep_awake") != "on" {
		t.Fatal("focus or keep awake status not read")
	}
	if err := setVia(t, "notifications.do_not_disturb", false); err != nil {
		t.Fatal(err)
	}
	if err := setVia(t, "notifications.focus_days", []any{"fri", "mon", "fri"}); err != nil {
		t.Fatal(err)
	}
	if err := setVia(t, "notifications.focus_to", "06:45"); err != nil {
		t.Fatal(err)
	}
	if err := setVia(t, "display.keep_awake", "2h"); err != nil {
		t.Fatal(err)
	}
	if err := setVia(t, "display.keep_awake", "off"); err != nil {
		t.Fatal(err)
	}
	c := calls(t, log)
	for _, w := range []string{"kwick-focus off\n", "kwick-focus days fri,mon\n", "kwick-focus to 06:45\n", "kwick-awake on 2h\n", "kwick-awake off\n"} {
		if !strings.Contains(c, w) {
			t.Fatalf("missing %q in %s", w, c)
		}
	}
	if _, err := validateSetting(settingByKey("notifications.focus_days"), []any{"funday"}); err == nil {
		t.Fatal("bad day accepted")
	}
	if err := settingByKey("notifications.focus_days").set(newSetCtx("test"), []string{}); err == nil {
		t.Fatal("empty day list accepted")
	}
	if _, err := validateSetting(settingByKey("display.keep_awake"), "3h"); err == nil {
		t.Fatal("3h accepted")
	}
	deviceStubs(t, map[string]string{"kwick-awake": awakeOff})
	if getVia(t, "display.keep_awake") != "off" {
		t.Fatal("keep awake off not read")
	}
}
