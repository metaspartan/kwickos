import configparser
import os
import re
import unittest

DESKTOP = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
ROOT = os.path.join(DESKTOP, "rootfs")
APPS = os.path.join(ROOT, "usr", "share", "applications")
LOCAL_APPS = os.path.join(ROOT, "usr", "local", "share", "applications")
DEBIAN_APPS = {"org.kde.dolphin.desktop", "org.kde.kate.desktop", "org.kde.kfontview.desktop", "org.gnome.font-viewer.desktop"}
MIME = re.compile(r"^(application|audio|font|image|inode|model|text|video)/[A-Za-z0-9][A-Za-z0-9.+_-]*$")
CONSTANTS = {"IMG": "image-viewer", "DOC": "document-viewer", "ARC": "archive-manager", "TXT": "editor",
             "VID": "video-player", "AUD": "music-player"}
ROLE_VENDORS = {"video-player": ["org.kde.haruna"], "music-player": ["org.kde.elisa"]}


def defaults():
    out = []
    section = None
    with open(os.path.join(ROOT, "etc", "xdg", "mimeapps.list"), encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line.startswith("["):
                section = line
            elif line and section == "[Default Applications]":
                mime, apps = line.split("=", 1)
                out.append((mime, [a for a in apps.split(";") if a]))
    return out


def entry(path):
    cp = configparser.ConfigParser(interpolation=None, strict=False)
    cp.optionxform = str
    cp.read(path, encoding="utf-8")
    return cp["Desktop Entry"]


def mimes(desktop):
    return [m for m in entry(os.path.join(APPS, desktop)).get("MimeType", "").split(";") if m]


def role_files():
    return sorted(f for f in os.listdir(APPS) if f.startswith("kwick-") and entry(os.path.join(APPS, f)).get("Exec", "").startswith("kwick-app "))


class MimeDefaults(unittest.TestCase):
    def setUp(self):
        self.defaults = defaults()
        self.map = dict(self.defaults)

    def first(self, mime):
        return self.map[mime][0]

    def test_types_are_unique_and_well_formed(self):
        names = [m for m, _ in self.defaults]
        self.assertEqual(sorted({n for n in names if names.count(n) > 1}), [])
        for n in names:
            self.assertRegex(n, MIME)

    def test_every_default_app_exists(self):
        missing = []
        for mime, apps in self.defaults:
            for app in apps:
                if app in DEBIAN_APPS:
                    continue
                if not os.path.isfile(os.path.join(APPS, app)):
                    missing.append("%s -> %s" % (mime, app))
        self.assertEqual(missing, [])

    def test_role_files_declare_their_types(self):
        for mime, apps in self.defaults:
            if apps[0].startswith("kwick-"):
                self.assertIn(mime, mimes(apps[0]), "%s does not declare %s" % (apps[0], mime))

    def test_role_types_all_have_defaults(self):
        for f in role_files():
            for mime in mimes(f):
                if f == "kwick-files.desktop":
                    continue
                self.assertIn(mime, self.map, "%s declares %s but mimeapps.list has no default" % (f, mime))
                self.assertEqual(self.first(mime), f, mime)

    def test_svg_opens_in_the_image_viewer(self):
        for mime in ("image/svg+xml", "image/svg+xml-compressed"):
            self.assertEqual(self.map[mime], ["kwick-image-viewer.desktop"])

    def test_images_open_in_the_image_viewer(self):
        for mime in ("image/png", "image/jpeg", "image/gif", "image/webp", "image/avif", "image/heif", "image/jxl",
                     "image/tiff", "image/jp2", "image/x-exr", "image/vnd.adobe.photoshop", "image/x-xcf",
                     "image/openraster", "application/x-krita", "image/x-canon-cr3", "image/x-adobe-dng",
                     "image/x-nikon-nef", "image/x-sony-arw", "image/vnd.microsoft.icon", "image/x-icns", "image/x-tga",
                     "image/qoi", "image/x-dds", "image/apng"):
            self.assertEqual(self.first(mime), "kwick-image-viewer.desktop", mime)
        for mime, apps in self.defaults:
            if mime.startswith("image/") and mime not in ("image/vnd.djvu", "image/vnd.djvu+multipage", "image/x-eps"):
                self.assertEqual(apps[0], "kwick-image-viewer.desktop", mime)

    def test_video_and_audio_open_in_players(self):
        for mime in ("video/mp4", "video/x-matroska", "video/webm", "video/quicktime", "video/vnd.avi", "video/mp2t"):
            self.assertEqual(self.first(mime), "kwick-video-player.desktop", mime)
        for mime in ("audio/mpeg", "audio/flac", "audio/ogg", "audio/x-opus+ogg", "audio/mp4", "audio/x-wavpack",
                     "audio/x-ape", "audio/midi", "audio/vnd.wave"):
            self.assertEqual(self.first(mime), "kwick-music-player.desktop", mime)
        for mime, apps in self.defaults:
            if mime.startswith("video/"):
                self.assertEqual(apps[0], "kwick-video-player.desktop", mime)
            if mime.startswith("audio/"):
                self.assertEqual(apps[0], "kwick-music-player.desktop", mime)

    def test_documents_and_archives(self):
        for mime in ("application/pdf", "application/epub+zip", "image/vnd.djvu", "application/oxps",
                     "application/vnd.ms-xpsdocument", "application/vnd.comicbook+zip", "application/vnd.comicbook-rar",
                     "application/x-cb7", "application/x-mobipocket-ebook", "application/postscript"):
            self.assertEqual(self.first(mime), "kwick-document-viewer.desktop", mime)
        for mime in ("application/zip", "application/x-7z-compressed", "application/vnd.rar", "application/x-compressed-tar",
                     "application/x-xz-compressed-tar", "application/x-zstd-compressed-tar", "application/zstd",
                     "application/vnd.efi.iso", "application/x-lz4", "application/x-lzip", "application/x-cpio"):
            self.assertEqual(self.first(mime), "kwick-archive-manager.desktop", mime)
        for mime in ("font/ttf", "font/otf", "font/woff", "font/woff2"):
            self.assertEqual(self.first(mime), "org.kde.kfontview.desktop", mime)
        for mime in ("text/markdown", "application/json", "text/x-python"):
            self.assertEqual(self.first(mime), "kwick-editor.desktop", mime)

    def test_kwick_app_knows_every_role(self):
        with open(os.path.join(ROOT, "usr", "bin", "kwick-app"), encoding="utf-8") as f:
            known = set(re.findall(r"^  ([a-z-]+)\)", f.read(), re.M))
        for f in role_files():
            role = entry(os.path.join(APPS, f))["Exec"].split()[1]
            self.assertIn(role, known, f)

    def test_role_icons_exist_in_every_theme(self):
        icons = os.path.join(ROOT, "usr", "share", "icons")
        for f in ("kwick-video-player.desktop", "kwick-music-player.desktop", "kwick-image-viewer.desktop"):
            icon = entry(os.path.join(APPS, f))["Icon"]
            for theme in ("hicolor", "KwickOS", "KwickOS-Fluent", "KwickOS-Linux"):
                self.assertTrue(os.path.isfile(os.path.join(icons, theme, "scalable", "apps", icon + ".svg")), theme + "/" + icon)

    def test_player_vendor_entries_are_folded_into_roles(self):
        for role, vendors in ROLE_VENDORS.items():
            for v in vendors:
                e = entry(os.path.join(LOCAL_APPS, v + ".desktop"))
                self.assertEqual(e["NoDisplay"], "true")
                self.assertEqual(e["Icon"], "kwick-" + role)

    def test_gen_apps_constants_match_role_files(self):
        with open(os.path.join(DESKTOP, "gen-apps.py"), encoding="utf-8") as f:
            src = f.read()
        for const, role in CONSTANTS.items():
            m = re.search(r'^%s = "([^"]*)"$' % const, src, re.M)
            self.assertIsNotNone(m, const)
            self.assertEqual([x for x in m.group(1).split(";") if x], mimes("kwick-%s.desktop" % role), const)
            self.assertIn('("%s", ' % role, src)


if __name__ == "__main__":
    unittest.main()
