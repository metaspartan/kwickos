package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func powerStub(t *testing.T, status string) string {
	t.Helper()
	bin := t.TempDir()
	log := filepath.Join(bin, "calls")
	stub := "#!/bin/sh\necho \"$*\" >> " + log + "\n" +
		"[ \"$1 $2\" = \"status --json\" ] && cat <<'EOF'\n" + status + "\nEOF\nexit 0\n"
	if err := os.WriteFile(filepath.Join(bin, "kwick-power"), []byte(stub), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
	return log
}

const laptopStatus = `{"battery":true,"batteries":1,"name":"BAT0","ac":false,"state":"discharging","percent":61,"charge_limit":{"supported":true,"setting":"on","end":85,"current_end":85,"current_start":80,"once":false},"profile":"balanced","profiles":["power-saver","balanced","performance"],"profile_ac":"performance","profile_battery":"power-saver","low_power_at":20,"low_power":false,"tuning":true,"hibernate":"no-resume","service":true,"last_sleep":null}`

func TestPowerSettingsOnLaptop(t *testing.T) {
	log := powerStub(t, laptopStatus)
	want := map[string]any{
		"power.battery_profile":      "power-saver",
		"power.ac_profile":           "performance",
		"power.low_power_at":         20,
		"power.charge_limit":         true,
		"power.charge_limit_percent": 85,
		"power.battery_saving":       true,
	}
	for key, v := range want {
		st := settingByKey(key)
		if st == nil {
			t.Fatalf("missing setting %s", key)
		}
		if st.Group != "power" || st.Privileged || strings.Join(st.Needs, " ") != "kwick-power" {
			t.Fatalf("%s: group %s privileged %v needs %v", key, st.Group, st.Privileged, st.Needs)
		}
		if ok, why := st.available(); !ok {
			t.Fatalf("%s not available: %s", key, why)
		}
		got, err := st.get(newSetCtx("test"))
		if err != nil || got != v {
			t.Fatalf("%s get = %v (%T) %v, want %v", key, got, got, err, v)
		}
	}
	for key, bad := range map[string]any{
		"power.battery_profile":      "turbo",
		"power.ac_profile":           "$(reboot)",
		"power.low_power_at":         75.0,
		"power.charge_limit_percent": 40.0,
		"power.charge_limit":         "maybe",
	} {
		if _, err := validateSetting(settingByKey(key), bad); err == nil {
			t.Fatalf("%s accepted %v", key, bad)
		}
	}
	sets := []struct {
		key  string
		in   any
		call string
	}{
		{"power.battery_profile", "balanced", "set profile-battery balanced"},
		{"power.ac_profile", "power-saver", "set profile-ac power-saver"},
		{"power.low_power_at", 30.0, "set low-power-at 30"},
		{"power.charge_limit", false, "set charge-limit off"},
		{"power.charge_limit_percent", "90", "set charge-limit-end 90"},
		{"power.battery_saving", "off", "set tuning off"},
	}
	for _, s := range sets {
		st := settingByKey(s.key)
		val, err := validateSetting(st, s.in)
		if err != nil {
			t.Fatalf("%s: %v", s.key, err)
		}
		if err := st.set(newSetCtx("test"), val); err != nil {
			t.Fatalf("%s set: %v", s.key, err)
		}
		b, _ := os.ReadFile(log)
		if !strings.Contains(string(b), s.call+"\n") {
			t.Fatalf("%s: calls %q, want %q", s.key, b, s.call)
		}
	}
}

func TestPowerSettingsWithoutBattery(t *testing.T) {
	log := powerStub(t, `{"battery":false,"batteries":0,"percent":-1,"charge_limit":{"supported":false},"profiles":["power-saver","balanced"]}`)
	for _, key := range []string{"power.battery_profile", "power.charge_limit", "power.low_power_at"} {
		st := settingByKey(key)
		if _, err := st.get(newSetCtx("test")); err == nil || !strings.Contains(err.Error(), "no battery") {
			t.Fatalf("%s get without battery: %v", key, err)
		}
		val, _ := validateSetting(st, map[string]any{"power.battery_profile": "balanced", "power.charge_limit": true, "power.low_power_at": 10.0}[key])
		if err := st.set(newSetCtx("test"), val); err == nil {
			t.Fatalf("%s set without battery succeeded", key)
		}
	}
	b, _ := os.ReadFile(log)
	if strings.Contains(string(b), "set ") {
		t.Fatalf("set called without battery: %q", b)
	}
}

func TestChargeLimitUnsupported(t *testing.T) {
	powerStub(t, `{"battery":true,"charge_limit":{"supported":false,"setting":"off","end":80},"profile_ac":"balanced"}`)
	if _, err := settingByKey("power.charge_limit").get(newSetCtx("test")); err == nil || !strings.Contains(err.Error(), "charge limit") {
		t.Fatalf("unsupported charge limit: %v", err)
	}
	if v, err := settingByKey("power.ac_profile").get(newSetCtx("test")); err != nil || v != "balanced" {
		t.Fatalf("ac profile: %v %v", v, err)
	}
}
