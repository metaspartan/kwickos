import hashlib
import importlib.machinery
import importlib.util
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-checksums"))
DATA = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "checksums"))
MENU = os.path.join(ROOT, "usr", "share", "kio", "servicemenus", "kwick-checksums.desktop")
NAUTILUS = os.path.join(ROOT, "etc", "skel", ".local", "share", "nautilus", "scripts", "Checksums")

_loader = importlib.machinery.SourceFileLoader("kwick_checksums", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_checksums", _loader)
ck = importlib.util.module_from_spec(_spec)
_loader.exec_module(ck)

DATA_BYTES = b"KwickOS checksum test\n" * 100000


def digests(data):
    return {"md5": hashlib.md5(data).hexdigest(), "sha1": hashlib.sha1(data).hexdigest(), "sha256": hashlib.sha256(data).hexdigest(),
            "sha512": hashlib.sha512(data).hexdigest(), "sha3_256": hashlib.sha3_256(data).hexdigest(),
            "sha3_512": hashlib.sha3_512(data).hexdigest(), "blake2b": hashlib.blake2b(data).hexdigest()}


class Hashing(unittest.TestCase):
    def test_one_pass_matches_hashlib(self):
        seen = []
        got = ck.hash_stream(io.BytesIO(DATA_BYTES), progress=seen.append)
        self.assertEqual(got, digests(DATA_BYTES))
        self.assertEqual(seen[-1], len(DATA_BYTES))
        self.assertEqual(seen, sorted(seen))
        self.assertGreater(len(seen), 1)

    def test_empty_input(self):
        self.assertEqual(ck.hash_stream(io.BytesIO(b"")), digests(b""))

    def test_cancel_stops_reading(self):
        calls = []

        def cancelled():
            calls.append(1)
            return len(calls) > 1

        self.assertIsNone(ck.hash_stream(io.BytesIO(DATA_BYTES), cancelled=cancelled))

    def test_labels_and_lengths(self):
        d = digests(b"x")
        for algo, label in ck.ALGOS:
            self.assertEqual(len(d[algo]), ck.LENGTHS[algo], label)

    def test_human_size(self):
        self.assertEqual(ck.human_size(1), "1 byte")
        self.assertEqual(ck.human_size(999), "999 bytes")
        self.assertEqual(ck.human_size(1500), "1.5 KB")
        self.assertEqual(ck.human_size(4700000000), "4.7 GB")


class Compare(unittest.TestCase):
    def setUp(self):
        self.d = digests(DATA_BYTES)
        self.files = [{"name": "a.iso", "state": "done", "hashes": self.d}, {"name": "b.iso", "state": "done", "hashes": digests(b"b")}]

    def test_detects_each_algorithm(self):
        for algo, label in ck.ALGOS:
            r = ck.match_expected(self.d[algo], self.files)
            self.assertEqual((r["status"], r["algo"], r["label"], r["file"]), ("match", algo, label, 0))

    def test_case_and_whitespace_tolerant(self):
        v = self.d["sha256"].upper()
        spaced = "  " + " ".join(v[i:i + 8] for i in range(0, 64, 8)) + "\n"
        self.assertEqual(ck.match_expected(spaced, self.files)["algo"], "sha256")
        colons = ":".join(self.d["md5"][i:i + 2] for i in range(0, 32, 2))
        self.assertEqual(ck.match_expected(colons, self.files)["algo"], "md5")

    def test_prefixes_and_sums_lines(self):
        self.assertEqual(ck.match_expected("sha256:" + self.d["sha256"], self.files)["algo"], "sha256")
        self.assertEqual(ck.match_expected("SHA512 (a.iso) = " + self.d["sha512"], self.files)["algo"], "sha512")
        self.assertEqual(ck.match_expected(self.d["blake2b"] + "  a.iso", self.files)["algo"], "blake2b")
        sri = "sha256-" + __import__("base64").b64encode(bytes.fromhex(self.d["sha256"])).decode()
        self.assertEqual(ck.match_expected(sri, self.files)["algo"], "sha256")

    def test_matches_second_file(self):
        r = ck.match_expected(digests(b"b")["sha3_512"], self.files)
        self.assertEqual((r["status"], r["file"], r["name"]), ("match", 1, "b.iso"))

    def test_no_match_invalid_empty_pending(self):
        r = ck.match_expected("0" * 64, self.files)
        self.assertEqual(r["status"], "nomatch")
        self.assertEqual(r["kinds"], ["SHA-256", "SHA3-256"])
        self.assertEqual(ck.match_expected("hello world", self.files)["status"], "invalid")
        self.assertEqual(ck.match_expected("abc123", self.files)["status"], "invalid")
        self.assertEqual(ck.match_expected("   ", self.files)["status"], "empty")
        busy = [{"name": "c", "state": "hashing", "hashes": {}}]
        self.assertEqual(ck.match_expected("0" * 40, busy)["status"], "pending")


class Siblings(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="kwick-checksums-test-")
        self.path = self.write("disk image.iso", DATA_BYTES)
        self.d = digests(DATA_BYTES)

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def write(self, name, data):
        p = os.path.join(self.dir, name)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "wb") as f:
            f.write(data if isinstance(data, bytes) else data.encode())
        return p

    def checks(self):
        return [(c["source"], c["algo"], c["ok"]) for c in ck.checks_for(self.path, self.d)]

    def test_no_siblings(self):
        self.write("notes.txt", "hello")
        self.assertEqual(self.checks(), [])

    def test_gnu_sums_file(self):
        self.write("SHA256SUMS", "%s *disk image.iso\n%s  other.iso\n" % (self.d["sha256"], "1" * 64))
        self.assertEqual(self.checks(), [("SHA256SUMS", "sha256", True)])

    def test_bsd_tagged_file(self):
        self.write("Fedora-CHECKSUM", "# disk image.iso: 1 bytes\nSHA256 (disk image.iso) = %s\nSHA512 (disk image.iso) = %s\n" % (self.d["sha256"], "f" * 128))
        self.assertEqual(self.checks(), [("Fedora-CHECKSUM", "sha256", True), ("Fedora-CHECKSUM", "sha512", False)])

    def test_dedicated_bare_hash(self):
        self.write("disk image.iso.sha256", self.d["sha256"].upper() + "\n")
        self.write("disk image.iso.md5", "0" * 32 + "\n")
        self.assertEqual(sorted(self.checks()), [("disk image.iso.md5", "md5", False), ("disk image.iso.sha256", "sha256", True)])

    def test_sha3_and_blake2_named_files(self):
        self.write("disk image.iso.sha3-512", "%s  disk image.iso\n" % self.d["sha3_512"])
        self.write("B2SUMS", "%s  disk image.iso\n" % self.d["blake2b"])
        self.assertEqual(sorted(self.checks()), [("B2SUMS", "blake2b", True), ("disk image.iso.sha3-512", "sha3_512", True)])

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

    def test_file_itself_is_not_a_sums_file(self):
        self.assertFalse(ck.is_sums_file("SHA256SUMS", "SHA256SUMS"))
        self.assertTrue(ck.is_sums_file("SHA256SUMS", "x.iso"))
        self.assertTrue(ck.is_sums_file("x.iso.sha256sum", "x.iso"))
        self.assertTrue(ck.is_sums_file("release.md5", "x.iso"))
        self.assertFalse(ck.is_sums_file("x.iso.sig", "x.iso"))
        self.assertFalse(ck.is_sums_file("readme.txt", "x.iso"))


