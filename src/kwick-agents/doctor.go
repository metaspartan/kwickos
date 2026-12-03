package main

import (
	"fmt"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"time"
)

type check struct {
	Name     string `json:"name"`
	OK       bool   `json:"ok"`
	Detail   string `json:"detail"`
	Level    string `json:"level"`
	Hint     string `json:"hint,omitempty"`
	Fix      string `json:"fix,omitempty"`
	FixLabel string `json:"fix_label,omitempty"`
}

func doctorChecks() []check {
	var cs []check
	add := func(c check) {
		if c.Level == "" {
			c.Level = map[bool]string{true: "ok", false: "fail"}[c.OK]
		}
		cs = append(cs, c)
	}
	add(check{Name: "arch", OK: true, Detail: hostArch()})
	cat, cerr := loadCatalog()
	if cerr != nil {
		add(check{Name: "catalog", OK: false, Detail: cerr.Error(), Hint: "reinstall the kwick-agents package"})
	} else {
		add(check{Name: "catalog", OK: true, Detail: catalogPath()})
	}
	if out, err := probeSandbox(); err != nil {
		c := check{Name: "bubblewrap", OK: false}
		if lookPath("bwrap") == "" {
			c.Detail = "not installed (sudo apt install bubblewrap)"
			c.Hint = "install bubblewrap: sudo apt install bubblewrap"
		} else {
			c.Detail = "cannot create a sandbox: " + strings.TrimSpace(out)
			c.Hint = bwrapHint(out)
		}
		add(c)
	} else {
		add(check{Name: "bubblewrap", OK: true, Detail: lookPath("bwrap") + " works (user, pid, ipc, uts and network namespaces)"})
	}
	add(check{Name: "keystore", OK: true, Detail: backendName()})
	dialogs := []string{}
	for _, t := range []string{"kdialog", "zenity", "notify-send"} {
		if lookPath(t) != "" {
			dialogs = append(dialogs, t)
		}
	}
	if guiEnv() && len(dialogs) > 0 {
		add(check{Name: "consent prompts", OK: true, Detail: "desktop dialogs via " + strings.Join(dialogs, ", ")})
	} else {
		add(check{Name: "consent prompts", OK: true, Detail: "terminal: answer with 'kwick-agents consent' (no desktop session or dialog tool)"})
	}
	if lookPath("pkexec") != "" && exists("/usr/share/polkit-1/actions/org.kwickos.agents.policy") {
		add(check{Name: "administrator prompts", OK: true, Detail: "polkit (pkexec) with org.kwickos.agents.policy"})
	} else {
		add(check{Name: "administrator prompts", OK: true, Detail: "no polkit; privileged MCP tools need 'sudo -n' or tell the user the command"})
	}
	add(check{Name: "mcp server", OK: exists(mcpPath), Detail: mcpPath, Hint: map[bool]string{true: "", false: "reinstall the kwick-agents package"}[exists(mcpPath)]})
	us := userScope()
	onPath := strings.Contains(":"+os.Getenv("PATH")+":", ":"+us.Bin+":")
	add(check{Name: "command shims", OK: true, Detail: fmt.Sprintf("%s (on PATH: %v); system installs use %s", shortPath(us.Bin), onPath, sysBin)})
	add(check{Name: "audit log", OK: true, Detail: auditPath()})
	cs = append(cs, configCheckRow(), installsCheckRow(cat), diskCheckRow(), logsCheckRow(), failuresCheckRow(), networkCheckRow(), inferenceCheckRow())
	for i := range cs {
		if cs[i].Level == "" {
			cs[i].Level = map[bool]string{true: "ok", false: "fail"}[cs[i].OK]
		}
	}
	return cs
}

func configCheckRow() check {
	var bad []string
	n := 0
	for _, c := range checkConfigFiles() {
		n++
		if !c.OK {
			how := "no backup, defaults will be used"
			if c.Backup {
				how = "a backup will be restored"
			}
			bad = append(bad, fmt.Sprintf("%s (%s; %s)", shortPath(c.Path), c.Problem, how))
		}
	}
	if len(bad) > 0 {
		return check{Name: "settings files", OK: false, Detail: "damaged: " + strings.Join(bad, "; "), Hint: "the damaged files are kept next to the originals as .corrupt copies", Fix: "kwick-agents doctor --fix", FixLabel: "Repair"}
	}
	return check{Name: "settings files", OK: true, Detail: fmt.Sprintf("%d files valid", n)}
}

