import gzip
import importlib.machinery
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from test_kwick_store import APPSTREAM, BACKEND, NIX_INDEX, World

REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
DESK = os.path.join(REPO, "desktop", "rootfs")
BASE = os.path.join(REPO, "rootfs")
KWICK_NIX = os.path.join(BASE, "usr", "bin", "kwick-nix")
KWICK_UPDATE = os.path.join(BASE, "usr", "sbin", "kwick-update")
STORE_PKG = os.path.join(DESK, "usr", "lib", "kwick", "store", "kwick-store-pkg")
STORE_QML = os.path.join(DESK, "usr", "share", "kwick", "store")
PINS = os.path.join(REPO, "config", "nix.env")
VERIFY = os.path.join(REPO, "scripts", "nix-tarball-verify.py")
SECWATCH = os.path.join(REPO, "scripts", "secwatch.sh")
POSIX = os.name == "posix"
ROOT_USER = POSIX and os.geteuid() == 0
HASH = "a" * 32
FIELDS = ("attr", "pname", "version", "description", "homepage", "license", "flags", "main")
INDEX_BUILT = "needs the Rust kwick-nix-index built (scripts/build-rust.sh or cargo build --release in src/rust/kwick-nix-index)"
STORE_BUILT = "needs the Rust store backend and kwick-nix-index built"


def load(name, path):
    loader = importlib.machinery.SourceFileLoader(name, path)
    spec = importlib.util.spec_from_loader(name, loader)
    mod = importlib.util.module_from_spec(spec)
    loader.exec_module(mod)
    return mod


def lf(path):
    with open(path, encoding="utf-8") as f:
        return f.read().replace("\r\n", "\n")


def rb(path):
    with open(path, "rb") as f:
        return f.read()


def brotli_stored(data):
    out = bytearray()
    state = [0, 0]

    def put(v, bits):
        state[0] |= v << state[1]
        state[1] += bits
        while state[1] >= 8:
            out.append(state[0] & 0xff)
            state[0] >>= 8
            state[1] -= 8

    def pad():
        if state[1]:
            put(0, 8 - state[1])

    put(0, 1)
    for i in range(0, len(data), 65536):
        chunk = data[i:i + 65536]
        put(0, 1)
        put(0, 2)
        put(len(chunk) - 1, 16)
        put(1, 1)
        pad()
        out.extend(chunk)
    put(1, 1)
    put(1, 1)
    pad()
    return bytes(out)


def pkg(pname, version, desc, plats=None, **meta):
    m = {"description": desc, "license": {"spdxId": "MIT", "free": True}, "homepage": "https://example.org/" + pname}
    if plats is not None:
        m["platforms"] = plats
    m.update(meta)
    return {"name": pname + "-" + version, "pname": pname, "version": version, "system": "x86_64-linux", "meta": m}


FIXTURE = {
    "packages": {
        "hello": pkg("hello", "2.12.3", "Program that produces a familiar, friendly greeting", ["x86_64-linux", "aarch64-linux"], mainProgram="hello"),
        "gimp": pkg("gimp", "3.0.6", "GNU Image Manipulation Program \u00e9diteur"),
        "kdePackages.kate": pkg("kate", "26.04.3", "Advanced text editor"),
        "vscode": pkg("vscode", "1.106.2", "Code editor", license={"shortName": "unfree", "free": False}),
        "oldssl": pkg("oldssl", "1.0", "Old TLS library", knownVulnerabilities=["CVE-1"]),
        "broken-thing": pkg("broken-thing", "1", "Does not build", broken=True),
        "armonly": pkg("armonly", "1", "Only on ARM", ["aarch64-linux"]),
        "bad attr": pkg("bad", "1", "Invalid attribute name"),
        "ripgrep": pkg("ripgrep", "15.1.0", "Fast grep", mainProgram="rg"),
    },
    "version": 2,
}


def manifest(home, elements):
    d = os.path.join(home, ".nix-profile")
    os.makedirs(d, exist_ok=True)
    with open(os.path.join(d, "manifest.json"), "w", encoding="utf-8") as f:
        json.dump({"version": 3, "elements": elements}, f)
    return os.path.join(d, "manifest.json")


def element(attr, version, url="flake:nixpkgs"):
    pname = attr.split(".")[-1]
    return {"active": True, "attrPath": "legacyPackages.x86_64-linux." + attr, "originalUrl": url, "outputs": None, "priority": 5, "storePaths": ["/nix/store/%s-%s-%s" % (HASH, pname, version)]}


