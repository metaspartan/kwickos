package main

import (
	"os"
	"path/filepath"
	"sync"
	"time"
)

type installProgress struct {
	Name    string `json:"name"`
	State   string `json:"state"`
	Label   string `json:"label,omitempty"`
	Done    int64  `json:"done"`
	Total   int64  `json:"total"`
	Error   string `json:"error,omitempty"`
	Session string `json:"session,omitempty"`
	PID     int    `json:"pid"`
	Updated string `json:"updated"`
}

var (
	progMu      sync.Mutex
	curInstall  string
	curSession  string
	installsDir = func() string { return filepath.Join(runtimeDir(), "installs") }
)

func installProgressPath(name string) string { return filepath.Join(installsDir(), name+".json") }

func beginInstall(name, session string) {
	progMu.Lock()
	curInstall, curSession = name, session
	progMu.Unlock()
	setInstallProgress("starting", "", 0, 0, "")
}

func setInstallProgress(state, label string, done, total int64, errMsg string) {
	progMu.Lock()
	name, sess := curInstall, curSession
	progMu.Unlock()
	if name == "" || !nameRe.MatchString(name) {
		return
	}
	os.MkdirAll(installsDir(), 0o700)
	writeJSONFile(installProgressPath(name), installProgress{Name: name, State: state, Label: label, Done: done, Total: total, Error: errMsg, Session: sess, PID: os.Getpid(), Updated: nowStamp()}, 0o600)
}

func finishInstall(err error) {
	progMu.Lock()
	name := curInstall
	progMu.Unlock()
	if name == "" {
		return
	}
	if err != nil {
		setInstallProgress("failed", "", 0, 0, err.Error())
	} else {
		os.Remove(installProgressPath(name))
	}
	progMu.Lock()
	curInstall, curSession = "", ""
	progMu.Unlock()
}

func readInstallProgress(name string) *installProgress {
	var p installProgress
	if readJSONFile(installProgressPath(name), &p) != nil || p.Name != name {
		return nil
	}
	if p.State != "failed" && !pidAlive(p.PID) {
		p.State = "failed"
		p.Error = "the install was interrupted; it continues where it stopped when you install again"
	}
	if p.State == "failed" {
		if t, err := time.Parse(time.RFC3339, p.Updated); err == nil && time.Since(t) > 24*time.Hour {
			os.Remove(installProgressPath(name))
			return nil
		}
	}
	return &p
}
