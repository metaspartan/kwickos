import importlib.machinery
import importlib.util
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
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
SCRIPT = os.path.join(REPO, "scripts", "wallpaper-catalogue.py")
SOURCE = os.path.join(REPO, "wallpapers")
ROOTFS = os.path.join(REPO, "desktop", "rootfs")
PLUGIN = os.path.join(ROOTFS, "usr", "share", "plasma", "wallpapers", "org.kwickos.procedural")
CLI = os.path.join(ROOTFS, "usr", "bin", "kwick-wallpaper")

_loader = importlib.machinery.SourceFileLoader("wallpaper_catalogue", SCRIPT)
_spec = importlib.util.spec_from_loader("wallpaper_catalogue", _loader)
wc = importlib.util.module_from_spec(_spec)
_loader.exec_module(wc)

POSIX = os.name == "posix" and shutil.which("sh") is not None

with open(os.path.join(SOURCE, "template", "shader.frag"), encoding="utf-8") as f:
    TEMPLATE_SHADER = f.read()
with open(os.path.join(SOURCE, "template", "manifest.json"), encoding="utf-8") as f:
    TEMPLATE_MANIFEST = json.load(f)


def manifest(**over):
    m = json.loads(json.dumps(TEMPLATE_MANIFEST))
    m["id"] = "sample"
    m.update(over)
    return m


class Tree:
    def __init__(self):
        self.root = tempfile.mkdtemp(prefix="kwick-wp-test-")
        shutil.copy(os.path.join(SOURCE, "manifest.schema.json"), os.path.join(self.root, "manifest.schema.json"))
        for k in wc.KINDS:
            os.makedirs(os.path.join(self.root, k))

    def add(self, ident, kind="community", man=None, shader=None, extra=None):
        d = os.path.join(self.root, kind, ident)
        os.makedirs(d)
        m = man if man is not None else manifest(id=ident)
        with open(os.path.join(d, "manifest.json"), "w", encoding="utf-8") as f:
            f.write(m if isinstance(m, str) else json.dumps(m))
        with open(os.path.join(d, "shader.frag"), "w", encoding="utf-8", newline="\n") as f:
            f.write(TEMPLATE_SHADER if shader is None else shader)
        for name, data in (extra or {}).items():
            with open(os.path.join(d, name), "wb") as f:
                f.write(data)
        return d

    def cleanup(self):
        shutil.rmtree(self.root, ignore_errors=True)


class Schema(unittest.TestCase):
    def setUp(self):
        self.schema = wc.load_schema()

    def errors(self, m):
        return wc.manifest_errors(m, self.schema)

    def test_template_and_valid_manifest(self):
        self.assertEqual(self.errors(manifest()), [])

    def test_required_fields(self):
        for key in ("id", "name", "author", "license", "tags", "parameters"):
            m = manifest()
            del m[key]
            self.assertTrue(any("missing " + key in e for e in self.errors(m)), key)

    def test_license_must_be_permissive(self):
        for bad in ("GPL-3.0-only", "CC-BY-NC-4.0", "CC-BY-SA-4.0", "proprietary", ""):
            self.assertTrue(self.errors(manifest(license=bad)), bad)
        for good in ("CC0-1.0", "CC-BY-4.0", "MIT", "0BSD"):
            self.assertEqual(self.errors(manifest(license=good)), [], good)

    def test_identifier_shape(self):
        for bad in ("A", "ab", "Sample", "-sample", "sample-", "sam_ple", "s" * 40, "../etc", "sample\n"):
            self.assertTrue(self.errors(manifest(id=bad)), bad)

    def test_unknown_keys_rejected(self):
        self.assertTrue(any("unknown key" in e for e in self.errors(manifest(texture="x.png"))))
        m = manifest()
        m["parameters"]["color"] = {"min": 0, "max": 1, "default": 0.5}
        self.assertTrue(any("unknown key color" in e for e in self.errors(m)))

    def test_parameter_ranges(self):
        m = manifest()
        m["parameters"]["speed"] = {"min": 1.0, "max": 2.0, "default": 3.0}
        self.assertTrue(any("between min and max" in e for e in self.errors(m)))
        m["parameters"]["speed"] = {"min": 1.0, "max": 1.0, "default": 1.0}
        self.assertTrue(any("greater than min" in e for e in self.errors(m)))
        m["parameters"]["speed"] = {"min": 0.0, "max": 9.0, "default": 1.0}
        self.assertTrue(any("above" in e for e in self.errors(m)))
        m["parameters"]["speed"] = {"min": 0.0, "max": 2.0, "default": True}
        self.assertTrue(self.errors(m))

    def test_tags_and_text(self):
        self.assertTrue(self.errors(manifest(tags=[])))
        self.assertTrue(self.errors(manifest(tags=["a", "a"])))
        self.assertTrue(self.errors(manifest(tags=["Space"])))
        self.assertTrue(self.errors(manifest(tags=["one", "two", "three", "four", "five", "six", "seven"])))
        self.assertTrue(self.errors(manifest(name="<b>x</b>")))
        self.assertTrue(self.errors(manifest(author='a"b')))
        self.assertTrue(self.errors(manifest(url="http://example.com")))
        self.assertTrue(self.errors(manifest(url="javascript:alert(1)")))
        self.assertTrue(self.errors(manifest(description="x" * 200)))

    def test_schema_file_is_json_schema(self):
        self.assertEqual(self.schema["type"], "object")
        self.assertIn("$defs", self.schema)


