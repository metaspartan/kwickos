import glob
import os
import platform
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
ROOT = os.path.join(REPO, "desktop", "rootfs")
DEST = os.environ.get("KWICK_RUST_DEST") or os.path.join(REPO, "out", "rust")
MACHINES = {"x86_64": 62, "amd64": 62, "aarch64": 183, "arm64": 183, "riscv64": 243}


def runs_here(path):
    try:
        with open(path, "rb") as f:
            head = f.read(20)
    except OSError:
        return False
    if len(head) < 20 or head[:4] != b"\x7fELF":
        return False
    want = MACHINES.get(platform.machine().lower())
    machine = int.from_bytes(head[18:20], "little" if head[5] == 1 else "big")
    return want is None or machine == want


def usable(path):
    return os.name == "posix" and os.path.isfile(path) and os.access(path, os.X_OK) and runs_here(path)


def crate_bins(crate, binary):
    cands = []
    if os.environ.get("KWICK_RUST_BIN"):
        cands.append(os.path.join(os.environ["KWICK_RUST_BIN"], binary))
    targets = [os.environ["CARGO_TARGET_DIR"]] if os.environ.get("CARGO_TARGET_DIR") else []
    targets.append(os.path.join(REPO, "src", "rust", crate, "target"))
    for t in targets:
        cands.append(os.path.join(t, "release", binary))
        cands.extend(sorted(glob.glob(os.path.join(t, "*", "release", binary))))
        cands.append(os.path.join(t, "debug", binary))
    return cands


def rust_bin(install_path, crate=None, binary=None):
    rel = install_path.lstrip("/")
    base = os.path.basename(rel)
    cands = [os.path.join(DEST, rel)] + crate_bins(crate or base, binary or base)
    for c in cands:
        if usable(c):
            return c
    return None


def needs_rust_bin(install_path, crate=None, binary=None):
    p = rust_bin(install_path, crate, binary)
    return unittest.skipUnless(p, "%s is not built: bash scripts/build-rust.sh native out/rust" % install_path)


def find(tool):
    for c in crate_bins(tool, tool) + [os.path.join(DEST, "usr", "bin", tool), os.path.join(ROOT, "usr", "bin", tool)]:
        if usable(c):
            return c
    return None


def missing(tool):
    return "%s is not built (bash scripts/build-rust.sh native out/rust, cargo build --release in src/rust/%s, or set KWICK_RUST_BIN)" % (tool, tool)