class Job(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="kwick-checksums-job-")

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_files_folders_and_missing(self):
        f = os.path.join(self.dir, "a.bin")
        with open(f, "wb") as h:
            h.write(b"abc")
        os.mkdir(os.path.join(self.dir, "folder"))
        state = os.path.join(self.dir, "state.json")
        job = ck.Job([f, os.path.join(self.dir, "folder"), os.path.join(self.dir, "gone"), "sftp://host/x"], state)
        self.assertTrue(job.run())
        with open(state, encoding="utf-8") as h:
            snap = json.load(h)
        self.assertTrue(snap["finished"])
        self.assertEqual([x["state"] for x in snap["files"]], ["done", "skipped", "skipped", "skipped"])
        self.assertEqual(snap["files"][0]["hashes"], digests(b"abc"))
        self.assertEqual(snap["files"][1]["kind"], "folder")
        self.assertEqual(snap["done"], snap["total"])
        self.assertEqual([a["id"] for a in snap["algos"]], [a for a, _ in ck.ALGOS])

    def test_file_uri(self):
        f = os.path.join(self.dir, "a b.bin")
        with open(f, "wb") as h:
            h.write(b"")
        if os.name == "posix":
            self.assertEqual(ck.local_path("file://" + f.replace(" ", "%20")), f)
        self.assertIsNone(ck.local_path("smb://host/share/x"))

    def test_cancelled_job_is_not_finished(self):
        f = os.path.join(self.dir, "a.bin")
        with open(f, "wb") as h:
            h.write(DATA_BYTES)
        job = ck.Job([f])
        self.assertFalse(job.run(cancelled=lambda: True))
        self.assertFalse(job.finished)

    def test_cli_print_and_compare(self):
        f = os.path.join(self.dir, "a.bin")
        with open(f, "wb") as h:
            h.write(b"abc")
        env = dict(os.environ)
        for k in ("WAYLAND_DISPLAY", "DISPLAY"):
            env.pop(k, None)
        p = subprocess.run([sys.executable, "-I", SCRIPT, "print", "--", f], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn(hashlib.sha256(b"abc").hexdigest(), p.stdout)
        self.assertIn("BLAKE2b", p.stdout)
        p = subprocess.run([sys.executable, "-I", SCRIPT, "compare", hashlib.sha1(b"abc").hexdigest().upper(), "--", f], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(p.returncode, 0)
        self.assertIn("SHA-1", p.stdout)
        p = subprocess.run([sys.executable, "-I", SCRIPT, "--", f], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(p.returncode, 0)
        self.assertIn(hashlib.md5(b"abc").hexdigest(), p.stdout)

    def test_match_command_reads_state(self):
        f = os.path.join(self.dir, "a.bin")
        with open(f, "wb") as h:
            h.write(b"abc")
        state = os.path.join(self.dir, "state.json")
        ck.Job([f], state).run()
        p = subprocess.run([sys.executable, "-I", SCRIPT, "match", state, "--", " " + hashlib.sha3_256(b"abc").hexdigest().upper() + " "],
                           capture_output=True, text=True, timeout=60)
        r = json.loads(p.stdout)
        self.assertEqual((r["status"], r["algo"]), ("match", "sha3_256"))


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
        for algo, _ in ck.ALGOS:
            self.assertIn('id: "%s"' % algo, qml)
        self.assertTrue(os.path.isfile(os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-checksums.svg")))

    def test_no_comments(self):
        with open(SCRIPT, encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.assertEqual([l for l in lines[1:] if l.lstrip().startswith("#")], [])
        with open(os.path.join(DATA, "Checksums.qml"), encoding="utf-8") as f:
            self.assertIsNone(re.search(r"^\s*//", f.read(), re.M))


if __name__ == "__main__":
    unittest.main()
