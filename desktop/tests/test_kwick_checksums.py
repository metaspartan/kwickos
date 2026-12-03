import base64
import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
import unittest

from rustbin import needs_rust_bin, rust_bin

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
DATA = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "checksums"))
MENU = os.path.join(ROOT, "usr", "share", "kio", "servicemenus", "kwick-checksums.desktop")
NAUTILUS = os.path.join(ROOT, "etc", "skel", ".local", "share", "nautilus", "scripts", "Checksums")
BIN = rust_bin("usr/bin/kwick-checksums")
ALGOS = [("md5", "MD5"), ("sha1", "SHA-1"), ("sha256", "SHA-256"), ("sha512", "SHA-512"), ("sha3_256", "SHA3-256"), ("sha3_512", "SHA3-512"), ("blake2b", "BLAKE2b")]

DATA_BYTES = b"KwickOS checksum test\n" * 100000


def digests(data):
    return {a: hashlib.new(a, data).hexdigest() for a, _ in ALGOS}


def env_without_display(**extra):
    env = dict(os.environ)
    for k in ("WAYLAND_DISPLAY", "DISPLAY"):
        env.pop(k, None)
    env.update(extra)
    return env


def run(*args, env=None, cwd=None):
    return subprocess.run([BIN] + list(args), capture_output=True, text=True, env=env or env_without_display(), cwd=cwd, timeout=120)


