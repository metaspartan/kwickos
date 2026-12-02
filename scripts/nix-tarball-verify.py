#!/usr/bin/env python3
import base64
import hashlib
import os
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request

CACHE = os.environ.get("NIX_VERIFY_CACHE", "https://cache.nixos.org")
UA = "kwickos-secwatch/1"
NIX32 = "0123456789abcdfghijklmnpqrsvwxyz"
ED25519_SPKI = bytes.fromhex("302a300506032b6570032100")


def fail(msg):
    sys.stderr.write("nix-tarball-verify: %s\n" % msg)
    sys.exit(1)


def nix32(b):
    n = (len(b) * 8 - 1) // 5 + 1
    out = []
    for i in range(n - 1, -1, -1):
        bit = i * 5
        j, k = divmod(bit, 8)
        c = b[j] >> k
        if j + 1 < len(b):
            c |= b[j + 1] << (8 - k)
        out.append(NIX32[c & 0x1F])
    return "".join(out)


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def get(url, dest=None):
    req = urllib.request.Request(url, headers={"User-Agent": UA})
    with urllib.request.urlopen(req, timeout=120) as r:
        if dest is None:
            return r.read()
        with open(dest, "wb") as f:
            shutil.copyfileobj(r, f)
    return None


def install_entry(script, system):
    with open(script, encoding="utf-8", errors="replace") as f:
        text = f.read()
    for block in re.split(r"\n\s*;;", text):
        m_sys = re.search(r"^\s*system=(\S+)\s*$", block, re.M)
        if not m_sys or m_sys.group(1) != system:
            continue
        m_hash = re.search(r"^\s*hash=([0-9a-f]{64})\s*$", block, re.M)
        m_path = re.search(r"^\s*path=([0-9a-df-np-sv-z]{32})/([A-Za-z0-9._+-]+)\s*$", block, re.M)
        if m_hash and m_path:
            return m_hash.group(1), m_path.group(1), m_path.group(2)
    return None


def parse_narinfo(text):
    d = {}
    for line in text.splitlines():
        k, sep, v = line.partition(": ")
        if sep:
            d.setdefault(k, []).append(v.strip())
    return d


def ed25519_verify(pub, sig, msg):
    with tempfile.TemporaryDirectory() as t:
        pk, sg, ms = (os.path.join(t, n) for n in ("pub.der", "sig", "msg"))
        for path, data in ((pk, ED25519_SPKI + pub), (sg, sig), (ms, msg)):
            with open(path, "wb") as f:
                f.write(data)
        p = subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", pk, "-keyform", "DER", "-rawin", "-in", ms, "-sigfile", sg], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        return p.returncode == 0 and b"Success" in p.stdout


def decompress(path, kind, dest):
    if kind in ("none", ""):
        shutil.copyfile(path, dest)
        return
    tool = {"zstd": ["zstd", "-dc"], "xz": ["xz", "-dc"], "bzip2": ["bzip2", "-dc"]}.get(kind)
    if tool is None:
        fail("unsupported NAR compression " + kind)
    if shutil.which(tool[0]):
        with open(dest, "wb") as o:
            if subprocess.run(tool + [path], stdout=o).returncode != 0:
                fail("could not decompress the NAR")
        return
    if kind == "zstd":
        try:
            from compression import zstd
        except ImportError:
            fail("zstd is needed to unpack the NAR")
        with zstd.open(path, "rb") as i, open(dest, "wb") as o:
            shutil.copyfileobj(i, o)
        return
    import bz2
    import lzma
    opener = lzma.open if kind == "xz" else bz2.open
    with opener(path, "rb") as i, open(dest, "wb") as o:
        shutil.copyfileobj(i, o)


