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

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from rustbin import needs_rust_bin, rust_bin

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
REPO = os.path.abspath(os.path.join(ROOT, "..", ".."))
BIN = "usr/bin/kwick-whats-using"
SCRIPT = rust_bin(BIN)
FORCE_QUIT = rust_bin("usr/bin/kwick-force-quit")
DATA = os.path.abspath(os.path.join(ROOT, "usr", "share", "kwick", "whats-using"))
MENU = os.path.join(ROOT, "usr", "share", "kio", "servicemenus", "kwick-whats-using.desktop")
LAUNCHER = os.path.join(ROOT, "usr", "share", "applications", "kwick-whats-using.desktop")
POLICY = os.path.join(ROOT, "usr", "share", "polkit-1", "actions", "org.kwickos.whatsusing.policy")
NAUTILUS = os.path.join(ROOT, "etc", "skel", ".local", "share", "nautilus", "scripts", "Whats Using This")
CRATE = os.path.join(REPO, "src", "rust", "kwick-whats-using")
OPS = ("end", "kill", "endall", "admin", "eject", "refresh")
POSIX = os.name == "posix" and os.path.isdir("/proc/self")
BASE = 3900000


def stat_line(pid, comm, ppid=1, state="S", start=1000):
    fields = [state, str(ppid)] + ["0"] * 17 + [str(start)] + ["0"] * 10
    return "%d (%s) %s\n" % (pid, comm, " ".join(fields))


def env_for(tmp, **kw):
    env = dict(os.environ, HOME=tmp, XDG_CONFIG_HOME=os.path.join(tmp, "config"), XDG_DATA_HOME=os.path.join(tmp, "data"),
               XDG_DATA_DIRS=os.path.join(tmp, "share"), XDG_RUNTIME_DIR=os.path.join(tmp, "run"), KWICK_FORCE_QUIT=os.path.join(tmp, "missing"))
    for k in ("WAYLAND_DISPLAY", "DISPLAY"):
        env.pop(k, None)
    env.update(kw)
    return env


