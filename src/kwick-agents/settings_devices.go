package main

import (
	"fmt"
	"regexp"
	"strings"
	"time"
)

var (
	clockPat     = regexp.MustCompile(`^([01][0-9]|2[0-3]):[0-5][0-9]$`)
	weekdayPat   = regexp.MustCompile(`^(mon|tue|wed|thu|fri|sat|sun)$`)
	colorFilters = []string{"none", "grayscale", "invert", "protanopia", "deuteranopia", "tritanopia"}
	a11ySizes    = []string{"default", "large", "larger", "largest"}
	awakeValues  = []string{"off", "on", "30m", "1h", "2h", "5h"}
)

func toolStatus(c *setCtx, tool string) (map[string]any, error) {
	m := jsonOf(c, tool, "status", "--json")
	if m == nil {
		return nil, fmt.Errorf("%s status --json failed", tool)
	}
	return m, nil
}

func statusField(tool, name string) func(c *setCtx) (any, error) {
	return func(c *setCtx) (any, error) {
		m, err := toolStatus(c, tool)
		if err != nil {
			return nil, err
		}
		if f, ok := m[name].(float64); ok {
			return int(f), nil
		}
		return m[name], nil
	}
}

func toolSet(tool string, args ...string) func(c *setCtx, v any) error {
	return func(c *setCtx, v any) error {
		return c.run(30*time.Second, tool, append(append([]string{}, args...), asText(v))...)
	}
}

func a11ySupported(c *setCtx, key string, want string) error {
	m, err := toolStatus(c, "kwick-a11y")
	if err != nil {
		return err
	}
	sup, _ := m["supported"].(map[string]any)
	sess, _ := m["session"].(string)
	if key == "filters" {
		list, _ := sup["filters"].([]any)
		for _, f := range list {
			if f == want {
				return nil
			}
		}
		names := []string{}
		for _, f := range list {
			names = append(names, fmt.Sprint(f))
		}
		return fmt.Errorf("the %s colour filter is not available on %s (available: %s)", want, sess, strings.Join(names, ", "))
	}
	if sup[key] != true {
		return fmt.Errorf("%s is not available on %s", strings.ReplaceAll(key, "_", " "), sess)
	}
	return nil
}

func a11ySet(key, sub string, conv func(v any) string) func(c *setCtx, v any) error {
	return func(c *setCtx, v any) error {
		val := conv(v)
		if key != "" && !(key == "filters" && val == "none") && !(key != "filters" && val == "off") {
			if err := a11ySupported(c, key, val); err != nil {
				return err
			}
		}
		return c.run(60*time.Second, "kwick-a11y", sub, val)
	}
}

func motionValue(v any) string {
	if v.(bool) {
		return "reduced"
	}
	return "full"
}

func nightLightGet(c *setCtx) (any, error) {
	if lookPath("kwick-night") != "" {
		m, err := toolStatus(c, "kwick-night")
		if err != nil {
			return nil, err
		}
		return m["schedule"] != "off", nil
	}
	switch desktopKind() {
	case "gnome":
		return gsetGet(c, "org.gnome.settings-daemon.plugins.color", "night-light-enabled") == "true", nil
	case "kde":
		return kread(c, "kwinrc", "NightColor", "Active") == "true", nil
	}
	return nil, fmt.Errorf("kwick-night is not installed")
}

func nightLightSet(c *setCtx, v any) error {
	on := v.(bool)
	if lookPath("kwick-night") != "" {
		if !on {
			return c.run(30*time.Second, "kwick-night", "schedule", "off")
		}
		m, err := toolStatus(c, "kwick-night")
		if err != nil {
			return err
		}
		if m["schedule"] != "off" {
			return nil
		}
		return c.run(30*time.Second, "kwick-night", "schedule", "always")
	}
	switch desktopKind() {
	case "gnome":
		return c.run(20*time.Second, "gsettings", "set", "org.gnome.settings-daemon.plugins.color", "night-light-enabled", fmt.Sprint(on))
	case "kde":
		if on {
			if err := c.run(20*time.Second, "kwriteconfig6", "--notify", "--file", "kwinrc", "--group", "NightColor", "--key", "Mode", "Constant"); err != nil {
				return err
			}
		}
		return c.run(20*time.Second, "kwriteconfig6", "--notify", "--file", "kwinrc", "--group", "NightColor", "--key", "Active", fmt.Sprint(on))
	}
	return fmt.Errorf("kwick-night is not installed")
}

