import gzip
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
DESK = os.path.join(REPO, "desktop", "rootfs")
RUST = os.path.join(REPO, "src", "rust")
STORE_PKG = os.path.join(DESK, "usr", "lib", "kwick", "store", "kwick-store-pkg")
STORE_QML = os.path.join(DESK, "usr", "share", "kwick", "store")
NIX_PINS = os.path.join(REPO, "config", "nix.env")
VENDOR = os.path.join(REPO, "config", "vendor")
SETTINGS_SRC = os.path.join(REPO, "src", "kwick-settings")
POSIX = os.name == "posix"
ROOT = POSIX and os.geteuid() == 0
ARCH = os.uname().machine if POSIX else "x86_64"
NBSP = "\u00a0"


def rust_bin(crate):
    cands = []
    if os.environ.get("KWICK_RUST_BIN_DIR"):
        cands.append(os.path.join(os.environ["KWICK_RUST_BIN_DIR"], crate))
    for triple in ("riscv64gc-unknown-linux-gnu" if ARCH == "riscv64" else ARCH + "-unknown-linux-gnu", ""):
        cands.append(os.path.join(RUST, crate, "target", triple, "release", crate))
    for c in cands:
        if POSIX and os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    return None


BACKEND = rust_bin("kwick-store-backend")
NIX_INDEX = rust_bin("kwick-nix-index")
BACKEND_SRC = os.path.join(RUST, "kwick-store-backend", "src", "main.rs")
BUILT = "needs the Rust store backend built (scripts/build-rust.sh or cargo build --release in src/rust/kwick-store-backend)"


def lf(path):
    with open(path, encoding="utf-8") as f:
        return f.read().replace("\r\n", "\n")


def nix_index_name():
    pins = dict(l.split("=", 1) for l in lf(NIX_PINS).split("\n") if "=" in l and not l.lstrip().startswith("#"))
    return "index-%s-x86_64-linux" % pins.get("NIXPKGS_BRANCH", "nixos-26.05").strip().strip("\"'")


def write(path, text, mode=0o644):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    os.chmod(path, mode)


APPSTREAM = """<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flathub">
<component type="desktop-application"><id>org.gnome.Calculator</id><name>Calculator</name><summary>Perform arithmetic and scientific calculations</summary><description><p>Calculator solves maths problems.</p></description>
<categories><category>Utility</category><category>Calculator</category></categories><keywords><keyword>maths</keyword></keywords>
<bundle type="flatpak" runtime="org.gnome.Platform/{a}/49">app/org.gnome.Calculator/{a}/stable</bundle><launchable type="desktop-id">org.gnome.Calculator.desktop</launchable>
<releases><release version="49.1" timestamp="{now}"/></releases><screenshots><screenshot type="default"><image type="source">https://example.org/calc.png</image></screenshot></screenshots>
<custom><value key="flathub::verification::verified">true</value></custom></component>
<component type="desktop-application"><id>com.daidouji.oneko</id><name>Oneko</name><summary>A cat chases your cursor</summary><description><p>Neko.</p></description>
<categories><category>Game</category><category>Amusement</category></categories>
<bundle type="flatpak" runtime="org.freedesktop.Platform/{a}/25.08">app/com.daidouji.oneko/{a}/stable</bundle><launchable type="desktop-id">com.daidouji.oneko.desktop</launchable>
<releases><release version="4.2" timestamp="1700000000"/></releases></component>
<component type="desktop-application"><id>com.google.Chrome</id><name>Google Chrome</name><summary>The browser from Google</summary><description><p>Chrome.</p></description>
<categories><category>Network</category><category>WebBrowser</category></categories>
<bundle type="flatpak" runtime="org.freedesktop.Platform/{a}/25.08">app/com.google.Chrome/{a}/stable</bundle><launchable type="desktop-id">com.google.Chrome.desktop</launchable></component>
<component type="desktop-application"><id>org.mozilla.firefox</id><name>Firefox</name><summary>Fast, private web browser</summary><description><p>Firefox.</p></description>
<categories><category>Network</category><category>WebBrowser</category></categories>
<bundle type="flatpak" runtime="org.freedesktop.Platform/{a}/25.08">app/org.mozilla.firefox/{a}/stable</bundle><launchable type="desktop-id">org.mozilla.firefox.desktop</launchable></component>
</components>
"""

DEP11 = """File: DEP-11
Version: '1.0'
Origin: debian-trixie-main
MediaBaseUrl: https://appstream.debian.org/media/trixie
---
Type: desktop-application
ID: galculator.desktop
Package: galculator
Name:
  C: Galculator
Summary:
  C: Scientific calculator
Description:
  C: >-
    <p>A GTK calculator with RPN.</p>
Categories:
- Utility
- Calculator
Icon:
  stock: galculator
Launchable:
  desktop-id:
  - galculator.desktop
---
Type: desktop-application
ID: firefox-esr.desktop
Package: firefox-esr
Name:
  C: Firefox ESR
Summary:
  C: Mozilla Firefox web browser, Extended Support Release
Categories:
- Network
- WebBrowser
Launchable:
  desktop-id:
  - firefox-esr.desktop
"""

PKGS = "\n".join("\t".join(r) for r in [
    ("firefox-esr", "1.1", "web", "200000", "70000000", "https://mozilla.org", "security", "Mozilla Firefox web browser, Extended Support Release"),
    ("galculator", "2.1.4-2", "math", "900", "300000", "http://galculator.mnim.org", "debian", "GTK 3 based scientific calculator"),
    ("htop", "3.4.1-5", "utils", "400", "170000", "https://htop.dev", "debian", "interactive processes viewer"),
    ("kwick-desktop", "0.7.7", "metapackages", "1", "1000", "", "kwickos", "KwickOS desktop"),
]) + "\n"

