package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const soundJSON = `{"available": true,
 "outputs": [{"id": 50, "name": "alsa_output.pci.analog-stereo", "label": "Speakers", "default": true, "volume": 70, "mute": false, "balance": -20},
             {"id": 51, "name": "bluez_output.AA_BB.1", "label": "AirPods Pro", "default": false, "volume": 80, "mute": false, "balance": 0}],
 "inputs": [{"id": 54, "name": "alsa_input.usb-Blue_Yeti.mono", "label": "Yeti Stereo Microphone", "default": true, "volume": 55, "mute": false, "balance": 0}],
 "settings": {"alert": "glass", "alert_volume": 60, "ui_sounds": true, "feedback": false, "startup": true, "boost": false, "mono": false,
              "noise": true, "ducking": false, "upmix": false, "rate": 0, "max_volume": 100}}`

func soundStub(t *testing.T, status string) string {
	t.Helper()
	bin := t.TempDir()
	log := filepath.Join(bin, "calls")
	stub := "#!/bin/sh\necho \"kwick-sound $*\" >> " + log + "\n" +
		"if [ \"$1 $2\" = \"status --json\" ]; then cat <<'EOF'\n" + status + "\nEOF\nexit 0; fi\n" +
		"case \"$3\" in *nothing*) echo \"kwick-sound: no output device matches\" >&2; exit 1;; esac\nexit 0\n"
	if err := os.WriteFile(filepath.Join(bin, "kwick-sound"), []byte(stub), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
	return log
}

func soundGet(t *testing.T, key string) (any, error) {
	t.Helper()
	st := settingByKey(key)
	if st == nil {
		t.Fatalf("missing setting %s", key)
	}
	return st.get(newSetCtx("test"))
}

func soundSetVia(t *testing.T, key string, in any) error {
	t.Helper()
	st := settingByKey(key)
	if ok, why := st.available(); !ok {
		t.Fatalf("%s not available: %s", key, why)
	}
	v, err := validateSetting(st, in)
	if err != nil {
		return err
	}
	return st.set(newSetCtx("test"), v)
}

func TestSoundSettingsRead(t *testing.T) {
	if os.PathSeparator != '/' {
		t.Skip("needs a POSIX shell for the stub")
	}
	soundStub(t, soundJSON)
	want := map[string]any{
		"sound.output_device":      "Speakers",
		"sound.input_device":       "Yeti Stereo Microphone",
		"sound.input_volume":       55,
		"sound.balance":            -20,
		"sound.alert_sound":        "glass",
		"sound.alert_volume":       60,
		"sound.ui_sounds":          true,
		"sound.volume_feedback":    false,
		"sound.startup_sound":      true,
		"sound.mono":               false,
		"sound.noise_suppression":  true,
		"sound.allow_above_100":    false,
		"sound.lower_during_calls": false,
		"sound.sample_rate":        "auto",
	}
	for k, v := range want {
		got, err := soundGet(t, k)
		if err != nil {
			t.Fatalf("%s: %v", k, err)
		}
		if got != v {
			t.Fatalf("%s = %#v, want %#v", k, got, v)
		}
	}
}

func TestSoundSettingsWrite(t *testing.T) {
	if os.PathSeparator != '/' {
		t.Skip("needs a POSIX shell for the stub")
	}
	log := soundStub(t, soundJSON)
	cases := []struct {
		key  string
		in   any
		call string
	}{
		{"sound.output_device", "AirPods Pro", "kwick-sound set output AirPods Pro"},
		{"sound.input_device", "Yeti", "kwick-sound set input Yeti"},
		{"sound.input_volume", "35%", "kwick-sound set input-volume 35"},
		{"sound.balance", float64(-100), "kwick-sound set balance -100"},
		{"sound.alert_sound", "tink", "kwick-sound set alert tink"},
		{"sound.alert_volume", float64(20), "kwick-sound set alert-volume 20"},
		{"sound.mono", true, "kwick-sound set mono on"},
		{"sound.noise_suppression", "off", "kwick-sound set noise off"},
		{"sound.allow_above_100", true, "kwick-sound set boost on"},
		{"sound.lower_during_calls", true, "kwick-sound set ducking on"},
		{"sound.startup_sound", false, "kwick-sound set startup off"},
		{"sound.volume_feedback", true, "kwick-sound set feedback on"},
		{"sound.ui_sounds", false, "kwick-sound set ui-sounds off"},
		{"sound.sample_rate", "96000", "kwick-sound set rate 96000"},
	}
	for _, c := range cases {
		if err := soundSetVia(t, c.key, c.in); err != nil {
			t.Fatalf("%s=%v: %v", c.key, c.in, err)
		}
		b, _ := os.ReadFile(log)
		if !strings.Contains(string(b), c.call+"\n") {
			t.Fatalf("%s: no %q in\n%s", c.key, c.call, b)
		}
	}
	if err := soundSetVia(t, "sound.output_device", "nothing here"); err == nil || !strings.Contains(err.Error(), "no output device") {
		t.Fatalf("unknown device: %v", err)
	}
}

func TestSoundSettingsValidate(t *testing.T) {
	bad := []struct {
		key string
		in  any
	}{
		{"sound.output_device", "--json"},
		{"sound.output_device", "-rf"},
		{"sound.output_device", ""},
		{"sound.output_device", "line\nbreak"},
		{"sound.output_device", strings.Repeat("a", 121)},
		{"sound.input_volume", float64(101)},
		{"sound.balance", float64(-101)},
		{"sound.balance", float64(2.5)},
		{"sound.alert_sound", "../../etc/passwd"},
		{"sound.alert_volume", "loud"},
		{"sound.sample_rate", "22050"},
		{"sound.mono", "maybe"},
	}
	for _, c := range bad {
		if _, err := validateSetting(settingByKey(c.key), c.in); err == nil {
			t.Fatalf("%s=%v accepted", c.key, c.in)
		}
	}
	for _, k := range []string{"sound.output_device", "sound.input_device", "sound.alert_sound", "sound.alert_volume", "sound.noise_suppression", "sound.mono"} {
		st := settingByKey(k)
		if st == nil || st.Group != "sound" || st.Privileged {
			t.Fatalf("%s must be an unprivileged sound setting", k)
		}
	}
}

func TestSoundNotRunning(t *testing.T) {
	if os.PathSeparator != '/' {
		t.Skip("needs a POSIX shell for the stub")
	}
	soundStub(t, `{"available": false, "outputs": [], "inputs": [], "settings": {}}`)
	if _, err := soundGet(t, "sound.output_device"); err == nil || !strings.Contains(err.Error(), "not running") {
		t.Fatalf("want not running, got %v", err)
	}
	soundStub(t, `{"available": true, "outputs": [], "inputs": [], "settings": {"rate": 48000}}`)
	if _, err := soundGet(t, "sound.output_device"); err == nil || !strings.Contains(err.Error(), "no output device") {
		t.Fatalf("want no output device, got %v", err)
	}
	if v, err := soundGet(t, "sound.sample_rate"); err != nil || v != "48000" {
		t.Fatalf("sample rate %v %v", v, err)
	}
}
