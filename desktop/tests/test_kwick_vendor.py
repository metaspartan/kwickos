import base64
import gzip
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from test_kwick_store import ARCH, BACKEND, World, write as write_text
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
DESK = os.path.join(REPO, "desktop", "rootfs")
BASE = os.path.join(REPO, "rootfs")
CATALOG = os.path.join(REPO, "config", "vendor")
KWICK_VENDOR = os.path.join(BASE, "usr", "bin", "kwick-vendor")
STORE_PKG = os.path.join(DESK, "usr", "lib", "kwick", "store", "kwick-store-pkg")
STORE_QML = os.path.join(DESK, "usr", "share", "kwick", "store")
PRIV = os.path.join(REPO, "desktop", "agents", "rootfs", "usr", "lib", "kwick", "agents", "kwick-agents-priv")
DROPIN = os.path.join(BASE, "usr", "lib", "systemd", "system", "docker.service.d", "10-kwick-kinit.conf")
POSIX = os.name == "posix"


def lf(path):
    with open(path, encoding="utf-8") as f:
        return f.read().replace("\r\n", "\n")


def tsv(name):
    rows = []
    for l in lf(os.path.join(CATALOG, name)).splitlines():
        if l.strip() and not l.startswith("#"):
            rows.append(l.split("\t"))
    return rows


def dearmor(data):
    if b"-----BEGIN PGP" not in data:
        return [data]
    blocks, cur, body = [], None, False
    for line in data.decode("ascii").splitlines():
        if line.startswith("-----BEGIN PGP"):
            cur, body = [], False
            continue
        if line.startswith("-----END PGP"):
            blocks.append(base64.b64decode("".join(cur)))
            cur = None
            continue
        if cur is None:
            continue
        if not body:
            if not line.strip():
                body = True
            elif ":" not in line:
                body = True
                cur.append(line.strip())
            continue
        if line.startswith("="):
            continue
        cur.append(line.strip())
    return blocks


def packets(b):
    i = 0
    while i < len(b):
        h = b[i]
        if h & 0x40:
            tag = h & 0x3F
            l0 = b[i + 1]
            if l0 < 192:
                ln, i = l0, i + 2
            elif l0 < 224:
                ln, i = ((l0 - 192) << 8) + b[i + 2] + 192, i + 3
            else:
                ln, i = int.from_bytes(b[i + 2:i + 6], "big"), i + 6
        else:
            tag = (h >> 2) & 0x0F
            lt = h & 3
            n = {0: 1, 1: 2, 2: 4}[lt]
            ln = int.from_bytes(b[i + 1:i + 1 + n], "big")
            i += 1 + n
        yield tag, b[i:i + ln]
        i += ln


def primary_fingerprints(path):
    with open(path, "rb") as f:
        data = f.read()
    res = []
    for blk in dearmor(data):
        for tag, body in packets(blk):
            if tag == 6 and body[0] == 4:
                res.append(hashlib.sha1(b"\x99" + len(body).to_bytes(2, "big") + body).hexdigest().upper())
    return res