STATUS = """Package: firefox-esr
Status: install ok installed
Version: 1.0
Installed-Size: 200000

Package: kwick-desktop
Status: install ok installed
Version: 0.7.7
Installed-Size: 1
Depends: firefox-esr

"""

FLATPAK = r"""#!/bin/sh
F=${FAKE:?}
L="$HOME/.local/share/flatpak"
mkdir -p "$L"
echo "flatpak $*" >> "$F/calls"
last=
for a; do last=$a; done
id=${last#app/}
id=${id%%/*}
case $1 in
list)
	case "$*" in *--system*) [ -f "$F/flatpaks" ] && cat "$F/flatpaks" ;; esac
	exit 0 ;;
remotes) echo flathub; exit 0 ;;
remote-ls)
	for a in org.gnome.Calculator com.daidouji.oneko com.google.Chrome org.mozilla.firefox; do
		printf 'app/%s/%s/stable\t%s\t77.1\302\240kB\t1.1\302\240MB\torg.freedesktop.Platform/%s/25.08\n' "$a" "$ARCH" "${FAKE_FP_VER:-4.2}" "$ARCH"
	done
	exit 0 ;;
remote-info)
	case "$*" in
	*--show-metadata*) printf '[Application]\nname=%s\n\n[Context]\nshared=network;ipc;\nsockets=wayland;fallback-x11;pulseaudio;\nfilesystems=xdg-download;\n' "$id" ;;
	*) printf '        ID: %s\n   Version: 4.2\n  Download: 77.1\302\240kB\n Installed: 1.1\302\240MB\n' "$id" ;;
	esac
	exit 0 ;;
install|update|uninstall)
	if [ -n "${FAKE_FAIL:-}" ]; then echo "error: Unable to load summary from remote flathub: While fetching https://dl.flathub.org/repo/summary.idx: [6] Could not resolve hostname"; exit 1; fi
	[ "$1" = uninstall ] && [ "$last" = --unused ] && exit 0
	touch "$F/flatpaks"
	grep -v "^$id	" "$F/flatpaks" > "$F/flatpaks.new"
	ver=4.2
	[ "$1" = update ] && ver=4.3
	echo "Installing 1/1… 100%"
	[ "$1" = uninstall ] || printf '%s\t%s\tstable\tflathub\t1.1\302\240MB\n' "$id" "$ver" >> "$F/flatpaks.new"
	mv "$F/flatpaks.new" "$F/flatpaks"
	touch "$L/.changed"
	exit 0 ;;
run) echo "run $*" >> "$F/launched"; exit 0 ;;
esac
exit 0
"""

APT = r"""#!/bin/sh
S=${KWICK_DPKG_DIR:?}/status
echo "apt-get $*" >> "${FAKE:?}/calls"
if [ -n "${FAKE_FAIL:-}" ]; then echo "Get:1 http://deb.debian.org/debian trixie/main $ARCH thing"; echo "E: failed to fetch http://deb.debian.org/debian/pool/main/g/x.deb: dial tcp: lookup deb.debian.org: Temporary failure in name resolution"; exit 100; fi
if [ -n "${FAKE_DISK:-}" ]; then echo "E: failed to fetch http://deb.debian.org/x.deb: write /var/cache/apt/archives/partial/x.deb: no space left on device"; exit 100; fi
sim= mode= pkgs=
for a; do case $a in -s) sim=1 ;; install|remove|update) mode=$a ;; -*) ;; *) pkgs="$pkgs $a" ;; esac; done
del() { awk -v p="$1" 'BEGIN { RS = ""; ORS = "\n\n" } { split($0, l, "\n"); if (l[1] != "Package: " p) print }' "$S" > "$S.new"; mv "$S.new" "$S"; }
for p in $pkgs; do
	case $mode in
	install)
		[ -n "$sim" ] && continue
		ver=${FAKE_VER:-2.1.4-2}
		echo "Upgrading: 0, Installing: 1, Removing: 0"
		echo "Get:1 http://deb.debian.org/debian trixie/main $ARCH $p $ver [100 kB]"
		echo "Unpacking $p ($ver) ..."
		echo "Setting up $p ($ver) ..."
		del "$p"
		printf 'Package: %s\nStatus: install ok installed\nVersion: %s\nInstalled-Size: 100\n\n' "$p" "$ver" >> "$S" ;;
	remove)
		if [ -n "$sim" ]; then echo "Remv $p [1]"; [ "$p" = firefox-esr ] && echo "Remv kwick-desktop [0.7.7]"; continue; fi
		echo "Removing $p ..."
		del "$p" ;;
	esac
done
exit 0
"""

