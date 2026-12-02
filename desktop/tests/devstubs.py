import os
import shutil
import subprocess
import tempfile
import unittest

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs"))
BIN = os.path.join(ROOT, "usr", "bin")

KWRITE = r'''#!/bin/sh
store=${KWICK_TEST_STORE:?}
echo "kwriteconfig6 $*" >> "$store/calls"
file= key= del= val= groups=
while [ $# -gt 0 ]; do
  case $1 in
    --notify) ;;
    --file) shift; file=$1 ;;
    --group) shift; groups="$groups/$1" ;;
    --key) shift; key=$1 ;;
    --delete) del=1 ;;
    *) val=$1 ;;
  esac
  shift
done
d="$store/kcfg/$file$groups"
mkdir -p "$d"
if [ -n "$del" ]; then rm -f "$d/$key"; else printf '%s' "$val" > "$d/$key"; fi
'''

KREAD = r'''#!/bin/sh
store=${KWICK_TEST_STORE:?}
file= key= def= groups=
while [ $# -gt 0 ]; do
  case $1 in
    --file) shift; file=$1 ;;
    --group) shift; groups="$groups/$1" ;;
    --key) shift; key=$1 ;;
    --default) shift; def=$1 ;;
  esac
  shift
done
f="$store/kcfg/$file$groups/$key"
if [ -f "$f" ]; then cat "$f"; echo; else echo "$def"; fi
'''

GSETTINGS = r'''#!/bin/sh
store=${KWICK_TEST_STORE:?}
echo "gsettings $*" >> "$store/calls"
mkdir -p "$store/gs"
case $1 in
  set) printf '%s' "$4" > "$store/gs/$2 $3" ;;
  reset) rm -f "$store/gs/$2 $3" ;;
  get) if [ -f "$store/gs/$2 $3" ]; then cat "$store/gs/$2 $3"; echo; else echo "${KWICK_TEST_GS_DEFAULT:-true}"; fi ;;
esac
'''

LOGGER = r'''#!/bin/sh
echo "%s $*" >> "${KWICK_TEST_STORE:?}/calls"
%s
'''

MAKOCTL = r'''#!/bin/sh
store=${KWICK_TEST_STORE:?}
echo "makoctl $*" >> "$store/calls"
touch "$store/mako"
case "$1 $2" in
  "mode -a") echo "$3" >> "$store/mako" ;;
  "mode -r") grep -vx "$3" "$store/mako" > "$store/mako.new"; mv "$store/mako.new" "$store/mako" ;;
  "mode ") echo default; cat "$store/mako" ;;
esac
'''


class Base(unittest.TestCase):
    script = ""

    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.store = os.path.join(self.tmp, "store")
        self.bin = os.path.join(self.tmp, "bin")
        self.home = os.path.join(self.tmp, "home")
        self.runtime = os.path.join(self.tmp, "run")
        for d in (self.store, self.bin, self.home, self.runtime):
            os.makedirs(d)
        open(self.calls_path, "w").close()
        self.stub("kwriteconfig6", KWRITE)
        self.stub("kreadconfig6", KREAD)
        self.stub("gsettings", GSETTINGS)
        self.stub("makoctl", MAKOCTL)
        for name in ("qdbus6", "hyprctl", "swaymsg", "pkill", "notify-send"):
            self.stub(name, LOGGER % (name, ""))
        self.env = {
            "PATH": self.bin + os.pathsep + os.environ.get("PATH", ""),
            "HOME": self.home,
            "XDG_CONFIG_HOME": os.path.join(self.home, ".config"),
            "XDG_RUNTIME_DIR": self.runtime,
            "KWICK_TEST_STORE": self.store,
            "TZ": "UTC",
            "LANG": "C",
        }

    def tearDown(self):
        subprocess.run(["sh", "-c", "for p in $(cat %s/*.pid 2>/dev/null); do kill $p 2>/dev/null; done" % os.path.join(self.runtime, "kwick")])
        shutil.rmtree(self.tmp, ignore_errors=True)

    @property
    def calls_path(self):
        return os.path.join(self.store, "calls")

    def stub(self, name, body):
        p = os.path.join(self.bin, name)
        with open(p, "w") as f:
            f.write(body)
        os.chmod(p, 0o755)

    def session(self, de):
        for k in ("XDG_CURRENT_DESKTOP", "HYPRLAND_INSTANCE_SIGNATURE", "SWAYSOCK"):
            self.env.pop(k, None)
        if de == "kde":
            self.env["XDG_CURRENT_DESKTOP"] = "KDE"
        elif de == "gnome":
            self.env["XDG_CURRENT_DESKTOP"] = "GNOME"
        elif de == "hyprland":
            self.env["XDG_CURRENT_DESKTOP"] = "Hyprland"
            self.env["HYPRLAND_INSTANCE_SIGNATURE"] = "test"
        elif de == "sway":
            self.env["XDG_CURRENT_DESKTOP"] = "sway"
            self.env["SWAYSOCK"] = os.path.join(self.tmp, "sway.sock")

    def run_tool(self, *args, check=True, script=None):
        p = subprocess.run(["sh", os.path.join(BIN, script or self.script)] + list(args), env=self.env, capture_output=True, text=True, timeout=60)
        if check and p.returncode != 0:
            self.fail("%s %s failed (%d): %s %s" % (script or self.script, " ".join(args), p.returncode, p.stdout, p.stderr))
        return p

    def kcfg(self, file, group, key):
        p = os.path.join(self.store, "kcfg", file, *group.split("/"), key)
        if not os.path.exists(p):
            return None
        with open(p) as f:
            return f.read()

    def gs(self, schema, key):
        p = os.path.join(self.store, "gs", schema + " " + key)
        if not os.path.exists(p):
            return None
        with open(p) as f:
            return f.read()

    def calls(self):
        with open(self.calls_path) as f:
            return f.read()

    def conf(self, name):
        p = os.path.join(self.home, ".config", "kwick", name)
        if not os.path.exists(p):
            return {}
        with open(p) as f:
            return dict(l.rstrip("\n").split("=", 1) for l in f if "=" in l)
