import glob
import os
import platform

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
ROOT = os.path.join(REPO, "desktop", "rootfs")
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


def find(tool):
    cands = []
    if os.environ.get("KWICK_RUST_BIN"):
        cands.append(os.path.join(os.environ["KWICK_RUST_BIN"], tool))
    targets = [os.environ["CARGO_TARGET_DIR"]] if os.environ.get("CARGO_TARGET_DIR") else []
    targets.append(os.path.join(REPO, "src", "rust", tool, "target"))
    for t in targets:
        cands.append(os.path.join(t, "release", tool))
        cands.extend(sorted(glob.glob(os.path.join(t, "*", "release", tool))))
        cands.append(os.path.join(t, "debug", tool))
    cands.append(os.path.join(ROOT, "usr", "bin", tool))
    for c in cands:
        if os.path.isfile(c) and os.access(c, os.X_OK) and runs_here(c):
            return c
    return None


def missing(tool):
    return "%s is not built (cargo build --release in src/rust/%s, or set KWICK_RUST_BIN)" % (tool, tool)