class Shader(unittest.TestCase):
    def bad(self, text, needle):
        errs = wc.shader_errors(text)
        self.assertTrue(any(needle in e for e in errs), (needle, errs))

    def body(self, main):
        return wc.HEADER + "\nvoid main()\n{\n" + main + "\n    fragColor = vec4(1.0) * qt_Opacity;\n}\n"

    def test_template_and_builtins_pass(self):
        self.assertEqual(wc.shader_errors(TEMPLATE_SHADER), [])
        for kind, d in wc.discover():
            with open(os.path.join(d, "shader.frag"), encoding="utf-8") as f:
                self.assertEqual(wc.shader_errors(f.read()), [], d)

    def test_header_command_matches_template(self):
        self.assertTrue(TEMPLATE_SHADER.startswith(wc.HEADER))

    def test_textures_and_extra_uniforms(self):
        self.bad(wc.HEADER.replace("};", "};\nlayout(binding = 1) uniform sampler2D src;") + "void main() { fragColor = texture(src, qt_TexCoord0) * qt_Opacity; }", "samplers")
        self.bad(self.body("    vec4 c = texture(x, qt_TexCoord0);"), "texture lookups")
        self.bad(wc.HEADER + "uniform float extra;\nvoid main() { fragColor = vec4(extra) * qt_Opacity; }", "no uniforms other")
        self.bad(wc.HEADER.replace("vec4 accent;", "vec4 accent;\n    float extra;") + "void main() { fragColor = vec4(1.0) * qt_Opacity; }", "uniform block must be exactly")
        self.bad(wc.HEADER.replace("float time;", "float t;") + "void main() { fragColor = vec4(1.0) * qt_Opacity; }", "uniform block must be exactly")

    def test_version_and_io(self):
        self.bad(wc.HEADER.replace("#version 440", "#version 450") + "void main() { fragColor = vec4(1.0) * qt_Opacity; }", "#version 440")
        self.bad(wc.HEADER.replace("out vec4 fragColor;", "out vec4 fragColor;\nlayout(location = 1) in vec2 other;") + "void main() { fragColor = vec4(1.0) * qt_Opacity; }", "only input")
        self.bad(wc.HEADER.replace("out vec4 fragColor;", "out vec4 fragColor;\nlayout(location = 1) out vec4 more;") + "void main() { fragColor = vec4(1.0) * qt_Opacity; }", "only output")
        self.bad(wc.HEADER + "void notmain() { fragColor = vec4(1.0) * qt_Opacity; }", "no void main")
        self.bad(wc.HEADER + "void main() { fragColor = vec4(1.0); }", "qt_Opacity")

    def test_loops(self):
        self.bad(self.body("    for (int i = 0; i < 65; i++) { }"), "limit is 64")
        self.bad(self.body("    for (int i = 0; i <= 64; i++) { }"), "limit is 64")
        self.assertEqual(wc.shader_errors(self.body("    for (int i = 0; i < 64; i++) { }")), [])
        self.assertEqual(wc.shader_errors(self.body("    for (int i = -1; i <= 1; i++) { }")), [])
        self.bad(self.body("    for (int i = 0; i < int(time); i++) { }"), "constant bound")
        self.bad(self.body("    for (float i = 0.0; i < 4.0; i++) { }"), "constant bound")
        self.bad(self.body("    int i = 0;\n    while (i < 4) { i++; }"), "while")
        self.bad(self.body("\n".join("    for (int i%d = 0; i%d < 2; i%d++) { }" % (n, n, n) for n in range(9))), "loops")

    def test_forbidden_features(self):
        self.bad("#version 440\n#extension GL_EXT_foo : enable\n" + wc.HEADER.split("\n", 1)[1] + "void main() { fragColor = vec4(1.0) * qt_Opacity; }", "extensions")
        self.bad(self.body("    if (time > 1.0) discard;"), "discard")
        self.bad(self.body("    float w = fwidth(time);"), "derivatives")
        self.bad(self.body("    float w = dFdx(qt_TexCoord0.x);"), "derivatives")
        self.bad(self.body("    gl_FragDepth = 0.5;"), "depth")

    def test_comments_do_not_hide_or_add_code(self):
        self.assertEqual(wc.shader_errors(self.body("    // texture(x, y) while discard\n    /* uniform sampler2D z; */")), [])

    def test_size_and_encoding(self):
        self.bad(self.body("    float a" + "a" * wc.MAX_SHADER_BYTES + " = 0.0;"), "bytes")
        self.bad(self.body("    float a = 0.0;\n" * (wc.MAX_SHADER_LINES + 1)), "lines")
        self.bad(self.body("    float café = 0.0;"), "ASCII")

    def test_builtins_have_no_comments(self):
        for kind, d in wc.discover():
            if kind != "builtin":
                continue
            with open(os.path.join(d, "shader.frag"), encoding="utf-8") as f:
                text = f.read()
            self.assertEqual(wc.strip_comments(text), text, d)