class CatalogTests(unittest.TestCase):
    def test_repos_are_pinned_by_key_hash_and_fingerprint(self):
        repos = tsv("repos.tsv")
        self.assertGreaterEqual(len(repos), 9)
        ids = set()
        for r in repos:
            self.assertEqual(len(r), 10, r)
            rid, vendor, uri, suite, comps, arches, keys, sums, fprs, foreign = r
            self.assertRegex(rid, r"^[a-z0-9][a-z0-9-]{0,31}$")
            self.assertNotIn(rid, ids)
            ids.add(rid)
            self.assertTrue(uri.startswith("https://"), uri)
            self.assertTrue(suite and comps)
            self.assertTrue(set(arches.split(",")) <= {"amd64", "arm64", "riscv64"}, arches)
            keys, sums, fprs = keys.split(","), sums.split(","), fprs.split(",")
            self.assertEqual(len(keys), len(sums), rid)
            got = []
            for k, s in zip(keys, sums):
                p = os.path.join(CATALOG, "keys", k)
                with open(p, "rb") as f:
                    self.assertEqual(hashlib.sha256(f.read()).hexdigest(), s, "%s: %s does not match its pin" % (rid, k))
                got += primary_fingerprints(p)
            self.assertEqual(sorted(got), sorted(fprs), "%s: the key files hold exactly the pinned primary keys" % rid)
            for f in foreign.split(","):
                self.assertTrue(f == "-" or re.match(r"^[a-z0-9][a-z0-9.-]*\.(list|sources)$", f), f)

    def test_apps_reference_their_repository(self):
        repos = {r[0]: r for r in tsv("repos.tsv")}
        apps = tsv("apps.tsv")
        names = [a[0] for a in apps]
        for want in ("chrome", "docker", "vscode", "edge", "brave", "spotify", "tailscale", "1password", "signal"):
            self.assertIn(want, names)
        for a in apps:
            self.assertEqual(len(a), 13, a)
            self.assertIn(a[1], repos)
            self.assertTrue(set(a[3].split(",")) <= set(repos[a[1]][5].split(",")), "%s: app arches must be published by its repository" % a[0])
            self.assertIn(a[6], ("yes", "no"))
            self.assertTrue(a[2] and all(re.match(r"^[a-z0-9][a-z0-9+.-]+$", p) for p in a[2].split(",")))
        docker = next(a for a in apps if a[0] == "docker")
        self.assertEqual(docker[2].split(","), ["docker-ce", "docker-ce-cli", "containerd.io", "docker-buildx-plugin", "docker-compose-plugin"])
        self.assertEqual(docker[10], "containerd,docker")
        self.assertEqual(next(a for a in apps if a[0] == "chrome")[3], "amd64,arm64")

    def test_docker_runs_without_socket_activation(self):
        d = lf(DROPIN)
        self.assertIn("ExecStart=\nExecStart=dockerd -H unix:///run/docker.sock --containerd=/run/containerd/containerd.sock", d)
        self.assertNotIn("fd://", d.split("ExecStart=\n", 1)[1])

    def test_images_and_updates_ship_the_catalog(self):
        mk = lf(os.path.join(REPO, "scripts", "mkrootfs.sh"))
        self.assertIn("usr/lib/kwick/vendor/keys", mk)
        self.assertIn("apt-config", mk)
        up = lf(os.path.join(REPO, "scripts", "mkupdatepkg.sh"))
        self.assertIn("usr/bin/kwick-vendor", up)
        self.assertIn("docker.service.d/10-kwick-kinit.conf", up)
        self.assertIn("config/vendor/keys", up)
        self.assertIn("scan_vendor_keys", lf(os.path.join(REPO, "scripts", "secwatch.sh")))


APT_STUB = r'''#!/bin/sh
echo "apt-get $*" >> "$STUB_LOG"
st=$KWICK_VENDOR_DPKG_STATUS
[ "$1" = update ] && exit 0
cmd=$1; shift
for p; do
  case $p in -*) continue ;; esac
  if [ "$cmd" = install ]; then
    [ "${STUB_FAIL:-}" = "$p" ] && { echo "E: Unable to locate package $p"; exit 100; }
    printf 'Package: %s\nStatus: install ok installed\nVersion: 1.0\n\n' "$p" >> "$st"
    [ -n "${STUB_FOREIGN:-}" ] && printf 'deb [arch=amd64] https://dl.google.com/linux/chrome/deb/ stable main\n' > "$STUB_FOREIGN"
  elif [ "$cmd" = remove ]; then
    awk -v p="$p" 'BEGIN { RS = ""; ORS = "\n\n" } $0 !~ ("Package: " p "\n") { print }' "$st" > "$st.n" && mv "$st.n" "$st"
  fi
done
exit 0
'''


