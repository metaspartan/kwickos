package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestInstallRefusesLocalDebFiles(t *testing.T) {
	for _, p := range []string{"evil.deb", "evil.deb=1.0"} {
		if validPkgs([]string{p}) == nil {
			t.Fatalf("%q was accepted; kpkg installs NAME.deb from the working directory", p)
		}
	}
	for _, p := range []string{"curl", "libc6:amd64", "git=1:2.47.3-0+deb13u1", "debian-archive-keyring"} {
		if err := validPkgs([]string{p}); err != nil {
			t.Fatalf("%q was refused: %v", p, err)
		}
	}
}

func ctlText(t *testing.T, res map[string]any) string {
	t.Helper()
	cs, _ := res["content"].([]map[string]any)
	if len(cs) == 0 {
		return ""
	}
	s, _ := cs[0]["text"].(string)
	return s
}

func waitInactive(t *testing.T, s *Server) {
	t.Helper()
	deadline := time.Now().Add(3 * time.Second)
	for s.shared.active() != nil && time.Now().Before(deadline) {
		time.Sleep(50 * time.Millisecond)
	}
	if s.shared.active() != nil {
		t.Fatal("the session did not end")
	}
}

func TestStopEndsAlwaysAllowedControlUntilAskedAgain(t *testing.T) {
	testHome(t)
	t.Setenv("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
	t.Setenv("KWICK_AGENTS_CONSENT_WAIT", "200ms")
	t.Setenv("WAYLAND_DISPLAY", "wayland-test")
	t.Setenv("DISPLAY", "")
	t.Setenv("XDG_CURRENT_DESKTOP", "")
	t.Setenv("PATH", t.TempDir())
	setGrant("test", ctlCap, "allow")
	s := newServer("test", nil, false)
	s.callTool("windows_list", map[string]any{})
	if s.shared.active() == nil {
		t.Fatal("an always-allowed agent did not get a session")
	}
	s.callTool("computer_release", map[string]any{})
	waitInactive(t, s)
	if controlRevoked("test") {
		t.Fatal("ending the session from the agent revoked it")
	}
	s.callTool("windows_list", map[string]any{})
	if s.shared.active() == nil {
		t.Fatal("an always-allowed agent did not get a new session after releasing it")
	}
	if err := cmdControl(opts{json: true}, []string{"stop"}); err != nil {
		t.Fatal(err)
	}
	waitInactive(t, s)
	res, _ := s.callTool("windows_list", map[string]any{})
	if txt := ctlText(t, res); !strings.Contains(txt, "did not answer") {
		t.Fatalf("after Stop the agent took control again without asking: %s", txt)
	}
	if s.shared.active() != nil {
		t.Fatal("after Stop the agent took control again without asking")
	}
	s2 := newServer("test", nil, false)
	s2.callTool("windows_list", map[string]any{})
	if s2.shared.active() != nil {
		t.Fatal("a new MCP session got control back without asking after Stop")
	}
	clearControlRevoked("test")
	s.callTool("windows_list", map[string]any{})
	if s.shared.active() == nil {
		t.Fatal("control did not resume once the user answered")
	}
	s.shared.stopControl("time limit reached")
	if !controlRevoked("test") {
		t.Fatal("the time limit did not require asking again")
	}
}

func TestInputRefusedWhileConsentIsOpen(t *testing.T) {
	testHome(t)
	t.Setenv("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
	t.Setenv("XDG_CURRENT_DESKTOP", "GNOME")
	st := &brokerState{}
	if err := st.guardInput(nil, true); err != nil {
		t.Fatalf("refused without a dialog: %v", err)
	}
	done := markAsking()
	if err := st.guardInput(nil, true); err == nil || !strings.Contains(err.Error(), "permission request is open") {
		t.Fatalf("typing allowed while a permission dialog is open: %v", err)
	}
	pt := [2]float64{10, 10}
	if err := st.guardInput(&pt, false); err == nil {
		t.Fatal("clicking allowed while a permission dialog is open")
	}
	done()
	if err := st.guardInput(nil, true); err != nil {
		t.Fatalf("still refused after the dialog closed: %v", err)
	}
	os.WriteFile(filepath.Join(askingDir(), "999999999-deadbeef"), nil, 0o600)
	if consentOpen() {
		t.Fatal("a marker from a dead process blocks input")
	}
}

func TestTypingStopsWhenSessionEnds(t *testing.T) {
	testHome(t)
	t.Setenv("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
	t.Setenv("XDG_CURRENT_DESKTOP", "")
	s := newServer("test", nil, false)
	c, err := s.shared.startControl(s, "test")
	if err != nil {
		t.Fatal(err)
	}
	in := &recInput{after: 2, onType: func() { c.stop("stopped with the Stop button") }}
	err = s.typeChecked(in, strings.Repeat("a", 32*6))
	if err == nil {
		t.Fatal("typing went on after Stop")
	}
	if in.typed > 2*32 {
		t.Fatalf("typed %d characters after Stop", in.typed-2*32)
	}
	c2, _ := s.shared.startControl(s, "test")
	in = &recInput{after: 1, onType: func() { markAsking() }}
	if err := s.typeChecked(in, "ab\ncd\nef"); err == nil || in.typed != 3 {
		t.Fatalf("typing went on into a permission dialog: typed %d, %v", in.typed, err)
	}
	c2.stop("ended by the agent")
}

type recInput struct {
	typed  int
	calls  int
	after  int
	onType func()
}

func (r *recInput) name() string                    { return "test" }
func (r *recInput) move(x, y float64) error         { return nil }
func (r *recInput) button(btn string, d bool) error { return nil }
func (r *recInput) scroll(dx, dy int) error         { return nil }
func (r *recInput) combo(k keyCombo) error          { return nil }
func (r *recInput) close()                          {}
func (r *recInput) typeText(s string) error {
	r.typed += len([]rune(s))
	r.calls++
	if r.calls == r.after && r.onType != nil {
		r.onType()
	}
	return nil
}

func TestChunkText(t *testing.T) {
	got := chunkText("abcdef\ngh\n\nijklmnop", 4)
	want := []string{"abcd", "ef\n", "gh\n", "\n", "ijkl", "mnop"}
	if strings.Join(got, "|") != strings.Join(want, "|") {
		t.Fatalf("got %q", got)
	}
	if strings.Join(chunkText("üüü", 2), "|") != "üü|ü" {
		t.Fatal("chunks split runes")
	}
}

func TestConsentLabelsCannotCarryMarkup(t *testing.T) {
	for _, in := range []string{"<b>x</b>", "a&lt;img src=x&gt;", "claude\n\nAllow once", "x<img src=\"http://e/\">", strings.Repeat("y", 300)} {
		out := cleanLabel(in)
		if strings.ContainsAny(out, "<>&\"\n=") || len([]rune(out)) > 64 {
			t.Fatalf("cleanLabel(%q) = %q", in, out)
		}
	}
	if cleanLabel("Claude Code 2.1 (vscode)") != "Claude Code 2.1 (vscode)" {
		t.Fatal("cleanLabel mangles an ordinary client name")
	}
	if markupEscape("<a href=x>&") != "&lt;a href=x&gt;&amp;" {
		t.Fatal("markupEscape")
	}
	s := newServer("test", nil, false)
	s.out = &strings.Builder{}
	s.handle([]byte(`{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"<font size=7>Calculator</font>"}}}`))
	if strings.ContainsAny(s.client, "<>") {
		t.Fatalf("client name kept markup: %q", s.client)
	}
}

func TestWallpaperPathCannotInjectOrEscapeFolders(t *testing.T) {
	home, proj := testHome(t)
	write := func(p string) string {
		os.MkdirAll(filepath.Dir(p), 0o755)
		if err := os.WriteFile(p, []byte("x"), 0o644); err != nil {
			t.Fatal(err)
		}
		return p
	}
	ok := write(filepath.Join(proj, "sky.png"))
	if _, err := wallpaperAllowed(ok, []string{proj}); err != nil {
		t.Fatalf("a wallpaper in the project was refused: %v", err)
	}
	spaced := write(filepath.Join(proj, "my sky.png"))
	if _, err := wallpaperAllowed(spaced, []string{proj}); err != nil {
		t.Fatalf("a path with a space was refused: %v", err)
	}
	own := write(filepath.Join(home, ".local/share/wallpapers/own.jpg"))
	if _, err := wallpaperAllowed(own, nil); err != nil {
		t.Fatalf("a wallpaper in the user's wallpaper folder was refused: %v", err)
	}
	for _, name := range []string{"x;exec touch pwned;.png", "x,exec touch pwned.png", "x\"y.png", "x$(id).png", "x`id`.png", "x\\y.png"} {
		p := write(filepath.Join(proj, name))
		if _, err := wallpaperAllowed(p, []string{proj}); err == nil {
			t.Fatalf("%q was accepted", name)
		}
	}
	private := write(filepath.Join(home, "Pictures/private.png"))
	if _, err := wallpaperAllowed(private, []string{proj}); err == nil {
		t.Fatal("a picture outside the granted folders was accepted")
	}
	link := filepath.Join(proj, "link.png")
	os.Symlink(private, link)
	if _, err := wallpaperAllowed(link, []string{proj}); err == nil {
		t.Fatal("a link out of the project was accepted")
	}
}