class Entries(unittest.TestCase):
    def setUp(self):
        self.tree = Tree()
        self.schema = wc.load_schema(os.path.join(self.tree.root, "manifest.schema.json"))

    def tearDown(self):
        self.tree.cleanup()

    def check(self, d):
        return wc.check_entry(d, "community", self.schema)

    def test_template_copy_is_valid(self):
        d = self.tree.add("my-wallpaper", man=dict(TEMPLATE_MANIFEST))
        self.assertEqual(self.check(d)["errors"], [])

    def test_folder_must_match_id(self):
        d = self.tree.add("other", man=manifest(id="sample"))
        self.assertTrue(any("must match the folder" in e for e in self.check(d)["errors"]))

    def test_missing_and_broken_files(self):
        d = self.tree.add("sample")
        os.remove(os.path.join(d, "shader.frag"))
        self.assertIn("shader.frag: missing", self.check(d)["errors"])
        d2 = self.tree.add("sample-two", man="{not json")
        self.assertTrue(any("not valid JSON" in e for e in self.check(d2)["errors"]))

    def test_unexpected_files(self):
        d = self.tree.add("sample", extra={"noise.png": b"\x89PNG", "build.sh": b"rm -rf /"})
        errs = self.check(d)["errors"]
        self.assertTrue(any(e.startswith("build.sh: unexpected") for e in errs))
        self.assertTrue(any(e.startswith("noise.png: unexpected") for e in errs))

    @unittest.skipUnless(POSIX, "needs symlinks")
    def test_symlinks_rejected(self):
        d = self.tree.add("sample")
        os.remove(os.path.join(d, "shader.frag"))
        os.symlink("/etc/passwd", os.path.join(d, "shader.frag"))
        self.assertTrue(any("symbolic links" in e for e in self.check(d)["errors"]))

    def test_preview_checks(self):
        png = b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\x0dIHDR" + (640).to_bytes(4, "big") + (360).to_bytes(4, "big") + b"\x08\x02\x00\x00\x00"
        d = self.tree.add("sample", extra={"preview.png": png})
        self.assertEqual(self.check(d)["errors"], [])
        d2 = self.tree.add("sample-two", man=manifest(id="sample-two"), extra={"preview.png": b"GIF89a" + b"\x00" * 40})
        self.assertTrue(any("not a PNG" in e for e in self.check(d2)["errors"]))
        big = png[:16] + (4000).to_bytes(4, "big") + (3000).to_bytes(4, "big") + png[24:]
        d3 = self.tree.add("sample-three", man=manifest(id="sample-three"), extra={"preview.png": big})
        self.assertTrue(any("at most 1920x1080" in e for e in self.check(d3)["errors"]))

    def test_duplicate_ids_across_kinds(self):
        self.tree.add("sample", kind="builtin")
        d = self.tree.add("sample", kind="community")
        res = wc.validate([d], src=self.tree.root, schema=self.schema)
        self.assertTrue(any("already used" in e for e in res[0]["errors"]))

    def test_changed_dirs(self):
        root = self.tree.root
        got = wc.changed_dirs([os.path.join(root, "community", "a", "shader.frag"), os.path.join(root, "community", "a", "manifest.json"),
                               os.path.join(root, "builtin", "b", "manifest.json"), os.path.join(root, "manifest.schema.json"),
                               os.path.join(root, "..", "README.md")], src=root)
        self.assertEqual(got, [os.path.join(root, "community", "a"), os.path.join(root, "builtin", "b")])

    def test_repository_catalogue_validates(self):
        res = wc.validate()
        ids = [r["manifest"]["id"] for r in res if r["manifest"]]
        self.assertEqual([r["errors"] for r in res if r["errors"]], [])
        self.assertGreaterEqual(len([r for r in res if r["kind"] == "builtin"]), 6)
        self.assertEqual(len(ids), len(set(ids)))


