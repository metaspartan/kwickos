package main

import (
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func aptConfigOut(t *testing.T, root string, args ...string) (string, int) {
	t.Helper()
	saved := cfg
	t.Cleanup(func() { cfg = saved })
	cfg = Config{Root: root}
	old := os.Stdout
	r, w, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	os.Stdout = w
	rc := mainAptConfig(args)
	w.Close()
	os.Stdout = old
	b, _ := io.ReadAll(r)
	return string(b), rc
}

func TestAptConfigShellForVendorScripts(t *testing.T) {
	out, rc := aptConfigOut(t, "/", "shell", "APT_SOURCESDIR", "Dir::Etc::sourceparts/d", "APT_TRUSTEDDIR", "Dir::Etc::trustedparts/d", "LISTS", "Dir::State::lists/d", "STATUS", "Dir::State::status/f", "ARCH", "APT::Architecture", "NONE", "Does::Not::Exist")
	if rc != 0 {
		t.Fatalf("rc %d", rc)
	}
	want := "APT_SOURCESDIR='/etc/apt/sources.list.d/'\nAPT_TRUSTEDDIR='/etc/apt/trusted.gpg.d/'\nLISTS='/var/lib/apt/lists/'\nSTATUS='/var/lib/dpkg/status'\nARCH='" + debArch() + "'\n"
	if out != want {
		t.Fatalf("got\n%s\nwant\n%s", out, want)
	}
}

func TestAptConfigHonoursRootAndOptions(t *testing.T) {
	root := t.TempDir()
	out, rc := aptConfigOut(t, root, "-o", "Dir::Etc::sourceparts=parts.d", "-oAPT::Get::Assume-Yes=true", "shell", "S", "Dir::Etc::sourceparts/d", "Y", "APT::Get::Assume-Yes/b", "R", "APT::Install-Recommends/b", "Q", "it's", "N", "Acquire::Retries/i")
	if rc != 0 {
		t.Fatalf("rc %d", rc)
	}
	want := "S='" + filepath.Join(root, "etc/apt/parts.d") + "/'\nY='true'\nR='false'\nN='0'\n"
	if out != want {
		t.Fatalf("got\n%s\nwant\n%s", out, want)
	}
	if _, rc := aptConfigOut(t, root, "shell", "ONLY"); rc == 0 {
		t.Fatal("an odd number of shell arguments must fail")
	}
	if _, rc := aptConfigOut(t, root, "bogus"); rc == 0 {
		t.Fatal("an unknown command must fail")
	}
}

func TestAptConfigDump(t *testing.T) {
	out, rc := aptConfigOut(t, "/", "dump", "Dir::Etc")
	if rc != 0 || !strings.Contains(out, "Dir::Etc::Sourceparts \"sources.list.d\";\n") || strings.Contains(out, "APT::") {
		t.Fatalf("rc %d out\n%s", rc, out)
	}
}

func TestAptConfigQuotesForEval(t *testing.T) {
	sh, err := exec.LookPath("sh")
	if err != nil {
		t.Skip("no sh")
	}
	out, _ := aptConfigOut(t, "/", "-o", "X::Y=a'b c", "shell", "V", "X::Y")
	got, err := exec.Command(sh, "-c", "eval \"$1\"; printf %s \"$V\"", "sh", out).Output()
	if err != nil || string(got) != "a'b c" {
		t.Fatalf("eval of %q gave %q, %v", out, got, err)
	}
}