class Tmp(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="kwick-checksums-test-")

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def write(self, name, data):
        p = os.path.join(self.dir, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(data if isinstance(data, bytes) else data.encode())
        return p

    def snapshot(self, *paths):
        p = run("print", "--json", "--", *paths)
        return p.returncode, json.loads(p.stdout)


@needs_rust_bin("usr/bin/kwick-checksums")
class Hashing(Tmp):
    def test_matches_hashlib(self):
        f = self.write("a.bin", DATA_BYTES)
        e = self.write("empty", b"")
        code, snap = self.snapshot(f, e)
        self.assertEqual(code, 0)
        self.assertEqual(snap["files"][0]["hashes"], digests(DATA_BYTES))
        self.assertEqual(list(snap["files"][0]["hashes"]), [a for a, _ in ALGOS])
        self.assertEqual(snap["files"][1]["hashes"], digests(b""))
        self.assertEqual((snap["total"], snap["done"], snap["finished"]), (len(DATA_BYTES), len(DATA_BYTES), True))
        self.assertEqual(snap["algos"], [{"id": a, "label": l} for a, l in ALGOS])

    def test_json_layout(self):
        f = self.write("a.bin", b"abc")
        p = run("print", "--json", f)
        self.assertTrue(p.stdout.startswith('{\n "algos": [\n  {\n   "id": "md5",\n   "label": "MD5"\n  },'), p.stdout[:80])
        entry = json.loads(p.stdout)["files"][0]
        self.assertEqual(list(entry), ["arg", "path", "name", "size", "done", "state", "error", "hashes", "checks"])
        self.assertEqual((entry["size"], entry["done"], entry["state"], entry["name"]), (3, 3, "done", "a.bin"))
        self.assertIn('"checks": []', p.stdout)

    def test_text_output(self):
        f = self.write("a.bin", b"abc")
        p = run("print", "--", f)
        self.assertEqual(p.returncode, 0, p.stderr)
        want = [f] + ["  %-8s  %s" % (l, digests(b"abc")[a]) for a, l in ALGOS]
        self.assertEqual(p.stdout.splitlines(), want)


@needs_rust_bin("usr/bin/kwick-checksums")
class Compare(Tmp):
    def setUp(self):
        super().setUp()
        self.d = digests(DATA_BYTES)
        self.a = self.write("a.iso", DATA_BYTES)
        self.b = self.write("b.iso", b"b")
        code, snap = self.snapshot(self.a, self.b)
        self.state = self.write("state.json", json.dumps(snap))

    def match(self, text, state=None):
        p = run("match", state or self.state, "--", text)
        self.assertEqual(p.returncode, 0, p.stderr)
        return json.loads(p.stdout)

    def test_detects_each_algorithm(self):
        for algo, label in ALGOS:
            r = self.match(self.d[algo])
            self.assertEqual((r["status"], r["algo"], r["label"], r["file"], r["name"]), ("match", algo, label, 0, "a.iso"))
            self.assertEqual(list(r), ["status", "algo", "label", "file", "name", "value"])

    def test_case_and_whitespace_tolerant(self):
        v = self.d["sha256"].upper()
        spaced = "  " + " ".join(v[i:i + 8] for i in range(0, 64, 8)) + "\n"
        self.assertEqual(self.match(spaced)["algo"], "sha256")
        colons = ":".join(self.d["md5"][i:i + 2] for i in range(0, 32, 2))
        self.assertEqual(self.match(colons)["algo"], "md5")

    def test_prefixes_and_sums_lines(self):
        self.assertEqual(self.match("sha256:" + self.d["sha256"])["algo"], "sha256")
        self.assertEqual(self.match("SHA512 (a.iso) = " + self.d["sha512"])["algo"], "sha512")
        self.assertEqual(self.match(self.d["blake2b"] + "  a.iso")["algo"], "blake2b")
        sri = "sha256-" + base64.b64encode(bytes.fromhex(self.d["sha256"])).decode()
        self.assertEqual(self.match(sri)["algo"], "sha256")
        url = "sha512-" + base64.urlsafe_b64encode(bytes.fromhex(self.d["sha512"])).decode().rstrip("=")
        self.assertEqual(self.match(url)["algo"], "sha512")

    def test_matches_second_file(self):
        r = self.match(digests(b"b")["sha3_512"])
        self.assertEqual((r["status"], r["file"], r["name"]), ("match", 1, "b.iso"))

    def test_no_match_invalid_empty_pending(self):
        p = run("match", self.state, "--", "0" * 64)
        self.assertEqual(p.stdout, '{"status":"nomatch","kinds":["SHA-256","SHA3-256"],"value":"%s"}\n' % ("0" * 64))
        self.assertEqual(self.match("hello world")["status"], "invalid")
        self.assertEqual(self.match("abc123")["status"], "invalid")
        self.assertEqual(self.match("   ")["status"], "empty")
        busy = self.write("busy.json", json.dumps({"files": [{"name": "c", "state": "hashing", "hashes": {}}]}))
        self.assertEqual(self.match("0" * 40, busy)["status"], "pending")
        self.assertEqual(self.match("0" * 40, os.path.join(self.dir, "missing.json"))["status"], "nomatch")

    def test_match_joins_words_and_needs_separator(self):
        r = json.loads(run("match", self.state, "--", "sha256:", self.d["sha256"]).stdout)
        self.assertEqual(r["algo"], "sha256")
        p = run("match", self.state, self.d["md5"])
        self.assertEqual(p.returncode, 2)
        self.assertIn("usage: kwick-checksums match STATE -- TEXT", p.stderr)

    def test_cli_compare(self):
        f = self.write("abc.bin", b"abc")
        p = run("compare", hashlib.sha1(b"abc").hexdigest().upper(), "--", f)
        self.assertEqual((p.returncode, p.stdout), (0, "%s matches the SHA-1 of %s\n" % (hashlib.sha1(b"abc").hexdigest(), f)))
        p = run("compare", "0" * 64, f)
        self.assertEqual((p.returncode, p.stdout), (1, "no match\n"))
        p = run("compare", "not hex", f)
        self.assertEqual((p.returncode, p.stdout), (1, "not a checksum\n"))
        self.assertEqual(run("compare", "x").returncode, 2)


@needs_rust_bin("usr/bin/kwick-checksums")
class Siblings(Tmp):
    def setUp(self):
        super().setUp()
        self.path = self.write("disk image.iso", DATA_BYTES)
        self.d = digests(DATA_BYTES)

    def checks(self):
        code, snap = self.snapshot(self.path)
        return sorted((c["source"], c["algo"], c["ok"]) for c in snap["files"][0]["checks"])

    def test_no_siblings(self):
        self.write("notes.txt", "hello")
        self.assertEqual(self.checks(), [])

    def test_gnu_sums_file(self):
        self.write("SHA256SUMS", "%s *disk image.iso\n%s  other.iso\n" % (self.d["sha256"], "1" * 64))
        self.assertEqual(self.checks(), [("SHA256SUMS", "sha256", True)])
        code, snap = self.snapshot(self.path)
        self.assertEqual(snap["files"][0]["checks"], [{"source": "SHA256SUMS", "algo": "sha256", "label": "SHA-256", "ok": True, "expected": self.d["sha256"]}])

    def test_bsd_tagged_file(self):
        self.write("Fedora-CHECKSUM", "# disk image.iso: 1 bytes\nSHA256 (disk image.iso) = %s\nSHA512 (disk image.iso) = %s\n" % (self.d["sha256"], "f" * 128))
        self.assertEqual(self.checks(), [("Fedora-CHECKSUM", "sha256", True), ("Fedora-CHECKSUM", "sha512", False)])
        p = run("print", self.path)
        self.assertEqual(p.returncode, 1)
        self.assertIn("  OK Fedora-CHECKSUM: SHA-256 matches\n", p.stdout)
        self.assertIn("  FAILED Fedora-CHECKSUM: SHA-512 does not match\n", p.stdout)

    def test_dedicated_bare_hash(self):
        self.write("disk image.iso.sha256", self.d["sha256"].upper() + "\n")
        self.write("disk image.iso.md5", "0" * 32 + "\n")
        self.assertEqual(self.checks(), [("disk image.iso.md5", "md5", False), ("disk image.iso.sha256", "sha256", True)])

    def test_sha3_and_blake2_named_files(self):
        self.write("disk image.iso.sha3-512", "%s  disk image.iso\n" % self.d["sha3_512"])
        self.write("B2SUMS", "%s  disk image.iso\n" % self.d["blake2b"])
        self.assertEqual(self.checks(), [("B2SUMS", "blake2b", True), ("disk image.iso.sha3-512", "sha3_512", True)])

    def test_unlabelled_length_finds_the_algorithm(self):
        self.write("checksums.txt", "%s  disk image.iso\n" % self.d["sha3_256"])
        self.assertEqual(self.checks(), [("checksums.txt", "sha3_256", True)])

    def test_clearsigned_sums(self):
        text = "-----BEGIN PGP SIGNED MESSAGE-----\nHash: SHA512\n\n%s  disk image.iso\n-----BEGIN PGP SIGNATURE-----\nabc\n-----END PGP SIGNATURE-----\n"
        self.write("SHA512SUMS.asc", text % self.d["sha512"])
        self.assertEqual(self.checks(), [("SHA512SUMS.asc", "sha512", True)])

    def test_exact_path_wins_over_basename(self):
        self.write("SHA256SUMS", "%s  ./disk image.iso\n%s  old/disk image.iso\n" % (self.d["sha256"], "2" * 64))
        self.assertEqual(self.checks(), [("SHA256SUMS", "sha256", True)])

    def test_bare_hash_in_shared_file_is_ignored(self):
        self.write("other.sha256", self.d["sha256"] + "\n")
        self.assertEqual(self.checks(), [])

    def test_which_names_are_sums_files(self):
        line = "%s  disk image.iso\n" % self.d["sha256"]
        for name in ("disk image.iso.sha256sum", "release.md5", "x.sig", "readme.txt"):
            self.write(name, line)
        self.assertEqual(self.checks(), [("disk image.iso.sha256sum", "sha256", True), ("release.md5", "sha256", True)])

    def test_sums_file_itself(self):
        s = self.write("SHA256SUMS", "%s  SHA256SUMS\n" % ("0" * 64))
        code, snap = self.snapshot(s)
        self.assertEqual(snap["files"][0]["checks"], [])


@needs_rust_bin("usr/bin/kwick-checksums")
class Job(Tmp):
    def test_files_folders_and_missing(self):
        f = self.write("a.bin", b"abc")
        os.mkdir(os.path.join(self.dir, "folder"))
        code, snap = self.snapshot(f, os.path.join(self.dir, "folder"), os.path.join(self.dir, "gone"), "sftp://host/x")
        self.assertEqual(code, 1)
        self.assertTrue(snap["finished"])
        self.assertEqual([x["state"] for x in snap["files"]], ["done", "skipped", "skipped", "skipped"])
        self.assertEqual(snap["files"][0]["hashes"], digests(b"abc"))
        self.assertEqual(snap["files"][1]["kind"], "folder")
        self.assertEqual(list(snap["files"][1])[-1], "kind")
        self.assertEqual(snap["files"][1]["error"], "Folders don’t have a checksum. Select the files inside it instead.")
        self.assertEqual(snap["files"][2]["error"], "The file no longer exists.")
        self.assertEqual(snap["files"][3]["error"], "Only files on this computer can be checked.")
        self.assertEqual(snap["done"], snap["total"])

    def test_file_uri_and_relative_paths(self):
        f = self.write("a b.bin", b"")
        code, snap = self.snapshot("file://" + f.replace(" ", "%20"), "a b.bin", "./x/../a b.bin")
        self.assertEqual([x["path"] for x in snap["files"]], [f, os.path.join(os.getcwd(), "a b.bin"), os.path.join(os.getcwd(), "a b.bin")])
        p = run("print", "--json", "a b.bin", cwd=self.dir)
        self.assertEqual(json.loads(p.stdout)["files"][0]["path"], f)
        code, snap = self.snapshot("smb://host/share/x")
        self.assertEqual(snap["files"][0]["state"], "skipped")

    def test_no_display_prints(self):
        f = self.write("a.bin", b"abc")
        p = run("--", f)
        self.assertEqual(p.returncode, 0)
        self.assertIn(hashlib.md5(b"abc").hexdigest(), p.stdout)
        self.assertEqual(run(f).stdout, p.stdout)

    def test_usage(self):
        self.assertEqual(run().returncode, 2)
        p = run("--help")
        self.assertEqual(p.returncode, 0)
        self.assertTrue(p.stdout.startswith("usage: kwick-checksums [--] FILE..."))
        self.assertEqual(run("--").returncode, 2)
        self.assertEqual(run("print", "--json").returncode, 2)


@needs_rust_bin("usr/bin/kwick-checksums")
class Window(Tmp):
    def setUp(self):
        super().setUp()
        self.cfg = os.path.join(self.dir, "cfg")
        self.bin = os.path.join(self.dir, "bin")
        self.run_dir = os.path.join(self.dir, "run")
        for d in (os.path.join(self.cfg, "kwick"), self.bin, self.run_dir):
            os.makedirs(d)
        self.stub("kwick-fonts", "#!/bin/sh\necho \"Selawik $2\"\necho\necho 'Cascadia Mono'\n")
        self.stub("kwick-layout", "#!/bin/sh\necho '{\"dark\": {\"accent\": \"#123456\"}}'\n")
        self.env = env_without_display(XDG_CONFIG_HOME=self.cfg, XDG_RUNTIME_DIR=self.run_dir, PATH=self.bin + os.pathsep + os.environ.get("PATH", ""))

    def stub(self, name, body):
        p = os.path.join(self.bin, name)
        with open(p, "w") as f:
            f.write(body)
        os.chmod(p, 0o755)
        return p

    def test_config(self):
        with open(os.path.join(self.cfg, "kwick", "layout"), "w") as f:
            f.write("windows\n")
        with open(os.path.join(self.cfg, "kwick", "appearance"), "w") as f:
            f.write("light")
        p = run("config", env=self.env)
        self.assertEqual(p.returncode, 0)
        cfg = json.loads(p.stdout)
        self.assertEqual(list(cfg), ["layout", "appearance", "colors", "font", "mono", "backend"])
        self.assertEqual((cfg["layout"], cfg["appearance"], cfg["font"], cfg["mono"]), ("windows", "light", "Selawik windows", "Cascadia Mono"))
        self.assertEqual(cfg["colors"], {"dark": {"accent": "#123456"}})
        self.assertEqual(os.path.realpath(cfg["backend"]), os.path.realpath(BIN))
        self.assertTrue(p.stdout.startswith('{"layout": "windows", "appearance": "light", "colors": {"dark": {"accent": "#123456"}}, '))
        with open(os.path.join(self.cfg, "kwick", "colors.json"), "w") as f:
            f.write('{"dark": {"bg": "#000"}, "light": {}}')
        os.remove(os.path.join(self.cfg, "kwick", "layout"))
        cfg = json.loads(run("config", env=self.env).stdout)
        self.assertEqual((cfg["layout"], cfg["appearance"], cfg["colors"]), ("macos", "light", {"dark": {"bg": "#000"}, "light": {}}))

    def test_opens_the_window_with_a_live_state_file(self):
        f = self.write("a.bin", DATA_BYTES)
        seen = os.path.join(self.dir, "seen")
        app = self.stub("app", "#!/bin/sh\nprintf '%%s\\n' \"$KWICK_APP_ID|$KWICK_APP_QML|$QT_QUICK_CONTROLS_STYLE|$QML_XHR_ALLOW_FILE_READ|$1\" > %s.tmp\nprintf '%%s\\n' \"$2\" >> %s.tmp\n"
                        "s=$(printf '%%s' \"$2\" | sed 's/.*\"state\":\"\\([^\"]*\\)\".*/\\1/')\n"
                        "i=0; while [ $i -lt 300 ] && ! grep -q '\"finished\":true' \"$s\"; do sleep 0.05; i=$((i+1)); done\n"
                        "cat \"$s\" >> %s.tmp; echo >> %s.tmp; mv %s.tmp %s\n" % ((seen,) * 6))
        env = dict(self.env, DISPLAY=":0", KWICK_SETTINGS_APP=app, KWICK_CHECKSUMS_DATA=DATA)
        p = run("--", f, env=env)
        self.assertEqual((p.returncode, p.stdout), (0, ""))
        with open(seen) as h:
            head, payload, state = h.read().splitlines()[:3]
        self.assertEqual(head, "kwick-checksums|%s|Basic|1|--" % os.path.join(DATA, "Checksums.qml"))
        cfg = json.loads(payload)
        self.assertEqual((cfg["count"], cfg["layout"]), (1, "macos"))
        self.assertTrue(cfg["state"].startswith(os.path.join(self.run_dir, "kwick-checksums", "job-")))
        snap = json.loads(state)
        self.assertEqual(snap["files"][0]["hashes"], digests(DATA_BYTES))
        self.assertFalse(os.path.exists(os.path.dirname(cfg["state"])))
        self.assertEqual(os.listdir(os.path.join(self.run_dir, "kwick-checksums")), [])

    def test_closing_the_window_stops_the_work(self):
        big = self.write("big.bin", b"\0" * (64 << 20))
        app = self.stub("app", "#!/bin/sh\nexit 0\n")
        env = dict(self.env, WAYLAND_DISPLAY="wayland-0", KWICK_SETTINGS_APP=app, KWICK_CHECKSUMS_DATA=DATA)
        t = time.time()
        p = run(big, big, big, big, env=env)
        self.assertEqual((p.returncode, p.stdout), (0, ""))
        self.assertLess(time.time() - t, 20)
        self.assertEqual(os.listdir(os.path.join(self.run_dir, "kwick-checksums")), [])


class Integration(unittest.TestCase):
    def test_service_menu(self):
        with open(MENU, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("MimeType=all/allfiles;", text)
        self.assertIn("Name=Checksums…", text)
        self.assertIn("Exec=kwick-checksums -- %F\n", text)

    def test_nautilus_script(self):
        with open(NAUTILUS, encoding="utf-8") as f:
            self.assertEqual(f.read(), '#!/bin/sh\nexec kwick-checksums -- "$@"\n')

    def test_window_files(self):
        with open(os.path.join(DATA, "Checksums.qml"), encoding="utf-8") as f:
            qml = f.read()
        bare = qml.replace('"{"', "")
        self.assertEqual(bare.count("{"), bare.count("}"))
        for algo, _ in ALGOS:
            self.assertIn('id: "%s"' % algo, qml)
        self.assertTrue(os.path.isfile(os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-checksums.svg")))

    def test_no_comments(self):
        with open(os.path.join(DATA, "Checksums.qml"), encoding="utf-8") as f:
            self.assertIsNone(re.search(r"^\s*//", f.read(), re.M))
        src = os.path.join(ROOT, "..", "..", "src", "rust", "kwick-checksums", "src")
        for name in os.listdir(src):
            with open(os.path.join(src, name), encoding="utf-8") as f:
                self.assertIsNone(re.search(r"^\s*//", f.read(), re.M), name)


if __name__ == "__main__":
    unittest.main()
