package main

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

func aptConfigTree() map[string]string {
	rec := "false"
	if cfg.Recommends {
		rec = "true"
	}
	t := map[string]string{
		"dir":                           "/",
		"dir::state":                    "var/lib/apt/",
		"dir::state::lists":             "lists/",
		"dir::state::status":            "/var/lib/dpkg/status",
		"dir::state::extended_states":   "extended_states",
		"dir::cache":                    "var/cache/apt/",
		"dir::cache::archives":          "archives/",
		"dir::etc":                      "etc/apt/",
		"dir::etc::sourcelist":          "sources.list",
		"dir::etc::sourceparts":         "sources.list.d",
		"dir::etc::trusted":             "trusted.gpg",
		"dir::etc::trustedparts":        "trusted.gpg.d",
		"dir::etc::main":                "apt.conf",
		"dir::etc::parts":               "apt.conf.d",
		"dir::etc::preferences":         "preferences",
		"dir::etc::preferencesparts":    "preferences.d",
		"dir::log":                      "var/log/apt",
		"dir::bin::dpkg":                "/usr/bin/dpkg",
		"apt::architecture":             cfg.Arch,
		"apt::install-recommends":       rec,
		"apt::install-suggests":         "false",
		"apt::get::assume-yes":          fmt.Sprint(cfg.Yes),
		"debug::nolocking":              "false",
		"acquire::languages":            "none",
		"apt::periodic::enable":         "0",
		"apt::sandbox::user":            "root",
		"apt::default-release":          cfg.TargetRelease,
		"apt::keep-downloaded-packages": fmt.Sprint(cfg.KeepDebs),
	}
	return t
}

var aptConfigNames = map[string]string{}

func aptConfigName(k string) string {
	if n, ok := aptConfigNames[strings.ToLower(k)]; ok {
		return n
	}
	parts := strings.Split(k, "::")
	for i, p := range parts {
		if p != "" {
			parts[i] = strings.ToUpper(p[:1]) + p[1:]
		}
	}
	return strings.Join(parts, "::")
}

func aptConfigResolve(t map[string]string, key string) string {
	k := strings.ToLower(key)
	v, ok := t[k]
	if k == "dir" {
		return strings.TrimRight(cfg.Root, "/") + "/"
	}
	if !ok {
		return ""
	}
	if strings.HasPrefix(v, "/") {
		return filepath.Join(cfg.Root, v)
	}
	i := strings.LastIndex(k, "::")
	if i < 0 || !strings.HasPrefix(k, "dir") {
		return v
	}
	return filepath.Join(aptConfigResolve(t, k[:i]), v)
}

func shellQuote(s string) string {
	return "'" + strings.ReplaceAll(s, "'", `'"'"'`) + "'"
}

func mainAptConfig(args []string) int {
	setupPaths()
	t := aptConfigTree()
	aptConfigNames = map[string]string{}
	var rest []string
	for i := 0; i < len(args); i++ {
		a := args[i]
		switch {
		case a == "-o" || a == "--option":
			if i+1 >= len(args) {
				fmt.Fprintln(os.Stderr, "E: option -o needs KEY=VALUE")
				return 100
			}
			i++
			a = "-o" + args[i]
			fallthrough
		case strings.HasPrefix(a, "-o"):
			kv := strings.TrimPrefix(strings.TrimPrefix(a, "-o"), "=")
			k, v, ok := strings.Cut(kv, "=")
			if !ok {
				fmt.Fprintf(os.Stderr, "E: option %s is not KEY=VALUE\n", kv)
				return 100
			}
			aptConfigNames[strings.ToLower(k)] = k
			t[strings.ToLower(k)] = v
		case a == "-c" || a == "--config-file":
			i++
		case strings.HasPrefix(a, "--config-file="), a == "--empty", a == "--no-empty", a == "-q", a == "--quiet", strings.HasPrefix(a, "--format"):
		case strings.HasPrefix(a, "-") && a != "-":
			fmt.Fprintf(os.Stderr, "E: Command line option '%s' is not understood\n", a)
			return 100
		default:
			rest = append(rest, a)
		}
	}
	if len(rest) == 0 {
		fmt.Println("Usage: apt-config [options] command\n\napt-config is the KwickOS (kpkg) reader for apt settings.\n\nCommands:\n  shell - shell mode\n  dump - show the configuration")
		return 0
	}
	switch rest[0] {
	case "shell":
		p := rest[1:]
		if len(p)%2 != 0 {
			fmt.Fprintln(os.Stderr, "E: Arguments not in pairs")
			return 100
		}
		for i := 0; i < len(p); i += 2 {
			name, key := p[i], p[i+1]
			val := ""
			switch {
			case strings.HasSuffix(key, "/d"):
				val = aptConfigResolve(t, strings.TrimSuffix(key, "/d"))
				if val != "" && !strings.HasSuffix(val, "/") {
					val += "/"
				}
			case strings.HasSuffix(key, "/f"):
				val = aptConfigResolve(t, strings.TrimSuffix(key, "/f"))
			case strings.HasSuffix(key, "/b"):
				v := strings.ToLower(t[strings.ToLower(strings.TrimSuffix(key, "/b"))])
				if v == "true" || v == "yes" || v == "1" || v == "on" {
					val = "true"
				} else {
					val = "false"
				}
			case strings.HasSuffix(key, "/i"):
				val = t[strings.ToLower(strings.TrimSuffix(key, "/i"))]
				if val == "" {
					val = "0"
				}
			default:
				val = t[strings.ToLower(key)]
			}
			if val == "" {
				continue
			}
			fmt.Printf("%s=%s\n", name, shellQuote(val))
		}
		return 0
	case "dump":
		keys := make([]string, 0, len(t))
		for k := range t {
			if len(rest) > 1 && !strings.HasPrefix(k, strings.ToLower(rest[1])) {
				continue
			}
			keys = append(keys, k)
		}
		sort.Strings(keys)
		for _, k := range keys {
			fmt.Printf("%s %q;\n", aptConfigName(k), t[k])
		}
		return 0
	}
	fmt.Fprintf(os.Stderr, "E: Invalid operation %s\n", rest[0])
	return 100
}