@unittest.skipUnless(POSIX and shutil.which("sh") and shutil.which("sha256sum"), "needs a POSIX shell")
class CliTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp)
        self.root = os.path.join(self.tmp, "root")
        self.cat = os.path.join(self.tmp, "cat")
        shutil.copytree(CATALOG, self.cat)
        os.makedirs(os.path.join(self.root, "etc", "apt", "sources.list.d"))
        os.makedirs(os.path.join(self.root, "var", "lib", "dpkg"))
        self.status = os.path.join(self.root, "var", "lib", "dpkg", "status")
        open(self.status, "w").close()
        self.bin = os.path.join(self.tmp, "bin")
        os.makedirs(self.bin)
        with open(os.path.join(self.bin, "apt-get"), "w") as f:
            f.write(APT_STUB)
        os.chmod(os.path.join(self.bin, "apt-get"), 0o755)
        self.log = os.path.join(self.tmp, "log")
        self.env = dict(os.environ, PATH=self.bin + ":" + os.environ.get("PATH", "/usr/bin:/bin"), KWICK_VENDOR_DIR=self.cat, KWICK_VENDOR_ROOT=self.root, KWICK_VENDOR_DPKG_STATUS=self.status, KWICK_VENDOR_ARCH="amd64", KWICK_VENDOR_PATH=self.bin, STUB_LOG=self.log)
        self.src = os.path.join(self.root, "etc", "apt", "sources.list.d")

    def kv(self, *args, env=None):
        e = dict(self.env)
        e.update(env or {})
        with open(KWICK_VENDOR, "rb") as f:
            script = f.read().replace(b"\r\n", b"\n")
        p = os.path.join(self.tmp, "kwick-vendor")
        with open(p, "wb") as f:
            f.write(script)
        return subprocess.run(["sh", p] + list(args), capture_output=True, text=True, env=e)

    def calls(self):
        try:
            return lf(self.log)
        except OSError:
            return ""

    def test_list_json(self):
        r = self.kv("list", "--json")
        self.assertEqual(r.returncode, 0, r.stderr)
        d = json.loads(r.stdout)
        self.assertEqual(d["arch"], "amd64")
        apps = {a["app"]: a for a in d["apps"]}
        self.assertEqual(apps["chrome"]["vendor"], "Google")
        self.assertEqual(apps["chrome"]["flathub"], "com.google.Chrome")
        self.assertIn("usermod", apps["docker"]["note"])
        self.assertFalse(apps["chrome"]["installed"])
        arm = json.loads(self.kv("list", "--json", env={"KWICK_VENDOR_ARCH": "arm64"}).stdout)
        names = [a["app"] for a in arm["apps"]]
        self.assertIn("chrome", names)
        self.assertNotIn("edge", names)
        rv = json.loads(self.kv("list", "--json", env={"KWICK_VENDOR_ARCH": "riscv64"}).stdout)
        self.assertEqual([a["app"] for a in rv["apps"]], ["tailscale"])
        self.assertEqual(len(json.loads(self.kv("list", "--all", "--json", env={"KWICK_VENDOR_ARCH": "riscv64"}).stdout)["apps"]), 9)

    def test_install_writes_a_pinned_deb822_source(self):
        foreign = os.path.join(self.src, "google-chrome.list")
        r = self.kv("install", "chrome", env={"STUB_FOREIGN": foreign})
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        s = lf(os.path.join(self.src, "kwick-vendor-chrome.sources"))
        self.assertIn("Types: deb\nURIs: https://dl.google.com/linux/chrome/deb\nSuites: stable\nComponents: main\nArchitectures: amd64\nSigned-By: /etc/apt/keyrings/kwick-vendor-chrome-google.asc\n", s)
        key = os.path.join(self.root, "etc", "apt", "keyrings", "kwick-vendor-chrome-google.asc")
        with open(key, "rb") as f, open(os.path.join(CATALOG, "keys", "google.asc"), "rb") as g:
            self.assertEqual(f.read(), g.read())
        self.assertFalse(os.path.exists(foreign), "the vendor's own unpinned list is replaced")
        self.assertIn('repo_add_once="false"', lf(os.path.join(self.root, "etc", "default", "google-chrome")))
        self.assertEqual(self.calls(), "apt-get update\napt-get install -y google-chrome-stable\n")
        st = json.loads(self.kv("status", "--json").stdout)
        self.assertEqual(st["repos"], ["chrome"])
        self.assertEqual(st["installed"][0]["app"], "chrome")
        self.assertEqual(self.kv("verify").returncode, 0)

    def test_install_docker_installs_every_package_and_names_services(self):
        r = self.kv("install", "docker")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("apt-get install -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin", self.calls())
        self.assertIn("systemctl enable --now containerd", r.stdout)
        self.assertIn("systemctl enable --now docker", r.stdout)
        self.assertIn("usermod -aG docker", r.stdout)
        s = lf(os.path.join(self.src, "kwick-vendor-docker.sources"))
        self.assertIn("URIs: https://download.docker.com/linux/debian\nSuites: trixie\nComponents: stable\n", s)

    def test_two_keys_and_arch_template(self):
        self.assertEqual(self.kv("add-repo", "vscode").returncode, 0)
        s = lf(os.path.join(self.src, "kwick-vendor-vscode.sources"))
        self.assertIn("Signed-By: /etc/apt/keyrings/kwick-vendor-vscode-microsoft.asc /etc/apt/keyrings/kwick-vendor-vscode-microsoft-2025.asc\n", s)
        self.assertEqual(self.kv("add-repo", "1password").returncode, 0)
        self.assertIn("URIs: https://downloads.1password.com/linux/debian/amd64\n", lf(os.path.join(self.src, "kwick-vendor-1password.sources")))

    def test_refuses_a_key_that_does_not_match_its_pin(self):
        with open(os.path.join(self.cat, "keys", "docker.asc"), "ab") as f:
            f.write(b"\n")
        r = self.kv("install", "docker")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("does not match its pin", r.stderr)
        self.assertFalse(os.path.exists(os.path.join(self.src, "kwick-vendor-docker.sources")))
        self.assertEqual(self.calls(), "")
        self.assertNotEqual(self.kv("verify").returncode, 0)

    def test_refuses_other_architectures_and_bad_names(self):
        r = self.kv("install", "edge", env={"KWICK_VENDOR_ARCH": "arm64"})
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not published for arm64", r.stderr)
        for bad in ("../x", "Chrome", "a;b", "-h", "nope"):
            self.assertNotEqual(self.kv("install", bad).returncode, 0, bad)
        self.assertFalse(os.listdir(self.src))

    def test_reuses_a_repository_configured_elsewhere(self):
        with open(os.path.join(self.src, "tailscale.list"), "w") as f:
            f.write("deb [signed-by=/usr/share/keyrings/tailscale-archive-keyring.gpg] https://pkgs.tailscale.com/stable/debian trixie main\n")
        r = self.kv("install", "tailscale")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("already configured in", r.stdout)
        self.assertEqual(sorted(os.listdir(self.src)), ["tailscale.list"])

    def test_remove_drops_the_repository_unless_kept_or_needed(self):
        self.kv("install", "docker")
        r = self.kv("remove-repo", "docker")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("still use", r.stderr)
        r = self.kv("remove", "docker", "--keep-repo")
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("apt-get remove -y docker-ce docker-ce-cli containerd.io docker-buildx-plugin docker-compose-plugin", self.calls())
        self.assertTrue(os.path.exists(os.path.join(self.src, "kwick-vendor-docker.sources")))
        self.assertEqual(self.kv("remove-repo", "docker").returncode, 0)
        self.assertFalse(os.path.exists(os.path.join(self.src, "kwick-vendor-docker.sources")))
        self.assertEqual(os.listdir(os.path.join(self.root, "etc", "apt", "keyrings")), [])
        self.kv("install", "chrome")
        self.assertEqual(self.kv("remove", "chrome").returncode, 0)
        self.assertEqual(os.listdir(self.src), [])

    def test_failed_install_reports_and_keeps_the_repository(self):
        r = self.kv("install", "signal", env={"STUB_FAIL": "signal-desktop"})
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("installing Signal failed", r.stderr)
        self.assertTrue(os.path.exists(os.path.join(self.src, "kwick-vendor-signal.sources")))

    def test_verify_detects_a_changed_keyring(self):
        self.kv("add-repo", "brave")
        with open(os.path.join(self.root, "etc", "apt", "keyrings", "kwick-vendor-brave-brave.gpg"), "ab") as f:
            f.write(b"x")
        r = self.kv("verify", "--json")
        self.assertNotEqual(r.returncode, 0)
        self.assertEqual(json.loads(r.stdout)["bad"], ["brave"])


