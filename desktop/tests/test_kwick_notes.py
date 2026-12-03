import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import rustbin

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..", "rootfs")
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
CRATE = os.path.join(REPO, "src", "rust", "kwick-notes")
WRAPPER = os.path.join(ROOT, "usr", "bin", "kwick-notes")
QML = os.path.join(ROOT, "usr", "share", "kwick", "notes")
LAUNCHER = os.path.join(ROOT, "usr", "share", "applications", "kwick-notes.desktop")
KEYS = os.path.join(ROOT, "usr", "share", "kwick", "keys", "defaults.json")
BIN = os.environ.get("KWICK_NOTES_BACKEND_BIN") or rustbin.rust_bin("usr/lib/kwick/notes/backend", "kwick-notes", "kwick-notes-backend") or os.path.join(CRATE, "target", "release", "kwick-notes-backend")


def read(p):
    with open(p, encoding="utf-8") as f:
        return f.read()


def usable():
    if not os.access(BIN, os.X_OK):
        return False
    try:
        return subprocess.run([BIN, "help"], capture_output=True, timeout=10).returncode == 0
    except OSError:
        return False


@unittest.skipUnless(usable(), "kwick-notes-backend is not built (cargo build --release in src/rust/kwick-notes, bash scripts/build-rust.sh native out/rust, or set KWICK_NOTES_BACKEND_BIN)")
class Backend(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-notes-serve-")
        self.root = os.path.join(self.tmp, "Notes")
        self.env = dict(os.environ, KWICK_NOTES_DIR=self.root, XDG_CACHE_HOME=os.path.join(self.tmp, "cache"),
                        XDG_CONFIG_HOME=os.path.join(self.tmp, "config"), HOME=self.tmp, PATH="/usr/bin:/bin")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def serve(self, reqs):
        p = subprocess.run([BIN, "serve"], input="".join(json.dumps(r) + "\n" for r in reqs), capture_output=True, text=True, env=self.env, timeout=30)
        out = {}
        for line in p.stdout.splitlines():
            j = json.loads(line)
            out[j["id"]] = j
        return out

    def cli(self, *args, **kw):
        return subprocess.run([BIN] + list(args), capture_output=True, text=True, env=self.env, timeout=30, **kw)

    def test_round_trip(self):
        out = self.serve([
            {"id": 1, "cmd": "init", "args": {}},
            {"id": 2, "cmd": "create", "args": {"folder": ""}},
            {"id": 3, "cmd": "save", "args": {"id": "New Note.md", "body": "# Hello\n\nworld _u_ and **bold _x**_\n"}},
            {"id": 4, "cmd": "read", "args": {"id": "Hello.md"}},
            {"id": 5, "cmd": "search", "args": {"q": "WORLD"}},
            {"id": 6, "cmd": "read", "args": {"id": "../x.md"}},
            {"id": 7, "cmd": "nope", "args": {}},
            {"id": 8, "cmd": "config", "args": {"sort": "title"}},
            {"id": 9, "cmd": "list", "args": {}},
        ])
        self.assertEqual(out[1]["rc"], 0)
        self.assertEqual(out[1]["out"]["notes"], [])
        self.assertEqual(out[2]["out"]["id"], "New Note.md")
        self.assertEqual(out[3]["out"]["id"], "Hello.md")
        self.assertEqual(out[4]["out"]["body"], "# Hello\n\nworld <u>u</u> and **bold <u>x</u>**\n")
        self.assertTrue(out[4]["out"]["rich"])
        self.assertIsInstance(out[4]["out"]["mtime"], str)
        self.assertEqual(out[5]["out"]["results"][0]["id"], "Hello.md")
        self.assertEqual(out[6]["rc"], 1)
        self.assertIn("error", out[6]["out"])
        self.assertEqual(out[7]["rc"], 1)
        self.assertEqual(out[8]["out"]["sort"], "title")
        self.assertEqual(json.loads(read(os.path.join(self.tmp, "config", "kwick", "notes.json")))["sort"], "title")
        note = out[9]["out"]["notes"][0]
        self.assertEqual((note["title"], note["snippet"], note["folder"]), ("Hello", "world u and bold x", ""))
        text = read(os.path.join(self.root, "Hello.md"))
        self.assertTrue(text.startswith("---\ncreated: "))
        self.assertIn("\nmodified: ", text)

    def test_files_from_elsewhere_are_notes(self):
        os.makedirs(os.path.join(self.root, "Work"))
        with open(os.path.join(self.root, "Work", "plan.md"), "w") as f:
            f.write("---\npinned: yes\ntags:\n  - a\n---\nPlan\n\n| a | b |\n|---|---|\n")
        out = self.serve([{"id": 1, "cmd": "list", "args": {}}, {"id": 2, "cmd": "read", "args": {"id": "Work/plan.md"}},
                          {"id": 3, "cmd": "pin", "args": {"id": "Work/plan.md", "on": False}}])
        n = out[1]["out"]["notes"][0]
        self.assertTrue(n["pinned"])
        self.assertEqual(out[1]["out"]["folders"][0]["id"], "Work")
        self.assertFalse(out[2]["out"]["rich"])
        self.assertIn("tags:\n  - a\n", read(os.path.join(self.root, "Work", "plan.md")))
        self.assertNotIn("pinned", read(os.path.join(self.root, "Work", "plan.md")))

    def test_trash_and_recover(self):
        out = self.serve([
            {"id": 1, "cmd": "folder-create", "args": {"name": "Work"}},
            {"id": 2, "cmd": "create", "args": {"folder": "Work", "body": "Report\n"}},
            {"id": 3, "cmd": "delete", "args": {"id": "Work/Report.md"}},
            {"id": 4, "cmd": "search", "args": {"q": "report"}},
            {"id": 5, "cmd": "restore", "args": {"id": ".trash/Report.md"}},
        ])
        self.assertEqual(out[3]["out"]["folder"], ".trash")
        self.assertEqual(out[3]["out"]["from"], "Work")
        self.assertEqual(out[4]["out"]["results"], [])
        self.assertEqual(out[5]["out"]["id"], "Work/Report.md")

    def test_cli(self):
        r = self.cli("new", input="Groceries\n\neggs\n")
        self.assertEqual(r.returncode, 0)
        self.assertTrue(r.stdout.strip().endswith("Groceries.md"))
        r = self.cli("search", "eggs")
        self.assertEqual(r.returncode, 0)
        self.assertIn("Groceries.md: eggs", r.stdout)
        self.assertEqual(self.cli("search", "zzz").returncode, 1)
        self.assertEqual(json.loads(self.cli("list", "--json").stdout)[0]["title"], "Groceries")
        out = os.path.join(self.tmp, "g.txt")
        self.assertEqual(self.cli("export", "Groceries.md", out).returncode, 0)
        self.assertEqual(read(out), "Groceries\n\neggs\n")

    def test_starts_fast(self):
        for i in range(300):
            os.makedirs(self.root, exist_ok=True)
            with open(os.path.join(self.root, "n%03d.md" % i), "w") as f:
                f.write("Note %d\n\n%s\n" % (i, "lorem ipsum " * 50))
        self.serve([{"id": 1, "cmd": "init", "args": {}}])
        t = time.monotonic()
        out = self.serve([{"id": 1, "cmd": "init", "args": {}}, {"id": 2, "cmd": "search", "args": {"q": "note 29"}}])
        self.assertLess(time.monotonic() - t, 2.0)
        self.assertEqual(len(out[1]["out"]["notes"]), 300)


class Packaging(unittest.TestCase):
    def test_crate(self):
        cargo = read(os.path.join(CRATE, "Cargo.toml"))
        self.assertIn('name = "kwick-notes-backend"', cargo)
        self.assertIn("[dependencies]\n\n", cargo)
        self.assertTrue(os.path.isfile(os.path.join(CRATE, "Cargo.lock")))
        self.assertEqual(read(os.path.join(CRATE, "install-path")).split(), ["kwick-notes-backend", "usr/lib/kwick/notes/backend"])
        self.assertIn("cargo build --release --locked", read(os.path.join(REPO, "scripts", "build-rust.sh")))
        self.assertFalse(os.path.exists(os.path.join(ROOT, "usr", "lib", "kwick", "notes", "backend")))

    def test_wrapper(self):
        text = read(WRAPPER)
        self.assertTrue(text.startswith("#!/bin/sh\n"))
        self.assertIn("KWICK_APP_ID=kwick-notes", text)
        self.assertIn("KWICK_APP_SINGLE=1", text)
        self.assertIn("/usr/share/kwick/notes", text)
        self.assertIn("/usr/lib/kwick/notes/backend", text)

    def test_launcher(self):
        text = read(LAUNCHER)
        self.assertIn("Name=Notes\n", text)
        self.assertIn("Icon=kwick-notes\n", text)
        self.assertIn("Exec=kwick-notes %F\n", text)
        self.assertIn("StartupWMClass=kwick-notes\n", text)
        self.assertIn("Actions=new-note;quick-note;\n", text)

    def test_icons(self):
        for theme in ("KwickOS", "KwickOS-Fluent", "KwickOS-Linux", "hicolor"):
            p = os.path.join(ROOT, "usr", "share", "icons", theme, "scalable", "apps", "kwick-notes.svg")
            self.assertTrue(os.path.isfile(p), p)
            self.assertIn("<svg", read(p))

    def test_qml_present(self):
        for name in ("Main.qml", "Look.qml", "Glyph.qml", "Editor.qml", "NoteList.qml", "Sidebar.qml", "Backend.qml", "qmldir"):
            self.assertTrue(os.path.isfile(os.path.join(QML, name)), name)
        self.assertIn('"/usr/lib/kwick/notes/backend"', read(os.path.join(QML, "Backend.qml")))

    def test_quick_note_shortcut(self):
        data = json.loads(read(KEYS))
        a = [x for x in data["actions"] if x["id"] == "quicknote"]
        self.assertEqual(len(a), 1)
        self.assertEqual(a[0]["command"], "kwick-notes --quick")

    def test_not_pinned_to_dock(self):
        for base, _, files in os.walk(os.path.join(ROOT, "etc")):
            for f in files:
                p = os.path.join(base, f)
                try:
                    text = read(p)
                except (UnicodeDecodeError, OSError):
                    continue
                self.assertNotIn("kwick-notes.desktop", text, p)


if __name__ == "__main__":
    unittest.main()