func installsCheckRow(cat *Catalog) check {
	us := userScope()
	pend := pendingRecovery(us)
	var broken []string
	brokenFix := ""
	if cat != nil {
		for name, in := range loadState(us).Agents {
			e := cat.byName[name]
			if e == nil {
				continue
			}
			if h, d := installHealth(e, in); h == "broken" {
				broken = append(broken, name+": "+d)
				if brokenFix == "" {
					brokenFix = "kwick-agents install " + name
				}
			}
		}
	}
	sort.Strings(broken)
	switch {
	case len(pend) > 0:
		return check{Name: "installs", OK: false, Detail: "interrupted install or update: " + strings.Join(pend, ", "), Hint: "the previous version is restored and leftovers removed", Fix: "kwick-agents doctor --fix", FixLabel: "Clean Up"}
	case len(broken) > 0:
		return check{Name: "installs", OK: false, Detail: strings.Join(broken, "; "), Fix: brokenFix, FixLabel: "Reinstall"}
	}
	return check{Name: "installs", OK: true, Detail: "no interrupted or damaged installs"}
}

func diskCheckRow() check {
	us := userScope()
	free, err := diskFree(us.Data)
	if err != nil {
		return check{Name: "disk space", OK: true, Level: "warn", Detail: "cannot check: " + err.Error()}
	}
	switch {
	case free < 256<<20:
		return check{Name: "disk space", OK: false, Detail: fmt.Sprintf("only %s free for %s; installs, logs and settings can fail", humanBytes(free), shortPath(us.Data)), Hint: "free some space in Settings > Storage", Fix: "kwick-agents logs --prune", FixLabel: "Clean Old Logs"}
	case free < 2<<30:
		return check{Name: "disk space", OK: true, Level: "warn", Detail: fmt.Sprintf("%s free; agents and models need room to install", humanBytes(free))}
	}
	return check{Name: "disk space", OK: true, Detail: humanBytes(free) + " free"}
}

func logsCheckRow() check {
	dir := activityRoot()
	if err := os.MkdirAll(sessionsDir(), 0o700); err != nil {
		return check{Name: "activity log", OK: false, Detail: friendlyWriteErr(dir, err).Error(), Fix: "kwick-agents doctor --fix", FixLabel: "Repair"}
	}
	probe := filepath.Join(sessionsDir(), fmt.Sprintf(".probe-%d", os.Getpid()))
	if err := os.WriteFile(probe, []byte("x"), 0o600); err != nil {
		return check{Name: "activity log", OK: false, Detail: friendlyWriteErr(probe, err).Error(), Hint: "agent sessions are not recorded until this is fixed"}
	}
	os.Remove(probe)
	files := sessionFiles()
	var total int64
	bad := 0
	oldest := time.Now()
	for _, p := range append(files, engineLogFiles()...) {
		if st, err := os.Stat(p); err == nil {
			total += st.Size()
			if st.ModTime().Before(oldest) {
				oldest = st.ModTime()
			}
		}
	}
	for i := len(files) - 1; i >= 0 && len(files)-i <= 20; i-- {
		n, _ := scanEvents(files[i], func(actEvent, []byte) bool { return true })
		bad += n
	}
	d := fmt.Sprintf("%s: %d sessions, %s, kept %d days", shortPath(dir), len(files), humanBytes(total), int(logRetention.Hours()/24))
	if total > logMaxTotal || time.Since(oldest) > logRetention+24*time.Hour {
		return check{Name: "activity log", OK: true, Level: "warn", Detail: d + "; older than the retention or larger than " + humanBytes(logMaxTotal), Fix: "kwick-agents logs --prune", FixLabel: "Clean Up"}
	}
	if bad > 0 {
		return check{Name: "activity log", OK: true, Level: "warn", Detail: fmt.Sprintf("%s; %d unreadable lines skipped (a crash or a full disk)", d, bad)}
	}
	return check{Name: "activity log", OK: true, Detail: d}
}