VENDOR_AS = """<?xml version="1.0" encoding="UTF-8"?>
<components version="0.8" origin="flathub">
<component type="desktop-application"><id>com.google.Chrome</id><name>Google Chrome</name><summary>The browser from Google</summary><description><p>Chrome</p></description>
<categories><category>Network</category><category>WebBrowser</category></categories><icon type="remote" width="128" height="128">https://dl.flathub.org/chrome.png</icon>
<bundle type="flatpak" runtime="org.freedesktop.Platform/{a}/25.08">app/com.google.Chrome/{a}/stable</bundle><launchable type="desktop-id">com.google.Chrome.desktop</launchable>
<screenshots><screenshot type="default"><image type="thumbnail" width="752">t</image><image type="source">f</image></screenshot></screenshots></component>
<component type="desktop-application"><id>com.spotify.Client</id><name>Spotify</name><summary>Music</summary><categories><category>Audio</category></categories><icon type="remote" width="128" height="128">https://dl.flathub.org/spotify.png</icon>
<bundle type="flatpak" runtime="org.freedesktop.Platform/{a}/25.08">app/com.spotify.Client/{a}/stable</bundle></component>
</components>
"""

APT_CACHE = r"""#!/bin/sh
[ "$1" = show ] || exit 1
printf 'Package: %s\nVersion: 157.0\nSize: 1\n\nPackage: %s\nVersion: 158.0\nSize: 120000000\nInstalled-Size: 350000\n\n' "$2" "$2"
"""


