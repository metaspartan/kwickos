import importlib.machinery
import importlib.util
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-whats-using"))
FORCE_QUIT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-force-quit"))
DATA = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "whats-using"))
MENU = os.path.join(ROOT, "usr", "share", "kio", "servicemenus", "kwick-whats-using.desktop")
LAUNCHER = os.path.join(ROOT, "usr", "share", "applications", "kwick-whats-using.desktop")
POLICY = os.path.join(ROOT, "usr", "share", "polkit-1", "actions", "org.kwickos.whatsusing.policy")
NAUTILUS = os.path.join(ROOT, "etc", "skel", ".local", "share", "nautilus", "scripts", "Whats Using This")

_loader = importlib.machinery.SourceFileLoader("kwick_whats_using", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_whats_using", _loader)
wu = importlib.util.module_from_spec(_spec)
_loader.exec_module(wu)
POSIX = os.name == "posix"


def stat_line(pid, comm, ppid=1, state="S", start=1000):
    fields = [state, str(ppid)] + ["0"] * 17 + [str(start)] + ["0"] * 10
    return "%d (%s) %s\n" % (pid, comm, " ".join(fields))


class FakeApps:
    def __init__(self, table):
        self.table = table

    def find(self, *keys):
        for k in keys:
            if k and k.lower() in self.table:
                return self.table[k.lower()]
        return None


class FakeIcons:
    def find(self, name):
        return "/icons/%s.svg" % name if name else ""


class FakeFQ:
    SESSION = {"plasmashell", "kwin_wayland", "systemd"}

    def __init__(self, table=None):
        self.table = table or {}

    def Apps(self):
        return FakeApps(self.table)

    def Icons(self):
        return FakeIcons()

    def session_component(self, p):
        return p.comm in self.SESSION or p.base in self.SESSION


@unittest.skipUnless(POSIX, "needs symlinks")
class Scanner(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-whats-using-test-")
        self.proc = os.path.join(self.tmp, "proc")
        self.sys = os.path.join(self.tmp, "sys")
        self.media = os.path.join(self.tmp, "media", "USB Stick")
        os.makedirs(os.path.join(self.media, "Movies"))
        os.makedirs(self.proc)
        self.movie = self.file(os.path.join(self.media, "Movies", "movie.mkv"))
        self.notes = self.file(os.path.join(self.tmp, "notes.txt"))
        self.mounts = [("/", "/dev/sda1"), (self.media, "/dev/sdb1")]
        self.write_mounts()

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write_mounts(self):
        os.makedirs(os.path.join(self.proc, "self"), exist_ok=True)
        lines = ["%d 1 8:%d / %s rw,relatime shared:1 - ext4 %s rw" % (20 + i, i, p.replace(" ", "\\040"), s) for i, (p, s) in enumerate(self.mounts)]
        with open(os.path.join(self.proc, "self", "mountinfo"), "w") as f:
            f.write("\n".join(lines) + "\n")

    def file(self, path, data="x"):
        with open(path, "w") as f:
            f.write(data)
        return path

    def add(self, pid, comm, uid=None, fds=(), cwd="/", exe=None, maps=(), ppid=1, start=1000, argv=None, state="S", hide_fd=False):
        uid = os.getuid() if uid is None else uid
        d = os.path.join(self.proc, str(pid))
        os.makedirs(d)
        self.file(os.path.join(d, "stat"), stat_line(pid, comm, ppid, state, start))
        self.file(os.path.join(d, "status"), "Name:\t%s\nUid:\t%d\t%d\t%d\t%d\n" % (comm, uid, uid, uid, uid))
        with open(os.path.join(d, "cmdline"), "wb") as f:
            f.write(b"\0".join(a.encode() for a in (argv or ["/usr/bin/" + comm])) + b"\0")
        os.symlink(exe or "/usr/bin/" + comm, os.path.join(d, "exe"))
        os.symlink(cwd, os.path.join(d, "cwd"))
        os.symlink("/", os.path.join(d, "root"))
        if hide_fd:
            os.symlink(os.path.join(self.tmp, "nowhere"), os.path.join(d, "fd"))
        else:
            os.makedirs(os.path.join(d, "fd"))
            for i, target in enumerate(fds):
                os.symlink(target, os.path.join(d, "fd", str(i)))
        lines = ["7f0000000000-7f0000001000 r--p 00000000 08:11 1234                       %s" % m for m in maps]
        lines.append("7ffd00000000-7ffd00021000 rw-p 00000000 00:00 0                          [stack]")
        self.file(os.path.join(d, "maps"), "\n".join(lines) + "\n")
        return "%d:%d" % (pid, start)

    def target(self, path):
        return wu.resolve_target(path, self.proc)

    def scan(self, *paths, skip=()):
        return wu.scan([self.target(p) for p in paths], self.proc, skip)

    def test_open_file_cwd_and_maps(self):
        self.add(100, "vlc", fds=["/dev/null", "socket:[123]", "pipe:[9]", self.movie])
        self.add(101, "bash", cwd=os.path.join(self.media, "Movies"))
        self.add(102, "python3", maps=["/usr/lib/libc.so.6", self.movie])
        self.add(103, "other", fds=[self.notes], cwd=self.tmp)
        found, hidden = self.scan(self.media)
        got = {p["comm"]: [(i["path"], i["kinds"]) for i in p["items"]] for p in found}
        self.assertEqual(got, {"vlc": [(self.movie, ["fd"])], "bash": [(os.path.join(self.media, "Movies"), ["cwd"])],
                               "python3": [(self.movie, ["map"])]})
        self.assertEqual(hidden, 0)

    def test_file_target_matches_only_that_file(self):
        self.add(100, "vlc", fds=[self.movie])
        self.add(101, "bash", cwd=os.path.join(self.media, "Movies"))
        self.add(102, "kate", fds=[self.movie + ".part"])
        found, _ = self.scan(self.movie)
        self.assertEqual([p["comm"] for p in found], ["vlc"])

    def test_prefix_is_not_a_parent(self):
        sibling = self.media + " 2"
        os.makedirs(sibling)
        self.add(100, "cp", fds=[self.file(os.path.join(sibling, "a"))])
        self.assertEqual(self.scan(self.media)[0], [])

    def test_deleted_files_and_folders(self):
        self.add(100, "app", fds=[self.movie + " (deleted)", os.path.join(self.media, "Movies")])
        found, _ = self.scan(self.media)
        items = {i["path"]: (i["kinds"], i["deleted"]) for i in found[0]["items"]}
        self.assertEqual(items, {self.movie: (["fd"], True), os.path.join(self.media, "Movies"): (["dir"], False)})

    def test_running_program_from_drive(self):
        exe = self.file(os.path.join(self.media, "tool"))
        self.add(100, "tool", exe=exe, maps=[exe])
        found, _ = self.scan(self.media)
        groups = wu.build_groups(found, [self.target(self.media)])
        self.assertEqual(groups[0]["procs"][0]["items"][0]["kinds"], ["exe"])
        self.assertEqual(groups[0]["procs"][0]["items"][0]["text"], "Running program")

    def test_skips_zombies_kernel_threads_and_self(self):
        self.add(100, "dead", fds=[self.movie], state="Z")
        self.add(101, "kworker/0:1", fds=[self.movie], ppid=2)
        self.add(102, "me", fds=[self.movie])
        self.assertEqual(self.scan(self.media, skip={102})[0], [])

    def test_unreadable_other_users_are_counted(self):
        self.add(100, "rootd", uid=os.getuid() + 1, hide_fd=True)
        self.add(101, "mine", hide_fd=True)
        real = os.listdir

        def listdir(path):
            if os.path.basename(path) == "fd":
                raise PermissionError(path)
            return real(path)

        with mock.patch.object(wu.os, "listdir", listdir):
            found, hidden = self.scan(self.media)
        self.assertEqual((found, hidden), ([], 1))

    def test_drive_target(self):
        t = self.target(self.media)
        self.assertEqual((t["kind"], t["device"], t["mount"]), ("drive", "/dev/sdb1", self.media))
        self.assertEqual(self.target(os.path.join(self.media, "Movies"))["kind"], "folder")
        self.assertEqual(self.target(self.movie)["mount"], self.media)
        self.assertEqual(self.target(self.tmp)["kind"], "folder")

    def test_missing_and_remote_targets(self):
        self.assertEqual(self.target(os.path.join(self.tmp, "gone"))["error"], "This item no longer exists.")
        self.assertTrue(wu.resolve_target("smb://host/share", self.proc)["error"])
        self.assertEqual(self.scan(os.path.join(self.tmp, "gone")), ([], 0))

    def test_mount_escapes(self):
        self.assertEqual(wu.mount_table(self.proc)[1]["point"], self.media)

    def test_labels(self):
        roots = [(self.media, True)]
        self.assertEqual(wu.label(self.movie, roots), "USB Stick/Movies/movie.mkv")
        self.assertEqual(wu.label(self.media, roots), "USB Stick")
        self.assertEqual(wu.label(self.notes, [(self.notes, False)]), "notes.txt")
        self.assertEqual(wu.label("/etc/x", [("/", True)]), "/etc/x")

    def test_kernel_holders(self):
        inner = os.path.join(self.media, "Movies")
        self.mounts.append((inner, "/dev/sdc1"))
        self.write_mounts()
        os.makedirs(os.path.join(self.sys, "block", "loop0", "loop"))
        self.file(os.path.join(self.sys, "block", "loop0", "loop", "backing_file"), self.movie + "\n")
        os.makedirs(os.path.join(self.sys, "block", "loop1", "loop"))
        self.file(os.path.join(self.sys, "block", "loop1", "loop", "backing_file"), self.notes + "\n")
        got = wu.kernel_holders([self.target(self.media)], self.proc, self.sys)
        self.assertEqual([(k["kind"], k["path"]) for k in got], [("mount", inner), ("loop", self.movie)])

    def test_groups_by_app_and_resolves_parents(self):
        me = os.getuid()
        self.add(50, "konsole", fds=[])
        self.add(100, "vlc", fds=[self.movie], start=5)
        self.add(101, "vlc", fds=[self.movie], start=6)
        self.add(102, "bash", cwd=self.media, ppid=50)
        self.add(103, "plasmashell", cwd=self.media)
        self.add(104, "rsync", fds=[self.movie], ppid=1)
        self.add(105, "sshd", uid=me + 1, fds=[self.movie])
        fq = FakeFQ({"vlc": {"id": "vlc", "Name": "VLC media player", "Icon": "vlc"},
                     "konsole": {"id": "org.kde.konsole", "Name": "Konsole", "Icon": "utilities-terminal"}})
        namer = wu.Namer(self.proc, fq)
        found, _ = self.scan(self.media)
        groups = wu.build_groups(found, [self.target(self.media)], me, namer)
        by = {g["name"]: g for g in groups}
        self.assertEqual(set(by), {"VLC media player", "Konsole", "plasmashell", "rsync", "sshd"})
        self.assertEqual(by["VLC media player"]["pids"], [100, 101])
        self.assertEqual(by["VLC media player"]["tokens"], ["100:5", "101:6"])
        self.assertEqual(by["VLC media player"]["icon"], "/icons/vlc.svg")
        self.assertEqual(by["Konsole"]["procs"][0]["name"], "bash")
        self.assertEqual(by["Konsole"]["procs"][0]["items"][0]["text"], "Working folder")
        self.assertTrue(by["plasmashell"]["protected"])
        self.assertEqual(by["plasmashell"]["tokens"], [])
        self.assertFalse(by["sshd"]["mine"])
        self.assertEqual(groups[-1]["name"], "sshd")
        self.assertEqual([g["name"] for g in groups if g["mine"]][-1], "plasmashell")

    def test_item_limit(self):
        files = [self.file(os.path.join(self.media, "f%03d" % i)) for i in range(wu.ITEMS + 7)]
        self.add(100, "indexer", fds=files)
        found, _ = self.scan(self.media)
        g = wu.build_groups(found, [self.target(self.media)])[0]
        self.assertEqual((len(g["procs"][0]["items"]), g["procs"][0]["more"]), (wu.ITEMS, 7))

    def test_block_device_target(self):
        t = {"path": "/dev/sdb1", "kind": "device", "roots": [["/dev/sdb1", False], [self.media, True]], "error": ""}
        self.add(100, "vlc", fds=[self.movie])
        self.add(101, "dd", fds=["/dev/sdb1"])
        found, _ = wu.scan([t], self.proc)
        self.assertEqual(sorted(p["comm"] for p in found), ["dd", "vlc"])


@unittest.skipUnless(POSIX, "needs signals and /proc")
class Ending(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="kwick-whats-using-end-")
        self.target = os.path.join(self.tmp, "held.bin")
        with open(self.target, "w") as f:
            f.write("x")
        self.state = os.path.join(self.tmp, "state.json")
        self.procs = []

    def tearDown(self):
        for p in self.procs:
            if p.poll() is None:
                p.kill()
            p.wait()
            p.stdout.close()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def hold(self, ignore_term=False):
        code = "import signal,sys,time\nf=open(sys.argv[1])\n"
        if ignore_term:
            code += "signal.signal(signal.SIGTERM, signal.SIG_IGN)\n"
        code += "print('ready', flush=True)\nwhile True: time.sleep(0.05)\n"
        p = subprocess.Popen([sys.executable, "-c", code, self.target], stdout=subprocess.PIPE, text=True)
        self.procs.append(p)
        self.assertEqual(p.stdout.readline().strip(), "ready")
        return p

    def session(self):
        s = wu.Session([wu.resolve_target(self.target)], self.state, namer=wu.Namer(fq=FakeFQ()))
        s.tick()
        return s

    def snap(self):
        with open(self.state, encoding="utf-8") as f:
            return json.load(f)

    def request(self, op, *tokens):
        p = subprocess.run([sys.executable, "-I", SCRIPT, "request", self.state, op] + list(tokens), capture_output=True, text=True, timeout=30)
        self.assertEqual(p.returncode, 0, p.stderr)

    def wait_for(self, s, cond, limit=8):
        deadline = time.monotonic() + limit
        while time.monotonic() < deadline:
            s.tick()
            if cond(self.snap()):
                return self.snap()
            time.sleep(0.05)
        self.fail("timed out: %s" % json.dumps(self.snap())[:400])

    def test_end_and_force_end(self):
        old = wu.WAIT
        wu.WAIT = 0.5
        try:
            polite = self.hold()
            stubborn = self.hold(ignore_term=True)
            s = self.session()
            snap = self.snap()
            pids = sorted(p for g in snap["groups"] for p in g["pids"])
            self.assertEqual(pids, sorted([polite.pid, stubborn.pid]))
            self.assertTrue(snap["scanned"])
            tokens = [t for g in snap["groups"] for t in g["tokens"]]
            self.request("end", *tokens)
            snap = self.wait_for(s, lambda v: polite.poll() is not None and list(v["ending"].values()) == ["stuck"])
            stuck = list(snap["ending"])
            self.assertEqual(stuck[0].split(":")[0], str(stubborn.pid))
            self.request("kill", *stuck)
            self.wait_for(s, lambda v: v["groups"] == [] and v["ending"] == {})
            self.assertEqual(stubborn.wait(5), -signal.SIGKILL)
        finally:
            wu.WAIT = old

    def test_end_all_and_bad_tokens(self):
        p = self.hold()
        s = self.session()
        self.request("end", "1:1", "%d:999" % p.pid)
        s.tick()
        self.assertIsNone(p.poll())
        self.request("endall")
        self.wait_for(s, lambda v: v["groups"] == [])
        self.assertIsNotNone(p.wait(5))

    def test_request_rejects_unknown_ops(self):
        p = subprocess.run([sys.executable, "-I", SCRIPT, "request", self.state, "rm"], capture_output=True, text=True, timeout=30)
        self.assertEqual(p.returncode, 2)

    def test_cli_table_and_json(self):
        holder = self.hold()
        env = dict(os.environ, KWICK_FORCE_QUIT=os.path.join(self.tmp, "missing"))
        for k in ("WAYLAND_DISPLAY", "DISPLAY"):
            env.pop(k, None)
        r = subprocess.run([sys.executable, "-I", SCRIPT, self.target], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("PID", r.stdout.splitlines()[0])
        self.assertTrue(any(l.split()[0] == str(holder.pid) and "held.bin  open file" in l for l in r.stdout.splitlines()[1:]), r.stdout)
        r = subprocess.run([sys.executable, "-I", SCRIPT, "--json", "--", self.target], capture_output=True, text=True, env=env, timeout=60)
        v = json.loads(r.stdout)
        self.assertEqual(r.returncode, 1)
        self.assertIn(holder.pid, [p for g in v["groups"] for p in g["pids"]])
        self.assertEqual(v["targets"][0]["kind"], "file")
        holder.kill()
        holder.wait()
        r = subprocess.run([sys.executable, "-I", SCRIPT, self.target], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 0)
        self.assertTrue(r.stdout.startswith("Nothing is using "))
        r = subprocess.run([sys.executable, "-I", SCRIPT, "open", "--", self.target], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 0)
        self.assertIn("Nothing is using", r.stdout)
        r = subprocess.run([sys.executable, "-I", SCRIPT, os.path.join(self.tmp, "gone")], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 2)

    def test_real_force_quit_names_processes(self):
        self.hold()
        old = wu.FORCE_QUIT
        wu.FORCE_QUIT = FORCE_QUIT
        try:
            fq = wu.load_force_quit()
        finally:
            wu.FORCE_QUIT = old
        self.assertIsNotNone(fq)
        r = wu.report([wu.resolve_target(self.target)], namer=wu.Namer(fq=fq))
        self.assertEqual(len(r["groups"]), 1)
        self.assertFalse(r["groups"][0]["protected"])


class Helpers(unittest.TestCase):
    def test_friendly_eject_errors(self):
        self.assertIn("still using", wu.friendly("Error unmounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.DeviceBusy: target is busy", "USB"))
        self.assertIn("wasn’t allowed", wu.friendly("GDBus.Error:org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain: Not authorized", "USB"))
        self.assertEqual(wu.friendly("", "USB"), "“USB” couldn’t be ejected.")

    def test_valid_proc(self):
        good = {"token": "5:6", "pid": 5, "ppid": 1, "uid": 0, "comm": "x", "base": "x", "start": "6", "items": [], "argv": []}
        self.assertTrue(wu.valid_proc(good))
        self.assertFalse(wu.valid_proc(dict(good, token="5")))
        self.assertFalse(wu.valid_proc(dict(good, pid="5")))
        self.assertFalse(wu.valid_proc([]))

    def test_items_text(self):
        items, more = wu.items_out([{"path": "/m/a", "kinds": ["map", "exe", "cwd"], "deleted": True}], [("/m", True)])
        self.assertEqual((items[0]["text"], items[0]["label"], more), ("Running program, working folder (deleted)", "m/a", 0))

    def test_unescape(self):
        self.assertEqual(wu.unescape("/media/a\\040b\\011c"), "/media/a b\tc")


class Integration(unittest.TestCase):
    def test_service_menu(self):
        with open(MENU, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("MimeType=all/all;inode/directory;", text)
        self.assertIn("Name=What’s Using This?", text)
        self.assertIn("Exec=kwick-whats-using open -- %F\n", text)
        with open(LAUNCHER, encoding="utf-8") as f:
            self.assertIn("Exec=kwick-whats-using open -- %F\n", f.read())

    def test_nautilus_script(self):
        self.assertRegex(os.path.basename(NAUTILUS), r"^[A-Za-z0-9 ._+@,=-]+$")
        with open(NAUTILUS, encoding="utf-8") as f:
            self.assertEqual(f.read(), '#!/bin/sh\nexec kwick-whats-using open -- "$@"\n')

    def test_policy(self):
        with open(POLICY, encoding="utf-8") as f:
            text = f.read()
        self.assertIn('<annotate key="org.freedesktop.policykit.exec.path">%s</annotate>' % wu.HELPER, text)
        self.assertIn("<allow_active>auth_admin_keep</allow_active>", text)

    def test_window_files(self):
        with open(os.path.join(DATA, "WhatsUsing.qml"), encoding="utf-8") as f:
            qml = f.read()
        bare = qml.replace('"{"', "")
        self.assertEqual(bare.count("{"), bare.count("}"))
        self.assertEqual(bare.count("("), bare.count(")"))
        self.assertIn("Nothing is using this.", qml)
        self.assertIn("You can move or delete it now.", qml)
        self.assertIn("You can eject it now.", qml)
        for op in ("end", "kill", "endall", "admin", "eject"):
            self.assertIn('request("%s"' % op, qml)
            self.assertIn(op, wu.OPS)
        self.assertTrue(os.path.isfile(os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-whats-using.svg")))

    def test_no_comments(self):
        with open(SCRIPT, encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.assertEqual([l for l in lines[1:] if l.lstrip().startswith("#")], [])
        with open(os.path.join(DATA, "WhatsUsing.qml"), encoding="utf-8") as f:
            self.assertIsNone(re.search(r"^\s*//", f.read(), re.M))


if __name__ == "__main__":
    unittest.main()