@unittest.skipUnless(POSIX, "needs a posix shell for the stub shader baker")
class Build(unittest.TestCase):
    def setUp(self):
        self.tree = Tree()
        self.dest = tempfile.mkdtemp(prefix="kwick-wp-dest-")
        self.bin = tempfile.mkdtemp(prefix="kwick-wp-bin-")
        qsb = os.path.join(self.bin, "qsb")
        with open(qsb, "w") as f:
            f.write('#!/bin/sh\nout=\nwhile [ $# -gt 1 ]; do case $1 in -o) out=$2; shift 2 ;; *) shift ;; esac; done\n'
                    'grep -q BROKEN "$1" && { echo "ERROR: syntax error" >&2; exit 1; }\nprintf QSB > "$out"\n')
        os.chmod(qsb, 0o755)
        self.env = os.environ.get("KWICK_QSB")
        os.environ["KWICK_QSB"] = qsb

    def tearDown(self):
        if self.env is None:
            os.environ.pop("KWICK_QSB", None)
        else:
            os.environ["KWICK_QSB"] = self.env
        self.tree.cleanup()
        shutil.rmtree(self.dest, ignore_errors=True)
        shutil.rmtree(self.bin, ignore_errors=True)

    def entries(self):
        with open(os.path.join(self.dest, wc.PLUGIN_DIR, "contents", "ui", "Catalogue.js"), encoding="utf-8") as f:
            js = f.read()
        self.assertTrue(js.startswith(".pragma library\n"))
        m = re.search(r"var entries = (\[.*?\n\])\n", js, re.S)
        return json.loads(m.group(1))

    def test_builds_catalogue(self):
        self.tree.add("zeta", kind="builtin", man=manifest(id="zeta", name="Zeta"))
        self.tree.add("alpha", kind="community", man=manifest(id="alpha", name="Alpha", author="Someone Else"))
        self.tree.add("beta", kind="builtin", man=manifest(id="beta", name="Beta", time=42))
        res = wc.build(self.dest, src=self.tree.root, render_images=False, log=lambda *a: None)
        self.assertTrue(res["ok"])
        e = self.entries()
        self.assertEqual([x["id"] for x in e], ["beta", "zeta", "alpha"])
        self.assertEqual([x["builtin"] for x in e], [True, True, False])
        self.assertEqual(e[0]["time"], 42)
        self.assertEqual(e[1]["time"], wc.DEFAULT_TIME)
        self.assertEqual(e[2]["author"], "Someone Else")
        self.assertEqual(e[2]["shader"], "../shaders/alpha.frag.qsb")
        self.assertEqual(e[2]["fallback"], "/usr/share/wallpapers/KwickLive-alpha/")
        for x in e:
            self.assertTrue(os.path.isfile(os.path.join(self.dest, wc.PLUGIN_DIR, "contents", "shaders", x["id"] + ".frag.qsb")))
        with open(os.path.join(self.dest, wc.PLUGIN_DIR, "contents", "catalogue.json"), encoding="utf-8") as f:
            self.assertEqual(json.load(f)["entries"], e)

    def test_strict_build_stops_on_broken_submission(self):
        self.tree.add("good", kind="builtin", man=manifest(id="good"))
        self.tree.add("bad", man=manifest(id="bad", license="GPL-3.0-only"))
        self.assertFalse(wc.build(self.dest, src=self.tree.root, render_images=False, log=lambda *a: None)["ok"])
        res = wc.build(self.dest, src=self.tree.root, render_images=False, strict=False, log=lambda *a: None)
        self.assertTrue(res["ok"])
        self.assertEqual([x["id"] for x in self.entries()], ["good"])

    def test_compile_failure_is_reported(self):
        self.tree.add("good", kind="builtin", man=manifest(id="good"))
        self.tree.add("broken", man=manifest(id="broken"), shader=TEMPLATE_SHADER.replace("void main()", "float BROKEN;\nvoid main()"))
        self.assertFalse(wc.build(self.dest, src=self.tree.root, render_images=False, log=lambda *a: None)["ok"])
        res = wc.build(self.dest, src=self.tree.root, render_images=False, strict=False, log=lambda *a: None)
        self.assertEqual([x["id"] for x in res["records"]], ["good"])
        broken = [r for r in res["results"] if r["folder"] == "broken"][0]
        self.assertTrue(any("syntax error" in e for e in broken["errors"]))

    def test_rebuild_removes_stale_files(self):
        self.tree.add("old", kind="builtin", man=manifest(id="old"))
        wc.build(self.dest, src=self.tree.root, render_images=False, log=lambda *a: None)
        stale = os.path.join(self.dest, wc.FALLBACK_DIR, wc.FALLBACK_PREFIX + "gone")
        os.makedirs(stale)
        shutil.rmtree(os.path.join(self.tree.root, "builtin", "old"))
        self.tree.add("new", kind="builtin", man=manifest(id="new"))
        wc.build(self.dest, src=self.tree.root, render_images=False, log=lambda *a: None)
        self.assertEqual(os.listdir(os.path.join(self.dest, wc.PLUGIN_DIR, "contents", "shaders")), ["new.frag.qsb"])
        self.assertFalse(os.path.exists(stale))

    def test_cli_validate_and_report(self):
        self.tree.add("good", man=manifest(id="good"))
        self.tree.add("bad", man=manifest(id="bad"), shader=TEMPLATE_SHADER.replace("qt_Opacity;\n}", "1.0;\n}"))
        changed = os.path.join(self.dest, "changed.txt")
        with open(changed, "w") as f:
            f.write("wallpapers/community/good/shader.frag\n")
        report = os.path.join(self.dest, "report.md")
        p = subprocess.run([sys.executable, "-B", SCRIPT, "--src", self.tree.root, "validate", "--report", report,
                            os.path.join(self.tree.root, "community", "good"), os.path.join(self.tree.root, "community", "bad")],
                           capture_output=True, text=True)
        self.assertEqual(p.returncode, 1)
        with open(report, encoding="utf-8") as f:
            text = f.read()
        self.assertIn("| fail |", text)
        self.assertIn("| pass |", text)
        p = subprocess.run([sys.executable, "-B", SCRIPT, "--src", self.tree.root, "validate", os.path.join(self.tree.root, "community", "good")],
                           capture_output=True, text=True)
        self.assertEqual(p.returncode, 0, p.stdout + p.stderr)
        p = subprocess.run([sys.executable, "-B", SCRIPT, "--src", self.tree.root, "header"], capture_output=True, text=True)
        self.assertEqual(p.stdout, wc.HEADER)