@unittest.skipUnless(POSIX and shutil.which("sh") and shutil.which("awk"), "needs a POSIX shell")
@unittest.skipUnless(BACKEND, "needs the Rust store backend built")
@unittest.skipUnless(ARCH == "x86_64", "the vendor fixtures are amd64 packages")
class StoreTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.w = w = World(self.tmp)
        self.sources = w.sources
        p = os.path.join(w.home, ".local", "share", "flatpak", "appstream", "flathub", ARCH, "active", "appstream.xml.gz")
        with gzip.open(p, "wt", encoding="utf-8") as f:
            f.write(VENDOR_AS.replace("{a}", ARCH))
        write_text(os.path.join(w.bin, "apt-cache"), APT_CACHE, 0o755)
        write_text(os.path.join(w.update, "updates"), "")
        self.assertEqual(w.cli("index", "--rebuild"), {"ok": True})

    def status(self, *pkgs):
        write_text(os.path.join(self.w.dpkg, "status"), "".join("Package: %s\nStatus: install ok installed\nVersion: %s\nInstalled-Size: 1024\n\n" % p for p in pkgs))

    def first(self, q):
        return self.w.cli("search", q)["items"][0]

    def test_entries_borrow_the_flathub_listing(self):
        c = self.w.cli("app", "vendor:chrome")
        self.assertEqual((c["id"], c["pkg"], c["vendor"], c["repo"]), ("com.google.Chrome", "google-chrome-stable", "Google", "chrome"))
        self.assertEqual(c["icon"], "https://dl.flathub.org/chrome.png")
        self.assertEqual(c["shots"][0]["full"], "f")
        self.assertEqual(c["desc"], "<p>Chrome</p>")
        self.assertTrue(c["prefer"])
        self.assertIn("google-chrome-stable", c["kw"])
        self.assertNotIn("system_only", c)
        d = self.w.cli("app", "vendor:docker")
        self.assertEqual((d["icon"], d["id"]), ("theme:docker", "docker"))
        self.assertTrue(d["system_only"])
        with open(os.path.join(self.w.cache, "index-6.json"), encoding="utf-8") as f:
            slim = {a["key"]: a for a in json.load(f)}
        self.assertNotIn("vendor:nothing", slim)
        self.assertEqual((slim["vendor:chrome"]["vendor"], slim["vendor:chrome"]["repo"], slim["vendor:chrome"]["prefer"]), ("Google", "chrome", True))

    def test_grouping_prefers_the_vendor_only_when_catalog_says_so(self):
        chrome = self.first("chrome")
        self.assertEqual(chrome["src"], "vendor")
        self.assertEqual(chrome["vendor"], "Google")
        self.assertEqual(chrome["srcs"], ["flathub", "vendor"])
        self.assertEqual(chrome["alt"]["flathub"]["key"], "flathub:com.google.Chrome")
        spotify = self.first("spotify")
        self.assertEqual(spotify["src"], "flathub")
        self.assertEqual(spotify["alt"]["vendor"], {"key": "vendor:spotify", "src": "vendor", "id": "com.spotify.Client", "pkg": "spotify-client", "vendor": "Spotify", "installed": False})

    def test_installed_state_comes_from_dpkg(self):
        self.status(("spotify-client", "1:1.3"))
        o = self.first("spotify")
        self.assertEqual(o["src"], "vendor")
        self.assertTrue(o["installed"])

    def test_app_page(self):
        o = self.w.cli("app", "vendor:chrome")
        self.assertEqual((o["src"], o["vendor"], o["origin"], o["pkg"]), ("vendor", "Google", "From Google", "google-chrome-stable"))
        self.assertFalse(o["repoOn"])
        self.assertEqual(o["remoteVer"], "")
        self.assertEqual(o["source"]["uri"], "https://dl.google.com/linux/chrome/deb")
        self.assertEqual(o["source"]["fingerprints"], ["EB4C1BFD4F042F6DDDCCEC917721F63BD38B4796"])
        self.assertEqual(o["source"]["file"], os.path.join(self.sources, "kwick-vendor-chrome.sources"))
        self.assertIn("dl.google.com", o["security"]["text"])
        self.assertIn("D38B 4796", o["security"]["text"])
        self.assertEqual(o["sandbox"]["rating"], "Not sandboxed")
        self.assertEqual([a["src"] for a in o["alts"]], ["flathub"])
        open(os.path.join(self.sources, "kwick-vendor-chrome.sources"), "w").close()
        self.status(("google-chrome-stable", "157.0"))
        write_text(os.path.join(self.w.update, "updates"), "system\tgoogle-chrome-stable\t157.0\t158.0\t1\t-\t0\n")
        o = self.w.cli("app", "vendor:chrome")
        self.assertTrue(o["repoOn"] and o["installed"])
        self.assertEqual((o["installedVer"], o["remoteVer"], o["download"], o["installedSize"]), ("157.0", "158.0", "120 MB", "358.4 MB"))
        self.assertEqual(o["update"]["to"], "158.0")
        d = self.w.cli("app", "vendor:docker")
        self.assertIn("usermod", d["hint"])
        self.assertEqual(d["services"], ["containerd", "docker"])
        self.assertEqual(self.w.cli("app", "vendor:../x"), {"error": "invalid app name"})
        self.assertEqual(self.w.cli("app", "vendor:nope"), {"error": "not found: vendor:nope"})

    def test_installed_updates_browse_and_sources(self):
        self.status(("docker-ce", "5:29.9"))
        write_text(os.path.join(self.w.update, "updates"), "system\tdocker-ce\t5:29.9\t5:29.10\t1\t-\t0\nsystem\tdocker-ce-cli\t1\t2\t1\t-\t0\n")
        inst = self.w.cli("installed")
        d = [i for i in inst["items"] if i.get("key") == "vendor:docker"]
        self.assertEqual(len(d), 1)
        self.assertTrue(d[0]["update"])
        self.assertEqual(d[0]["vendor"], "Docker")
        self.assertTrue(d[0]["system_only"], "Docker has no window to open, so the Store shows Installed instead of Open")
        u = self.w.cli("updates")
        self.assertEqual([a["key"] for a in u["apps"]], ["vendor:docker"])
        self.assertEqual(u["apps"][0]["src"], "vendor")
        self.assertEqual(sorted(s["name"] for s in u["system"]), ["docker-ce", "docker-ce-cli"])
        b = self.w.cli("browse", "vendor")
        self.assertEqual(b["name"], "From the Makers")
        keys = [i["key"] for i in b["items"]]
        self.assertIn("vendor:spotify", keys)
        self.assertTrue(all(i["src"] == "vendor" and i.get("vendor") for i in b["items"]))
        src = self.w.cli("sources")["vendor"]
        self.assertTrue(src["installed"])
        self.assertIn("Google", src["vendors"])
        self.assertEqual(src["on"], [])

    def test_home_features_vendor_apps_without_crowding_featured(self):
        cur = json.loads(lf(os.path.join(STORE_QML, "curated.json")))
        self.assertLessEqual(len(cur["featured"]), 6)
        makers = next(s for s in cur["sections"] if s["id"] == "makers")
        self.assertEqual(makers["items"][:3], ["vendor:chrome", "vendor:vscode", "vendor:docker"])
        self.assertIn("vendor:docker", next(s for s in cur["sections"] if s["id"] == "develop")["items"])
        self.assertIn("com.discordapp.Discord", next(s for s in cur["sections"] if s["id"] == "play")["items"])
        self.assertTrue(any(f["id"] == "com.parsecgaming.parsec" for f in cur["featured"]))


