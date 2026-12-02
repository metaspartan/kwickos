package main

import (
	"fmt"
	"regexp"
	"strings"
	"time"
)

var (
	ssidPat   = regexp.MustCompile(`^.{1,32}$`)
	btNamePat = regexp.MustCompile(`^.{1,64}$`)
	btAddrPat = regexp.MustCompile(`^[0-9A-Fa-f]{2}(:[0-9A-Fa-f]{2}){5}$`)
)

func networkStatus(c *setCtx) (map[string]any, error) {
	m := jsonOf(c, "kwick-network", "status", "--json")
	if m == nil {
		return nil, fmt.Errorf("kwick-network status --json failed")
	}
	if m["running"] != true {
		return nil, fmt.Errorf("NetworkManager is not running")
	}
	return m, nil
}

func wifiField(name string) func(c *setCtx) (any, error) {
	return func(c *setCtx) (any, error) {
		m, err := networkStatus(c)
		if err != nil {
			return nil, err
		}
		w, _ := m["wifi"].(map[string]any)
		if w == nil || w["available"] != true {
			return nil, fmt.Errorf("this computer has no Wi-Fi")
		}
		return w[name], nil
	}
}

func btState(c *setCtx) (map[string]any, error) {
	m := jsonOf(c, "kwick-bluetooth", "state")
	if m == nil {
		return nil, fmt.Errorf("kwick-bluetooth state failed")
	}
	if m["available"] != true {
		if r, ok := m["reason"].(string); ok && r != "" {
			return nil, fmt.Errorf("%s", r)
		}
		return nil, fmt.Errorf("no Bluetooth adapter")
	}
	return m, nil
}

func btDevices(m map[string]any) []map[string]any {
	list, _ := m["devices"].([]any)
	out := []map[string]any{}
	for _, d := range list {
		if x, ok := d.(map[string]any); ok {
			out = append(out, x)
		}
	}
	return out
}

func btConnectedNames(c *setCtx) (any, error) {
	m, err := btState(c)
	if err != nil {
		return nil, err
	}
	names := []string{}
	for _, d := range btDevices(m) {
		if d["connected"] == true {
			names = append(names, fmt.Sprint(d["name"]))
		}
	}
	return strings.Join(names, ", "), nil
}

func btFind(c *setCtx, want string) (map[string]any, error) {
	m, err := btState(c)
	if err != nil {
		return nil, err
	}
	devs := btDevices(m)
	for _, d := range devs {
		if strings.EqualFold(fmt.Sprint(d["address"]), want) {
			return d, nil
		}
	}
	var hits []map[string]any
	for _, d := range devs {
		if strings.EqualFold(fmt.Sprint(d["name"]), want) || strings.EqualFold(fmt.Sprint(d["system_name"]), want) {
			hits = append(hits, d)
		}
	}
	if len(hits) == 1 {
		return hits[0], nil
	}
	if len(hits) > 1 {
		return nil, fmt.Errorf("more than one paired device is called %q; use its address", want)
	}
	names := []string{}
	for _, d := range devs {
		names = append(names, fmt.Sprint(d["name"]))
	}
	if len(names) == 0 {
		return nil, fmt.Errorf("no paired Bluetooth devices; pair %q in Settings > Bluetooth first", want)
	}
	return nil, fmt.Errorf("no paired device called %q (paired: %s)", want, strings.Join(names, ", "))
}

func btConnect(on bool) func(c *setCtx, v any) error {
	return func(c *setCtx, v any) error {
		d, err := btFind(c, v.(string))
		if err != nil {
			return err
		}
		addr := fmt.Sprint(d["address"])
		if !btAddrPat.MatchString(addr) {
			return fmt.Errorf("bad device address %q", addr)
		}
		if (d["connected"] == true) == on {
			return nil
		}
		if on {
			return c.run(45*time.Second, "kwick-bluetooth", "connect", addr)
		}
		return c.run(30*time.Second, "kwick-bluetooth", "disconnect", addr)
	}
}

func networkSettings() []*setting {
	net := []string{"kwick-network"}
	bt := []string{"kwick-bluetooth"}
	return []*setting{
		{Key: "wifi.join", Group: "network", Title: "Wi-Fi network", Type: "string", Pattern: ssidPat, Needs: net,
			Description: "The Wi-Fi network (SSID) this computer is on, or \"\" when it is on none. Setting it joins a saved network or an open one in range; networks that need a password must be joined once in Settings > Network, so agents never handle Wi-Fi passwords.",
			get:         wifiField("ssid"),
			set: func(c *setCtx, v any) error {
				s := v.(string)
				if len(s) > 32 {
					return fmt.Errorf("wifi.join: network names are at most 32 bytes")
				}
				return c.run(70*time.Second, "kwick-network", "connect", s)
			}},
		{Key: "wifi.hotspot", Group: "network", Title: "Wi-Fi hotspot (Internet Sharing)", Type: "bool", Needs: net,
			Description: "Share this computer's connection over a Wi-Fi hotspot with the name and password set in Settings > Network. With a single Wi-Fi radio, Wi-Fi disconnects while the hotspot is on.",
			get: func(c *setCtx) (any, error) {
				m, err := networkStatus(c)
				if err != nil {
					return nil, err
				}
				return m["hotspot"] == true, nil
			},
			set: func(c *setCtx, v any) error { return c.run(60*time.Second, "kwick-network", "hotspot", onOff(v)) }},
		{Key: "bluetooth.connect", Group: "network", Title: "Connect a Bluetooth device", Type: "string", Pattern: btNamePat, Needs: bt,
			Description: "Paired devices that are connected now, comma separated (\"\" for none). Setting it to a paired device's name or address connects it; pairing new devices needs the user in Settings > Bluetooth.",
			get:         btConnectedNames, set: btConnect(true)},
		{Key: "bluetooth.disconnect", Group: "network", Title: "Disconnect a Bluetooth device", Type: "string", Pattern: btNamePat, Needs: bt,
			Description: "Reads the connected devices like bluetooth.connect. Setting it to a paired device's name or address disconnects it.",
			get:         btConnectedNames, set: btConnect(false)},
		{Key: "bluetooth.discoverable", Group: "network", Title: "Bluetooth discoverable", Type: "bool", Needs: bt,
			Description: "Let nearby phones and computers find this computer and ask to pair, until turned off.",
			get: func(c *setCtx) (any, error) {
				m, err := btState(c)
				if err != nil {
					return nil, err
				}
				return m["discoverable"] == true, nil
			},
			set: func(c *setCtx, v any) error {
				return c.run(30*time.Second, "kwick-bluetooth", "discoverable", onOff(v))
			}},
		{Key: "bluetooth.name", Group: "network", Title: "Bluetooth name", Type: "string", Pattern: btNamePat, Needs: bt,
			Description: "How this computer appears to other Bluetooth devices.",
			get: func(c *setCtx) (any, error) {
				m, err := btState(c)
				if err != nil {
					return nil, err
				}
				return m["name"], nil
			},
			set: func(c *setCtx, v any) error { return c.run(30*time.Second, "kwick-bluetooth", "name", v.(string)) }},
	}
}