@needs_rust_bin(BIN)
@unittest.skipUnless(POSIX, "needs symlinks and /proc")
class Scanner(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="kwick-whats-using-test-"))
        self.proc = os.path.join(self.tmp, "proc")
        self.sys = os.path.join(self.tmp, "sys")
        self.media = os.path.join(self.tmp, "media", "USB Stick")
        os.makedirs(os.path.join(self.media, "Movies"))
        os.makedirs(self.proc)
        os.makedirs(os.path.join(self.tmp, "run"))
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
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as f:
            f.write(data)
        return path

    def add(self, pid, comm, uid=None, fds=(), cwd="/", exe=None, maps=(), ppid=1, start=1000, argv=None, state="S"):
        pid += BASE
        uid = os.getuid() if uid is None else uid
        d = os.path.join(self.proc, str(pid))
        os.makedirs(d)
        self.file(os.path.join(d, "stat"), stat_line(pid, comm, ppid if ppid <= 2 else ppid + BASE, state, start))
        self.file(os.path.join(d, "status"), "Name:\t%s\nUid:\t%d\t%d\t%d\t%d\n" % (comm, uid, uid, uid, uid))
        with open(os.path.join(d, "cmdline"), "wb") as f:
            f.write(b"\0".join(a.encode() for a in (argv or ["/usr/bin/" + comm])) + b"\0")
        os.symlink(exe or "/usr/bin/" + comm, os.path.join(d, "exe"))
        os.symlink(cwd, os.path.join(d, "cwd"))
        os.symlink("/", os.path.join(d, "root"))
        os.makedirs(os.path.join(d, "fd"))
        for i, target in enumerate(fds):
            os.symlink(target, os.path.join(d, "fd", str(i)))
        lines = ["7f0000000000-7f0000001000 r--p 00000000 08:11 1234                       %s" % m for m in maps]
        lines.append("7ffd00000000-7ffd00021000 rw-p 00000000 00:00 0                          [stack]")
        self.file(os.path.join(d, "maps"), "\n".join(lines) + "\n")
        return "%d:%d" % (pid, start)

    def run_cli(self, *args, **env):
        e = env_for(self.tmp, KWICK_PROC=self.proc, KWICK_SYS=self.sys, **env)
        return subprocess.run([SCRIPT] + list(args), capture_output=True, text=True, env=e, timeout=60)

    def report(self, *paths, **env):
        r = self.run_cli("--json", "--", *paths, **env)
        self.assertNotIn(r.returncode, (127, -6), r.stderr)
        return r.returncode, json.loads(r.stdout)

    def held(self, *paths):
        _, v = self.report(*paths)
        return {p["name"]: [(i["path"], i["kinds"]) for i in p["items"]] for g in v["groups"] for p in g["procs"]}

    def test_open_file_cwd_and_maps(self):
        self.add(100, "vlc", fds=["/dev/null", "socket:[123]", "pipe:[9]", self.movie])
        self.add(101, "bash", cwd=os.path.join(self.media, "Movies"))
        self.add(102, "python3", maps=["/usr/lib/libc.so.6", self.movie])
        self.add(103, "other", fds=[self.notes], cwd=self.tmp)
        code, v = self.report(self.media)
        self.assertEqual(code, 1)
        got = {p["name"]: [(i["path"], i["kinds"]) for i in p["items"]] for g in v["groups"] for p in g["procs"]}
        self.assertEqual(got, {"vlc": [(self.movie, ["fd"])], "bash": [(os.path.join(self.media, "Movies"), ["cwd"])],
                               "python3": [(self.movie, ["map"])]})
        self.assertEqual(v["hidden"], 0)
        self.assertEqual(list(v), ["targets", "groups", "kernel", "hidden"])

    def test_file_target_matches_only_that_file(self):
        self.add(100, "vlc", fds=[self.movie])
        self.add(101, "bash", cwd=os.path.join(self.media, "Movies"))
        self.add(102, "kate", fds=[self.movie + ".part"])
        self.assertEqual(list(self.held(self.movie)), ["vlc"])

    def test_prefix_is_not_a_parent(self):
        sibling = self.media + " 2"
        self.add(100, "cp", fds=[self.file(os.path.join(sibling, "a"))])
        code, v = self.report(self.media)
        self.assertEqual((code, v["groups"]), (0, []))

    def test_deleted_files_and_folders(self):
        self.add(100, "app", fds=[self.movie + " (deleted)", os.path.join(self.media, "Movies")])
        _, v = self.report(self.media)
        items = {i["path"]: (i["kinds"], i["deleted"], i["text"]) for i in v["groups"][0]["procs"][0]["items"]}
        self.assertEqual(items, {self.movie: (["fd"], True, "Open file (deleted)"), os.path.join(self.media, "Movies"): (["dir"], False, "Open folder")})

    def test_running_program_from_drive(self):
        exe = self.file(os.path.join(self.media, "tool"))
        self.add(100, "tool", exe=exe, maps=[exe])
        _, v = self.report(self.media)
        item = v["groups"][0]["procs"][0]["items"][0]
        self.assertEqual((item["kinds"], item["text"], item["label"]), (["exe"], "Running program", "USB Stick/tool"))

    def test_skips_zombies_and_kernel_threads(self):
        self.add(100, "dead", fds=[self.movie], state="Z")
        self.add(101, "kworker/0:1", fds=[self.movie], ppid=2)
        self.assertEqual(self.report(self.media)[1]["groups"], [])

    def test_drive_target(self):
        _, v = self.report(self.media, os.path.join(self.media, "Movies"), self.movie, self.tmp)
        t = v["targets"]
        self.assertEqual((t[0]["kind"], t[0]["device"], t[0]["mount"], t[0]["name"]), ("drive", "/dev/sdb1", self.media, "USB Stick"))
        self.assertEqual(list(t[0]), ["arg", "path", "name", "kind", "mount", "device", "ejectable", "error"])
        self.assertEqual(t[1]["kind"], "folder")
        self.assertEqual(t[2]["mount"], self.media)
        self.assertEqual((t[3]["kind"], t[3]["mount"]), ("folder", "/"))

    def test_missing_and_remote_targets(self):
        code, v = self.report(os.path.join(self.tmp, "gone"), "smb://host/share")
        self.assertEqual(code, 2)
        self.assertEqual(v["targets"][0]["error"], "This item no longer exists.")
        self.assertEqual(v["targets"][1]["error"], "Only items on this computer can be checked.")
        self.assertEqual((v["groups"], v["hidden"]), ([], 0))
        r = self.run_cli(os.path.join(self.tmp, "gone"))
        self.assertEqual((r.returncode, r.stdout), (2, "%s: This item no longer exists.\n" % os.path.join(self.tmp, "gone")))
        _, v = self.report("file://" + self.media.replace(" ", "%20"))
        self.assertEqual(v["targets"][0]["path"], self.media)

    def test_labels_and_table(self):
        self.add(100, "vlc", fds=[self.movie, self.notes])
        r = self.run_cli(self.media)
        self.assertEqual(r.returncode, 1)
        self.assertEqual(r.stdout.splitlines()[0].split(), ["PID", "USER", "APP", "USING"])
        row = r.stdout.splitlines()[1]
        self.assertEqual(row.split()[0], str(BASE + 100))
        self.assertTrue(row.endswith("vlc  USB Stick/Movies/movie.mkv  open file"), row)
        self.assertEqual(r.stdout, "\n".join(l.rstrip() for l in r.stdout.splitlines()) + "\n")

    def test_kernel_holders(self):
        inner = os.path.join(self.media, "Movies")
        self.mounts.append((inner, "/dev/sdc1"))
        self.write_mounts()
        self.file(os.path.join(self.sys, "block", "loop0", "loop", "backing_file"), self.movie + "\n")
        self.file(os.path.join(self.sys, "block", "loop1", "loop", "backing_file"), self.notes + "\n")
        code, v = self.report(self.media)
        self.assertEqual(code, 1)
        self.assertEqual([(k["kind"], k["path"], k["device"]) for k in v["kernel"]], [("mount", inner, "/dev/sdc1"), ("loop", self.movie, "/dev/loop0")])
        r = self.run_cli(self.media)
        self.assertIn("-    kernel  Disk image attached as /dev/loop0  USB Stick/Movies/movie.mkv", r.stdout)

    def write_app(self, did, name, exe, icon):
        self.file(os.path.join(self.tmp, "share", "applications", did + ".desktop"), "[Desktop Entry]\nType=Application\nName=%s\nExec=%s\nIcon=%s\n" % (name, exe, icon))
        self.file(os.path.join(self.tmp, "share", "icons", "hicolor", "scalable", "apps", icon + ".svg"), "<svg/>")

    @unittest.skipUnless(FORCE_QUIT, "kwick-force-quit is not built")
    def test_groups_by_app_and_resolves_parents(self):
        me = os.getuid()
        self.write_app("vlc", "VLC media player", "vlc %U", "vlc")
        self.write_app("org.kde.konsole", "Konsole", "konsole", "utilities-terminal")
        self.add(50, "konsole")
        self.add(100, "vlc", fds=[self.movie], start=5)
        self.add(101, "vlc", fds=[self.movie], start=6)
        self.add(102, "bash", cwd=self.media, ppid=50)
        self.add(103, "plasmashell", cwd=self.media)
        self.add(104, "rsync", fds=[self.movie], ppid=1)
        self.add(105, "sshd", uid=me + 1, fds=[self.movie])
        _, v = self.report(self.media, KWICK_FORCE_QUIT=FORCE_QUIT)
        groups = v["groups"]
        by = {g["name"]: g for g in groups}
        self.assertEqual(set(by), {"VLC media player", "Konsole", "plasmashell", "rsync", "sshd"})
        self.assertEqual(by["VLC media player"]["pids"], [BASE + 100, BASE + 101])
        self.assertEqual(by["VLC media player"]["tokens"], ["%d:5" % (BASE + 100), "%d:6" % (BASE + 101)])
        self.assertTrue(by["VLC media player"]["icon"].endswith("/hicolor/scalable/apps/vlc.svg"))
        self.assertEqual(by["VLC media player"]["id"], "vlc@%d" % me)
        self.assertEqual(by["rsync"]["id"], "cmd:rsync@%d" % me)
        self.assertEqual(by["Konsole"]["procs"][0]["name"], "bash")
        self.assertEqual(by["Konsole"]["procs"][0]["items"][0]["text"], "Working folder")
        self.assertTrue(by["plasmashell"]["protected"])
        self.assertEqual(by["plasmashell"]["tokens"], [])
        self.assertFalse(by["sshd"]["mine"])
        self.assertEqual(groups[-1]["name"], "sshd")
        self.assertEqual([g["name"] for g in groups if g["mine"]][-1], "plasmashell")
        self.assertEqual(list(groups[0]), ["id", "name", "icon", "uid", "user", "mine", "system", "procs", "protected", "tokens", "pids"])
        self.assertEqual(list(groups[0]["procs"][0]), ["token", "pid", "name", "cmd", "user", "mine", "protected", "items", "more"])
        r = self.run_cli(self.media, KWICK_FORCE_QUIT=FORCE_QUIT)
        self.assertIn("Konsole (bash)", r.stdout)
        self.assertIn("plasmashell [desktop]", r.stdout)

    def test_names_fall_back_without_force_quit(self):
        self.add(100, "vlc", fds=[self.movie])
        _, v = self.report(self.media)
        self.assertEqual((v["groups"][0]["name"], v["groups"][0]["icon"]), ("vlc", ""))

    def test_item_limit(self):
        files = [self.file(os.path.join(self.media, "f%03d" % i)) for i in range(57)]
        self.add(100, "indexer", fds=files)
        _, v = self.report(self.media)
        p = v["groups"][0]["procs"][0]
        self.assertEqual((len(p["items"]), p["more"]), (50, 7))
        r = self.run_cli(self.media)
        self.assertTrue(r.stdout.rstrip("\n").endswith("and 7 more"), r.stdout[-200:])

    def test_watch_protocol(self):
        tok = self.add(100, "vlc", fds=[self.movie])
        prot = self.add(101, "plasmashell", fds=[self.movie])
        e = env_for(self.tmp, KWICK_PROC=self.proc, KWICK_SYS=self.sys)
        feeder = subprocess.Popen(["sh", "-c", 'sleep 0.4; printf "%s\\n" "$1"; sleep 0.4', "sh",
                                   json.dumps({"op": "end", "tokens": [tok, prot, "1:1", 7]})], stdout=subprocess.PIPE)
        r = subprocess.run([SCRIPT, "watch", "--", self.media], stdin=feeder.stdout, capture_output=True, text=True, env=e, timeout=30)
        feeder.wait()
        feeder.stdout.close()
        msgs = [json.loads(l) for l in r.stdout.splitlines()]
        self.assertEqual(r.returncode, 0)
        self.assertEqual(msgs[0]["type"], "scan")
        p = next(p for p in msgs[0]["procs"] if p["token"] == tok)
        self.assertEqual(list(p), ["pid", "ppid", "start", "state", "uid", "comm", "exe", "argv", "base", "token", "kernel", "items"])
        self.assertEqual(p["items"], [{"path": self.movie, "kinds": ["fd"], "deleted": False}])
        sent = [m for m in msgs if m["type"] == "sent"]
        self.assertEqual(sent, [{"type": "sent", "op": "end", "tokens": [tok], "failed": [prot, "1:1", 7]}])
        self.assertIn('{"type":"sent","op":"end","tokens":["%s"],"failed":["%s","1:1",7]}' % (tok, prot), r.stdout)

    def test_cli_usage_and_errors(self):
        r = self.run_cli()
        self.assertEqual(r.returncode, 2)
        self.assertTrue(r.stdout.startswith("usage: kwick-whats-using [--json] [--] PATH..."))
        self.assertEqual(self.run_cli("--help").returncode, 0)
        self.assertEqual(self.run_cli("open").returncode, 2)
        self.assertEqual(self.run_cli("--json").returncode, 2)
        r = self.run_cli("request", os.path.join(self.tmp, "nope", "state.json"), "end")
        self.assertEqual((r.returncode, r.stderr), (1, "kwick-whats-using: no such window\n"))

    def test_config(self):
        os.makedirs(os.path.join(self.tmp, "config", "kwick"))
        self.file(os.path.join(self.tmp, "config", "kwick", "layout"), "windows\n")
        self.file(os.path.join(self.tmp, "config", "kwick", "appearance"), "light\n")
        self.file(os.path.join(self.tmp, "config", "kwick", "colors.json"), '{"dark": {"a": 0.5, "b": "é"}, "light": {}}')
        r = self.run_cli("config")
        self.assertEqual(r.returncode, 0)
        self.assertTrue(r.stdout.startswith('{"layout": "windows", "appearance": "light", "colors": {"dark": {"a": 0.5, "b": "é"}, "light": {}}, '), r.stdout)
        self.assertEqual(json.loads(r.stdout)["backend"], SCRIPT)


