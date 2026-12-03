#!/usr/bin/env python3
import os
import re
import sys

SCOPE = ("drivers/", "sound/", "fs/", "net/", "crypto/", "virt/", "block/")
SKIP_DIRS = ("drivers/video/fbdev", "drivers/xen", "arch/x86/xen", "net/9p/trans_xen", "drivers/gpu/drm/xen")
SKIP_NAME = re.compile(r"DEBUG|KUNIT|SELFTEST|_TEST$|^TEST_|XEN")


def kconfig_symbols(ksrc, karch):
    scope = SCOPE + (f"arch/{karch}/crypto/", f"arch/{karch}/kvm/", "lib/crypto/")
    syms = {}
    for root, dirs, files in os.walk(ksrc):
        rel = os.path.relpath(root, ksrc).replace(os.sep, "/") + "/"
        dirs[:] = [d for d in dirs if d not in ("Documentation", "tools", "samples", ".git")]
        for f in files:
            if not f.startswith("Kconfig"):
                continue
            cur = None
            depth = 0
            with open(os.path.join(root, f), errors="replace") as fh:
                for line in fh:
                    s = line.strip()
                    if s.startswith("choice"):
                        depth += 1
                        cur = None
                        continue
                    if s.startswith("endchoice"):
                        depth -= 1
                        cur = None
                        continue
                    m = re.match(r"(?:menu)?config\s+(\w+)", s)
                    if m:
                        cur = m.group(1)
                        e = syms.setdefault(cur, {"dir": rel, "choice": False, "deps": [], "prompt": False})
                        e["choice"] |= depth > 0
                        continue
                    if cur and re.match(r"(bool|tristate|prompt)\s+[\"']", s):
                        syms[cur]["prompt"] = True
                    if re.match(r"(endmenu|endif|menu\b|if\b|comment\b|source\b)", s):
                        cur = None
                        continue
                    m = re.match(r"depends on\s+(.*)", s)
                    if m and cur:
                        syms[cur]["deps"].append(m.group(1))
    return syms, scope


def in_scope(entry, scope):
    d = entry["dir"]
    return d.startswith(scope) and not d.startswith(SKIP_DIRS)


def read_config(path):
    vals = {}
    with open(path) as fh:
        for line in fh:
            m = re.match(r"CONFIG_(\w+)=(.*)", line)
            if m:
                vals[m.group(1)] = m.group(2)
            m = re.match(r"# CONFIG_(\w+) is not set", line)
            if m:
                vals[m.group(1)] = "n"
    return vals


def generate(ksrc, karch, debian_cfg, out):
    syms, scope = kconfig_symbols(ksrc, karch)
    deb = read_config(debian_cfg)
    lines = []
    for s, v in deb.items():
        e = syms.get(s)
        if v not in ("y", "m") or not e or e["choice"] or not e["prompt"] or SKIP_NAME.search(s) or not in_scope(e, scope):
            continue
        lines.append((e["dir"], s, v))
    lines.sort()
    with open(out, "w", newline="\n") as fh:
        for _, s, v in lines:
            fh.write(f"CONFIG_{s}={v}\n")
    print(f"{out}: {len(lines)} options from {os.path.basename(debian_cfg)}")


def raise_only(debian_frag, cur_cfg, out):
    cur = read_config(cur_cfg)
    n = 0
    with open(debian_frag) as fh, open(out, "w", newline="\n") as o:
        for line in fh:
            m = re.match(r"CONFIG_(\w+)=(\S+)", line)
            if m and cur.get(m.group(1)) != "y":
                o.write(line)
                n += 1
    print(f"debian drivers: {n} options to raise")


def check(ksrc, karch, final_cfg, debian_frag, ours, strict, known_file):
    syms, _ = kconfig_symbols(ksrc, karch)
    fin = read_config(final_cfg)
    deb = read_config(debian_frag)
    mine = {}
    for f in ours:
        mine.update(read_config(f))
    known = set()
    if known_file and os.path.exists(known_file):
        with open(known_file) as fh:
            known = {l.strip() for l in fh if l.strip()}
    missing = []
    for s, v in sorted(deb.items()):
        if s not in syms or s in mine or not syms[s]["prompt"]:
            continue
        if fin.get(s) in ("y", "m"):
            continue
        missing.append((s, v, " && ".join(syms[s]["deps"]) or "-"))
    new = [m for m in missing if m[0] not in known]
    for s, v, d in new:
        print(f"  {s} (debian={v}) depends on: {d}")
    print(f"debian drivers missing from this kernel: {len(missing)} ({len(missing) - len(new)} known, {len(new)} new)")
    return 1 if strict and new else 0


def main():
    if len(sys.argv) < 2:
        sys.exit("usage: kernel-debian.py generate KSRC KARCH DEBIAN_CONFIG OUT | raise DEBIAN_FRAG CONFIG OUT | check [--strict] [--known FILE] KSRC KARCH CONFIG DEBIAN_FRAG [OUR_FRAGMENTS...]")
    cmd, args = sys.argv[1], sys.argv[2:]
    if cmd == "generate":
        generate(*args[:4])
    elif cmd == "raise":
        raise_only(*args[:3])
    elif cmd == "check":
        strict = "--strict" in args
        known = None
        if "--known" in args:
            i = args.index("--known")
            known = args[i + 1]
            del args[i:i + 2]
        args = [a for a in args if a != "--strict"]
        sys.exit(check(args[0], args[1], args[2], args[3], args[4:], strict, known))
    else:
        sys.exit(f"unknown command {cmd}")


if __name__ == "__main__":
    main()
