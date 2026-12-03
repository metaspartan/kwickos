import configparser
import os
import re
import unittest

DESKTOP = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
REPO = os.path.dirname(DESKTOP)
ROOT = os.path.join(DESKTOP, "rootfs")
ARCHES = ("amd64", "arm64", "riscv64")
LAYOUTS = ("macos", "windows", "linux")

REQUIRED = {
    "images": [
        "qt6-image-formats-plugins", "kimageformat6-plugins", "qt6-svg-plugins", "libheif-plugin-dav1d",
        "libheif-plugin-libde265", "libheif-plugin-x265", "libraw23t64", "libexiv2-28", "imagemagick",
    ],
    "gtk image loaders": [
        "heif-gdk-pixbuf", "heif-thumbnailer", "webp-pixbuf-loader", "libjxl-gdk-pixbuf", "librsvg2-common",
        "libgdk-pixbuf2.0-bin",
    ],
    "codecs": ["ffmpeg", "libavcodec-extra", "gstreamer1.0-plugins-good", "gstreamer1.0-plugins-ugly", "gstreamer1.0-libav"],
    "gpu video": ["mesa-va-drivers", "mesa-vdpau-drivers", "mesa-vulkan-drivers", "vainfo"],
    "players": ["haruna", "elisa", "vlc-plugin-base", "vlc-plugin-fluidsynth", "fluidsynth", "timgm6mb-soundfont"],
    "documents": ["okular", "okular-extra-backends", "djvulibre-bin", "ghostscript", "gnome-epub-thumbnailer"],
    "thumbnails": ["kio-extras", "kdegraphics-thumbnailers", "ffmpegthumbs", "ffmpegthumbnailer", "gnome-font-viewer"],
    "archives": ["ark", "7zip", "unzip", "zip", "bzip2", "zstd", "lzip", "lz4", "xz-utils", "libarchive-tools"],
    "glance": [
        "qml6-module-qtquick3d", "libpoppler-qt6-3t64", "libarchive13t64", "qml6-module-qtmultimedia",
        "qml6-module-org-kde-syntaxhighlighting",
    ],
}

ARCH_REQUIRED = {
    "amd64": ["intel-media-va-driver-non-free", "i965-va-driver", "nvidia-vaapi-driver", "libmfx-gen1.2", "unrar"],
    "arm64": ["unrar"],
    "riscv64": ["unrar"],
}

NON_FREE = {"unrar", "intel-media-va-driver-non-free", "intel-microcode", "amd64-microcode", "firmware-misc-nonfree",
            "firmware-amd-graphics", "firmware-intel-graphics", "firmware-nvidia-graphics", "firmware-realtek",
            "firmware-iwlwifi", "firmware-atheros", "firmware-brcm80211", "firmware-mediatek", "firmware-intel-sound",
            "firmware-cirrus", "firmware-libertas", "firmware-sof-signed"}

OUTSIDE_DEBIAN = {"libdvdcss2", "w64codecs", "w32codecs", "libfdk-aac2", "ffmpeg-full", "vlc-plugin-libdvdcss",
                  "gstreamer1.0-plugins-ugly-extra", "lame-restricted", "ubuntu-restricted-extras"}

PLUGINS = ["imagethumbnail", "jpegthumbnail", "svgthumbnail", "rawthumbnail", "exrthumbnail", "kraorathumbnail",
           "windowsimagethumbnail", "cursorthumbnail", "ffmpegthumbs", "audiothumbnail", "gsthumbnail",
           "comicbookthumbnail", "ebookthumbnail", "mobithumbnail", "djvuthumbnail", "opendocumentthumbnail",
           "fontthumbnail", "textthumbnail", "directorythumbnail", "appimagethumbnail", "kwickmodelthumbnail"]


def words(path):
    out = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith("#"):
                continue
            out.extend(line.split())
    return out


def ini(path):
    cp = configparser.ConfigParser(interpolation=None, strict=False)
    cp.optionxform = str
    cp.read(path, encoding="utf-8")
    return cp