func failuresCheckRow() check {
	ss := listSessions(logFilter{Since: time.Now().Add(-24 * time.Hour), Limit: 200})
	failed, interrupted := 0, 0
	last := ""
	for _, s := range ss {
		switch s.State {
		case "failed":
			failed++
		case "interrupted":
			interrupted++
		default:
			continue
		}
		if last == "" {
			last = s.Agent + ": " + clip(s.LastError, 160)
		}
	}
	if failed+interrupted == 0 {
		return check{Name: "recent sessions", OK: true, Detail: fmt.Sprintf("%d sessions in the last 24 hours, none failed", len(ss))}
	}
	return check{Name: "recent sessions", OK: true, Level: "warn", Detail: fmt.Sprintf("%d failed and %d interrupted in the last 24 hours; last: %s", failed, interrupted, last), Fix: "kwick-agents sessions --errors", FixLabel: "Show"}
}

func networkCheckRow() check {
	if offlineMode() {
		return check{Name: "network", OK: true, Level: "warn", Detail: "offline mode is on (" + offlineEnv + "=1): installs use only cached downloads"}
	}
	if !hasDefaultRoute() {
		return check{Name: "network", OK: true, Level: "warn", Detail: "no network connection: installs and cloud agents will fail until you connect"}
	}
	return check{Name: "network", OK: true, Detail: "connected"}
}

func inferenceCheckRow() check {
	cfg := loadInferConfig()
	h := readHealth()
	if h != nil && (h.State == "failed" || h.State == "crashed" || h.State == "restarting") {
		d := h.Reason
		if d == "" {
			d = "the local model server " + h.State
		}
		return check{Name: "local model server", OK: false, Detail: d, Hint: h.Hint, Fix: "kwick-agents inference service restart", FixLabel: "Restart Server"}
	}
	if !serviceRunning() {
		if err := portConflict(cfg.port()); err != nil {
			return check{Name: "local model server", OK: false, Detail: err.Error()}
		}
		if cfg.Enabled {
			return check{Name: "local model server", OK: false, Detail: "turned on but not running", Fix: "kwick-agents inference service start", FixLabel: "Start Server"}
		}
		return check{Name: "local model server", OK: true, Detail: "off"}
	}
	if h != nil && h.Restarts > 0 {
		return check{Name: "local model server", OK: true, Level: "warn", Detail: fmt.Sprintf("running; restarted %d times (last: %s)", h.Restarts, h.Reason)}
	}
	return check{Name: "local model server", OK: true, Detail: "running"}
}

type fixResult struct {
	Restored []string       `json:"restored"`
	Configs  []configRepair `json:"configs"`
	Logs     pruneResult    `json:"logs"`
}

func doctorFix() fixResult {
	var r fixResult
	us := userScope()
	if unlock, err := lockScope(us); err == nil {
		r.Restored = append(append([]string{}, lastRecovered...), recoverInstalls(us)...)
		unlock()
	}
	r.Configs = repairConfigFiles()
	os.MkdirAll(sessionsDir(), 0o700)
	os.MkdirAll(engineLogsDir(), 0o700)
	r.Logs = pruneLogs()
	if r.Restored == nil {
		r.Restored = []string{}
	}
	if r.Configs == nil {
		r.Configs = []configRepair{}
	}
	return r
}

func cmdDoctor(o opts) error {
	var fixed *fixResult
	if o.fix {
		f := doctorFix()
		fixed = &f
		if !o.json {
			for _, n := range f.Restored {
				say("fixed: %s", n)
			}
			for _, c := range f.Configs {
				say("fixed: %s %s", shortPath(c.Path), c.Action)
			}
			if f.Logs.Removed > 0 {
				say("fixed: removed %d old log files", f.Logs.Removed)
			}
		}
	}
	cs := doctorChecks()
	failed := false
	for _, c := range cs {
		if !c.OK {
			failed = true
		}
	}
	if o.json {
		out := map[string]any{"schema": 1, "ok": !failed, "checks": cs}
		if fixed != nil {
			out["fixed"] = fixed
		}
		emitJSON(out)
	} else {
		for _, c := range cs {
			m := "ok  "
			if !c.OK {
				m = "FAIL"
			} else if c.Level == "warn" {
				m = "warn"
			}
			fmt.Printf("%s %-22s %s\n", m, c.Name, c.Detail)
			if c.Hint != "" && (!c.OK || c.Level == "warn") {
				fmt.Printf("     %-22s %s\n", "", c.Hint)
			}
			if c.Fix != "" && (!c.OK || c.Level == "warn") {
				fmt.Printf("     %-22s fix: %s\n", "", c.Fix)
			}
		}
	}
	if failed {
		return exitErr{1}
	}
	return nil
}