@unittest.skipUnless(NIX_INDEX, INDEX_BUILT)
class NixEnv(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.home = os.path.join(self.tmp, "home")
        self.cache = os.path.join(self.tmp, "cache")
        os.makedirs(self.home)
        self.fixture = os.path.join(self.tmp, "packages.json")
        with open(self.fixture, "w", encoding="utf-8") as f:
            json.dump(FIXTURE, f)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("KWICK_", "XDG_"))}
        self.env.update({"KWICK_NIX_MACHINE": "x86_64", "HOME": self.home, "XDG_CACHE_HOME": os.path.join(self.home, ".cache"), "XDG_STATE_HOME": os.path.join(self.home, ".local/state"),
                         "KWICK_NIX_CACHE": self.cache, "KWICK_NIX_PINS": PINS, "KWICK_NIX_CONF": os.path.join(self.tmp, "none.conf")})

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def ix(self, *args, inp=None, **extra):
        return subprocess.run([NIX_INDEX] + list(args), env=dict(self.env, **extra), input=inp, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=120)

    def jx(self, *args, **extra):
        p = self.ix(*args, **extra)
        try:
            return json.loads(p.stdout)
        except ValueError:
            raise AssertionError("kwick-nix-index %s printed %r (stderr %r)" % (args, p.stdout[:300], p.stderr[-300:]))

    def build(self, src=None, **extra):
        r = self.jx("build", "--from", src or self.fixture, **extra)
        self.assertTrue(r["ok"], r)
        return r

    @staticmethod
    def rows(path):
        return {p[0]: dict(zip(FIELDS, p)) for p in (l.split("\t") for l in lf(path).splitlines()) if len(p) >= len(FIELDS)}

    def attrs(self, *args):
        return [r["attr"] for r in self.jx("search", *args, "--json")["results"]]