@needs_rust_bin(BIN)
@unittest.skipUnless(POSIX and shutil.which("sh"), "needs signals and /proc")
class Window(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="kwick-whats-using-end-"))
        self.target = os.path.join(self.tmp, "held.bin")
        with open(self.target, "w") as f:
            f.write("x")
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.bin)
        os.makedirs(os.path.join(self.tmp, "run"))
        self.log = os.path.join(self.tmp, "qml.log")
        with open(os.path.join(self.bin, "qml6"), "w") as f:
            f.write('#!/bin/sh\nprintf "%s\\n" "$@" > "$KWICK_TEST_LOG.tmp"\nenv > "$KWICK_TEST_LOG.env"\nmv "$KWICK_TEST_LOG.tmp" "$KWICK_TEST_LOG"\n'
                    'while [ ! -e "$KWICK_TEST_LOG.quit" ]; do sleep 0.05; done\n')
        os.chmod(os.path.join(self.bin, "qml6"), 0o755)
        self.procs = []
        self.window = None

    def tearDown(self):
        if self.window is not None:
            open(self.log + ".quit", "w").close()
            try:
                self.window.wait(10)
            except subprocess.TimeoutExpired:
                self.window.kill()
                self.window.wait()
        for p in self.procs:
            if p.poll() is None:
                p.kill()
            p.wait()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def hold(self, ignore_term=False):
        script = ("trap '' TERM; " if ignore_term else "") + 'exec 3<"$1"; exec sleep 60'
        p = subprocess.Popen(["sh", "-c", script, "sh", self.target])
        self.procs.append(p)
        deadline = time.monotonic() + 5
        while time.monotonic() < deadline:
            try:
                with open("/proc/%d/comm" % p.pid) as f:
                    comm = f.read().strip()
                if os.readlink("/proc/%d/fd/3" % p.pid) == self.target and comm == "sleep":
                    break
            except OSError:
                pass
            time.sleep(0.02)
        return p

    def open(self, **env):
        e = env_for(self.tmp, WAYLAND_DISPLAY="wayland-test", KWICK_WHATS_USING_DATA=DATA, KWICK_SETTINGS_APP=os.path.join(self.tmp, "no-app"),
                    KWICK_TEST_LOG=self.log, KWICK_WHATS_USING_WAIT="0.5", QT_QUICK_CONTROLS_STYLE="Fusion",
                    PATH=self.bin + ":/usr/local/bin:/usr/bin:/bin", **env)
        self.window = subprocess.Popen([SCRIPT, "open", "--", self.target], env=e, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.monotonic() + 10
        while not os.path.exists(self.log):
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.05)
        with open(self.log) as f:
            args = f.read().splitlines()
        self.assertEqual(args[0], os.path.join(DATA, "WhatsUsing.qml"))
        self.assertEqual(args[1], "--")
        cfg = json.loads(args[2])
        self.state = cfg["state"]
        with open(self.log + ".env") as f:
            env_lines = f.read().splitlines()
        self.assertIn("QT_QUICK_CONTROLS_STYLE=Basic", env_lines)
        self.assertIn("KWICK_WHATS_USING_STYLE=Fusion", env_lines)
        self.assertIn("QML_XHR_ALLOW_FILE_READ=1", env_lines)
        return cfg

    def snap(self):
        with open(self.state, encoding="utf-8") as f:
            return json.load(f)

    def request(self, op, *tokens):
        p = subprocess.run([SCRIPT, "request", self.state, op] + list(tokens), capture_output=True, text=True, timeout=30)
        self.assertEqual(p.returncode, 0, p.stderr)

    def wait_for(self, cond, limit=10):
        deadline = time.monotonic() + limit
        while time.monotonic() < deadline:
            try:
                v = self.snap()
                if cond(v):
                    return v
            except (OSError, ValueError):
                pass
            time.sleep(0.05)
        self.fail("timed out: %s" % json.dumps(self.snap())[:400])

    def test_end_and_force_end(self):
        polite = self.hold()
        stubborn = self.hold(ignore_term=True)
        cfg = self.open()
        self.assertEqual(list(cfg), ["layout", "appearance", "colors", "font", "mono", "backend", "state", "targets"])
        self.assertEqual(cfg["backend"], SCRIPT)
        self.assertEqual(cfg["targets"][0]["path"], self.target)
        self.assertEqual(oct(os.stat(os.path.dirname(os.path.dirname(self.state))).st_mode & 0o777), "0o700")
        snap = self.wait_for(lambda v: v["scanned"] and len(v["groups"]) == 1 and len(v["groups"][0]["pids"]) == 2)
        self.assertEqual(sorted(snap["groups"][0]["pids"]), sorted([polite.pid, stubborn.pid]))
        self.assertEqual(list(snap), ["targets", "groups", "kernel", "hidden", "admin", "adminMessage", "canAdmin", "ending", "eject", "scanned", "serial"])
        tokens = snap["groups"][0]["tokens"]
        self.request("end", "1:1", *tokens)
        snap = self.wait_for(lambda v: polite.poll() is not None and list(v["ending"].values()) == ["stuck"])
        stuck = list(snap["ending"])
        self.assertEqual(stuck[0].split(":")[0], str(stubborn.pid))
        self.request("kill", *stuck)
        self.wait_for(lambda v: v["groups"] == [] and v["ending"] == {})
        self.assertEqual(stubborn.wait(5), -signal.SIGKILL)
        open(self.log + ".quit", "w").close()
        self.assertEqual(self.window.wait(10), 0)
        self.assertFalse(os.path.exists(os.path.dirname(self.state)))

    def test_end_all_and_bad_tokens(self):
        p = self.hold()
        self.open()
        self.wait_for(lambda v: len(v["groups"]) == 1)
        self.request("end", "1:1", "%d:999" % p.pid)
        time.sleep(0.5)
        self.assertIsNone(p.poll())
        self.request("endall")
        self.wait_for(lambda v: v["groups"] == [])
        self.assertIsNotNone(p.wait(5))

    def test_request_files(self):
        d = os.path.join(self.tmp, "job")
        os.makedirs(d)
        state = os.path.join(d, "state.json")
        r = subprocess.run([SCRIPT, "request", state, "end", "12:34", "x;y", "5:6"], capture_output=True, text=True, timeout=30)
        self.assertEqual(r.returncode, 0, r.stderr)
        names = os.listdir(d)
        self.assertEqual(len(names), 1)
        self.assertRegex(names[0], r"^req-\d{20}-\d+\.json$")
        with open(os.path.join(d, names[0])) as f:
            self.assertEqual(f.read(), '{"op": "end", "tokens": ["12:34", "5:6"]}')
        self.assertEqual(subprocess.run([SCRIPT, "request", state, "rm"], capture_output=True, timeout=30).returncode, 2)

    def test_cli_table_and_json(self):
        holder = self.hold()
        env = env_for(self.tmp)
        r = subprocess.run([SCRIPT, self.target], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 1, r.stderr)
        self.assertIn("PID", r.stdout.splitlines()[0])
        self.assertTrue(any(l.split()[0] == str(holder.pid) and "held.bin  open file" in l for l in r.stdout.splitlines()[1:]), r.stdout)
        r = subprocess.run([SCRIPT, "--json", "--", self.target], capture_output=True, text=True, env=env, timeout=60)
        v = json.loads(r.stdout)
        self.assertEqual(r.returncode, 1)
        self.assertIn(holder.pid, [p for g in v["groups"] for p in g["pids"]])
        self.assertEqual(v["targets"][0]["kind"], "file")
        self.assertTrue(r.stdout.startswith('{\n "targets": [\n  {\n   "arg": '))
        holder.kill()
        holder.wait()
        r = subprocess.run([SCRIPT, self.target], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 0)
        self.assertEqual(r.stdout, "Nothing is using %s.\n" % self.target)
        r = subprocess.run([SCRIPT, "open", "--", self.target], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 0)
        self.assertIn("Nothing is using", r.stdout)
        r = subprocess.run([SCRIPT, os.path.join(self.tmp, "gone")], capture_output=True, text=True, env=env, timeout=60)
        self.assertEqual(r.returncode, 2)

    def test_eject_unmounts_then_powers_off(self):
        drive = os.path.join(self.tmp, "USB")
        os.makedirs(drive)
        fake = os.path.join(self.tmp, "fakeproc")
        os.makedirs(os.path.join(fake, "self"))
        with open(os.path.join(fake, "self", "mountinfo"), "w") as f:
            f.write("20 1 8:1 / / rw - ext4 /dev/sda1 rw\n21 1 8:17 / %s rw - vfat /dev/sdx1 rw\n" % drive)
        calls = os.path.join(self.tmp, "udisks.log")
        with open(os.path.join(self.bin, "udisksctl"), "w") as f:
            f.write('#!/bin/sh\nprintf "%%s\\n" "$*" >> "%s"\n'
                    'case "$*" in "unmount --no-user-interaction"*) echo "Error unmounting /dev/sdx1: GDBus.Error:org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain: Not authorized" >&2; exit 1;; esac\n'
                    'case "$1" in power-off) exit 3;; esac\nexit 0\n' % calls)
        os.chmod(os.path.join(self.bin, "udisksctl"), 0o755)
        self.target = drive
        cfg = self.open(KWICK_PROC=fake)
        t = cfg["targets"][0]
        self.assertEqual((t["kind"], t["device"], t["ejectable"]), ("drive", "/dev/sdx1", True))
        self.wait_for(lambda v: v["scanned"])
        self.request("eject")
        v = self.wait_for(lambda v: v["eject"]["state"] == "done")
        self.assertEqual(v["eject"]["message"], "“USB” was unmounted. You can unplug it once its light stops blinking.")
        with open(calls) as f:
            self.assertEqual(f.read(), "unmount --no-user-interaction -b /dev/sdx1\nunmount -b /dev/sdx1\npower-off --no-user-interaction -b /dev/sdx1\n")
        with open(os.path.join(self.bin, "udisksctl"), "w") as f:
            f.write('#!/bin/sh\necho "Error unmounting /dev/sdx1: GDBus.Error:org.freedesktop.UDisks2.Error.DeviceBusy: target is busy" >&2\nexit 1\n')
        self.request("eject")
        v = self.wait_for(lambda v: v["eject"]["state"] == "failed")
        self.assertEqual(v["eject"]["message"], "Something is still using “USB”. Check as administrator to see system processes.")

    @unittest.skipUnless(os.getuid() == 0 and shutil.which("setpriv"), "needs root to run the window as another user")
    def test_admin_helper(self):
        fake = os.path.join(self.tmp, "fakeproc")
        seen = os.path.join(self.tmp, "seen")
        pid = 3999990
        for root in (fake, seen):
            d = os.path.join(root, str(pid))
            os.makedirs(os.path.join(d, "fd"))
            with open(os.path.join(d, "stat"), "w") as f:
                f.write(stat_line(pid, "daemon", 1, "S", 77))
            with open(os.path.join(d, "status"), "w") as f:
                f.write("Uid:\t0\t0\t0\t0\n")
            with open(os.path.join(d, "cmdline"), "wb") as f:
                f.write(b"/usr/sbin/daemon\0")
            for n in ("exe", "cwd", "root"):
                os.symlink("/usr/sbin/daemon" if n == "exe" else "/", os.path.join(d, n))
            os.makedirs(os.path.join(root, "self"))
            shutil.copy("/proc/self/mountinfo", os.path.join(root, "self", "mountinfo"))
        os.symlink(self.target, os.path.join(seen, str(pid), "fd", "3"))
        os.chmod(os.path.join(fake, str(pid), "fd"), 0)
        with open(os.path.join(self.bin, "pkexec"), "w") as f:
            f.write('#!/bin/sh\nKWICK_PROC="%s" exec "$@"\n' % seen)
        os.chmod(os.path.join(self.bin, "pkexec"), 0o755)
        os.chmod(self.tmp, 0o755)
        for root, dirs, files in os.walk(self.tmp):
            for n in dirs + files:
                p = os.path.join(root, n)
                if not os.path.islink(p) and p != os.path.join(fake, str(pid), "fd"):
                    os.chown(p, 65534, 65534)
        os.chown(self.tmp, 65534, 65534)
        os.chown(self.target, 65534, 65534)
        e = env_for(self.tmp, WAYLAND_DISPLAY="wayland-test", KWICK_WHATS_USING_DATA=DATA, KWICK_SETTINGS_APP=os.path.join(self.tmp, "no-app"),
                    KWICK_TEST_LOG=self.log, KWICK_WHATS_USING_WAIT="0.5", PATH=self.bin + ":/usr/local/bin:/usr/bin:/bin", KWICK_PROC=fake)
        self.window = subprocess.Popen(["setpriv", "--reuid=65534", "--regid=65534", "--clear-groups", SCRIPT, "open", "--", self.target], env=e,
                                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.monotonic() + 10
        while not os.path.exists(self.log):
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.05)
        with open(self.log) as f:
            self.state = json.loads(f.read().splitlines()[2])["state"]
        v = self.wait_for(lambda v: v["scanned"])
        self.assertEqual((v["hidden"], v["canAdmin"], v["admin"], v["groups"]), (1, True, "off", []))
        subprocess.run(["setpriv", "--reuid=65534", "--regid=65534", "--clear-groups", SCRIPT, "request", self.state, "admin"], check=True, timeout=30)
        v = self.wait_for(lambda v: v["admin"] == "on" and v["groups"])
        self.assertEqual(v["hidden"], 0)
        g = v["groups"][0]
        self.assertEqual((g["name"], g["mine"], g["system"], g["tokens"]), ("daemon", False, True, ["%d:77" % pid]))
        subprocess.run(["setpriv", "--reuid=65534", "--regid=65534", "--clear-groups", SCRIPT, "request", self.state, "end", "%d:77" % pid], check=True, timeout=30)
        v = self.wait_for(lambda v: v["ending"].get("%d:77" % pid) == "stuck")
        self.assertEqual(v["admin"], "on")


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
        self.assertIn('<annotate key="org.freedesktop.policykit.exec.path">/usr/bin/kwick-whats-using</annotate>', text)
        self.assertIn("<allow_active>auth_admin_keep</allow_active>", text)
        with open(os.path.join(CRATE, "src", "main.rs"), encoding="utf-8") as f:
            self.assertIn('const HELPER: &str = "/usr/bin/kwick-whats-using";', f.read())
        with open(os.path.join(CRATE, "install-path"), encoding="utf-8") as f:
            self.assertEqual(f.read(), "usr/bin/kwick-whats-using\n")

    def test_window_files(self):
        with open(os.path.join(DATA, "WhatsUsing.qml"), encoding="utf-8") as f:
            qml = f.read()
        bare = qml.replace('"{"', "")
        self.assertEqual(bare.count("{"), bare.count("}"))
        self.assertEqual(bare.count("("), bare.count(")"))
        self.assertIn("Nothing is using this.", qml)
        self.assertIn("You can move or delete it now.", qml)
        self.assertIn("You can eject it now.", qml)
        with open(os.path.join(CRATE, "src", "main.rs"), encoding="utf-8") as f:
            src = f.read()
        for op in ("end", "kill", "endall", "admin", "eject"):
            self.assertIn('request("%s"' % op, qml)
            self.assertIn(op, OPS)
            self.assertIn('"%s"' % op, src)
        self.assertTrue(os.path.isfile(os.path.join(ROOT, "usr", "share", "icons", "hicolor", "scalable", "apps", "kwick-whats-using.svg")))
        self.assertFalse(os.path.exists(os.path.join(ROOT, "usr", "bin", "kwick-whats-using")))

    def test_no_comments(self):
        for d in (os.path.join(CRATE, "src"), os.path.join(REPO, "src", "rust", "kwick-force-quit", "src")):
            for n in os.listdir(d):
                with open(os.path.join(d, n), encoding="utf-8") as f:
                    text = f.read()
                self.assertIsNone(re.search(r"^\s*//", text, re.M), n)
                self.assertIsNone(re.search(r"/\*", text), n)
        with open(os.path.join(DATA, "WhatsUsing.qml"), encoding="utf-8") as f:
            self.assertIsNone(re.search(r"^\s*//", f.read(), re.M))


if __name__ == "__main__":
    unittest.main()
