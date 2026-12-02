package main

import (
	"fmt"
	"regexp"
	"strconv"
	"time"
)

var (
	soundDevicePat = regexp.MustCompile(`^[\p{L}\p{N}][^\x00-\x1f\x7f]{0,119}$`)
	alertSounds    = []string{"default", "boop", "chime", "click", "glass", "hum", "ping", "pop", "question", "string", "swing", "tink", "warning", "bell", "message"}
	sampleRates    = []string{"auto", "44100", "48000", "88200", "96000", "176400", "192000"}
)

func soundStatus(c *setCtx) (map[string]any, error) {
	m := jsonOf(c, "kwick-sound", "status", "--json")
	if m == nil {
		return nil, fmt.Errorf("kwick-sound status --json failed")
	}
	if m["available"] == false {
		return nil, fmt.Errorf("sound is not running (PipeWire); kwick-sound restart starts it again")
	}
	return m, nil
}

func soundDefault(m map[string]any, list string) map[string]any {
	items, _ := m[list].([]any)
	for _, it := range items {
		if d, ok := it.(map[string]any); ok && d["default"] == true {
			return d
		}
	}
	return nil
}

func soundDevice(list, field string) func(c *setCtx) (any, error) {
	return func(c *setCtx) (any, error) {
		m, err := soundStatus(c)
		if err != nil {
			return nil, err
		}
		d := soundDefault(m, list)
		if d == nil {
			if list == "outputs" {
				return nil, fmt.Errorf("there is no output device")
			}
			return nil, fmt.Errorf("there is no input device")
		}
		if f, ok := d[field].(float64); ok {
			return int(f), nil
		}
		return d[field], nil
	}
}

func soundSetting(name string) func(c *setCtx) (any, error) {
	return func(c *setCtx) (any, error) {
		m, err := soundStatus(c)
		if err != nil {
			return nil, err
		}
		s, _ := m["settings"].(map[string]any)
		v := s[name]
		if f, ok := v.(float64); ok {
			if name == "rate" {
				if f == 0 {
					return "auto", nil
				}
				return strconv.Itoa(int(f)), nil
			}
			return int(f), nil
		}
		return v, nil
	}
}

func soundSet(key string, conv func(v any) string) func(c *setCtx, v any) error {
	return func(c *setCtx, v any) error {
		return c.run(60*time.Second, "kwick-sound", "set", key, conv(v))
	}
}

func soundSettings() []*setting {
	need := []string{"kwick-sound"}
	return []*setting{
		{Key: "sound.output_device", Group: "sound", Title: "Output device", Type: "string", Pattern: soundDevicePat, Needs: need,
			Description: "Where sound plays: the name shown in Settings > Sound (for example Speakers, AirPods Pro or LG HDR 4K), a PipeWire node name, or a unique part of the name. Reads the current default output. `kwick-sound devices` lists them.",
			get:         soundDevice("outputs", "label"), set: soundSet("output", asText)},
		{Key: "sound.input_device", Group: "sound", Title: "Input device", Type: "string", Pattern: soundDevicePat, Needs: need,
			Description: "The microphone apps record from, named as in Settings > Sound, a PipeWire node name or a unique part of the name.",
			get:         soundDevice("inputs", "label"), set: soundSet("input", asText)},
		{Key: "sound.input_volume", Group: "sound", Title: "Input volume", Type: "int", Min: 0, Max: 100, Step: 1, Needs: need,
			Description: "Volume of the default microphone in percent.",
			get:         soundDevice("inputs", "volume"), set: soundSet("input-volume", asText)},
		{Key: "sound.balance", Group: "sound", Title: "Balance", Type: "int", Min: -100, Max: 100, Step: 1, Needs: need,
			Description: "Left/right balance of the default output: -100 is only left, 0 centered, 100 only right.",
			get:         soundDevice("outputs", "balance"), set: soundSet("balance", asText)},
		{Key: "sound.alert_sound", Group: "sound", Title: "Alert sound", Type: "enum", Values: alertSounds, Needs: need,
			Description: "Sound for alerts and the system bell; default keeps the sound theme's own. Sounds whose files are not installed are refused.",
			get:         soundSetting("alert"), set: soundSet("alert", asText)},
		{Key: "sound.alert_volume", Group: "sound", Title: "Alert volume", Type: "int", Min: 0, Max: 100, Step: 1, Needs: need,
			Description: "Volume of alerts and notification sounds in percent, separate from the output volume.",
			get:         soundSetting("alert_volume"), set: soundSet("alert-volume", asText)},
		{Key: "sound.ui_sounds", Group: "sound", Title: "Play user interface sound effects", Type: "bool", Needs: need,
			Description: "Event sounds such as emptying the trash or plugging in a device (Plasma and GNOME).",
			get:         soundSetting("ui_sounds"), set: soundSet("ui-sounds", onOff)},
		{Key: "sound.volume_feedback", Group: "sound", Title: "Play feedback when volume is changed", Type: "bool", Needs: need,
			get: soundSetting("feedback"), set: soundSet("feedback", onOff)},
		{Key: "sound.startup_sound", Group: "sound", Title: "Play sound on startup", Type: "bool", Needs: need,
			Description: "A short chime when you log in.",
			get:         soundSetting("startup"), set: soundSet("startup", onOff)},
		{Key: "sound.mono", Group: "sound", Title: "Mono audio", Type: "bool", Needs: need,
			Description: "Play left and right as one channel on every speaker.",
			get:         soundSetting("mono"), set: soundSet("mono", onOff)},
		{Key: "sound.noise_suppression", Group: "sound", Title: "Noise suppression", Type: "bool", Needs: need,
			Description: "Remove background noise and echo from the microphone for every app (PipeWire's WebRTC filter).",
			get:         soundSetting("noise"), set: soundSet("noise", onOff)},
		{Key: "sound.allow_above_100", Group: "sound", Title: "Allow volume above 100%", Type: "bool", Needs: need,
			Description: "Let the output volume go up to 150%. Turning it off brings louder outputs back to 100%.",
			get:         soundSetting("boost"), set: soundSet("boost", onOff)},
		{Key: "sound.lower_during_calls", Group: "sound", Title: "Lower other sounds during calls", Type: "bool", Needs: need,
			Description: "While an app plays a call (media role Communication), other sounds play at 20%. Restarts WirePlumber once.",
			get:         soundSetting("ducking"), set: soundSet("ducking", onOff)},
		{Key: "sound.sample_rate", Group: "sound", Title: "Sample rate", Type: "enum", Values: sampleRates, Needs: need,
			Description: "PipeWire's sample rate: auto follows what plays; a number in Hz forces it for every device.",
			get:         soundSetting("rate"), set: soundSet("rate", asText)},
	}
}
