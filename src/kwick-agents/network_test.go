package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const (
	netStatusJSON = `{"running": true, "connectivity": "full", "wifi": {"available": true, "enabled": true, "ssid": "Home: 5G", "signal": 78, "known": ["Home: 5G", "Office"]}, "hotspot": false, "wired": false}`
	netNoWifiJSON = `{"running": true, "connectivity": "full", "wifi": {"available": false, "enabled": false, "ssid": "", "signal": 0, "known": []}, "hotspot": false, "wired": true}`
	btStateJSON   = `{"service": true, "available": true, "name": "Carsen's KwickOS", "powered": true, "discoverable": false, "devices": [
		{"address": "AC:80:0A:12:34:56", "name": "Carsen's Headphones", "system_name": "WH-1000XM5", "connected": true},
		{"address": "F4:73:35:AA:BB:CC", "name": "Keyboard K380", "system_name": "Keyboard K380", "connected": false},
		{"address": "F4:73:35:AA:BB:CD", "name": "Twin", "system_name": "Twin", "connected": false},
		{"address": "F4:73:35:AA:BB:CE", "name": "Twin", "system_name": "Twin", "connected": false}], "nearby": []}`
	btNoAdapterJSON = `{"service": false, "available": false, "reason": "The Bluetooth service is not running", "devices": [], "nearby": []}`
)

func networkStubs(t *testing.T, netJSON, btJSON string) string {
	t.Helper()
	bin := t.TempDir()
	log := filepath.Join(bin, "calls")
	write := func(name, body string) {
		if err := os.WriteFile(filepath.Join(bin, name), []byte(body), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	write("kwick-network", "#!/bin/sh\necho \"kwick-network $*\" >> "+log+"\n"+
		"[ \"$1 $2\" = \"status --json\" ] && cat <<'EOF'\n"+netJSON+"\nEOF\nexit 0\n")
	write("kwick-bluetooth", "#!/bin/sh\necho \"kwick-bluetooth $*\" >> "+log+"\n"+
		"[ \"$1\" = state ] && cat <<'EOF'\n"+btJSON+"\nEOF\nexit 0\n")
	t.Setenv("PATH", bin+string(os.PathListSeparator)+os.Getenv("PATH"))
	return log
}

func TestNetworkSettingsSchema(t *testing.T) {
	for _, k := range []string{"wifi.join", "wifi.hotspot", "bluetooth.connect", "bluetooth.disconnect", "bluetooth.discoverable", "bluetooth.name"} {
		st := settingByKey(k)
		if st == nil {
			t.Fatalf("missing %s", k)
		}
		if st.Group != "network" || st.Privileged || st.Description == "" {
			t.Fatalf("%s: group %s privileged %v", k, st.Group, st.Privileged)
		}
	}
	for k, bad := range map[string]any{"wifi.join": strings.Repeat("x", 33), "wifi.hotspot": "maybe", "bluetooth.connect": "bad\nname", "bluetooth.discoverable": "sometimes", "bluetooth.name": ""} {
		if _, err := validateSetting(settingByKey(k), bad); err == nil {
			t.Fatalf("%s accepted %q", k, bad)
		}
	}
}

func TestWifiSettings(t *testing.T) {
	log := networkStubs(t, netStatusJSON, btStateJSON)
	if got := getVia(t, "wifi.join"); got != "Home: 5G" {
		t.Fatalf("wifi.join = %v", got)
	}
	if got := getVia(t, "wifi.hotspot"); got != false {
		t.Fatalf("wifi.hotspot = %v", got)
	}
	if err := setVia(t, "wifi.join", "Office"); err != nil {
		t.Fatal(err)
	}
	if err := setVia(t, "wifi.hotspot", true); err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{"kwick-network connect Office\n", "kwick-network hotspot on\n"} {
		if !strings.Contains(calls(t, log), want) {
			t.Fatalf("no call %q in %s", want, calls(t, log))
		}
	}
	if err := setVia(t, "wifi.join", "Café ☕ naïve—long-name-here"); err == nil || !strings.Contains(err.Error(), "32 bytes") {
		t.Fatalf("long multibyte name: %v", err)
	}
}

func TestWifiWithoutHardware(t *testing.T) {
	networkStubs(t, netNoWifiJSON, btNoAdapterJSON)
	if _, err := settingByKey("wifi.join").get(newSetCtx("test")); err == nil || !strings.Contains(err.Error(), "no Wi-Fi") {
		t.Fatalf("wifi.join without Wi-Fi: %v", err)
	}
	if _, err := settingByKey("bluetooth.connect").get(newSetCtx("test")); err == nil || !strings.Contains(err.Error(), "not running") {
		t.Fatalf("bluetooth without adapter: %v", err)
	}
}

func TestBluetoothSettings(t *testing.T) {
	log := networkStubs(t, netStatusJSON, btStateJSON)
	if got := getVia(t, "bluetooth.connect"); got != "Carsen's Headphones" {
		t.Fatalf("bluetooth.connect = %v", got)
	}
	if got := getVia(t, "bluetooth.discoverable"); got != false {
		t.Fatalf("bluetooth.discoverable = %v", got)
	}
	if got := getVia(t, "bluetooth.name"); got != "Carsen's KwickOS" {
		t.Fatalf("bluetooth.name = %v", got)
	}
	for _, s := range []struct {
		key  string
		in   any
		call string
	}{
		{"bluetooth.connect", "keyboard k380", "kwick-bluetooth connect F4:73:35:AA:BB:CC"},
		{"bluetooth.connect", "f4:73:35:aa:bb:cc", "kwick-bluetooth connect F4:73:35:AA:BB:CC"},
		{"bluetooth.disconnect", "WH-1000XM5", "kwick-bluetooth disconnect AC:80:0A:12:34:56"},
		{"bluetooth.discoverable", true, "kwick-bluetooth discoverable on"},
		{"bluetooth.name", "Studio Mac", "kwick-bluetooth name Studio Mac"},
	} {
		if err := setVia(t, s.key, s.in); err != nil {
			t.Fatalf("%s: %v", s.key, err)
		}
		if !strings.Contains(calls(t, log), s.call+"\n") {
			t.Fatalf("%s: no call %q in %s", s.key, s.call, calls(t, log))
		}
	}
	before := calls(t, log)
	if err := setVia(t, "bluetooth.connect", "Carsen's Headphones"); err != nil {
		t.Fatal(err)
	}
	if strings.Contains(strings.TrimPrefix(calls(t, log), before), "connect AC:80") {
		t.Fatal("connected an already connected device again")
	}
	if err := setVia(t, "bluetooth.connect", "Twin"); err == nil || !strings.Contains(err.Error(), "more than one") {
		t.Fatalf("ambiguous name: %v", err)
	}
	if err := setVia(t, "bluetooth.connect", "AirPods"); err == nil || !strings.Contains(err.Error(), "Keyboard K380") {
		t.Fatalf("unknown device: %v", err)
	}
}