VENDOR_TOOL = r"""#!/bin/sh
S=${KWICK_DPKG_DIR:?}/status
echo "kwick-vendor $*" >> "${FAKE:?}/calls"
src=${KWICK_VENDOR_SOURCES:?}/kwick-vendor-$2.sources
del() { awk -v p="$1" 'BEGIN { RS = ""; ORS = "\n\n" } { split($0, l, "\n"); if (l[1] != "Package: " p) print }' "$S" > "$S.new"; mv "$S.new" "$S"; }
[ "$2" = tailscale ] || { echo "kwick-vendor: unknown app $2" >&2; exit 1; }
case $1 in
install|update)
	if [ -n "${FAKE_FAIL:-}" ]; then echo "E: failed to fetch https://pkgs.tailscale.com/stable/debian/dists/trixie/InRelease: dial tcp: lookup pkgs.tailscale.com: no such host"; echo "kwick-vendor: apt-get update failed" >&2; exit 1; fi
	printf 'Types: deb\nURIs: https://pkgs.tailscale.com/stable/debian\n' > "$src"
	ver=1.104.6
	[ "$1" = update ] && ver=1.104.7
	echo "Setting up tailscale ($ver) ..."
	del tailscale
	printf 'Package: tailscale\nStatus: install ok installed\nVersion: %s\nInstalled-Size: 30000\n\n' "$ver" >> "$S" ;;
remove)
	echo "Removing tailscale ..."
	del tailscale
	[ "${3:-}" = --keep-repo ] || rm -f "$src" ;;
esac
"""

NIX_TOOL = r"""#!/bin/sh
M="$HOME/.nix-profile/manifest.json"
echo "kwick-nix $*" >> "${FAKE:?}/calls"
case $1 in
status) echo '{"enabled":true,"supported":true,"cache":true,"branch":"nixos-26.05","version":"2.36.0","index":{"path":"x"}}' ;;
install|remove|upgrade)
	mkdir -p "$HOME/.nix-profile"
	[ -f "$M" ] || echo '{"version":3,"elements":{}}' > "$M"
	python3 -I - "$1" "${2:-}" "$M" <<'EOF'
import json, sys
act, attr, path = sys.argv[1:4]
m = json.load(open(path))
els = m["elements"]
if act == "install":
    els[attr] = {"active": True, "attrPath": "legacyPackages.x86_64-linux." + attr, "originalUrl": "flake:nixpkgs", "storePaths": ["/nix/store/0c3ys7q7mzq0ip6n0zs6qrwxn5z0r0zl-%s-2.12.1" % attr]}
elif act == "remove":
    els.pop(attr, None)
else:
    for k, e in els.items():
        e["storePaths"] = [p.replace("2.12.1", "2.12.2") for p in e["storePaths"]]
open(path + ".new", "w").write(json.dumps(m))
import os
os.replace(path + ".new", path)
EOF
	echo "[100%] done" ;;
esac
"""

AGENTS = r"""#!/bin/sh
case "$*" in
"list --json") echo '{"modules":[{"id":"claude-code","title":"Claude Code","description":"Coding agent in the terminal","state":"no"}]}' ;;
"inference models --json") echo '{"models":[{"id":"qwen3:4b","title":"Qwen3 4B","quant":"Q4_K_M","size":2500000000,"license":"apache-2.0","fit":{"verdict":"gpu","need_mb":3000,"budget_mb":8000},"installed":false}]}' ;;
*) echo '{}' ;;
esac
"""

ARCH_TOOL = r"""#!/bin/sh
case $1 in
status) echo '{"enabled":true,"supported":true,"version":"2026.11"}' ;;
search) case "$*" in *--aur*) echo '{"results":[{"name":"yay","version":"12.5","repo":"aur","description":"AUR helper","votes":2500}]}' ;; *) echo '{"results":[{"name":"htop","version":"3.4.1","repo":"extra","description":"Interactive process viewer"}]}' ;; esac ;;
info) printf '%s\n' '{"package":{"Name":"yay","Version":"12.5","Description":"AUR helper","URL":"https://github.com/Jguer/yay"},"commit":"0123456789abcdef","pkgbuild":"pkgname=yay\nbuild() { make; }","risk":"low"}' ;;
list) echo '{"packages":[]}' ;;
upgrade) echo '{"updates":[]}' ;;
esac
"""


