package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"time"
)

var sinceRe = regexp.MustCompile(`^([0-9]+)(s|m|h|d|w)$`)

func parseSince(s string, now time.Time) (time.Time, error) {
	s = strings.TrimSpace(strings.ToLower(s))
	if s == "" {
		return time.Time{}, nil
	}
	if m := sinceRe.FindStringSubmatch(s); m != nil {
		n, _ := strconv.Atoi(m[1])
		unit := map[string]time.Duration{"s": time.Second, "m": time.Minute, "h": time.Hour, "d": 24 * time.Hour, "w": 7 * 24 * time.Hour}[m[2]]
		return now.Add(-time.Duration(n) * unit), nil
	}
	switch s {
	case "today":
		y, mo, d := now.Date()
		return time.Date(y, mo, d, 0, 0, 0, 0, now.Location()), nil
	case "yesterday":
		y, mo, d := now.Add(-24 * time.Hour).Date()
		return time.Date(y, mo, d, 0, 0, 0, 0, now.Location()), nil
	}
	for _, layout := range []string{time.RFC3339Nano, time.RFC3339, "2006-01-02T15:04:05", "2006-01-02 15:04:05", "2006-01-02 15:04", "2006-01-02"} {
		if t, err := time.ParseInLocation(layout, s, now.Location()); err == nil {
			return t, nil
		}
		if t, err := time.ParseInLocation(layout, strings.ToUpper(s), now.Location()); err == nil {
			return t, nil
		}
	}
	return time.Time{}, fmt.Errorf("--since needs a time like 30m, 2h, 7d, today or 2026-12-01")
}

func logFilterFrom(o opts) (logFilter, error) {
	f := logFilter{Search: o.search, Session: o.session, Errors: o.errors, Kind: o.kind, Limit: o.n}
	if o.session != "" && !sessionIDRe.MatchString(o.session) {
		return f, fmt.Errorf("%q is not a session id (see: kwick-agents sessions)", o.session)
	}
	if o.agent != "" {
		if o.agent == "inference" {
			f.Agent = "inference"
		} else if a, err := canonicalAgent(o.agent); err == nil {
			f.Agent = a
		} else {
			f.Agent = o.agent
		}
	}
	t, err := parseSince(o.since, time.Now())
	if err != nil {
		return f, err
	}
	f.Since = t
	return f, nil
}

func eventLine(ev actEvent) string {
	t := ev.Time
	if p, err := time.Parse(time.RFC3339Nano, ev.Time); err == nil {
		t = p.Local().Format("2006-01-02 15:04:05")
	}
	var b strings.Builder
	fmt.Fprintf(&b, "%s  %-12s %-8s", t, clip(ev.Agent, 12), ev.Event)
	switch ev.Event {
	case "tool":
		b.WriteString(" " + ev.Tool)
		if ev.Args != "" {
			b.WriteString(" " + ev.Args)
		}
		if ev.Decision != "" {
			b.WriteString("  [" + ev.Decision + "]")
		}
	case "start":
		if ev.Data != nil {
			var p []string
			for _, k := range []string{"command", "model", "endpoint", "project"} {
				if v, ok := ev.Data[k].(string); ok && v != "" {
					p = append(p, k+"="+v)
				}
			}
			if v, ok := ev.Data["sandbox"].(bool); ok {
				p = append(p, "sandbox="+strconv.FormatBool(v))
			}
			b.WriteString(" " + ev.Kind + " " + strings.Join(p, " "))
		}
	case "stop":
		if ev.Data != nil {
			fmt.Fprintf(&b, " exit=%d", numInt(ev.Data["exit_code"]))
			if u, ok := ev.Data["usage"].(map[string]any); ok {
				var keys []string
				for k := range u {
					keys = append(keys, k)
				}
				sort.Strings(keys)
				for _, k := range keys {
					fmt.Fprintf(&b, " %s=%v", k, u[k])
				}
			}
		}
		if len(ev.Files) > 0 {
			fmt.Fprintf(&b, " files=%d", len(ev.Files))
		}
	default:
		if ev.Data != nil {
			var keys []string
			for k := range ev.Data {
				if k != "engine" {
					keys = append(keys, k)
				}
			}
			sort.Strings(keys)
			for _, k := range keys {
				fmt.Fprintf(&b, " %s=%v", k, ev.Data[k])
			}
		}
	}
	if ev.Message != "" {
		b.WriteString("  " + ev.Message)
	}
	if ev.Duration > 0 {
		fmt.Fprintf(&b, "  %s", fmtDuration(ev.Duration))
	}
	if ev.OK != nil && !*ev.OK {
		b.WriteString("  FAILED")
	}
	if ev.Error != "" {
		b.WriteString("  error: " + ev.Error)
	}
	return b.String()
}