func dndGet(c *setCtx) (any, error) {
	if lookPath("kwick-focus") != "" {
		m, err := toolStatus(c, "kwick-focus")
		if err != nil {
			return nil, err
		}
		return m["on"], nil
	}
	switch desktopKind() {
	case "gnome":
		return gsetGet(c, "org.gnome.desktop.notifications", "show-banners") == "false", nil
	case "kde":
		u := kread(c, "plasmanotifyrc", "DoNotDisturb", "Until")
		if u == "" {
			return false, nil
		}
		t, err := parseKDateTime(u)
		return err == nil && t.After(time.Now()), nil
	}
	return nil, fmt.Errorf("kwick-focus is not installed")
}

func dndSet(c *setCtx, v any) error {
	on := v.(bool)
	if lookPath("kwick-focus") != "" {
		return c.run(30*time.Second, "kwick-focus", onOff(on))
	}
	switch desktopKind() {
	case "gnome":
		return c.run(20*time.Second, "gsettings", "set", "org.gnome.desktop.notifications", "show-banners", fmt.Sprint(!on))
	case "kde":
		if on {
			return c.run(20*time.Second, "kwriteconfig6", "--notify", "--file", "plasmanotifyrc", "--group", "DoNotDisturb", "--key", "Until", dndUntil())
		}
		return c.run(20*time.Second, "kwriteconfig6", "--notify", "--file", "plasmanotifyrc", "--group", "DoNotDisturb", "--key", "Until", "--delete")
	}
	return fmt.Errorf("kwick-focus is not installed")
}