class Helpers(unittest.TestCase):
    def test_scale_value(self):
        r = {"min": 0.2, "max": 3.0, "default": 1.0}
        self.assertAlmostEqual(wc.scale_value(r, 0), 0.2)
        self.assertAlmostEqual(wc.scale_value(r, 0.5), 1.0)
        self.assertAlmostEqual(wc.scale_value(r, 1), 3.0)
        self.assertAlmostEqual(wc.scale_value(r, 0.25), 0.6)
        self.assertAlmostEqual(wc.scale_value(r, 2), 3.0)

    def test_gnome_xml_escapes(self):
        rec = {"id": "x-y", "name": "Rock & <Roll>", "fallback": "/usr/share/wallpapers/KwickLive-x-y/"}
        xml = wc.gnome_xml([rec])
        self.assertIn("Rock &amp; &lt;Roll&gt;", xml)
        self.assertIn("/usr/share/wallpapers/KwickLive-x-y/contents/images_dark/2560x1440.png", xml)

    def test_render_qml_embeds_jobs(self):
        q = wc.render_qml([{"id": "a", "out": "/tmp/a.png"}], [], (480, 270))
        self.assertIn("width: 480", q)
        self.assertIn('"/tmp/a.png"', q)
        self.assertNotIn("//", q.replace("file://", ""))

    def test_report_without_changes(self):
        self.assertIn("No wallpaper submissions changed", wc.report([]))


