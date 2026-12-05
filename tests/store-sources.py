#!/usr/bin/env python3
import gzip, json, os, re, subprocess, sys, tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
LISTPAGE = os.path.join(ROOT, "desktop", "rootfs", "usr", "share", "kwick", "store", "ListPage.qml")
STORE_QML = os.path.join(ROOT, "desktop", "rootfs", "usr", "share", "kwick", "store")
ARCH = os.uname().machine if os.name == "posix" else "x86_64"


def find_backend():
    cands = []
    if os.environ.get("KWICK_STORE_BACKEND"):
        cands.append(os.environ["KWICK_STORE_BACKEND"])
    triple = "riscv64gc-unknown-linux-gnu" if ARCH == "riscv64" else ARCH + "-unknown-linux-gnu"
    cands.extend([
        os.path.join(ROOT, "src", "rust", "kwick-store-backend", "target", triple, "release", "kwick-store-backend"),
        os.path.join(ROOT, "src", "rust", "kwick-store-backend", "target", "release", "kwick-store-backend"),
        os.path.join(ROOT, "desktop", "rootfs", "usr", "lib", "kwick", "store", "backend"),
        "/usr/lib/kwick/store/backend",
    ])
    for c in cands:
        if os.path.isfile(c) and os.access(c, os.X_OK):
            return c
    raise FileNotFoundError("kwick-store-backend binary not found; build src/rust/kwick-store-backend")


BACKEND = find_backend()
fail = 0


def check(cond, msg):
    global fail
    print(("ok    " if cond else "FAIL  ") + msg)
    if not cond:
        fail = 1


APPSTREAM = """<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flathub">
<component type="desktop-application"><id>org.kde.kmines</id><name>KMines</name><summary>Minesweeper</summary>
<bundle type="flatpak">app/org.kde.kmines/{a}/stable</bundle><launchable type="desktop-id">org.kde.kmines.desktop</launchable></component>
<component type="desktop-application"><id>org.example.Solo</id><name>Solo</name><summary>Single source app</summary>
<bundle type="flatpak">app/org.example.Solo/{a}/stable</bundle></component>
</components>
""".replace("{a}", ARCH)

DEP11 = """---
File: DEP-11
Version: '0.16'
Origin: debian-trixie-main
---
Type: desktop-application
ID: org.kde.kmines.desktop
Package: kmines
Name:
  C: KMines
Summary:
  C: Minesweeper
Launchable:
  desktop-id:
  - org.kde.kmines.desktop
"""

with tempfile.TemporaryDirectory(prefix="kwick-store-sources-") as tmp:
    home = os.path.join(tmp, "home")
    cache = os.path.join(home, ".cache", "kwick", "store")
    as_dir = os.path.join(home, ".local", "share", "flatpak", "appstream", "flathub", ARCH, "active")
    dep_dir = os.path.join(cache, "dep11")
    dpkg = os.path.join(tmp, "dpkg")
    state = os.path.join(tmp, "state")
    update = os.path.join(tmp, "update")
    sources = os.path.join(tmp, "sources")
    summaries = os.path.join(tmp, "summaries")
    fbin = os.path.join(tmp, "bin")
    for d in (as_dir, dep_dir, os.path.join(dpkg, "info"), state, update, sources, summaries, fbin):
        os.makedirs(d, exist_ok=True)
    with gzip.open(os.path.join(as_dir, "appstream.xml.gz"), "wt", encoding="utf-8") as f:
        f.write(APPSTREAM)
    with gzip.open(os.path.join(dep_dir, "trixie_main.yml.gz"), "wt", encoding="utf-8") as f:
        f.write(DEP11)
    open(os.path.join(dpkg, "status"), "w", encoding="utf-8").close()
    open(os.path.join(cache, "pkgs.tsv"), "w", encoding="utf-8").close()
    env = {k: v for k, v in os.environ.items() if not k.startswith(("KWICK_", "XDG_"))}
    env.update({
        "HOME": home,
        "LANG": "C.UTF-8",
        "PATH": fbin + ":/usr/bin:/bin",
        "KWICK_STORE_PATH": fbin,
        "KWICK_STORE_DATA": STORE_QML,
        "KWICK_STORE_STATE": state,
        "KWICK_UPDATE_DIR": update,
        "KWICK_DPKG_DIR": dpkg,
        "KWICK_VENDOR_DIR": os.path.join(tmp, "novendor"),
        "KWICK_VENDOR_SOURCES": sources,
        "KWICK_FLATPAK_SUMMARIES": summaries,
        "KWICK_NIX_INDEX_BIN": os.path.join(tmp, "nonix"),
        "KWICK_NIX_BIN": os.path.join(tmp, "nonixbin"),
    })

    def run_be(*args):
        p = subprocess.run([BACKEND] + list(args), env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, timeout=60)
        if p.returncode != 0:
            raise RuntimeError("backend %s failed (%d): %s" % (args, p.returncode, p.stderr))
        return json.loads(p.stdout)

    kmines_res = run_be("search", "KMines").get("items") or []
    o = next((a for a in kmines_res if a.get("key") == "flathub:org.kde.kmines"), {})
    solo_res = run_be("search", "Solo").get("items") or []
    solo = next((a for a in solo_res if a.get("key") == "flathub:org.example.Solo"), {})

check(o.get("src") == "flathub" and o.get("srcs") == ["flathub", "apt"], "a merged app lists both sources with Flathub first")
alt = (o.get("alt") or {}).get("apt") or {}
check(alt.get("key") == "apt:org.kde.kmines.desktop" and alt.get("src") == "apt" and alt.get("pkg") == "kmines", "the merged app carries the Debian entry to install when Debian is chosen")
check("flathub" not in (o.get("alt") or {}), "the shown source is not repeated as an alternative")
check(solo.get("key") == "flathub:org.example.Solo" and "alt" not in solo, "a single-source app has no alternatives")

qml = open(LISTPAGE, encoding="utf-8").read()
check(re.search(r"app: page\.filter !== \"all\".*modelData\.alt\[page\.filter\]", qml) is not None, "search results filtered to one source install from that source")
sys.exit(fail)