class IndexTests(NixEnv):
    def test_build_filters_and_flags(self):
        r = self.build()
        self.assertEqual(os.path.basename(r["path"]), "index-nixos-26.05-x86_64-linux.tsv")
        self.assertTrue(r["changed"])
        rows = self.rows(r["path"])
        self.assertEqual(sorted(rows), ["gimp", "hello", "kdePackages.kate", "oldssl", "ripgrep", "vscode"])
        self.assertEqual(list(rows), sorted(rows, key=str.lower))
        self.assertEqual(rows["vscode"]["flags"], "u")
        self.assertEqual(rows["oldssl"]["flags"], "i")
        self.assertEqual(rows["kdePackages.kate"]["pname"], "kate")
        self.assertEqual(rows["hello"]["main"], "hello")
        self.assertIn("\u00e9diteur", rows["gimp"]["description"])
        with open(r["path"][:-4] + ".meta", encoding="utf-8") as f:
            meta = json.load(f)
        self.assertEqual((meta["branch"], meta["system"], meta["count"], meta["revision"]), ("nixos-26.05", "x86_64-linux", 6, "local"))
        p = self.jx("path")
        self.assertEqual((p["path"], p["count"], p["system"]), (r["path"], 6, "x86_64-linux"))

    def test_platform_filter_for_arm(self):
        r = self.build(KWICK_NIX_MACHINE="aarch64")
        self.assertIn("armonly", self.rows(r["path"]))
        self.assertTrue(r["path"].endswith("aarch64-linux.tsv"))

    def test_brotli_compressed_index(self):
        br = os.path.join(self.tmp, "packages.json.br")
        with open(br, "wb") as f:
            f.write(brotli_stored(rb(self.fixture)))
        r = self.build(br)
        self.assertEqual(r["count"], 6)
        self.assertTrue(os.path.exists(br))

    def test_a_broken_index_is_reported(self):
        bad = os.path.join(self.tmp, "bad.json")
        with open(bad, "w") as f:
            f.write(json.dumps(FIXTURE)[:200])
        p = self.ix("build", "--from", bad)
        self.assertEqual(p.returncode, 1)
        self.assertIn("truncated", json.loads(p.stdout)["error"])
        with open(bad, "w") as f:
            f.write('{"packages": {}}')
        self.assertEqual(self.jx("build", "--from", bad), {"ok": False, "error": "the nixpkgs index looks empty"})

    def test_search_ranks_exact_names_first(self):
        self.build()
        self.assertEqual(self.attrs("grep")[0], "ripgrep")
        self.assertEqual(self.attrs("hello"), ["hello"])
        self.assertEqual(self.jx("search", "--json"), {"query": "", "results": [], "indexed": True})
        self.assertEqual(self.attrs("kate")[0], "kdePackages.kate")
        self.assertEqual(self.ix("search", "grep").stdout, "ripgrep (15.1.0)  Fast grep\n")

    def test_search_by_byte_scan(self):
        r = self.build()
        self.assertEqual(self.attrs("fast", "GREP"), ["ripgrep"])
        self.assertEqual(sorted(self.attrs("editor")), ["kdePackages.kate", "vscode"])
        self.assertEqual(self.attrs("editor", "--limit", "1"), ["vscode"])
        self.assertEqual(self.jx("info", "gimp")["version"], "3.0.6")
        p = self.ix("info", "nope")
        self.assertEqual((p.returncode, json.loads(p.stdout)), (1, {"error": "not in the index: nope"}))
        with open(r["path"], "a", encoding="utf-8") as f:
            f.write("zzz\tzzz\t1\tNew\t\t\t\t\n")
        self.assertEqual(self.jx("info", "zzz")["version"], "1")

    def test_profile_reports_updates_and_foreign_flakes(self):
        self.build()
        manifest(self.home, {"hello": element("hello", "2.12.2"), "kate": element("kdePackages.kate", "26.04.3"), "tool": element("tool", "0.1", "github:someone/tool")})
        prof = {e["attr"]: e for e in self.jx("profile")["elements"]}
        self.assertEqual(prof["hello"]["version"], "2.12.2")
        self.assertEqual(prof["hello"]["update"], "2.12.3")
        self.assertNotIn("update", prof["kdePackages.kate"])
        self.assertEqual(prof["tool"]["version"], "0.1")
        self.assertNotIn("latest", prof["tool"])
        self.assertEqual([e["attr"] for e in self.jx("updates")["updates"]], ["hello"])
        p = self.ix("element", "kdePackages.kate")
        self.assertEqual((p.returncode, p.stdout), (0, "kate\n"))
        p = self.ix("element", "missing")
        self.assertEqual((p.returncode, p.stdout), (1, ""))

    def test_profile_never_offers_a_downgrade(self):
        self.build()
        manifest(self.home, {"hello": element("hello", "2.13.0")})
        self.assertNotIn("update", self.jx("profile")["elements"][0])

    def test_manifest_version_2_list(self):
        self.build()
        d = os.path.join(self.home, ".nix-profile")
        os.makedirs(d)
        with open(os.path.join(d, "manifest.json"), "w") as f:
            json.dump({"version": 2, "elements": [element("hello", "2.12.2")]}, f)
        els = self.jx("profile")["elements"]
        self.assertEqual((els[0]["name"], els[0]["attr"]), ("hello", "hello"))

    def test_tsv_for_kwick_update(self):
        self.build()
        manifest(self.home, {"hello": element("hello", "2.12.2"), "oldssl": element("oldssl", "0.9")})
        passwd = os.path.join(self.tmp, "passwd")
        with open(passwd, "w") as f:
            f.write("svc:x:100:100::%s:/bin/sh\nalice:x:1000:1000::%s:/bin/sh\n" % (self.home, self.home))
        rows = [l.split("\t") for l in self.ix("tsv", KWICK_NIX_PASSWD=passwd).stdout.splitlines()]
        self.assertEqual(len(rows), 2)
        by = {r[1]: r for r in rows}
        self.assertEqual(by["hello"][:5], ["nix", "hello", "2.12.2", "2.12.3", "0"])
        self.assertIn("(alice)", by["hello"][5])
        self.assertEqual(by["oldssl"][6], "1")
        self.assertTrue(all(len(r) == 7 for r in rows))

    @unittest.skipUnless(shutil.which("curl") or shutil.which("wget"), "needs curl or wget")
    def test_channel_download_and_unchanged_revision(self):
        chan = os.path.join(self.tmp, "channels", "nixos-26.05")
        os.makedirs(chan)
        with open(os.path.join(chan, "packages.json.br"), "wb") as f:
            f.write(brotli_stored(rb(self.fixture)))
        with open(os.path.join(chan, "git-revision"), "w") as f:
            f.write("b" * 40 + "\n")
        url = "file://" + os.path.join(self.tmp, "channels")
        r = self.jx("build", KWICK_NIX_CHANNELS=url)
        self.assertTrue(r["ok"] and r["changed"], r)
        self.assertEqual(r["revision"], "b" * 40)
        r2 = self.jx("build", KWICK_NIX_CHANNELS=url)
        self.assertFalse(r2["changed"])
        self.assertFalse(os.path.exists(os.path.join(self.cache, "packages.json.br")))
        self.assertFalse(self.jx("build", "--if-stale", "3600", KWICK_NIX_CHANNELS="file:///nonexistent")["changed"])

    def test_progress_filter(self):
        lines = [
            '@nix {"action":"start","id":1,"type":108,"text":"copying 3 paths"}',
            '@nix {"action":"start","id":2,"type":100,"text":"copying path hello"}',
            '@nix {"action":"result","id":2,"type":105,"fields":[50,100,1,0]}',
            '@nix {"action":"msg","level":0,"msg":"error: \\u001b[31;1mboom\\u001b[0m"}',
            '@nix {"action":"msg","level":3,"msg":"chatter"}',
            "plain line",
        ]
        text = self.ix("progress", inp="".join(l + "\n" for l in lines)).stdout
        self.assertIn("[0%] copying 3 paths", text)
        self.assertIn("[50%] Downloading", text)
        self.assertIn("error: boom", text)
        self.assertNotIn("chatter", text)
        self.assertIn("plain line", text)

    def test_cli_info_and_invalid_attr(self):
        self.build()
        p = self.ix("info", "ripgrep")
        self.assertEqual((p.returncode, json.loads(p.stdout)["main"]), (0, "rg"))
        p = self.ix("info", "nixpkgs#x")
        self.assertEqual(p.returncode, 1)
        self.assertIn("invalid", json.loads(p.stdout)["error"])
        self.assertEqual(self.ix().returncode, 2)
        self.assertEqual(self.ix("nope").returncode, 2)