class WiringTests(unittest.TestCase):
    def test_store_pkg_runs_kwick_vendor(self):
        s = lf(STORE_PKG)
        self.assertIn("install:vendor | remove:vendor | update:vendor)", s)
        self.assertIn("run_fed apt kwick-vendor", s)
        self.assertIn("--keep-repo", s)
        self.assertIn("kwick-vendor:", s.split("last_error() {", 1)[1].split("}", 1)[0])

    @unittest.skipUnless(POSIX and shutil.which("sh") and os.name == "posix" and os.geteuid() == 0, "needs root and sh")
    def test_store_pkg_validates_vendor_names(self):
        with tempfile.TemporaryDirectory() as t:
            env = dict(os.environ, KWICK_STORE_STATE=t, KWICK_UPDATE_DIR=t)
            for args in (["install", "vendor", "a;b"], ["install", "vendor"], ["remove", "vendor", "chrome", "--nope"], ["update", "vendor", "Chrome"]):
                r = subprocess.run(["sh", STORE_PKG] + args, capture_output=True, text=True, env=env)
                self.assertNotEqual(r.returncode, 0, args)
                self.assertIn("expected one vendor app name", r.stderr)

    def test_qml_wiring(self):
        look = lf(os.path.join(STORE_QML, "Look.qml"))
        self.assertIn('vendor: "Vendor"', look)
        self.assertIn("function sourceLabel(s, a)", look)
        store = lf(os.path.join(STORE_QML, "Store.qml"))
        self.assertIn('" vendor " + s.q(vid)', store)
        self.assertIn("readonly property bool vendorOn", store)
        page = lf(os.path.join(STORE_QML, "AppPage.qml"))
        self.assertIn('"From " + (page.a.vendor', page)
        self.assertIn('"From " + chip.modelData.vendor', page)
        for f in ("ListPage.qml", "InstalledPage.qml"):
            self.assertIn('["flathub", "vendor", "apt"', lf(os.path.join(STORE_QML, f)))
        main = lf(os.path.join(STORE_QML, "Main.qml"))
        self.assertIn('Store.vendorOn ? ["Vendors"]', main)
        self.assertIn("keepRepo: !dropRepo", main)
        self.assertIn('openCategory("vendor", "From the Makers")', lf(os.path.join(STORE_QML, "HomePage.qml")))
        self.assertIn("vendor:", lf(os.path.join(STORE_QML, "Glyph.qml")))

    def test_agents_helper_installs_vendor_apps(self):
        s = lf(PRIV)
        self.assertIn("vendor-install)", s)
        self.assertIn('kwick-vendor install "$a"', s)


if __name__ == "__main__":
    unittest.main()