class Nar:
    def __init__(self, f):
        self.f = f

    def num(self):
        b = self.f.read(8)
        if len(b) != 8:
            raise ValueError("truncated NAR")
        return int.from_bytes(b, "little")

    def pad(self, n):
        if n % 8:
            self.f.read(8 - n % 8)

    def str(self, limit=4096):
        n = self.num()
        if n > limit:
            raise ValueError("NAR string too long")
        s = self.f.read(n)
        self.pad(n)
        return s

    def expect(self, want):
        got = self.str()
        if got != want:
            raise ValueError("NAR: expected %r, got %r" % (want, got))

    def node(self, path, files):
        self.expect(b"(")
        self.expect(b"type")
        t = self.str()
        if t == b"regular":
            tag = self.str()
            if tag == b"executable":
                self.expect(b"")
                tag = self.str()
            if tag != b"contents":
                raise ValueError("NAR: bad regular file")
            n = self.num()
            h = hashlib.sha256()
            left = n
            while left:
                chunk = self.f.read(min(left, 1 << 20))
                if not chunk:
                    raise ValueError("truncated NAR")
                h.update(chunk)
                left -= len(chunk)
            self.pad(n)
            files[path] = h.hexdigest()
            self.expect(b")")
        elif t == b"symlink":
            self.expect(b"target")
            self.str()
            self.expect(b")")
        elif t == b"directory":
            while True:
                tag = self.str()
                if tag == b")":
                    break
                if tag != b"entry":
                    raise ValueError("NAR: bad directory")
                self.expect(b"(")
                self.expect(b"name")
                name = self.str().decode("utf-8", "replace")
                if not name or "/" in name or name in (".", ".."):
                    raise ValueError("NAR: bad entry name")
                self.expect(b"node")
                self.node(path + "/" + name, files)
                self.expect(b")")
        else:
            raise ValueError("NAR: unknown node type")

    def read(self):
        self.expect(b"nix-archive-1")
        files = {}
        self.node("", files)
        return files


def main(argv):
    if len(argv) < 4:
        sys.stderr.write("usage: nix-tarball-verify.py SYSTEM TARBALL INSTALL_SCRIPT KEYNAME:BASE64...\n")
        return 2
    system, tarball, script, keys = argv[0], argv[1], argv[2], argv[3:]
    trusted = {}
    for k in keys:
        name, sep, b64 = k.partition(":")
        try:
            raw = base64.b64decode(b64, validate=True)
        except ValueError:
            raw = b""
        if not sep or len(raw) != 32:
            fail("bad pinned key " + k)
        trusted[name] = raw
    ent = install_entry(script, system)
    if not ent:
        fail("the install script lists no tarball for " + system)
    want_sha, hashpart, fname = ent
    got_sha = sha256_file(tarball)
    if got_sha != want_sha:
        fail("tarball sha256 %s differs from the install script (%s)" % (got_sha, want_sha))
    info = parse_narinfo(get("%s/%s.narinfo" % (CACHE, hashpart)).decode("utf-8", "replace"))
    store_path = (info.get("StorePath") or [""])[0]
    nar_hash = (info.get("NarHash") or [""])[0]
    nar_size = (info.get("NarSize") or [""])[0]
    refs = (info.get("References") or [""])[0].split()
    if not re.match(r"^/nix/store/%s-[A-Za-z0-9._+-]+$" % hashpart, store_path) or not re.match(r"^sha256:[0-9a-df-np-sv-z]{52}$", nar_hash) or not nar_size.isdigit():
        fail("malformed narinfo for " + hashpart)
    fingerprint = ("1;%s;%s;%s;%s" % (store_path, nar_hash, nar_size, ",".join("/nix/store/" + r for r in refs))).encode()
    signer = ""
    for s in info.get("Sig") or []:
        name, _, b64 = s.partition(":")
        if name not in trusted:
            continue
        try:
            sig = base64.b64decode(b64, validate=True)
        except ValueError:
            continue
        if len(sig) == 64 and ed25519_verify(trusted[name], sig, fingerprint):
            signer = name
            break
    if not signer:
        fail("no valid signature from a pinned key on " + store_path)
    url = (info.get("URL") or [""])[0]
    if not re.match(r"^nar/[A-Za-z0-9]+\.nar(\.[a-z0-9]+)?$", url):
        fail("malformed NAR URL")
    with tempfile.TemporaryDirectory() as t:
        packed, nar = os.path.join(t, "nar.packed"), os.path.join(t, "nar")
        get("%s/%s" % (CACHE, url), packed)
        decompress(packed, (info.get("Compression") or ["none"])[0], nar)
        h = hashlib.sha256()
        size = 0
        with open(nar, "rb") as f:
            for chunk in iter(lambda: f.read(1 << 20), b""):
                h.update(chunk)
                size += len(chunk)
        if "sha256:" + nix32(h.digest()) != nar_hash or str(size) != nar_size:
            fail("the NAR does not match its signed hash")
        with open(nar, "rb") as f:
            try:
                files = Nar(f).read()
            except ValueError as e:
                fail(str(e))
    if files.get("/" + fname) != got_sha:
        fail("the signed store path does not contain this tarball")
    print("%s %s %s" % (signer, store_path, got_sha))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
