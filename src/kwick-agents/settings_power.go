package main

import (
	"fmt"
	"strconv"
	"time"
)

var powerProfiles = []string{"power-saver", "balanced", "performance"}

func batteryStatus(c *setCtx) (map[string]any, error) {
	m := jsonOf(c, "kwick-power", "status", "--json")
	if m == nil {
		return nil, fmt.Errorf("kwick-power status --json failed")
	}
	if m["battery"] != true {
		return nil, fmt.Errorf("this machine has no battery, so battery settings do nothing here")
	}
	return m, nil
}

func powerSet(key string, conv func(v any) string) func(c *setCtx, v any) error {
	return func(c *setCtx, v any) error {
		if _, err := batteryStatus(c); err != nil {
			return err
		}
		return c.run(60*time.Second, "kwick-power", "set", key, conv(v))
	}
}

func asText(v any) string {
	switch x := v.(type) {
	case float64:
		return strconv.Itoa(int(x))
	case int:
		return strconv.Itoa(x)
	case string:
		return x
	}
	return fmt.Sprint(v)
}

func powerSettings() []*setting {
	field := func(name string) func(c *setCtx) (any, error) {
		return func(c *setCtx) (any, error) {
			m, err := batteryStatus(c)
			if err != nil {
				return nil, err
			}
			return m[name], nil
		}
	}
	number := func(name string) func(c *setCtx) (any, error) {
		return func(c *setCtx) (any, error) {
			m, err := batteryStatus(c)
			if err != nil {
				return nil, err
			}
			if f, ok := m[name].(float64); ok {
				return int(f), nil
			}
			return nil, nil
		}
	}
	limit := func(name string) func(c *setCtx) (any, error) {
		return func(c *setCtx) (any, error) {
			m, err := batteryStatus(c)
			if err != nil {
				return nil, err
			}
			l, _ := m["charge_limit"].(map[string]any)
			if l == nil || l["supported"] != true {
				return nil, fmt.Errorf("this battery has no charge limit control")
			}
			switch name {
			case "on":
				return l["setting"] == "on" && l["once"] != true, nil
			default:
				if f, ok := l["end"].(float64); ok {
					return int(f), nil
				}
			}
			return nil, nil
		}
	}
	need := []string{"kwick-power"}
	return []*setting{
		{Key: "power.battery_profile", Group: "power", Title: "Power mode on battery", Type: "enum", Values: powerProfiles, Needs: need,
			Description: "Power mode kwick-power switches to when the laptop runs on battery (power-saver is Low Power Mode). A mode picked by hand on battery is remembered here too. Only on machines with a battery.",
			get:         field("profile_battery"), set: powerSet("profile-battery", asText)},
		{Key: "power.ac_profile", Group: "power", Title: "Power mode on power adapter", Type: "enum", Values: powerProfiles, Needs: need,
			Description: "Power mode kwick-power switches to when the laptop is plugged in. Falls back to balanced where performance is not supported. Only on machines with a battery.",
			get:         field("profile_ac"), set: powerSet("profile-ac", asText)},
		{Key: "power.low_power_at", Group: "power", Title: "Low Power Mode automatically at", Type: "int", Min: 0, Max: 50, Step: 5, Needs: need,
			Description: "On battery, switch to Low Power Mode (power-saver) at or below this charge in percent, until plugged in. 0 turns it off; otherwise 5 to 50. Default 20.",
			get:         number("low_power_at"), set: powerSet("low-power-at", asText)},
		{Key: "power.charge_limit", Group: "power", Title: "Limit battery charging", Type: "bool", Needs: need,
			Description: "Stop charging at power.charge_limit_percent to slow battery wear (uses the battery's charge_control_end_threshold; only on batteries that support it). System-wide: polkit allows administrators in the active session.",
			get:         limit("on"), set: powerSet("charge-limit", onOff)},
		{Key: "power.charge_limit_percent", Group: "power", Title: "Charge limit", Type: "int", Min: 50, Max: 100, Step: 5, Needs: need,
			Description: "The charge limit in percent used when power.charge_limit is on. Default 80.",
			get:         limit("end"), set: powerSet("charge-limit-end", asText)},
		{Key: "power.battery_saving", Group: "power", Title: "Save power on battery", Type: "bool", Needs: need,
			Description: "On battery, let idle PCI devices and HD audio sleep and write to disk less often; undone on the power adapter.",
			get:         field("tuning"), set: powerSet("tuning", onOff)},
	}
}
