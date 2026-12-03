import configparser
import json
import os
import re
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
GLANCE = os.path.join(REPO, "src", "kwick-quicklook")


def read(*parts):
    with open(os.path.join(*parts), encoding="utf-8") as f:
        return f.read()


class GlancePreviews(unittest.TestCase):
    def test_every_kind_has_a_preview(self):
        kinds = set()
        for line in re.findall(r'm_kind = ([^\n]*)', read(GLANCE, "quicklook.cpp")):
            kinds |= set(re.findall(r'QStringLiteral\("([a-z]+)"\)', line))
        main = read(GLANCE, "qml", "Main.qml")
        cases = set(re.findall(r'case "([a-z]+)":', main))
        for kind in ("model", "raw", "svg", "comic", "book", "document", "animation", "video", "audio", "pdf", "font", "archive"):
            self.assertIn(kind, kinds)
        self.assertEqual(sorted(kinds - cases - {"info"}), [])

    def test_loaded_previews_are_in_the_module(self):
        main = read(GLANCE, "qml", "Main.qml")
        cmake = read(GLANCE, "CMakeLists.txt")
        files = set(re.findall(r'file = (?:[^"]*)"([A-Za-z]+\.qml)"', main)) | set(re.findall(r'"([A-Za-z]+Preview\.qml)"', main))
        self.assertIn("ModelPreview.qml", files)
        for f in files:
            self.assertIn("qml/" + f, cmake)
            self.assertTrue(os.path.isfile(os.path.join(GLANCE, "qml", f)), f)

    def test_heavy_modules_load_lazily(self):
        main = read(GLANCE, "qml", "Main.qml")
        for module in ("QtQuick3D", "QtMultimedia", "org.kde.syntaxhighlighting", "KwickQuickLook.Model"):
            self.assertNotIn("import " + module, main)
        self.assertNotRegex(main, r"\b(ModelPreview|MediaPreview|TextPreview)\s*\{")
        self.assertIn("import KwickQuickLook.Model", read(GLANCE, "qml", "ModelPreview.qml"))
        self.assertNotRegex(read(GLANCE, "CMakeLists.txt"), r"target_link_libraries\(kwick-quicklook PRIVATE[^)]*Quick3D")

    def test_glyphs_are_bundled(self):
        cmake = read(GLANCE, "CMakeLists.txt")
        used = set()
        for name in os.listdir(os.path.join(GLANCE, "qml")):
            text = read(GLANCE, "qml", name)
            for line in re.findall(r'\bicon: ([^\n;]*)', text):
                used |= set(re.findall(r'"([a-z]+)"', line))
        for icon in used:
            self.assertIn("icons/%s.svg" % icon, cmake)
            self.assertTrue(os.path.isfile(os.path.join(GLANCE, "icons", icon + ".svg")), icon)

    def test_model_thumbnailers_agree(self):
        plugin = json.loads(read(GLANCE, "thumbnail", "modelthumbnail.json"))
        kde = set(plugin["KPlugin"]["MimeTypes"])
        entry = configparser.ConfigParser(interpolation=None)
        entry.read_string(read(GLANCE, "kwick-model.thumbnailer"))
        gnome = {m for m in entry["Thumbnailer Entry"]["MimeType"].split(";") if m}
        self.assertEqual(kde, gnome)
        for m in ("model/stl", "model/obj", "model/gltf+json", "model/gltf-binary", "model/3mf", "model/x-ply"):
            self.assertIn(m, kde)
        self.assertIn("%i", entry["Thumbnailer Entry"]["Exec"])
        self.assertIn("%o", entry["Thumbnailer Entry"]["Exec"])
        mesh = read(GLANCE, "mesh.cpp")
        for m in kde:
            self.assertIn('"%s"' % m, mesh)

    def test_ply_has_a_mime_type(self):
        xml = read(GLANCE, "kwick-models.xml")
        self.assertIn('type="model/x-ply"', xml)
        self.assertIn('pattern="*.ply"', xml)
        self.assertIn("update-mime-database", read(REPO, "desktop", "Dockerfile"))

    def test_thumbnailers_are_installed_and_enabled(self):
        cmake = read(GLANCE, "CMakeLists.txt")
        self.assertRegex(cmake, r"install\(TARGETS kwickmodelthumbnail DESTINATION \$\{CMAKE_INSTALL_LIBDIR\}/qt6/plugins/kf6/thumbcreator\)")
        self.assertIn("DESTINATION ${CMAKE_INSTALL_DATADIR}/thumbnailers", cmake)
        self.assertIn("DESTINATION ${CMAKE_INSTALL_DATADIR}/mime/packages", cmake)
        for layout in ("macos", "windows", "linux"):
            rc = read(REPO, "desktop", "rootfs", "usr", "share", "kwick", "files", layout, "dolphinrc")
            self.assertRegex(rc, r"Plugins=[^\n]*\bkwickmodelthumbnail\b")

    def test_native_build_has_the_new_dependencies(self):
        script = read(REPO, "scripts", "mknativepkg.sh")
        for dep in ("qt6-quick3d-dev", "libraw-dev", "libexiv2-dev"):
            self.assertIn(dep, script)
        packages = read(REPO, "desktop", "packages.list").split()
        for runtime in ("qml6-module-qtquick3d", "libraw23t64", "libexiv2-28", "kimageformat6-plugins", "qt6-image-formats-plugins", "qt6-svg-plugins"):
            self.assertIn(runtime, packages)

    def test_sources_have_no_comments(self):
        hits = []
        for root, dirs, files in os.walk(GLANCE):
            for name in files:
                path = os.path.join(root, name)
                text = read(path)
                if name.endswith((".cpp", ".h", ".qml")):
                    stripped = re.sub(r'"(?:\\.|[^"\\\n])*"', '""', text)
                    for n, line in enumerate(stripped.splitlines(), 1):
                        if re.search(r"(^|[^:])//|/\*", line):
                            hits.append("%s:%d" % (os.path.relpath(path, REPO), n))
        self.assertEqual(hits, [])


if __name__ == "__main__":
    unittest.main()