class PackageLists(unittest.TestCase):
    def setUp(self):
        self.common = words(os.path.join(DESKTOP, "packages.list"))
        self.arch = {a: words(os.path.join(DESKTOP, "packages.%s.list" % a)) for a in ARCHES}

    def test_every_package_is_listed_once(self):
        for a in ARCHES:
            names = self.common + self.arch[a]
            dupes = sorted({n for n in names if names.count(n) > 1})
            self.assertEqual(dupes, [], "listed more than once for %s" % a)

    def test_package_names_are_debian_names(self):
        for a in ARCHES:
            for n in self.common + self.arch[a]:
                self.assertRegex(n, r"^[a-z0-9][a-z0-9+.-]+$")

    def test_media_packages_are_installed(self):
        for group, names in REQUIRED.items():
            missing = [n for n in names if n not in self.common]
            self.assertEqual(missing, [], "packages.list lacks %s packages" % group)

    def test_arch_media_packages_are_installed(self):
        for a, names in ARCH_REQUIRED.items():
            missing = [n for n in names if n not in self.arch[a]]
            self.assertEqual(missing, [], "packages.%s.list lacks them" % a)

    def test_nothing_from_outside_debian(self):
        for a in ARCHES:
            self.assertEqual(sorted(OUTSIDE_DEBIAN.intersection(self.common + self.arch[a])), [])

    def test_non_free_packages_stay_out_of_the_metapackage(self):
        with open(os.path.join(REPO, "scripts", "mkdesktoppkg.sh"), encoding="utf-8") as f:
            src = f.read()
        m = re.search(r"grep -Ev '\^\(([^)]*)\)'", src)
        self.assertIsNotNone(m, "mkdesktoppkg.sh no longer filters non-free packages")
        strip = re.compile("^(%s)" % m.group(1))
        leaked = [n for n in self.common if n in NON_FREE and not strip.match(n)]
        self.assertEqual(leaked, [], "non-free packages would become kwick-desktop dependencies")


class Thumbnails(unittest.TestCase):
    def test_dolphin_preview_plugins_match_across_layouts(self):
        lists = {}
        for layout in LAYOUTS:
            cp = ini(os.path.join(ROOT, "usr", "share", "kwick", "files", layout, "dolphinrc"))
            lists[layout] = cp["PreviewSettings"]["Plugins"].split(",")
        self.assertEqual(lists["macos"], lists["windows"])
        self.assertEqual(lists["macos"], lists["linux"])
        plugins = lists["macos"]
        self.assertEqual(len(plugins), len(set(plugins)))
        self.assertEqual([p for p in PLUGINS if p not in plugins], [])

    def test_kdeglobals_previews_cover_large_and_remote_files(self):
        cp = ini(os.path.join(ROOT, "etc", "xdg", "kdeglobals"))
        prev = cp["PreviewSettings"]
        self.assertGreaterEqual(int(prev["MaximumSize"]), 100 * 1024 * 1024)
        self.assertGreater(int(prev["MaximumRemoteSize"]), 0)
        dolphin = ini(os.path.join(ROOT, "usr", "share", "kwick", "files", "macos", "dolphinrc"))
        self.assertEqual(prev["Plugins"], dolphin["PreviewSettings"]["Plugins"])

    def test_nautilus_thumbnails_everywhere(self):
        with open(os.path.join(ROOT, "usr", "share", "glib-2.0", "schemas", "90_kwickos.gschema.override"), encoding="utf-8") as f:
            text = f.read()
        m = re.search(r"^\[org\.gnome\.nautilus\.preferences\]\n((?:[^\[\n].*\n)*)", text, re.M)
        self.assertIsNotNone(m)
        keys = dict(line.split("=", 1) for line in m.group(1).splitlines() if "=" in line)
        self.assertEqual(keys["show-image-thumbnails"], "'always'")
        self.assertGreaterEqual(int(keys["thumbnail-limit"]), 1024)

    def test_gnome_thumbnailers_are_well_formed(self):
        d = os.path.join(ROOT, "usr", "share", "thumbnailers")
        seen = {}
        for name in sorted(os.listdir(d)):
            cp = ini(os.path.join(d, name))
            entry = cp["Thumbnailer Entry"]
            self.assertTrue(entry["TryExec"].startswith("/usr/bin/"))
            self.assertIn(entry["TryExec"], entry["Exec"])
            self.assertIn("%o", entry["Exec"])
            self.assertTrue("%i" in entry["Exec"] or "%u" in entry["Exec"])
            for mime in filter(None, entry["MimeType"].split(";")):
                self.assertNotIn(mime, seen, "%s is thumbnailed by %s and %s" % (mime, seen.get(mime), name))
                seen[mime] = name
        for mime in ("image/x-canon-cr3", "image/x-adobe-dng", "image/x-nikon-nef", "image/vnd.adobe.photoshop", "image/x-xcf",
                     "application/pdf"):
            self.assertIn(mime, seen)

    def test_haruna_uses_safe_hardware_decoding(self):
        cp = ini(os.path.join(ROOT, "etc", "xdg", "haruna", "haruna.conf"))
        self.assertEqual(cp["Playback"]["HWDecoding"], "auto-safe")


if __name__ == "__main__":
    unittest.main()