class World:
    def __init__(self, tmp):
        self.tmp = tmp
        self.home = os.path.join(tmp, "home")
        self.cache = os.path.join(self.home, ".cache", "kwick", "store")
        self.bin = os.path.join(tmp, "bin")
        self.fake = os.path.join(tmp, "fake")
        self.dpkg = os.path.join(tmp, "dpkg")
        self.state = os.path.join(tmp, "state")
        self.update = os.path.join(tmp, "update")
        self.sources = os.path.join(tmp, "sources")
        self.nixcache = os.path.join(tmp, "nixcache")
        for d in (self.cache, self.bin, self.fake, os.path.join(self.dpkg, "info"), self.state, self.update, self.sources, self.nixcache):
            os.makedirs(d, exist_ok=True)
        as_dir = os.path.join(self.home, ".local", "share", "flatpak", "appstream", "flathub", ARCH, "active")
        os.makedirs(as_dir, exist_ok=True)
        with gzip.open(os.path.join(as_dir, "appstream.xml.gz"), "wt", encoding="utf-8") as f:
            f.write(APPSTREAM.replace("{a}", ARCH).replace("{now}", str(int(time.time()) - 86400)))
        os.makedirs(os.path.join(self.cache, "dep11"), exist_ok=True)
        with gzip.open(os.path.join(self.cache, "dep11", "trixie_main.yml.gz"), "wt", encoding="utf-8") as f:
            f.write(DEP11)
        write(os.path.join(self.cache, "pkgs.tsv"), PKGS)
        write(os.path.join(self.dpkg, "status"), STATUS)
        write(os.path.join(self.update, "updates"), "system\tfirefox-esr\t1.0\t1.1\t70000000\t-\t1\n")
        write(os.path.join(self.tmp, "summaries", "flathub.idx"), "idx")
        write(os.path.join(self.tmp, "nixbin"), "")
        for name, text in (("flatpak", FLATPAK), ("apt-get", APT), ("kwick-vendor", VENDOR_TOOL), ("kwick-nix", NIX_TOOL), ("kwick-agents", AGENTS), ("kwick-arch", ARCH_TOOL)):
            write(os.path.join(self.bin, name), text, 0o755)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("KWICK_", "XDG_"))}
        self.env.update({
            "HOME": self.home, "FAKE": self.fake, "ARCH": ARCH, "LANG": "C.UTF-8",
            "PATH": self.bin + ":/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin",
            "KWICK_STORE_PATH": self.bin + ":/usr/bin:/bin",
            "KWICK_STORE_DATA": STORE_QML, "KWICK_STORE_STATE": self.state, "KWICK_UPDATE_DIR": self.update,
            "KWICK_DPKG_DIR": self.dpkg, "KWICK_VENDOR_DIR": VENDOR, "KWICK_VENDOR_SOURCES": self.sources,
            "KWICK_FLATPAK_SUMMARIES": os.path.join(self.tmp, "summaries"),
            "KWICK_NIX_INDEX_BIN": NIX_INDEX or BACKEND, "KWICK_NIX_BIN": os.path.join(self.tmp, "nixbin"), "KWICK_NIX_CACHE": self.nixcache,
            "KWICK_NIX_PINS": NIX_PINS, "KWICK_NIX_CONF": os.path.join(self.tmp, "none"), "KWICK_NIX_MACHINE": "x86_64",
        })
        name = nix_index_name()
        rows = [
            ("hello", "hello", "2.12.2", "Program that produces a familiar, friendly greeting", "https://www.gnu.org/software/hello/", "GPL-3.0-or-later", "", "hello"),
            ("galculator", "galculator", "2.1.4", "GTK 3 based scientific calculator", "http://galculator.mnim.org", "GPL-2.0-or-later", "", "galculator"),
            ("ripgrep", "ripgrep", "14.1.1", "Utility that combines the usability of The Silver Searcher with the raw speed of grep", "https://github.com/BurntSushi/ripgrep", "MIT", "", "rg"),
        ]
        write(os.path.join(self.nixcache, name + ".tsv"), "".join("\t".join(r) + "\n" for r in sorted(rows)))
        write(os.path.join(self.nixcache, name + ".meta"), json.dumps({"branch": "nixos-26.05", "system": "x86_64-linux", "revision": "local", "built": int(time.time()), "count": len(rows)}))

    def cli(self, *args, extra=None):
        env = dict(self.env, **(extra or {}))
        p = subprocess.run([BACKEND] + list(args), env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=120, stdin=subprocess.DEVNULL)
        try:
            return json.loads(p.stdout)
        except ValueError:
            raise AssertionError("backend %s printed %r (stderr %r)" % (args, p.stdout[:300], p.stderr[-300:]))

    def pkg(self, *args, extra=None):
        path = os.path.join(self.tmp, "kwick-store-pkg")
        if not os.path.exists(path):
            text = lf(STORE_PKG).replace("PATH=/usr/local/sbin:", "PATH=%s:/usr/local/sbin:" % self.bin, 1)
            write(path, text, 0o755)
        env = dict(self.env, **(extra or {}))
        return subprocess.run(["sh", path] + list(args), env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=120, stdin=subprocess.DEVNULL)