func fmtDuration(ms float64) string {
	d := time.Duration(ms) * time.Millisecond
	switch {
	case d < time.Second:
		return fmt.Sprintf("%dms", d.Milliseconds())
	case d < time.Minute:
		return fmt.Sprintf("%.1fs", d.Seconds())
	case d < time.Hour:
		return fmt.Sprintf("%dm%02ds", int(d.Minutes()), int(d.Seconds())%60)
	}
	return fmt.Sprintf("%dh%02dm", int(d.Hours()), int(d.Minutes())%60)
}

func cmdLogs(o opts) error {
	if o.prune {
		r := pruneLogs()
		if o.json {
			emitJSON(map[string]any{"schema": 1, "dir": activityRoot(), "prune": r})
		} else {
			say("Removed %d old log files (%s); %d kept, %s in %s", r.Removed, humanBytes(r.Freed), r.Kept, humanBytes(r.Bytes), shortPath(activityRoot()))
		}
		return nil
	}
	f, err := logFilterFrom(o)
	if err != nil {
		return err
	}
	engines := f.Agent == "" || f.Agent == "inference"
	if o.export != "" {
		f.Limit = 0
		n, err := exportLogs(f, engines, o.export)
		if err != nil {
			return err
		}
		if o.export != "-" {
			if o.json {
				emitJSON(map[string]any{"schema": 1, "path": o.export, "events": n})
			} else {
				say("Exported %d events to %s (secrets redacted)", n, o.export)
			}
		}
		return nil
	}
	evs := readEvents(f, engines)
	if o.json && !o.follow {
		emitJSON(map[string]any{"schema": activitySchema, "dir": activityRoot(), "events": evs})
		return nil
	}
	out := bufio.NewWriter(os.Stdout)
	for _, ev := range evs {
		printEvent(out, ev, o.json)
	}
	out.Flush()
	if !o.follow {
		if len(evs) == 0 && !o.json {
			say("No agent activity recorded yet%s (%s)", map[bool]string{true: " that matches", false: ""}[f.Agent != "" || f.Search != "" || f.Session != "" || !f.Since.IsZero()], shortPath(activityRoot()))
		}
		return nil
	}
	f.Since = time.Time{}
	followLogs(f, engines, os.Stdout, o.json, nil, 500*time.Millisecond)
	return nil
}

func printEvent(w io.Writer, ev actEvent, asJSON bool) {
	if asJSON {
		b, _ := json.Marshal(ev)
		w.Write(append(b, '\n'))
		return
	}
	fmt.Fprintln(w, eventLine(ev))
}

func exportLogs(f logFilter, engines bool, dest string) (int, error) {
	evs := readEvents(f, engines)
	var sb strings.Builder
	for _, ev := range evs {
		ev.Message = redactString(ev.Message)
		ev.Error = redactString(ev.Error)
		ev.Args = redactString(ev.Args)
		if ev.Data != nil {
			ev.Data, _ = redactValue(ev.Data).(map[string]any)
		}
		b, err := json.Marshal(ev)
		if err != nil {
			continue
		}
		sb.Write(b)
		sb.WriteByte('\n')
	}
	if dest == "-" {
		_, err := io.WriteString(os.Stdout, sb.String())
		return len(evs), err
	}
	if !filepath.IsAbs(dest) {
		if cwd, err := os.Getwd(); err == nil {
			dest = filepath.Join(cwd, dest)
		}
	}
	if err := writeFileAtomic(dest, []byte(sb.String()), 0o600); err != nil {
		return 0, friendlyWriteErr(dest, err)
	}
	return len(evs), nil
}