@unittest.skipUnless(POSIX and shutil.which("sh") and shutil.which("python3"), "needs a POSIX shell")
class CliTests(NixEnv):
    def setUp(self):
        super().setUp()
        self.build()
        self.nixdir = os.path.join(self.tmp, "nix")
        b = os.path.join(self.nixdir, "var/nix/profiles/default/bin")
        os.makedirs(b)
        self.log = os.path.join(self.tmp, "nix.log")
        self.pinned_nix = dict(l.split("=", 1) for l in lf(PINS).splitlines() if "=" in l)["NIX_VERSION"]
        with open(os.path.join(b, "nix"), "w") as f:
            f.write('#!/bin/sh\necho "UNFREE=${NIXPKGS_ALLOW_UNFREE:-} $*" >> "$KWICK_TEST_LOG"\n[ "$1" = --version ] && echo "nix (Nix) %s"\nexit 0\n' % self.pinned_nix)
        os.chmod(os.path.join(b, "nix"), 0o755)
        self.etc = os.path.join(self.tmp, "etc-nix")
        os.makedirs(self.etc)
        open(os.path.join(self.etc, "nix.conf"), "w").close()
        self.passwd = os.path.join(self.tmp, "passwd")
        with open(self.passwd, "w") as f:
            f.write("alice:x:1000:1000::%s:/bin/sh\n" % self.home)
        self.cli = os.path.join(self.tmp, "kwick-nix")
        with open(self.cli, "w") as f:
            f.write(lf(KWICK_NIX))
        os.chmod(self.cli, 0o755)
        self.cenv = dict(self.env, KWICK_NIX_DIR=self.nixdir, KWICK_NIX_ETC=self.etc, KWICK_NIX_STATE=os.path.join(self.tmp, "state"), KWICK_NIX_CACHE=self.cache, KWICK_NIX_PINS=PINS, KWICK_NIX_CONF=os.path.join(self.tmp, "none"), KWICK_NIX_INDEX_BIN=NIX_INDEX, KWICK_NIX_PASSWD=self.passwd, KWICK_NIX_GROUP=os.path.join(self.tmp, "group"), KWICK_TEST_LOG=self.log, HOME=self.home)

    def run_cli(self, *args):
        return subprocess.run(["sh", self.cli] + list(args), env=self.cenv, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, stdin=subprocess.DEVNULL)

    def calls(self):
        try:
            return [l for l in lf(self.log).splitlines() if "--help" not in l and "--version" not in l]
        except OSError:
            return []

    def test_status_json(self):
        p = self.run_cli("status", "--json")
        self.assertEqual(p.returncode, 0, p.stderr)
        d = json.loads(p.stdout)
        self.assertTrue(d["enabled"])
        self.assertEqual(d["version"], self.pinned_nix)
        self.assertEqual(d["pinned"], self.pinned_nix)
        self.assertFalse(d["update"])
        self.assertEqual(d["branch"], "nixos-26.05")
        self.assertEqual(d["index"]["count"], 6)

    def test_install_remove_upgrade(self):
        manifest(self.home, {"kate": element("kdePackages.kate", "26.04.3")})
        self.assertEqual(self.run_cli("install", "hello").returncode, 0)
        self.assertEqual(self.run_cli("install", "vscode", "--unfree").returncode, 0)
        self.assertEqual(self.run_cli("remove", "kdePackages.kate").returncode, 0)
        self.assertEqual(self.run_cli("upgrade").returncode, 0)
        self.assertEqual(self.calls(), [
            "UNFREE= profile add nixpkgs#hello",
            "UNFREE=1 profile add --impure nixpkgs#vscode",
            "UNFREE= profile remove kate",
            "UNFREE=1 profile upgrade --all --impure",
        ])

    def test_rejects_flake_references_and_shell_text(self):
        for bad in ("github:evil/x#y", "nixpkgs#hello", "a;b", "$(id)", "*"):
            p = self.run_cli("install", bad)
            self.assertEqual(p.returncode, 2, bad)
        self.assertEqual(self.calls(), [])

    def test_off_and_unsupported(self):
        shutil.rmtree(self.nixdir)
        p = self.run_cli("install", "hello")
        self.assertEqual(p.returncode, 6)
        self.assertIn("Nix is off", p.stderr)
        d = json.loads(self.run_cli("status", "--json").stdout)
        self.assertFalse(d["enabled"])

    def test_list_json_and_search(self):
        manifest(self.home, {"hello": element("hello", "2.12.2")})
        d = json.loads(self.run_cli("list", "--json").stdout)
        self.assertEqual(d["elements"][0]["update"], "2.12.3")
        d = json.loads(self.run_cli("search", "grep", "--json").stdout)
        self.assertEqual(d["results"][0]["attr"], "ripgrep")

    @unittest.skipUnless(ROOT_USER, "needs root")
    def test_disable_needs_confirmation_then_cleans_up(self):
        manifest(self.home, {"hello": element("hello", "2.12.2")})
        os.makedirs(os.path.join(self.home, ".local/state/nix/profiles"))
        open(os.path.join(self.home, "keep.txt"), "w").close()
        p = self.run_cli("disable")
        self.assertEqual(p.returncode, 3)
        self.assertTrue(os.path.isdir(self.nixdir))
        p = self.run_cli("disable", "--yes")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertFalse(os.path.exists(self.nixdir))
        self.assertFalse(os.path.exists(self.etc))
        self.assertFalse(os.path.exists(self.cache))
        self.assertFalse(os.path.exists(os.path.join(self.home, ".local/state/nix")))
        self.assertTrue(os.path.exists(os.path.join(self.home, "keep.txt")))

    @unittest.skipUnless(ROOT_USER, "needs root")
    def test_kwick_update_upgrades_nix(self):
        var = os.path.join(self.tmp, "update")
        fake = os.path.join(self.tmp, "fake-kwick-nix")
        with open(fake, "w") as f:
            f.write('#!/bin/sh\necho "$*" >> "$KWICK_TEST_LOG"\n[ "$1" = _tsv ] && printf \'nix\\thello\\t2.12.2\\t2.12.3\\t0\\tgreeting (alice)\\t0\\n\'\nexit 0\n')
        os.chmod(fake, 0o755)
        upd = os.path.join(self.tmp, "kwick-update")
        with open(upd, "w") as f:
            f.write(lf(KWICK_UPDATE))
        env = dict(self.cenv, KWICK_UPDATE_DIR=var, KWICK_UPDATE_CONF=os.path.join(self.tmp, "none"), KWICK_CRONTAB=os.path.join(self.tmp, "crontab"), KWICK_NIX_CLI=fake, KWICK_NIX_BIN=os.path.join(self.nixdir, "var/nix/profiles/default/bin/nix"), KWICK_KSTATE=os.path.join(self.tmp, "kstate"), KWICK_KEEPFLAG=os.path.join(self.tmp, "keep"))
        p = subprocess.run(["sh", upd, "upgrade", "nix", "--quiet"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, stdin=subprocess.DEVNULL, timeout=300)
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        self.assertIn("upgrade --all-users", lf(self.log))
        p = subprocess.run(["sh", upd, "status", "--json"], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=120)
        d = json.loads(p.stdout)
        self.assertTrue(d["nix"]["enabled"])
        self.assertIn({"kind": "nix", "name": "hello", "from": "2.12.2", "to": "2.12.3", "size": 0, "summary": "greeting (alice)", "security": False}, d["updates"])


GIMP_AS = """<component type="desktop-application"><id>org.gimp.GIMP</id><name>GIMP</name><summary>Create images and edit photographs</summary><description><p>GIMP.</p></description>
<categories><category>Graphics</category></categories><bundle type="flatpak" runtime="org.gnome.Platform/{a}/49">app/org.gimp.GIMP/{a}/stable</bundle><launchable type="desktop-id">org.gimp.GIMP.desktop</launchable></component>
</components>"""

GIMP_DEP11 = """File: DEP-11
Version: '1.0'
Origin: debian-trixie-main
---
Type: desktop-application
ID: org.gimp.GIMP
Package: gimp
Name:
  C: GIMP
Summary:
  C: Image editor
Icon:
  stock: gimp
Launchable:
  desktop-id:
  - org.gimp.GIMP.desktop
---
Type: desktop-application
ID: org.kde.kate
Package: kate
Name:
  C: Kate
Summary:
  C: Text editor
Launchable:
  desktop-id:
  - org.kde.kate.desktop
---
Type: desktop-application
ID: org.example.None
Package: nothing-in-nix
Name:
  C: None
"""


@unittest.skipUnless(POSIX and shutil.which("sh") and shutil.which("awk"), "needs a POSIX shell")
@unittest.skipUnless(BACKEND and NIX_INDEX, STORE_BUILT)
class StoreTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.w = w = World(self.tmp)
        self.home = w.home
        fixture = os.path.join(self.tmp, "packages.json")
        with open(fixture, "w", encoding="utf-8") as f:
            json.dump(FIXTURE, f)
        p = subprocess.run([NIX_INDEX, "build", "--from", fixture], env=w.env, stdout=subprocess.PIPE, text=True)
        self.assertTrue(json.loads(p.stdout)["ok"], p.stdout)
        arch = os.uname().machine
        as_path = os.path.join(w.home, ".local", "share", "flatpak", "appstream", "flathub", arch, "active", "appstream.xml.gz")
        with gzip.open(as_path, "wt", encoding="utf-8") as f:
            f.write(APPSTREAM.replace("{a}", arch).replace("{now}", "1700000000").replace("</components>", GIMP_AS.replace("{a}", arch)))
        with gzip.open(os.path.join(w.cache, "dep11", "trixie_extra.yml.gz"), "wt", encoding="utf-8") as f:
            f.write(GIMP_DEP11)
        self.assertEqual(w.cli("index", "--rebuild"), {"ok": True})

    def fake_nix(self, text):
        path = os.path.join(self.w.bin, "kwick-nix")
        with open(path, "w") as f:
            f.write(text)
        os.chmod(path, 0o755)
        return path

    def test_twins_group_with_their_apps(self):
        r = self.w.cli("search", "gimp")
        o = r["items"][0]
        self.assertEqual(o["key"], "flathub:org.gimp.GIMP")
        self.assertEqual(o["srcs"], ["flathub", "apt", "nix"])
        self.assertEqual((o["alt"]["nix"]["pkg"], o["alt"]["nix"]["key"]), ("gimp", "nix:gimp"))
        self.assertEqual(len(r["items"]), 1)
        self.assertNotIn("nix:gimp", [p["key"] for p in r["packages"]])
        kate = self.w.cli("search", "kate")["items"][0]
        self.assertEqual((kate["key"], kate["alt"]["nix"]["pkg"]), ("apt:org.kde.kate", "kdePackages.kate"))
        twin = self.w.cli("app", "nix:gimp")
        self.assertEqual((twin["name"], twin["remoteVer"], twin["icon"]), ("GIMP", "3.0.6", "theme:gimp"))
        self.assertIn("apt", [x["src"] for x in twin["alts"]])

    def test_installed_state_comes_from_the_profile(self):
        manifest(self.home, {"gimp": element("gimp", "3.0.5")})
        self.assertTrue(self.w.cli("app", "nix:gimp")["installed"])
        self.assertTrue(self.w.cli("search", "gimp")["items"][0]["installed"])

    def test_search_lists_plain_nix_packages_without_twins(self):
        plain = [p for p in self.w.cli("search", "grep")["packages"] if p["src"] == "nix"]
        self.assertEqual(plain[0]["key"], "nix:ripgrep")
        self.assertTrue(plain[0]["plain"])
        self.assertTrue([p for p in self.w.cli("search", "vscode")["packages"] if p["key"] == "nix:vscode"][0]["unfree"])

    def test_app_page(self):
        manifest(self.home, {"hello": element("hello", "2.12.2")})
        hello, code, ssl = (self.w.cli("app", k) for k in ("nix:hello", "nix:vscode", "nix:oldssl"))
        self.assertEqual((hello["installedVer"], hello["remoteVer"]), ("2.12.2", "2.12.3"))
        self.assertEqual(hello["update"], {"from": "2.12.2", "to": "2.12.3"})
        self.assertEqual(hello["security"]["level"], "ok")
        self.assertEqual(hello["repo"], "nixos-26.05")
        self.assertEqual(hello["main"], "hello")
        self.assertTrue(code["unfree"])
        self.assertEqual(code["security"]["level"], "info")
        self.assertEqual(ssl["security"]["level"], "bad")
        self.assertIn("error", self.w.cli("app", "nix:github:x"))
        self.assertEqual(self.w.cli("app", "nix:nope"), {"error": "not found: nix:nope"})

    def test_no_cache_on_riscv_is_explained(self):
        self.fake_nix("#!/bin/sh\n[ \"$1\" = status ] && echo '{\"enabled\":true,\"supported\":true,\"cache\":false,\"branch\":\"nixos-26.05\",\"index\":{}}'\nexit 0\n")
        self.assertIn("RISC-V", self.w.cli("app", "nix:ripgrep")["security"]["text"])
        src = self.w.cli("sources")["nix"]
        self.assertFalse(src["cache"])
        self.assertFalse(src["indexed"])

    def test_updates_and_installed(self):
        manifest(self.home, {"hello": element("hello", "2.12.2"), "gimp": element("gimp", "3.0.6")})
        upd = self.w.cli("updates")
        self.assertEqual([(u["key"], u["from"], u["to"]) for u in upd["nix"]], [("nix:hello", "2.12.2", "2.12.3")])
        keys = {i["key"]: i for i in self.w.cli("installed")["items"]}
        self.assertEqual(keys["nix:gimp"]["name"], "GIMP")
        self.assertTrue(keys["nix:hello"]["update"])
        self.assertFalse(keys["nix:gimp"]["update"])

    def test_list_rows_have_no_dangling_separator(self):
        for page in ("ListPage.qml", "InstalledPage.qml", "UpdatesPage.qml"):
            self.assertNotIn('package  ·  " : "', lf(os.path.join(STORE_QML, page)))
            self.assertNotIn('(modelData.size ? "  ·  "', lf(os.path.join(STORE_QML, page)))

    def test_userjob_validates_names(self):
        out = [self.w.cli("userjob", *a) for a in (("nix", "install", "github:evil/x"), ("nix", "enable"), ("nix", "install", "a", "b"))]
        self.assertTrue(all(o["ok"] is False for o in out))
        self.assertEqual(out[0]["error"], "invalid name")
        self.assertEqual(out[1]["error"], "unsupported")

    def test_userjob_runs_kwick_nix_with_progress(self):
        self.fake_nix('#!/bin/sh\necho "$*" > "%s/args"\necho "[40%%] copying path"\necho "Installed $2"\n' % self.tmp)
        out = self.w.cli("userjob", "nix", "install", "vscode", "--unfree")
        self.assertTrue(out["ok"], out)
        self.assertEqual(out, {"ok": True, "rc": 0, "message": "Done"})
        self.assertEqual(lf(os.path.join(self.tmp, "args")).split(), ["install", "vscode", "--progress", "--unfree"])
        job = os.path.join(self.w.cache, "job")
        res = lf(os.path.join(job, "result")).split()
        self.assertEqual(res[:2] + res[3:4], ["install", "0", "nix:vscode"])
        self.assertIn("[40%] copying path", lf(os.path.join(job, "log")))
        self.assertFalse(os.path.exists(os.path.join(job, "job")))
        self.fake_nix('#!/bin/sh\necho "kwick-nix: no space left"\nexit 5\n')
        out = self.w.cli("userjob", "nix", "remove", "vscode")
        self.assertEqual(out, {"ok": False, "rc": 5, "message": "kwick-nix: no space left"})
        self.assertTrue(lf(os.path.join(job, "result")).startswith("remove 5 "))
        self.assertTrue(lf(os.path.join(job, "result")).rstrip("\n").endswith(" nix:vscode no space left"))

    def test_sources_and_qml_wiring(self):
        src = self.w.cli("sources")["nix"]
        self.assertTrue(src["enabled"] and src["installed"] and src["indexed"])
        self.assertEqual(self.w.cli("sources", extra={"KWICK_STORE_PATH": "/usr/bin:/bin"})["nix"], {"installed": False, "available": False})
        store = lf(os.path.join(STORE_QML, "Store.qml"))
        self.assertIn('userjob nix install', store)
        self.assertIn('" enable nix"', store.replace("(o.kind === \"remove\" ? \"disable\" : \"enable\") + \" nix\"", '" enable nix"'))
        self.assertIn("__nix__", store)
        self.assertIn('nix: "Nix"', lf(os.path.join(STORE_QML, "Look.qml")))
        self.assertIn("Store.nixEnable()", lf(os.path.join(STORE_QML, "HomePage.qml")))
        self.assertIn("page.nix", lf(os.path.join(STORE_QML, "UpdatesPage.qml")))
        for page in ("ListPage.qml", "InstalledPage.qml"):
            self.assertIn('"apt", "nix", "arch"', lf(os.path.join(STORE_QML, page)))
        pkgsh = lf(STORE_PKG)
        self.assertIn("enable:nix | disable:nix)", pkgsh)
        self.assertIn("disable --yes", pkgsh)

    def test_kwick_nix_calls_the_index_directly(self):
        s = lf(KWICK_NIX)
        self.assertNotIn('python3 -I "$INDEX"', s)
        self.assertIn('"$INDEX" progress', s)


class PackagingTests(unittest.TestCase):
    def test_units_and_profile(self):
        units = os.path.join(BASE, "usr", "lib", "systemd", "system")
        d = lf(os.path.join(units, "nix-daemon.service"))
        self.assertIn("ExecStart=/nix/var/nix/profiles/default/bin/nix-daemon --daemon", d)
        self.assertIn("ConditionPathExists=/nix/var/nix/profiles/default/bin/nix-daemon", d)
        self.assertIn("WantedBy=multi-user.target", d)
        for t in ("kwick-nix-gc", "kwick-nix-index"):
            self.assertIn("WantedBy=timers.target", lf(os.path.join(units, t + ".timer")))
            self.assertIn("Type=oneshot", lf(os.path.join(units, t + ".service")))
        prof = lf(os.path.join(BASE, "etc", "profile.d", "40-kwick-nix.sh"))
        self.assertIn('"$HOME/.nix-profile/share"', prof)
        plasma = lf(os.path.join(DESK, "etc", "xdg", "plasma-workspace", "env", "30-kwick-nix.sh"))
        self.assertIn(".nix-profile/share", plasma)

    @unittest.skipUnless(POSIX and shutil.which("sh"), "needs a POSIX shell")
    def test_profile_snippet_is_idempotent(self):
        prof = os.path.join(BASE, "etc", "profile.d", "40-kwick-nix.sh")
        script = 'd=$1; shift; for i in 1 2; do . "$d"; done; printf "%s\\n%s\\n" "$PATH" "$XDG_DATA_DIRS"'
        with tempfile.TemporaryDirectory() as t:
            with open(os.path.join(t, "p.sh"), "w") as f:
                f.write(lf(prof).replace("/nix/var/nix/profiles/default", t + "/nix"))
            os.makedirs(os.path.join(t, "nix"))
            p = subprocess.run(["sh", "-c", script, "sh", os.path.join(t, "p.sh")], env={"HOME": "/home/u", "PATH": "/usr/bin:/bin"}, stdout=subprocess.PIPE, text=True)
        path, data = p.stdout.splitlines()
        self.assertEqual(path, "/home/u/.nix-profile/bin:/usr/bin:/bin:%s/nix/bin" % t)
        self.assertEqual(data, "/usr/local/share:/usr/share:/home/u/.nix-profile/share:%s/nix/share" % t)

    def test_pins(self):
        env = dict(l.split("=", 1) for l in lf(PINS).split("\n") if "=" in l)
        self.assertRegex(env["NIX_VERSION"], r"^\d+\.\d+\.\d+$")
        for k in ("NIX_SHA256_AMD64", "NIX_SHA256_ARM64", "NIX_SHA256_RISCV64"):
            self.assertRegex(env[k], r"^[0-9a-f]{64}$")
        self.assertEqual(env["NIX_CACHE_KEY"], "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=")
        comps = lf(os.path.join(REPO, "config", "secwatch", "components.tsv"))
        rows = [l.split("\t") for l in comps.split("\n") if l.startswith("nix")]
        self.assertEqual(sorted(r[0] for r in rows), ["nixamd64", "nixarm64", "nixriscv64"])
        self.assertTrue(all(len(r) == 13 and r[8] == "nixcache" for r in rows))
        signers = lf(os.path.join(REPO, "config", "secwatch", "signers.tsv"))
        self.assertIn("nix\tnixcache\t" + env["NIX_CACHE_KEY"], signers)


class VerifyTests(unittest.TestCase):
    def setUp(self):
        self.v = load("nix_tarball_verify", VERIFY)

    def test_nix32(self):
        import hashlib
        self.assertEqual(self.v.nix32(hashlib.sha256(b"").digest()), "0mdqa9w1p6cmli6976v4wi0sw9r4p5prkj7lzfd1877wk11c9c73")

    def test_nar_parser(self):
        def s(b):
            return len(b).to_bytes(8, "little") + b + b"\0" * ((8 - len(b) % 8) % 8)
        data = b"tarball bytes"
        nar = b"".join(s(x) for x in [b"nix-archive-1", b"(", b"type", b"directory", b"entry", b"(", b"name", b"nix.tar.xz", b"node", b"(", b"type", b"regular", b"contents", data, b")", b")", b"entry", b"(", b"name", b"nix-support", b"node", b"(", b"type", b"directory", b")", b")", b")"])
        files = self.v.Nar(io.BytesIO(nar)).read()
        import hashlib
        self.assertEqual(files, {"/nix.tar.xz": hashlib.sha256(data).hexdigest()})
        with self.assertRaises(ValueError):
            self.v.Nar(io.BytesIO(nar[:40])).read()

    def test_install_script_entry(self):
        with tempfile.NamedTemporaryFile("w", suffix=".sh", delete=False) as f:
            f.write("case x in\n    Linux.x86_64)\n        hash=%s\n        path=%s/nix-2.36.0-x86_64-linux.tar.xz\n        system=x86_64-linux\n        ;;\n    Linux.aarch64)\n        hash=%s\n        path=%s/nix-2.36.0-aarch64-linux.tar.xz\n        system=aarch64-linux\n        ;;\nesac\n" % ("1" * 64, "b" * 32, "2" * 64, "c" * 32))
        try:
            self.assertEqual(self.v.install_entry(f.name, "aarch64-linux"), ("2" * 64, "c" * 32, "nix-2.36.0-aarch64-linux.tar.xz"))
            self.assertIsNone(self.v.install_entry(f.name, "riscv64-linux"))
        finally:
            os.unlink(f.name)


@unittest.skipUnless(POSIX and shutil.which("bash"), "needs bash")
class SecwatchTests(unittest.TestCase):
    def test_nix_pins_move_together(self):
        with tempfile.TemporaryDirectory() as t:
            os.makedirs(os.path.join(t, "config", "secwatch"))
            os.makedirs(os.path.join(t, "scripts"))
            for rel in ("config/nix.env", "config/secwatch/components.tsv", "config/secwatch/signers.tsv"):
                with open(os.path.join(t, rel), "w") as f:
                    f.write(lf(os.path.join(REPO, rel)))
            with open(os.path.join(t, "scripts", "secwatch.sh"), "w") as f:
                f.write(lf(SECWATCH))
            env = dict(os.environ, SRC=t, SECWATCH_WORK=os.path.join(t, "work"))
            old = lf(os.path.join(t, "config", "nix.env"))
            cur = dict(l.split("=", 1) for l in old.split("\n") if "=" in l)["NIX_VERSION"]
            row = lambda n, c: "\t".join(["bump", n, cur, "2.36.9", c * 64, "https://releases.nixos.org/nix/nix-2.36.9/x.tar.xz", "auto", "cache.nixos.org-1", "patch release"])
            part = os.path.join(t, "part.tsv")
            with open(part, "w") as f:
                f.write(row("nixamd64", "d") + "\n")
            p = subprocess.run(["bash", os.path.join(t, "scripts", "secwatch.sh"), "apply", part], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            self.assertNotEqual(p.returncode, 0)
            full = os.path.join(t, "full.tsv")
            with open(full, "w") as f:
                f.write("\n".join([row("nixamd64", "d"), row("nixarm64", "e"), row("nixriscv64", "f")]) + "\n")
            shutil.copy(os.path.join(REPO, "config", "nix.env"), os.path.join(t, "config", "nix.env"))
            with open(os.path.join(t, "config", "nix.env"), "w") as f:
                f.write(old)
            p = subprocess.run(["bash", os.path.join(t, "scripts", "secwatch.sh"), "apply", full], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            self.assertEqual(p.returncode, 0, p.stderr)
            new = dict(l.split("=", 1) for l in lf(os.path.join(t, "config", "nix.env")).split("\n") if "=" in l)
            self.assertEqual(new["NIX_VERSION"], "2.36.9")
            self.assertEqual((new["NIX_SHA256_AMD64"], new["NIX_SHA256_ARM64"], new["NIX_SHA256_RISCV64"]), ("d" * 64, "e" * 64, "f" * 64))
            self.assertEqual(new["NIXPKGS_BRANCH"], cur and "nixos-26.05")


if __name__ == "__main__":
    unittest.main()