func deviceSettings() []*setting {
	desk := []string{"kde", "gnome", "hyprland", "sway"}
	a11y := []string{"kwick-a11y"}
	night := []string{"kwick-night"}
	focus := []string{"kwick-focus"}
	return []*setting{
		{Key: "display.night_light", Group: "display", Title: "Night Shift", Type: "bool", Desktops: desk,
			Description: "Warmer screen colours to reduce blue light. Turning it on keeps the current schedule (display.night_shift) or, when none is set, keeps it on all the time; off turns the schedule off.",
			get:         nightLightGet, set: nightLightSet},
		{Key: "display.night_shift", Group: "display", Title: "Night Shift schedule", Type: "enum", Values: []string{"off", "sunset", "custom", "always"}, Desktops: desk, Needs: night,
			Description: "off; sunset: from sunset to sunrise at the location of the system time zone (no location service is used); custom: from display.night_shift_from to display.night_shift_to; always: on all the time. KWin Night Light, GNOME Night Light, or wlsunset on Hyprland and sway.",
			get:         statusField("kwick-night", "schedule"), set: toolSet("kwick-night", "schedule")},
		{Key: "display.night_shift_from", Group: "display", Title: "Night Shift starts at", Type: "string", Pattern: clockPat, Needs: night,
			Description: "Start of the custom Night Shift schedule as HH:MM (24-hour). Default 22:00.",
			get:         statusField("kwick-night", "from"), set: toolSet("kwick-night", "from")},
		{Key: "display.night_shift_to", Group: "display", Title: "Night Shift ends at", Type: "string", Pattern: clockPat, Needs: night,
			Description: "End of the custom Night Shift schedule as HH:MM (24-hour). Default 07:00.",
			get:         statusField("kwick-night", "to"), set: toolSet("kwick-night", "to")},
		{Key: "display.night_shift_warmth", Group: "display", Title: "Night Shift color temperature", Type: "int", Min: 0, Max: 100, Step: 5, Needs: night,
			Description: "0 is least warm (6000 K), 100 most warm (2500 K). Default 50 (4250 K).",
			get:         statusField("kwick-night", "warmth"), set: toolSet("kwick-night", "warmth")},
		{Key: "display.keep_awake", Group: "display", Title: "Keep Awake", Type: "enum", Values: awakeValues, Needs: []string{"kwick-awake"},
			Description: "Keep the computer and display from going to sleep while idle, like caffeinate: on until turned off, or for 30m, 1h, 2h or 5h. Reads on or off. Closing the lid or choosing Sleep still sleeps.",
			get: func(c *setCtx) (any, error) {
				m, err := toolStatus(c, "kwick-awake")
				if err != nil {
					return nil, err
				}
				if m["on"] == true {
					return "on", nil
				}
				return "off", nil
			},
			set: func(c *setCtx, v any) error {
				s := v.(string)
				if s == "off" {
					return c.run(20*time.Second, "kwick-awake", "off")
				}
				if s == "on" {
					return c.run(20*time.Second, "kwick-awake", "on")
				}
				return c.run(20*time.Second, "kwick-awake", "on", s)
			}},

		{Key: "notifications.do_not_disturb", Group: "notifications", Title: "Do Not Disturb (Focus)", Type: "bool", Desktops: desk,
			Description: "Silence notification popups until turned off again (Plasma, GNOME, or mako on Hyprland and sway).",
			get:         dndGet, set: dndSet},
		{Key: "notifications.focus_schedule", Group: "notifications", Title: "Do Not Disturb on a schedule", Type: "bool", Needs: focus,
			Description: "Turn Do Not Disturb on every chosen day from notifications.focus_from to notifications.focus_to; it turns off again at the end unless it was already on.",
			get: func(c *setCtx) (any, error) {
				m, err := toolStatus(c, "kwick-focus")
				if err != nil {
					return nil, err
				}
				return m["schedule"], nil
			},
			set: func(c *setCtx, v any) error { return c.run(30*time.Second, "kwick-focus", "schedule", onOff(v)) }},
		{Key: "notifications.focus_from", Group: "notifications", Title: "Do Not Disturb starts at", Type: "string", Pattern: clockPat, Needs: focus,
			Description: "Start of the Do Not Disturb schedule as HH:MM (24-hour). Default 22:00.",
			get:         statusField("kwick-focus", "from"), set: toolSet("kwick-focus", "from")},
		{Key: "notifications.focus_to", Group: "notifications", Title: "Do Not Disturb ends at", Type: "string", Pattern: clockPat, Needs: focus,
			Description: "End of the Do Not Disturb schedule as HH:MM (24-hour); earlier than the start means the next morning. Default 07:00.",
			get:         statusField("kwick-focus", "to"), set: toolSet("kwick-focus", "to")},
		{Key: "notifications.focus_days", Group: "notifications", Title: "Do Not Disturb schedule days", Type: "list", MaxItems: 7, Pattern: weekdayPat, Needs: focus,
			Description: "Days the schedule starts on: any of mon, tue, wed, thu, fri, sat, sun.",
			get:         statusField("kwick-focus", "days"),
			set: func(c *setCtx, v any) error {
				days := v.([]string)
				if len(days) == 0 {
					return fmt.Errorf("notifications.focus_days needs at least one day")
				}
				return c.run(30*time.Second, "kwick-focus", "days", strings.Join(days, ","))
			}},

		{Key: "accessibility.zoom", Group: "accessibility", Title: "Zoom with keyboard shortcuts", Type: "bool", Needs: a11y,
			Description: "Zoom the whole screen with the keyboard: Meta+= and Meta+- on Plasma, Alt+Super+8 and Alt+Super+=/- on GNOME, Super+Alt+= and Super+Alt+- on Hyprland. Not on sway.",
			get:         statusField("kwick-a11y", "zoom"), set: a11ySet("zoom", "zoom", onOff)},
		{Key: "accessibility.color_filter", Group: "accessibility", Title: "Color filter", Type: "enum", Values: colorFilters, Needs: a11y,
			Description: "Colour filter for the whole screen. Plasma: invert and the protanopia, deuteranopia and tritanopia corrections; GNOME: grayscale and invert; Hyprland: all of them; sway: none.",
			get:         statusField("kwick-a11y", "filter"), set: a11ySet("filters", "filter", asText)},
		{Key: "accessibility.reduce_motion", Group: "accessibility", Title: "Reduce motion", Type: "bool", Needs: a11y,
			Description: "Turn off window and desktop animations; turning it off again restores the speed of the effects preset.",
			get:         statusField("kwick-a11y", "reduce_motion"), set: a11ySet("", "motion", motionValue)},
		{Key: "accessibility.pointer_size", Group: "accessibility", Title: "Pointer size", Type: "enum", Values: a11ySizes, Needs: a11y,
			Description: "default (28 px on Plasma, 24 px elsewhere), large 36, larger 48 or largest 64 px.",
			get:         statusField("kwick-a11y", "pointer"), set: a11ySet("pointer", "pointer", asText)},
		{Key: "accessibility.text_size", Group: "accessibility", Title: "Text size", Type: "enum", Values: a11ySizes, Needs: a11y,
			Description: "default 100%, large 115%, larger 130% or largest 150% of the layout's font sizes, for KDE and GTK apps. Open apps pick it up when restarted.",
			get:         statusField("kwick-a11y", "text"), set: a11ySet("text", "text", asText)},
		{Key: "accessibility.sticky_keys", Group: "accessibility", Title: "Sticky keys", Type: "bool", Needs: a11y,
			Description: "Press modifier keys one at a time for shortcuts (Plasma and GNOME).",
			get:         statusField("kwick-a11y", "sticky_keys"), set: a11ySet("sticky_keys", "sticky", onOff)},
	}
}