class Server:
    def __init__(self, world):
        self.p = subprocess.Popen([BACKEND, "serve"], env=world.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.seq = 0
        self.seen = {}
        self.lock = threading.Lock()

    def send(self, obj):
        self.p.stdin.write((json.dumps(obj) + "\n").encode())
        self.p.stdin.flush()

    def reply(self, rid, timeout=60):
        end = time.time() + timeout
        while rid not in self.seen:
            if time.time() > end:
                raise AssertionError("no reply for %s" % rid)
            line = self.p.stdout.readline()
            if not line:
                raise AssertionError("the server exited")
            j = json.loads(line)
            self.seen[j.get("id")] = j
        return self.seen.pop(rid)

    def call(self, cmd, *args, **kw):
        self.seq += 1
        req = {"id": self.seq, "cmd": cmd, "args": list(args)}
        req.update(kw)
        self.send(req)
        return self.reply(self.seq)

    def out(self, cmd, *args):
        j = self.call(cmd, *args)
        self.assert_ok(j)
        return j["out"]

    @staticmethod
    def assert_ok(j):
        if j.get("rc") != 0 or not isinstance(j.get("out"), dict) or j["out"].get("error"):
            raise AssertionError("bad reply %r" % (j,))

    def close(self):
        try:
            self.p.stdin.close()
        except OSError:
            pass
        try:
            return self.p.wait(10)
        finally:
            self.p.stdout.close()


@unittest.skipUnless(POSIX and shutil.which("sh") and shutil.which("awk"), "needs a POSIX shell")
@unittest.skipUnless(BACKEND, BUILT)
class StoreEndToEnd(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.w = World(self.tmp)
        r = self.w.cli("index")
        self.assertEqual(r, {"ok": True})
        self.s = Server(self.w)
        self.addCleanup(self.s.close)

    def keys(self, d, field="items"):
        return [i["key"] for i in d.get(field, [])]

    def test_every_page_answers_from_the_warm_backend(self):
        s = self.s
        self.assertTrue(s.out("ping")["ok"])
        home = s.out("home")
        self.assertIn("flathub:org.gnome.Calculator", [f["key"] for f in home["featured"]] + [i["key"] for sec in home["sections"] for i in sec["items"]])
        self.assertTrue(any(c["count"] > 0 for c in home["categories"]))
        src = s.out("sources")
        self.assertTrue(src["flathub"]["catalog"])
        self.assertTrue(src["nix"]["enabled"])
        self.assertTrue(src["arch"]["enabled"])
        self.assertTrue(src["agents"]["installed"])
        self.assertTrue(src["vendor"]["installed"])
        for cat in ("create", "work", "play", "develop"):
            self.assertIn("items", s.out("browse", cat))
        self.assertIn("flathub:com.daidouji.oneko", self.keys(s.out("browse", "play")))
        self.assertIn("vendor:tailscale", self.keys(s.out("browse", "vendor")))
        r = s.out("search", "calculator")
        self.assertIn("flathub:org.gnome.Calculator", self.keys(r))
        self.assertIn("apt:galculator.desktop", self.keys(r) + [a.get("key") for i in r["items"] for a in (i.get("alt") or {}).values()])
        self.assertTrue(s.out("search", "a")["items"])
        self.assertEqual(s.out("search", "zzqxv")["items"], [])
        self.assertIn("apt:htop", self.keys(s.out("search", "htop"), "packages"))
        self.assertIn("nix:ripgrep", self.keys(s.out("search", "ripgrep"), "packages"))
        self.assertEqual(self.keys(s.out("search", "claude"), "agents"), ["agent:claude-code"])
        arch = s.out("search-arch", "htop")
        self.assertEqual(self.keys(arch), ["arch:htop"])
        self.assertEqual(self.keys(s.out("search-arch", "yay", "--aur")), ["aur:yay"])
        fp = s.out("app", "flathub:org.gnome.Calculator")
        self.assertEqual((fp["installed"], fp["remoteVer"], fp["download"], fp["installedSize"]), (False, "4.2", "77.1 kB", "1.1 MB"))
        self.assertEqual(fp["desc"], "<p>Calculator solves maths problems.</p>")
        self.assertEqual(fp["shots"][0]["full"], "https://example.org/calc.png")
        self.assertTrue(fp["verified"])
        self.assertNotIn(NBSP, fp["download"])
        self.assertEqual({p["id"] for p in fp["permissions"]}, {"network", "files", "display", "audio"})
        deb = s.out("app", "apt:galculator.desktop")
        self.assertEqual((deb["installed"], deb["pkg"], deb["remoteVer"], deb["download"]), (False, "galculator", "2.1.4-2", "300 KB"))
        plain = s.out("app", "apt:htop")
        self.assertEqual((plain["name"], plain["remoteVer"]), ("htop", "3.4.1-5"))
        nix = s.out("app", "nix:hello")
        self.assertEqual((nix["installed"], nix["remoteVer"]), (False, "2.12.2"))
        v = s.out("app", "vendor:tailscale")
        self.assertEqual((v["installed"], v["repoOn"], v["vendor"]), (False, False, "Tailscale"))
        self.assertEqual(s.out("app", "agent:claude-code")["name"], "Claude Code")
        self.assertEqual(s.out("app", "model:qwen3:4b")["name"], "Qwen3 4B")
        aur = s.out("app", "aur:yay")
        self.assertIn("pkgname=yay", aur["pkgbuild"])
        self.assertIn("error", s.call("app", "nix:../../etc")["out"])
        self.assertIn("error", s.call("app", "flathub:org.example.Missing")["out"])
        upd = s.out("updates")
        self.assertEqual([a["key"] for a in upd["apps"]], ["apt:firefox-esr.desktop"])
        self.assertTrue(upd["apps"][0]["security"])
        inst = s.out("installed")
        self.assertIsInstance(inst["items"], list)
        self.assertEqual(s.out("job"), {"running": False})
        self.assertRegex(s.out("state")["stamp"], r"^[0-9a-f]{16}$")
        self.assertIn("layout", s.out("appearance"))

    def test_warm_answers_match_the_command_line(self):
        for args in (("home",), ("search", "calculator"), ("browse", "create"), ("app", "flathub:com.daidouji.oneko"), ("app", "apt:galculator.desktop"), ("app", "nix:hello"), ("app", "vendor:tailscale"), ("updates",), ("sources",)):
            warm = self.s.out(*args)
            cold = self.w.cli(*args)
            self.assertEqual(json.dumps(warm, sort_keys=True), json.dumps(cold, sort_keys=True), args)

    def test_requests_that_are_not_pages_are_refused(self):
        for cmd, args in (("userjob", ["nix", "install", "hello"]), ("refresh", []), ("appstream", []), ("serve", []), ("index", ["--rebuild"]), ("nope", [])):
            j = self.s.call(cmd, *args)
            self.assertEqual(j["rc"], 2, cmd)
            self.assertIn("unknown command", j["out"]["error"])
        self.s.p.stdin.write(b"not json\n[1,2]\n")
        self.s.p.stdin.flush()
        self.assertTrue(self.s.out("ping")["ok"])
        self.assertFalse(os.path.exists(os.path.join(self.w.fake, "calls")) and "kwick-nix install" in lf(os.path.join(self.w.fake, "calls")))

    def test_ui_cache_is_written_for_startup_pages(self):
        j = self.s.call("home", save=True)
        Server.assert_ok(j)
        path = os.path.join(self.w.cache, "ui-home.json")
        for _ in range(50):
            if os.path.exists(path):
                break
            time.sleep(0.05)
        with open(path, encoding="utf-8") as f:
            self.assertEqual(json.load(f)["count"], j["out"]["count"])
        Server.assert_ok(self.s.call("search", "calc", save=True))
        self.assertFalse(os.path.exists(os.path.join(self.w.cache, "ui-search.json")))

    def test_the_server_exits_when_the_store_closes(self):
        self.assertTrue(self.s.out("ping")["ok"])
        self.assertEqual(self.s.close(), 0)

    def test_outside_changes_reach_the_warm_backend(self):
        s = self.s
        st0 = s.out("state")["stamp"]
        self.assertFalse(s.out("app", "apt:galculator.desktop")["installed"])
        subprocess.run([os.path.join(self.w.bin, "apt-get"), "install", "-y", "galculator"], env=self.w.env, stdout=subprocess.DEVNULL, check=True)
        self.assertTrue(s.out("app", "apt:galculator.desktop")["installed"])
        st1 = s.out("state")["stamp"]
        self.assertNotEqual(st0, st1)
        self.assertTrue(any(i.get("installed") for i in s.out("search", "galculator")["items"]))
        subprocess.run([os.path.join(self.w.bin, "flatpak"), "install", "-y", "flathub", "app/com.daidouji.oneko//stable"], env=self.w.env, stdout=subprocess.DEVNULL, check=True)
        self.assertTrue(s.out("app", "flathub:com.daidouji.oneko")["installed"])
        self.assertIn("flathub:com.daidouji.oneko", self.keys(s.out("installed")))
        self.assertNotEqual(st1, s.out("state")["stamp"])
        subprocess.run([os.path.join(self.w.bin, "kwick-nix"), "install", "hello"], env=self.w.env, stdout=subprocess.DEVNULL, check=True)
        self.assertTrue(s.out("app", "nix:hello")["installed"])
        self.assertIn("nix:hello", self.keys(s.out("installed")))
        subprocess.run([os.path.join(self.w.bin, "apt-get"), "remove", "-y", "galculator"], env=self.w.env, stdout=subprocess.DEVNULL, check=True)
        self.assertFalse(s.out("app", "apt:galculator.desktop")["installed"])
        write(os.path.join(self.w.update, "updates"), "")
        self.assertEqual(s.out("updates")["apps"], [])

    def test_updates_skip_apps_that_are_no_longer_installed(self):
        s, w = self.s, self.w
        write(os.path.join(w.update, "updates"), "apps\tcom.daidouji.oneko\t4.1\t4.2\t1000\tOneko\t0\nsystem\tgalculator\t2.1.3\t2.1.4-2\t300000\t-\t0\nsystem\tfirefox-esr\t1.0\t1.1\t70000000\t-\t1\n")
        u = s.out("updates")
        self.assertEqual([a["key"] for a in u["apps"]], ["apt:firefox-esr.desktop"])
        self.assertIsNone(s.out("app", "flathub:com.daidouji.oneko")["update"])
        self.assertIsNone(s.out("app", "apt:galculator.desktop")["update"])
        subprocess.run([os.path.join(w.bin, "flatpak"), "install", "-y", "flathub", "app/com.daidouji.oneko//stable"], env=w.env, stdout=subprocess.DEVNULL, check=True)
        subprocess.run([os.path.join(w.bin, "apt-get"), "install", "-y", "galculator"], env=w.env, stdout=subprocess.DEVNULL, check=True)
        u = s.out("updates")
        self.assertEqual(sorted(a["key"] for a in u["apps"]), ["apt:firefox-esr.desktop", "apt:galculator.desktop", "flathub:com.daidouji.oneko"])
        self.assertEqual(s.out("app", "flathub:com.daidouji.oneko")["update"]["to"], "4.2")
        self.assertEqual(s.out("app", "apt:galculator.desktop")["update"]["to"], "2.1.4-2")

    def test_a_rebuilt_catalog_reaches_the_warm_backend(self):
        s = self.s
        self.assertEqual(s.out("search", "zebra")["items"], [])
        p = os.path.join(self.w.home, ".local", "share", "flatpak", "appstream", "flathub", ARCH, "active", "appstream.xml.gz")
        with gzip.open(p, "wt", encoding="utf-8") as f:
            f.write(APPSTREAM.replace("{a}", ARCH).replace("{now}", "1700000000").replace("Oneko", "Zebra Oneko"))
        self.assertEqual(self.w.cli("index"), {"ok": True})
        self.assertIn("flathub:com.daidouji.oneko", self.keys(s.out("search", "zebra")))

    def test_store_pkg_installs_updates_and_removes_from_each_source(self):
        if not ROOT:
            self.skipTest("kwick-store-pkg runs as root")
        s, w = self.s, self.w
        for args, key, field in (
                (("install", "apt", "galculator"), "apt:galculator.desktop", None),
                (("install", "flatpak", "flathub", "com.daidouji.oneko"), "flathub:com.daidouji.oneko", None),
                (("install", "vendor", "tailscale"), "vendor:tailscale", "repoOn")):
            r = w.pkg(*args)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            a = s.out("app", key)
            self.assertTrue(a["installed"], key)
            if field:
                self.assertTrue(a[field])
            self.assertFalse(os.path.exists(os.path.join(w.state, "job")))
            self.assertTrue(lf(os.path.join(w.state, "result")).startswith("install 0 "))
        self.assertEqual(s.out("app", "vendor:tailscale")["installedVer"], "1.104.6")
        self.assertEqual(w.pkg("update", "vendor", "tailscale").returncode, 0)
        self.assertEqual(s.out("app", "vendor:tailscale")["installedVer"], "1.104.7")
        self.assertEqual(w.pkg("update", "flatpak", "com.daidouji.oneko").returncode, 0)
        self.assertEqual(s.out("app", "flathub:com.daidouji.oneko")["installedVer"], "4.3")
        self.assertEqual(w.pkg("update", "apt", "firefox-esr").returncode, 0)
        self.assertIn("apt-get install -y --only-upgrade firefox-esr", lf(os.path.join(w.fake, "calls")))
        for args, key in ((("remove", "apt", "galculator"), "apt:galculator.desktop"), (("remove", "flatpak", "com.daidouji.oneko"), "flathub:com.daidouji.oneko"), (("remove", "vendor", "tailscale"), "vendor:tailscale")):
            r = w.pkg(*args)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertFalse(s.out("app", key)["installed"], key)
        self.assertFalse(s.out("app", "vendor:tailscale")["repoOn"])
        r = w.pkg("remove", "apt", "firefox-esr")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("would also remove kwick-desktop", r.stderr)
        r = w.pkg("remove", "apt", "kwick-desktop")
        self.assertIn("part of KwickOS", r.stderr)

    def test_store_pkg_failures_say_what_went_wrong(self):
        if not ROOT:
            self.skipTest("kwick-store-pkg runs as root")
        w = self.w
        for args in (("install", "apt", "galculator"), ("install", "flatpak", "flathub", "com.daidouji.oneko"), ("install", "vendor", "tailscale")):
            r = w.pkg(*args, extra={"FAKE_FAIL": "1"})
            self.assertEqual(r.returncode, 1, args)
            self.assertEqual(r.stdout.strip(), "could not reach the download server; check the internet connection", args)
            self.assertFalse(os.path.exists(os.path.join(w.state, "job")))
            self.assertFalse(os.path.exists(os.path.join(w.state, "progress")))
            self.assertTrue(lf(os.path.join(w.state, "result")).startswith("install 1 "))
        r = w.pkg("install", "apt", "galculator", extra={"FAKE_DISK": "1"})
        self.assertEqual((r.returncode, r.stdout.strip()), (1, "there is not enough free disk space"))
        self.assertFalse(self.s.out("app", "apt:galculator.desktop")["installed"])
        for bad in (("install", "apt", "a;b"), ("install", "flatpak", "flathub", "../x"), ("install", "vendor", "Chrome"), ("remove", "apt")):
            self.assertNotEqual(w.pkg(*bad).returncode, 0, bad)

    def test_store_pkg_refuses_a_second_install_at_the_same_time(self):
        if not ROOT or not shutil.which("flock"):
            self.skipTest("needs root and flock")
        lock = os.path.join(self.w.state, "lock")
        holder = subprocess.Popen([sys.executable, "-c", "import fcntl,sys,time; f=open(sys.argv[1],'w'); fcntl.flock(f, fcntl.LOCK_EX); time.sleep(30)", lock])
        self.addCleanup(holder.kill)
        for _ in range(100):
            if os.path.exists(lock):
                break
            time.sleep(0.05)
        time.sleep(0.2)
        r = self.w.pkg("install", "apt", "galculator")
        self.assertEqual(r.returncode, 1)
        self.assertIn("another install is running", r.stderr)
        holder.kill()
        holder.wait()
        r = self.w.pkg("install", "apt", "galculator")
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_store_pkg_lock_is_not_inherited_by_what_it_starts(self):
        text = lf(STORE_PKG)
        self.assertIn('"$@" </dev/null 8>&- 2>&1', text)
        self.assertIn("flock -n 8", text)
        self.assertIn("Waiting for another installer to finish", text)

    def test_nix_user_jobs_install_and_remove(self):
        r = self.w.cli("userjob", "nix", "install", "hello")
        self.assertTrue(r["ok"], r)
        self.assertTrue(self.s.out("app", "nix:hello")["installed"])
        r = self.w.cli("userjob", "nix", "remove", "hello")
        self.assertTrue(r["ok"], r)
        self.assertFalse(self.s.out("app", "nix:hello")["installed"])
        self.assertFalse(self.w.cli("userjob", "nix", "install", "a;b")["ok"])

    def test_the_index_is_reused_while_its_inputs_are_unchanged(self):
        meta = os.path.join(self.w.cache, "index-6.json.meta")
        with open(meta, encoding="utf-8") as f:
            built = json.load(f)["built"]
        before = os.stat(os.path.join(self.w.cache, "index-6.json")).st_mtime_ns
        time.sleep(1.1)
        self.assertEqual(self.w.cli("index"), {"ok": True})
        with open(meta, encoding="utf-8") as f:
            self.assertEqual(json.load(f)["built"], built)
        self.assertEqual(os.stat(os.path.join(self.w.cache, "index-6.json")).st_mtime_ns, before)

    def test_a_cancelled_request_answers_cancelled(self):
        s = self.s
        j = s.call("ping", cancel=True)
        self.assertEqual((j["id"], j["rc"]), (s.seq, 0))
        j = s.call("search", "a", cancel=True)
        self.assertEqual(j, {"id": s.seq, "cancelled": True})
        j = s.call("search", "a")
        Server.assert_ok(j)
        self.assertTrue(j["out"]["items"])

    def test_a_newer_request_in_the_same_group_wins(self):
        s = self.s
        s.send({"id": 100, "cmd": "search", "args": ["a"], "group": "search"})
        s.send({"id": 101, "cmd": "search", "args": ["calculator"], "group": "search"})
        s.send({"id": 102, "cmd": "cancel", "group": "nothing"})
        last = s.reply(101)
        Server.assert_ok(last)
        self.assertIn("flathub:org.gnome.Calculator", self.keys(last["out"]))
        first = s.reply(100)
        self.assertTrue(first.get("cancelled") or first.get("rc") == 0, first)

    def test_invalidate_drops_cached_answers(self):
        s = self.s
        self.assertTrue(s.out("invalidate")["ok"])
        self.assertTrue(s.out("invalidate", "dpkg", "catalog")["ok"])
        self.assertGreater(s.out("home")["count"], 0)

    def test_flatpak_table_is_read_once_and_kept_on_disk(self):
        w = self.w
        for _ in range(2):
            fp = w.cli("app", "flathub:com.daidouji.oneko")
            self.assertEqual((fp["remoteVer"], fp["download"], fp["installedSize"]), ("4.2", "77.1 kB", "1.1 MB"))
        calls = lf(os.path.join(w.fake, "calls"))
        self.assertEqual(calls.count("flatpak remote-ls"), 1, calls)
        self.assertIn("--cached", calls)
        with open(os.path.join(w.cache, "flatpak-flathub.json"), encoding="utf-8") as f:
            table = json.load(f)
        row = table["refs"]["app/com.daidouji.oneko/%s/stable" % ARCH]
        self.assertEqual(row, {"version": "4.2", "download": "77.1 kB", "installed": "1.1 MB", "runtime": "org.freedesktop.Platform/%s/25.08" % ARCH})
        self.assertIsInstance(table["key"], list)

    def test_unknown_and_broken_input_on_the_command_line(self):
        p = subprocess.run([BACKEND], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=self.w.env)
        self.assertEqual(p.returncode, 2)
        self.assertIn("usage: backend {app|appearance|appstream|browse|home|index|installed|job|launch|refresh|search|search-arch|serve|sources|state|updates|userjob}", p.stderr)
        self.assertEqual(self.w.cli("app", "flathub:org.example.Missing"), {"error": "not found: flathub:org.example.Missing"})
        self.assertEqual(self.w.cli("app", "vendor:Bad_Name"), {"error": "invalid app name"})
        self.assertEqual(self.w.cli("userjob", "flatpak"), {"ok": False, "error": "usage: userjob arch|flatpak ACTION [NAME] [flags]"})
        self.assertEqual(self.w.cli("userjob", "arch", "install", "../x"), {"ok": False, "error": "invalid name"})

    def test_job_reports_the_newest_result(self):
        w = self.w
        os.makedirs(os.path.join(w.cache, "job"), exist_ok=True)
        write(os.path.join(w.state, "result"), "install 0 100 apt:galculator Done\n")
        write(os.path.join(w.cache, "job", "result"), "remove 1 200 nix:hello kwick-nix: it broke\n")
        self.assertEqual(self.s.out("job"), {"running": False, "result": {"kind": "remove", "rc": 1, "time": 200, "target": "nix:hello", "message": "kwick-nix: it broke"}})
        write(os.path.join(w.state, "job"), "%d install apt:galculator 123\n" % os.getpid())
        write(os.path.join(w.state, "progress"), "40\tUnpacking galculator\n")
        j = self.s.out("job")
        self.assertEqual((j["running"], j["kind"], j["target"], j["since"], j["progress"], j["message"]), (True, "install", "apt:galculator", 123, 40, "Unpacking galculator"))


class Wiring(unittest.TestCase):
    def test_store_talks_to_one_warm_backend(self):
        store = lf(os.path.join(STORE_QML, "Store.qml"))
        served = json.loads(re.search(r"readonly property var served: (\[[^\]]*\])", store).group(1))
        be = lf(BACKEND_SRC)
        backend = re.findall(r'"([a-z-]+)"', re.search(r"^pub const SERVED: \[&str; \d+\] = \[([^\]]*)\]", be, re.M).group(1))
        self.assertEqual(sorted(served), sorted(backend))
        for cmd in ("userjob", "refresh", "appstream", "index", "serve"):
            self.assertNotIn(cmd, served)
        self.assertIn('s.worker.start(s.bin, ["serve"])', store)
        self.assertIn("KwickWorkers.create()", store)
        self.assertIn("s.cli(left[id].args, left[id].cb, left[id].save)", store, "requests in flight when the backend dies are retried")
        self.assertIn('s.call("state"', store)
        self.assertIn("signal resync()", store)
        main = lf(os.path.join(STORE_QML, "Main.qml"))
        self.assertIn('Store.call(name, cb, "", true)', main)
        self.assertIn('}, "search")', main)
        self.assertIn("function onResync()", main)
        self.assertIn("function onResync() { page.load(true) }", lf(os.path.join(STORE_QML, "AppPage.qml")))

    def test_split_matches_the_shell_quoting_used_by_q(self):
        store = lf(os.path.join(STORE_QML, "Store.qml"))
        self.assertIn('''return "'" + String(x).replace(/'/g, "'\\\\''") + "'"''', store)

    def test_single_user_nix_installs_without_build_users(self):
        s = lf(os.path.join(REPO, "rootfs", "usr", "bin", "kwick-nix"))
        self.assertIn('[ "$single" = 1 ] && bug=', s)
        self.assertEqual(s.count('nix-env" --option build-users-group "$bug" -p "$NIXDIR/var/nix/profiles/default"'), 2)

    def test_app_host_offers_workers(self):
        main = lf(os.path.join(SETTINGS_SRC, "main.cpp"))
        self.assertIn('setContextProperty(QStringLiteral("KwickWorkers"), &workers)', main)
        self.assertIn("worker.cpp", lf(os.path.join(SETTINGS_SRC, "CMakeLists.txt")))
        w = lf(os.path.join(SETTINGS_SRC, "worker.cpp"))
        self.assertIn("closeWriteChannel", w)
        self.assertIn("QQmlEngine::CppOwnership", w)


if __name__ == "__main__":
    unittest.main()
