import contextlib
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
from unittest import mock

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
DESK = os.path.join(REPO, "desktop", "rootfs")
BASE = os.path.join(REPO, "rootfs")
INDEX_BIN = os.path.join(BASE, "usr", "lib", "kwick", "nix", "kwick-nix-index")
KWICK_NIX = os.path.join(BASE, "usr", "bin", "kwick-nix")
KWICK_UPDATE = os.path.join(BASE, "usr", "sbin", "kwick-update")
BACKEND = os.path.join(DESK, "usr", "lib", "kwick", "store", "backend")
STORE_PKG = os.path.join(DESK, "usr", "lib", "kwick", "store", "kwick-store-pkg")
STORE_QML = os.path.join(DESK, "usr", "share", "kwick", "store")
PINS = os.path.join(REPO, "config", "nix.env")
VERIFY = os.path.join(REPO, "scripts", "nix-tarball-verify.py")
SECWATCH = os.path.join(REPO, "scripts", "secwatch.sh")
POSIX = os.name == "posix"
ROOT_USER = POSIX and os.geteuid() == 0
HASH = "a" * 32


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


class NixEnv(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.home = os.path.join(self.tmp, "home")
        self.cache = os.path.join(self.tmp, "cache")
        os.makedirs(self.home)
        self.fixture = os.path.join(self.tmp, "packages.json")
        with open(self.fixture, "w", encoding="utf-8") as f:
            json.dump(FIXTURE, f)
        self.env = mock.patch.dict(os.environ, {"KWICK_NIX_MACHINE": "x86_64", "HOME": self.home, "XDG_CACHE_HOME": os.path.join(self.home, ".cache"), "XDG_STATE_HOME": os.path.join(self.home, ".local/state")})
        self.env.start()
        self.ix = load("kwick_nix_index_t", INDEX_BIN)
        self.ix.SYS_CACHE = self.cache
        self.ix.USER_CACHE = os.path.join(self.home, ".cache", "kwick", "nix")
        self.ix.PINS = PINS
        self.ix.CONF = os.path.join(self.tmp, "none.conf")
        self.ix.HOME = self.home

    def tearDown(self):
        self.env.stop()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def build(self):
        r = self.ix.build(source=self.fixture)
        self.assertTrue(r["ok"], r)
        return r


class IndexTests(NixEnv):
    def test_build_filters_and_flags(self):
        r = self.build()
        self.assertEqual(os.path.basename(r["path"]), "index-nixos-26.05-x86_64-linux.tsv")
        rows = {x["attr"]: x for x in self.ix.rows(path=r["path"])}
        self.assertEqual(sorted(rows), ["gimp", "hello", "kdePackages.kate", "oldssl", "ripgrep", "vscode"])
        self.assertEqual(rows["vscode"]["flags"], "u")
        self.assertEqual(rows["oldssl"]["flags"], "i")
        self.assertEqual(rows["kdePackages.kate"]["pname"], "kate")
        self.assertEqual(rows["hello"]["main"], "hello")
        self.assertIn("\u00e9diteur", rows["gimp"]["description"])
        meta = self.ix.load_meta(r["path"])
        self.assertEqual((meta["branch"], meta["system"], meta["count"]), ("nixos-26.05", "x86_64-linux", 6))

    def test_platform_filter_for_arm(self):
        os.environ["KWICK_NIX_MACHINE"] = "aarch64"
        r = self.build()
        attrs = [x["attr"] for x in self.ix.rows(path=r["path"])]
        self.assertIn("armonly", attrs)
        self.assertTrue(r["path"].endswith("aarch64-linux.tsv"))

    def test_stream_parser_survives_tiny_chunks(self):
        raw = json.dumps(FIXTURE, ensure_ascii=False).encode("utf-8")
        chunks = (raw[i:i + 7] for i in range(0, len(raw), 7))
        got = dict(self.ix.stream_packages(chunks))
        self.assertEqual(set(got), set(FIXTURE["packages"]))
        self.assertEqual(got["gimp"]["meta"]["description"], FIXTURE["packages"]["gimp"]["meta"]["description"])

    def test_search_ranks_exact_names_first(self):
        self.build()
        res = self.ix.search("grep")
        self.assertEqual(res[0]["attr"], "ripgrep")
        self.assertEqual([r["attr"] for r in self.ix.search("hello")], ["hello"])
        self.assertEqual(self.ix.search(""), [])
        self.assertEqual(self.ix.search("kate")[0]["attr"], "kdePackages.kate")

    def test_search_by_byte_scan(self):
        r = self.build()
        self.assertEqual([x["attr"] for x in self.ix.search("fast GREP")], ["ripgrep"])
        self.assertEqual(sorted(x["attr"] for x in self.ix.search("editor")), ["kdePackages.kate", "vscode"])
        self.assertEqual(self.ix.lookup(["gimp", "nope"]).keys(), {"gimp"})
        with open(r["path"], "a", encoding="utf-8") as f:
            f.write("zzz\tzzz\t1\tNew\t\t\t\t\n")
        self.assertEqual(self.ix.lookup(["zzz"])["zzz"]["version"], "1")

    def test_profile_reports_updates_and_foreign_flakes(self):
        self.build()
        mp = manifest(self.home, {"hello": element("hello", "2.12.2"), "kate": element("kdePackages.kate", "26.04.3"), "tool": element("tool", "0.1", "github:someone/tool")})
        self.assertEqual(self.ix.manifest_path(), mp)
        prof = {e["attr"]: e for e in self.ix.profile()}
        self.assertEqual(prof["hello"]["version"], "2.12.2")
        self.assertEqual(prof["hello"]["update"], "2.12.3")
        self.assertNotIn("update", prof["kdePackages.kate"])
        self.assertEqual(prof["tool"]["version"], "0.1")
        self.assertNotIn("latest", prof["tool"])
        self.assertEqual(self.ix.element_for("kdePackages.kate"), "kate")
        self.assertEqual(self.ix.element_for("missing"), "")

    def test_profile_never_offers_a_downgrade(self):
        self.build()
        manifest(self.home, {"hello": element("hello", "2.13.0")})
        self.assertNotIn("update", self.ix.profile()[0])

    def test_manifest_version_2_list(self):
        self.build()
        d = os.path.join(self.home, ".nix-profile")
        os.makedirs(d)
        with open(os.path.join(d, "manifest.json"), "w") as f:
            json.dump({"version": 2, "elements": [element("hello", "2.12.2")]}, f)
        els = self.ix.elements(os.path.join(d, "manifest.json"))
        self.assertEqual((els[0]["name"], els[0]["attr"]), ("hello", "hello"))

    def test_tsv_for_kwick_update(self):
        self.build()
        manifest(self.home, {"hello": element("hello", "2.12.2"), "oldssl": element("oldssl", "0.9")})
        with mock.patch.object(self.ix, "home_users", lambda: iter([("alice", self.home)])):
            rows = [l.split("\t") for l in self.ix.tsv_all()]
        self.assertEqual(len(rows), 2)
        by = {r[1]: r for r in rows}
        self.assertEqual(by["hello"][:5], ["nix", "hello", "2.12.2", "2.12.3", "0"])
        self.assertIn("(alice)", by["hello"][5])
        self.assertEqual(by["oldssl"][6], "1")
        self.assertTrue(all(len(r) == 7 for r in rows))

    def test_channel_download_and_unchanged_revision(self):
        rel = os.path.join(self.tmp, "releases", "nixos-26.05.1.abc")
        os.makedirs(rel)
        shutil.copy(self.fixture, os.path.join(rel, "packages.json.br"))
        with open(os.path.join(rel, "git-revision"), "w") as f:
            f.write("b" * 40 + "\n")
        calls = []

        def fake_get(url, dest=None, timeout=0):
            calls.append(url)
            if url.endswith("/nixos-26.05/git-revision"):
                return rb(os.path.join(rel, "git-revision")), rel + "/git-revision"
            shutil.copy(url, dest)
            return None, url

        with mock.patch.object(self.ix, "http_get", fake_get), mock.patch.object(self.ix, "decompressed", lambda p: iter([rb(p)])):
            r = self.ix.build()
            self.assertTrue(r["ok"] and r["changed"], r)
            self.assertEqual(r["revision"], "b" * 40)
            n = len(calls)
            r2 = self.ix.build()
            self.assertFalse(r2["changed"])
            self.assertEqual(len(calls), n + 1)
        self.assertFalse(os.path.exists(os.path.join(self.cache, "packages.json.br")))

    def test_progress_filter(self):
        lines = [
            '@nix {"action":"start","id":1,"type":108,"text":"copying 3 paths"}',
            '@nix {"action":"start","id":2,"type":100,"text":"copying path hello"}',
            '@nix {"action":"result","id":2,"type":105,"fields":[50,100,1,0]}',
            '@nix {"action":"msg","level":0,"msg":"error: \\u001b[31;1mboom\\u001b[0m"}',
            '@nix {"action":"msg","level":3,"msg":"chatter"}',
            "plain line",
        ]
        out = io.StringIO()
        self.ix.progress(iter(l + "\n" for l in lines), out)
        text = out.getvalue()
        self.assertIn("[0%] copying 3 paths", text)
        self.assertIn("[50%] Downloading", text)
        self.assertIn("error: boom", text)
        self.assertNotIn("chatter", text)
        self.assertIn("plain line", text)

    def test_cli_info_and_invalid_attr(self):
        self.build()
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            self.assertEqual(self.ix.main(["info", "ripgrep"]), 0)
            self.assertEqual(self.ix.main(["info", "nixpkgs#x"]), 1)
        out = buf.getvalue().splitlines()
        self.assertEqual(json.loads(out[0])["main"], "rg")
        self.assertIn("invalid", json.loads(out[1])["error"])


@unittest.skipUnless(POSIX and shutil.which("sh") and shutil.which("python3"), "needs a POSIX shell")
class CliTests(NixEnv):
    def setUp(self):
        super().setUp()
        self.build()
        self.nixdir = os.path.join(self.tmp, "nix")
        b = os.path.join(self.nixdir, "var/nix/profiles/default/bin")
        os.makedirs(b)
        self.log = os.path.join(self.tmp, "nix.log")
        with open(os.path.join(b, "nix"), "w") as f:
            f.write('#!/bin/sh\necho "UNFREE=${NIXPKGS_ALLOW_UNFREE:-} $*" >> "$KWICK_TEST_LOG"\n[ "$1" = --version ] && echo "nix (Nix) 2.36.0"\nexit 0\n')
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
        idx = os.path.join(self.tmp, "kwick-nix-index")
        with open(idx, "w") as f:
            f.write(lf(INDEX_BIN))
        os.chmod(idx, 0o755)
        self.cenv = dict(os.environ, KWICK_NIX_DIR=self.nixdir, KWICK_NIX_ETC=self.etc, KWICK_NIX_STATE=os.path.join(self.tmp, "state"), KWICK_NIX_CACHE=self.cache, KWICK_NIX_PINS=PINS, KWICK_NIX_CONF=os.path.join(self.tmp, "none"), KWICK_NIX_INDEX_BIN=idx, KWICK_NIX_PASSWD=self.passwd, KWICK_NIX_GROUP=os.path.join(self.tmp, "group"), KWICK_TEST_LOG=self.log, HOME=self.home)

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
        self.assertEqual(d["version"], "2.36.0")
        self.assertEqual(d["pinned"], "2.36.0")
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


class StoreTests(NixEnv):
    def setUp(self):
        super().setUp()
        self.build()
        self.be = load("kwick_store_backend_nix", BACKEND)
        self.be.NIX_MOD["m"] = self.ix
        self.be.nix_on = lambda: True
        self.be.nix_exe = lambda: "/usr/bin/kwick-nix"
        self.be.nix_status = lambda: {"enabled": True, "supported": True, "cache": True, "branch": "nixos-26.05", "version": "2.36.0", "index": {"path": "x"}}
        self.be.CACHE = os.path.join(self.tmp, "store")
        self.be.INDEX = os.path.join(self.be.CACHE, "index-5.json")
        self.be.FULL_CACHE.clear()

    def apps(self):
        apt = [
            {"key": "apt:org.gimp.GIMP", "src": "apt", "id": "org.gimp.GIMP", "pkg": "gimp", "name": "GIMP", "summary": "Image editor", "icon": "theme:gimp", "desktop": ["org.gimp.GIMP.desktop"], "shots": []},
            {"key": "apt:org.kde.kate", "src": "apt", "id": "org.kde.kate", "pkg": "kate", "name": "Kate", "summary": "Text editor", "desktop": ["org.kde.kate.desktop"], "shots": []},
            {"key": "apt:org.example.None", "src": "apt", "id": "org.example.None", "pkg": "nothing-in-nix", "name": "None", "shots": []},
        ]
        fp = [{"key": "flathub:org.gimp.GIMP", "src": "flathub", "remote": "flathub", "id": "org.gimp.GIMP", "cid": "org.gimp.GIMP", "name": "GIMP", "desktop": ["org.gimp.GIMP.desktop"], "shots": []}]
        return fp + apt + self.be.nix_twins(apt)

    def test_twins_match_attr_and_pname(self):
        tw = {t["key"]: t for t in self.be.nix_twins(self.apps()[1:4])}
        self.assertEqual(sorted(tw), ["nix:gimp", "nix:kdePackages.kate"])
        self.assertEqual(tw["nix:gimp"]["id"], "org.gimp.GIMP")
        self.assertEqual(tw["nix:gimp"]["ver"], "3.0.6")
        self.assertEqual(tw["nix:kdePackages.kate"]["pkg"], "kdePackages.kate")
        self.assertEqual(tw["nix:gimp"]["icon"], "theme:gimp")

    def test_grouping_shows_nix_as_an_alternative(self):
        apps = self.apps()
        self.be.index = lambda: apps
        ctx = self.be.Ctx(live=False)
        o = ctx.obj(apps[0])
        self.assertEqual(o["srcs"], ["flathub", "apt", "nix"])
        self.assertEqual(o["alt"]["nix"]["pkg"], "gimp")
        self.assertEqual(o["alt"]["nix"]["key"], "nix:gimp")
        self.assertEqual(len(self.be.dedupe(ctx, apps)), 3)

    def test_installed_state_comes_from_the_profile(self):
        apps = self.apps()
        self.be.index = lambda: apps
        manifest(self.home, {"gimp": element("gimp", "3.0.5")})
        with mock.patch.object(self.be, "dpkg_status", lambda: {}), mock.patch.object(self.be, "flatpak_installed", lambda: {}):
            ctx = self.be.Ctx()
        nixg = ctx.by_nix["gimp"]
        self.assertTrue(ctx.installed(nixg))
        self.assertTrue(ctx.obj(apps[0])["installed"])

    def test_search_lists_plain_nix_packages_without_twins(self):
        apps = self.apps()
        self.be.index = lambda: apps
        with mock.patch.object(self.be, "dpkg_status", lambda: {}), mock.patch.object(self.be, "flatpak_installed", lambda: {}), mock.patch.object(self.be, "agents_list", lambda: []):
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                self.be.cmd_search(["grep"])
                self.be.cmd_search(["gimp"])
        a, b = [json.loads(l) for l in buf.getvalue().splitlines()]
        plain = [p for p in a["packages"] if p["src"] == "nix"]
        self.assertEqual(plain[0]["key"], "nix:ripgrep")
        self.assertTrue(plain[0]["plain"])
        self.assertNotIn("nix:gimp", [p["key"] for p in b["packages"]])
        self.assertIn("nix", b["items"][0]["srcs"])

    def test_app_page(self):
        apps = self.apps()
        self.be.index = lambda: apps
        manifest(self.home, {"hello": element("hello", "2.12.2")})
        out = []
        with mock.patch.object(self.be, "dpkg_status", lambda: {}), mock.patch.object(self.be, "flatpak_installed", lambda: {}), mock.patch.object(self.be, "out", out.append), mock.patch.object(self.be, "full_entry", lambda e: e):
            self.be.cmd_app(["nix:hello"])
            self.be.cmd_app(["nix:vscode"])
            self.be.cmd_app(["nix:oldssl"])
            self.be.cmd_app(["nix:gimp"])
            self.be.cmd_app(["nix:github:x"])
            self.be.cmd_app(["nix:nope"])
        hello, code, ssl, gimp, bad, nope = out
        self.assertEqual((hello["installedVer"], hello["remoteVer"]), ("2.12.2", "2.12.3"))
        self.assertEqual(hello["update"], {"from": "2.12.2", "to": "2.12.3"})
        self.assertEqual(hello["security"]["level"], "ok")
        self.assertEqual(hello["repo"], "nixos-26.05")
        self.assertTrue(code["unfree"])
        self.assertEqual(code["security"]["level"], "info")
        self.assertEqual(ssl["security"]["level"], "bad")
        self.assertEqual(gimp["name"], "GIMP")
        self.assertIn("apt", [x["src"] for x in gimp["alts"]])
        self.assertIn("error", bad)
        self.assertIn("error", nope)

    def test_no_cache_on_riscv_is_explained(self):
        self.be.nix_status = lambda: {"enabled": True, "supported": True, "cache": False, "branch": "nixos-26.05", "index": {}}
        self.be.index = lambda: []
        out = []
        with mock.patch.object(self.be, "dpkg_status", lambda: {}), mock.patch.object(self.be, "flatpak_installed", lambda: {}), mock.patch.object(self.be, "out", out.append):
            self.be.cmd_app(["nix:ripgrep"])
        self.assertIn("RISC-V", out[0]["security"]["text"])
        src = self.be.nix_source()
        self.assertFalse(src["cache"])

    def test_updates_and_installed(self):
        apps = self.apps()
        self.be.index = lambda: apps
        manifest(self.home, {"hello": element("hello", "2.12.2"), "gimp": element("gimp", "3.0.6")})
        out = []
        with mock.patch.object(self.be, "dpkg_status", lambda: {}), mock.patch.object(self.be, "flatpak_installed", lambda: {}), mock.patch.object(self.be, "out", out.append), mock.patch.object(self.be, "agents_list", lambda: []), mock.patch.object(self.be, "local_models_list", lambda: []), mock.patch.object(self.be, "arch_status", lambda: None), mock.patch.object(self.be, "desktop_files_by_pkg", lambda: {}), mock.patch.object(self.be, "pending_updates", lambda: {}):
            self.be.cmd_updates([])
            self.be.cmd_installed([])
        upd, inst = out
        self.assertEqual([(u["key"], u["from"], u["to"]) for u in upd["nix"]], [("nix:hello", "2.12.2", "2.12.3")])
        keys = {i["key"]: i for i in inst["items"]}
        self.assertEqual(keys["nix:gimp"]["name"], "GIMP")
        self.assertTrue(keys["nix:hello"]["update"])

    def test_apt_tsv_match(self):
        path = os.path.join(self.tmp, "pkgs.tsv")
        with open(path, "w", encoding="utf-8") as f:
            f.write("ripgrep\t14\tutils\t1\t1\th\tdebian\tRecursively searches directories\nvim\t9\teditors\t1\t1\th\tdebian\tVi IMproved\n")
        self.assertEqual([p[0] for p in self.be.tsv_match(path, ["improved", "vi"])], ["vim"])
        self.assertEqual(self.be.tsv_match(path, ["nothing"]), [])
        self.assertEqual(self.be.tsv_match(os.path.join(self.tmp, "missing"), ["x"]), [])

    def test_list_rows_have_no_dangling_separator(self):
        for page in ("ListPage.qml", "InstalledPage.qml", "UpdatesPage.qml"):
            self.assertNotIn('package  ·  " : "', lf(os.path.join(STORE_QML, page)))
            self.assertNotIn('(modelData.size ? "  ·  "', lf(os.path.join(STORE_QML, page)))

    def test_userjob_validates_names(self):
        out = []
        with mock.patch.object(self.be, "out", out.append):
            self.be.cmd_userjob(["nix", "install", "github:evil/x"])
            self.be.cmd_userjob(["nix", "enable"])
            self.be.cmd_userjob(["nix", "install", "a", "b"])
        self.assertTrue(all(o["ok"] is False for o in out))
        self.assertEqual(out[0]["error"], "invalid name")

    @unittest.skipUnless(POSIX, "needs a POSIX shell")
    def test_userjob_runs_kwick_nix_with_progress(self):
        fake = os.path.join(self.tmp, "kwick-nix")
        with open(fake, "w") as f:
            f.write('#!/bin/sh\necho "$*" > "%s/args"\necho "[40%%] copying path"\necho "Installed $2"\n' % self.tmp)
        os.chmod(fake, 0o755)
        self.be.nix_exe = lambda: fake
        out = []
        with mock.patch.object(self.be, "out", out.append):
            self.be.cmd_userjob(["nix", "install", "vscode", "--unfree"])
        self.assertTrue(out[0]["ok"], out)
        self.assertEqual(lf(os.path.join(self.tmp, "args")).split(), ["install", "vscode", "--progress", "--unfree"])
        res = lf(os.path.join(self.be.CACHE, "job", "result")).split()
        self.assertEqual(res[:2] + res[3:4], ["install", "0", "nix:vscode"])

    def test_sources_and_qml_wiring(self):
        src = self.be.nix_source()
        self.assertTrue(src["enabled"] and src["installed"] and src["indexed"])
        self.be.nix_status = lambda: None
        self.assertEqual(self.be.nix_source(), {"installed": False, "available": False})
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