class Plugin(unittest.TestCase):
    def read(self, *parts):
        with open(os.path.join(PLUGIN, *parts), encoding="utf-8") as f:
            return f.read()

    def test_metadata(self):
        meta = json.loads(self.read("metadata.json"))
        self.assertEqual(meta["KPackageStructure"], "Plasma/Wallpaper")
        self.assertEqual(meta["KPlugin"]["Id"], wc.PLUGIN_ID)
        self.assertTrue(PLUGIN.replace(os.sep, "/").endswith(wc.PLUGIN_DIR))

    def test_config_page_covers_every_setting(self):
        keys = re.findall(r'<entry name="(\w+)"', self.read("contents", "config", "main.xml"))
        config = self.read("contents", "ui", "config.qml")
        self.assertIn("Wallpaper", keys)
        main = self.read("contents", "ui", "main.qml")
        for k in keys:
            self.assertRegex(config, r"property \w+ cfg_%s\b" % k)
            self.assertRegex(config, r"property \w+ cfg_%sDefault\b" % k)
            self.assertRegex(main, r"\bcfg\.%s\b" % k)

    def test_no_comments_in_plugin(self):
        for name in ("main.qml", "config.qml", "Scene.qml"):
            text = self.read("contents", "ui", name)
            self.assertNotRegex(text.replace("file://", ""), r"(^|\s)//|/\*", name)

    def test_qml_mapping_matches_python(self):
        main = self.read("contents", "ui", "main.qml")
        self.assertIn('range.min + (range["default"] - range.min) * p * 2', main)
        self.assertIn('range["default"] + (range.max - range["default"]) * (p - 0.5) * 2', main)

    def test_not_the_default(self):
        for layout in ("macos", "windows", "linux"):
            with open(os.path.join(ROOTFS, "usr", "share", "kwick", "plasma", layout + ".js"), encoding="utf-8") as f:
                self.assertIn('d.wallpaperPlugin = "org.kde.image"', f.read())