func followLogs(f logFilter, engines bool, w io.Writer, asJSON bool, stop <-chan struct{}, every time.Duration) {
	offs := map[string]int64{}
	list := func() []string {
		files := sessionFiles()
		if f.Session != "" {
			files = []string{sessionPath(f.Session)}
		}
		if engines && f.Session == "" {
			files = append(files, engineLogFiles()...)
		}
		return files
	}
	for _, p := range list() {
		if st, err := os.Stat(p); err == nil {
			offs[p] = st.Size()
		}
	}
	for {
		select {
		case <-stop:
			return
		case <-time.After(every):
		}
		for _, p := range list() {
			st, err := os.Stat(p)
			if err != nil {
				continue
			}
			off, known := offs[p]
			if !known {
				off = 0
			}
			if st.Size() < off {
				off = 0
			}
			if st.Size() == off {
				offs[p] = off
				continue
			}
			fh, err := os.Open(p)
			if err != nil {
				continue
			}
			fh.Seek(off, io.SeekStart)
			b, _ := io.ReadAll(io.LimitReader(fh, 8<<20))
			fh.Close()
			end := strings.LastIndexByte(string(b), '\n')
			if end < 0 {
				offs[p] = off
				continue
			}
			offs[p] = off + int64(end) + 1
			for _, line := range strings.Split(string(b[:end]), "\n") {
				var ev actEvent
				if json.Unmarshal([]byte(line), &ev) != nil || ev.Event == "" {
					continue
				}
				if f.matchEvent(ev, []byte(line)) {
					printEvent(w, ev, asJSON)
				}
			}
		}
	}
}

func cmdSessions(o opts) error {
	f, err := logFilterFrom(o)
	if err != nil {
		return err
	}
	f.Search = o.search
	if o.errors {
		f.Errors = false
	}
	ss := listSessions(logFilter{Agent: f.Agent, Session: f.Session, Since: f.Since, Search: f.Search, Kind: f.Kind, Limit: 0})
	if o.errors {
		var keep []sessionSummary
		for _, s := range ss {
			if s.State == "failed" || s.State == "interrupted" || s.Errors > 0 {
				keep = append(keep, s)
			}
		}
		ss = keep
	}
	if o.n > 0 && len(ss) > o.n {
		ss = ss[:o.n]
	}
	if ss == nil {
		ss = []sessionSummary{}
	}
	if o.json {
		emitJSON(map[string]any{"schema": activitySchema, "dir": activityRoot(), "sessions": ss})
		return nil
	}
	if len(ss) == 0 {
		say("No agent sessions recorded yet (%s)", shortPath(sessionsDir()))
		return nil
	}
	for _, s := range ss {
		t := s.Started
		if p, err := time.Parse(time.RFC3339Nano, s.Started); err == nil {
			t = p.Local().Format("2006-01-02 15:04")
		}
		extra := ""
		if s.ExitCode != nil && *s.ExitCode != 0 {
			extra = fmt.Sprintf(" exit=%d", *s.ExitCode)
		}
		if s.LastError != "" && s.State != "ok" {
			extra += "  " + clip(s.LastError, 80)
		}
		fmt.Printf("%s  %-12s %-8s %-11s %8s  tools=%-4d errors=%-3d %s%s\n", t, clip(s.Agent, 12), s.Kind, s.State, fmtDuration(s.Duration), s.ToolCalls, s.Errors, s.ID, extra)
	}
	return nil
}