@unittest.skipUnless(POSIX, "needs a posix shell")
class Cli(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-wallpaper-cli-")
        self.walls = os.path.join(self.home, "walls")
        for ident, name in (("aurora", "Aurora"), ("dunes", "Dunes")):
            d = os.path.join(self.walls, "KwickLive-" + ident)
            for sub in ("images", "images_dark"):
                os.makedirs(os.path.join(d, "contents", sub))
                with open(os.path.join(d, "contents", sub, "2560x1440.png"), "wb") as f:
                    f.write(b"\x89PNG")
            with open(os.path.join(d, "metadata.json"), "w") as f:
                f.write(wc.fallback_metadata({"id": ident, "name": name, "author": "KwickOS", "license": "CC0-1.0"}))
        self.bin = os.path.join(self.home, "bin")
        os.makedirs(self.bin)
        self.log = os.path.join(self.home, "calls.log")
        for name in ("qdbus6", "gsettings", "pgrep", "pkill", "swaybg", "setsid", "noctalia"):
            p = os.path.join(self.bin, name)
            with open(p, "w") as f:
                f.write('#!/bin/sh\nprintf "%%s %%s\\n" "%s" "$*" >> "%s"\n%s\n' % (name, self.log, "exit 1" if name == "pgrep" else "exit 0"))
            os.chmod(p, 0o755)
        self.config = os.path.join(self.home, "config")

    def tearDown(self):
        shutil.rmtree(self.home, ignore_errors=True)

    def run_cli(self, *args, desktop="sway"):
        env = dict(os.environ, PATH=self.bin + os.pathsep + os.environ.get("PATH", ""), KWICK_WALLPAPERS=self.walls,
                   XDG_CONFIG_HOME=self.config, HOME=self.home, XDG_CURRENT_DESKTOP=desktop)
        return subprocess.run(["sh", CLI] + list(args), capture_output=True, text=True, env=env)

    def calls(self):
        try:
            with open(self.log) as f:
                return f.read()
        except FileNotFoundError:
            return ""

    def test_list(self):
        out = self.run_cli("list").stdout.splitlines()
        self.assertEqual(out, ["aurora\tAurora\tKwickOS", "dunes\tDunes\tKwickOS"])

    def test_tiling_set_links_still_image(self):
        p = self.run_cli("set", "dunes")
        self.assertEqual(p.returncode, 0, p.stderr)
        link = os.path.join(self.config, "kwick", "wallpaper")
        self.assertEqual(os.readlink(link), os.path.join(self.walls, "KwickLive-dunes", "contents", "images_dark", "2560x1440.png"))
        with open(os.path.join(self.config, "kwick", "appearance"), "w") as f:
            f.write("light\n")
        self.run_cli("set", "aurora")
        self.assertEqual(os.readlink(link), os.path.join(self.walls, "KwickLive-aurora", "contents", "images", "2560x1440.png"))
        self.assertEqual(self.run_cli("current").stdout.strip(), "aurora")

    def test_plasma_set_uses_live_plugin(self):
        p = self.run_cli("set", "aurora", desktop="KDE")
        self.assertEqual(p.returncode, 0, p.stderr)
        self.assertIn("org.kwickos.procedural", self.calls())
        self.assertIn("'Wallpaper', 'aurora'", self.calls())
        self.run_cli("still", "dunes", desktop="KDE")
        self.assertIn("KwickLive-dunes/", self.calls())

    def test_gnome_set_uses_still_images(self):
        self.run_cli("set", "dunes", desktop="GNOME")
        self.assertIn("picture-uri-dark file://" + self.walls + "/KwickLive-dunes/contents/images_dark/2560x1440.png", self.calls())

    def test_rejects_bad_identifiers(self):
        for bad in ("../etc", "Aurora", "a';x", "", "missing"):
            p = self.run_cli("set", bad, desktop="KDE")
            self.assertNotEqual(p.returncode, 0, bad)
        self.assertEqual(self.calls(), "")


if __name__ == "__main__":
    unittest.main()
