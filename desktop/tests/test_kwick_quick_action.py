import importlib.machinery
import importlib.util
import io
import json
import os
import re
import shutil
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import time
import unittest
import zlib

sys.dont_write_bytecode = True

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "rootfs")
SCRIPT = os.path.abspath(os.path.join(ROOT, "usr", "bin", "kwick-quick-action"))
MENUS = os.path.join(ROOT, "usr", "share", "kio", "servicemenus")
NAUTILUS = os.path.join(ROOT, "etc", "skel", ".local", "share", "nautilus", "scripts", "Quick Actions")

_loader = importlib.machinery.SourceFileLoader("kwick_quick_action", SCRIPT)
_spec = importlib.util.spec_from_loader("kwick_quick_action", _loader)
qa = importlib.util.module_from_spec(_spec)
_loader.exec_module(qa)

POSIX = os.name == "posix"


def segment(marker, payload):
    return bytes([0xFF, marker]) + struct.pack(">H", len(payload) + 2) + payload


def sof(marker=0xC0, width=4, height=2, components=3, precision=8):
    comps = b"".join(bytes([i + 1, 0x11, 0]) for i in range(components))
    return segment(marker, bytes([precision]) + struct.pack(">HH", height, width) + bytes([components]) + comps)


def exif(orientation, big=False):
    e = ">" if big else "<"
    head = (b"MM\x00*" if big else b"II*\x00") + struct.pack(e + "I", 8)
    ifd = struct.pack(e + "H", 2) + struct.pack(e + "HHI", 0x010F, 2, 4) + b"Cam\x00"
    ifd += struct.pack(e + "HHIHH", 0x0112, 3, 1, orientation, 0) + struct.pack(e + "I", 0)
    return segment(0xE1, b"Exif\x00\x00" + head + ifd)


def icc_profile(space=b"RGB "):
    body = bytearray(132)
    struct.pack_into(">I", body, 0, 132)
    body[4:8] = b"none"
    struct.pack_into(">I", body, 8, 0x02100000)
    body[12:16] = b"mntr"
    body[16:20] = space
    body[20:24] = b"XYZ "
    body[36:40] = b"acsp"
    struct.pack_into(">iii", body, 68, 63190, 65536, 54061)
    return bytes(body)


def icc_segments(profile, parts=2):
    size = (len(profile) + parts - 1) // parts
    chunks = [profile[i:i + size] for i in range(0, len(profile), size)]
    return b"".join(segment(0xE2, b"ICC_PROFILE\x00" + bytes([i + 1, len(chunks)]) + c) for i, c in enumerate(chunks))


def jfif(units=1, density=72):
    return segment(0xE0, b"JFIF\x00\x01\x02" + bytes([units]) + struct.pack(">HH", density, density) + b"\x00\x00")


def jpeg(*segments):
    return b"\xff\xd8" + b"".join(segments) + segment(0xDA, b"\x01\x01\x00\x00\x3f\x00") + b"\x00\x11\x22\xff\xd9"


def check_pdf(test, data):
    test.assertTrue(data.startswith(b"%PDF-1."))
    m = re.search(rb"startxref\n(\d+)\n%%EOF\n$", data)
    test.assertIsNotNone(m)
    xref = int(m.group(1))
    test.assertEqual(data[xref:xref + 5], b"xref\n")
    table, trailer = data[xref:].split(b"trailer\n", 1)
    lines = table.split(b"\n")
    first, count = map(int, lines[1].split())
    test.assertEqual(first, 0)
    entries = [l + b"\n" for l in lines[2:2 + count]]
    test.assertEqual(len(entries), count)
    test.assertTrue(all(len(e) == 20 for e in entries))
    test.assertEqual(entries[0], b"0000000000 65535 f \n")
    for n, e in enumerate(entries[1:], 1):
        test.assertTrue(e.endswith(b" n \n"))
        off = int(e[:10])
        test.assertTrue(data[off:].startswith(b"%d 0 obj\n" % n), n)
    test.assertIn(b"/Size %d" % count, trailer)
    for s in re.finditer(rb"/Length (\d+) >>\nstream\n", data):
        end = s.end() + int(s.group(1))
        test.assertEqual(data[end:end + 10], b"\nendstream")
    kids = re.search(rb"/Type /Pages /Kids \[([^\]]*)\] /Count (\d+)", data)
    test.assertIsNotNone(kids)
    pages = len(re.findall(rb"/Type /Page /Parent", data))
    test.assertEqual(int(kids.group(2)), pages)
    test.assertEqual(len(re.findall(rb"\d+ 0 R", kids.group(1))), pages)
    return pages


class Naming(unittest.TestCase):
    def test_natural_order_like_finder(self):
        names = ["page 10.png", "Page 2.png", "page 1.png", "page 1a.png", "b.pdf", "a10.jpg", "a9.jpg", "A1.jpg"]
        self.assertEqual(qa.natural_sorted(names),
                         ["A1.jpg", "a9.jpg", "a10.jpg", "b.pdf", "page 1.png", "page 1a.png", "Page 2.png", "page 10.png"])
        paths = ["/x/z/scan 3.jpg", "/x/a/scan 12.jpg", "/x/scan 1.pdf"]
        self.assertEqual(qa.natural_sorted(paths), ["/x/scan 1.pdf", "/x/z/scan 3.jpg", "/x/a/scan 12.jpg"])

    def test_copy_names(self):
        names = qa.copy_names("Photo", ".jpg")
        self.assertEqual([next(names) for _ in range(4)], ["Photo.jpg", "Photo copy.jpg", "Photo copy 2.jpg", "Photo copy 3.jpg"])
        names = qa.copy_names(".hidden", "")
        self.assertEqual([next(names) for _ in range(2)], [".hidden", ".hidden copy"])

    def test_place_never_overwrites(self):
        d = tempfile.mkdtemp(prefix="kwick-qa-test-")
        self.addCleanup(shutil.rmtree, d, True)
        for name in ("a b.pdf", "a b copy.pdf"):
            with open(os.path.join(d, name), "w") as f:
                f.write("keep")
        made = []
        for i in range(2):
            fd, tmp = qa.new_temp(d)
            with os.fdopen(fd, "w") as f:
                f.write("new%d" % i)
            made.append(qa.place(tmp, d, "a b", ".pdf"))
            self.assertFalse(os.path.exists(tmp))
        self.assertEqual([os.path.basename(p) for p in made], ["a b copy 2.pdf", "a b copy 3.pdf"])
        for name in ("a b.pdf", "a b copy.pdf"):
            with open(os.path.join(d, name)) as f:
                self.assertEqual(f.read(), "keep")
        self.assertEqual([n for n in os.listdir(d) if n.startswith(".kwick-qa-")], [])


class Arguments(unittest.TestCase):
    def test_usage_errors(self):
        for argv in ([], ["explode", "a.png"], ["convert"], ["convert", "--"], ["convert", "--bogus", "a.png"],
                     ["convert", "--format"], ["convert", "--format", "gif", "a.png"], ["convert", "--size", "huge", "a"],
                     ["rotate-left", "--format", "png", "a.png"], ["encode", "--quality", "4k", "a.mp4"],
                     ["convert-audio", "--format", "flac", "a.wav"], ["convert", "-x.png"]):
            with self.assertRaises(qa.Usage, msg=argv):
                qa.parse_args(argv)

    def test_flags_and_files(self):
        action, opts, files = qa.parse_args(["convert", "--format=JPG", "--size", "1280", "--strip-metadata", "a b.png",
                                             "--", "-dash.png", "--format"])
        self.assertEqual(action, "convert")
        self.assertEqual(opts, {"format": "jpeg", "size": "medium", "metadata": "strip"})
        self.assertEqual(files, ["a b.png", "-dash.png", "--format"])
        self.assertEqual(qa.parse_args(["encode", "--quality", "720", "x.mov"])[1], {"quality": "720p"})
        self.assertEqual(qa.parse_args(["convert-audio", "--format", "MP3", "x.wav"])[1], {"audio": "mp3"})
        self.assertEqual(qa.parse_args(["convert", "--format", "heif", "--size", "Actual-Size", "x"])[1],
                         {"format": "heic", "size": "actual"})
        self.assertEqual(qa.parse_args(["rotate-left", "./-x.png", "été 写真.png"])[2],
                         ["./-x.png", "été 写真.png"])

    def test_check_files(self):
        d = tempfile.mkdtemp(prefix="kwick-qa-test-")
        self.addCleanup(shutil.rmtree, d, True)
        good = []
        for name in ("a b.png", "-x.jpg", "été 写真.png", "noext"):
            p = os.path.join(d, name)
            open(p, "w").close()
            good.append(p)
        notes = os.path.join(d, "notes.txt")
        open(notes, "w").close()
        sub = os.path.join(d, "folder.png")
        os.mkdir(sub)
        ok, bad = qa.check_files(good + [notes, sub, os.path.join(d, "gone.png")], "image")
        self.assertEqual(ok, good)
        self.assertEqual(dict(bad), {"notes.txt": "Not an image", "folder.png": "Not a regular file",
                                     "gone.png": "No such file"})
        ok, bad = qa.check_files([os.path.join(d, "a b.png"), os.path.join(d, "x.pdf")], "document")
        self.assertEqual(len(bad), 1)

    @unittest.skipUnless(POSIX and hasattr(os, "mkfifo"), "needs fifos")
    def test_fifo_is_refused(self):
        d = tempfile.mkdtemp(prefix="kwick-qa-test-")
        self.addCleanup(shutil.rmtree, d, True)
        p = os.path.join(d, "pipe.png")
        os.mkfifo(p)
        self.assertEqual(qa.check_files([p], "image"), ([], [("pipe.png", "Not a regular file")]))

    def test_writable_formats_parsing(self):
        im7 = ("   Format  Module    Mode  Description\n-----------------------------\n"
               "     HEIC  HEIC      r--   High Efficiency Image Format (1.17.6)\n"
               "     JPEG* JPEG      rw-   Joint Photographic Experts Group JFIF format\n"
               "      PNG* PNG       rw-   Portable Network Graphics\n"
               "     WEBP* WEBP      rw+   WebP Image Format\n")
        im6 = "     HEIC* HEIC      rw+   Apple High efficiency Image Format\n      JPEG* JPEG      rw-   Joint\n"
        saved = qa.quiet, qa.magick
        self.addCleanup(lambda: (setattr(qa, "quiet", saved[0]), setattr(qa, "magick", saved[1])))
        qa.magick = lambda: ["magick"]
        for table, want, avail in ((im7, {"JPEG", "PNG", "WEBP"}, ["jpeg", "png", "webp"]),
                                   (im6, {"HEIC", "JPEG"}, ["jpeg", "heic"])):
            qa.CACHE.clear()
            qa.quiet = lambda cmd, timeout=10, t=table: (0, t)
            self.assertEqual(qa.writable_formats(), want)
            self.assertEqual(qa.available_formats(), avail)
        qa.CACHE.clear()

    def test_resolution(self):
        self.assertEqual(qa.parse_resolution(["300", "300", "PixelsPerInch"]), 300.0)
        self.assertAlmostEqual(qa.parse_resolution(["118.11", "118.11", "PixelsPerCentimeter"]), 300.0, places=1)
        self.assertEqual(qa.parse_resolution(["0", "0", "Undefined"]), 72.0)
        self.assertEqual(qa.parse_resolution(["1", "1", "PixelsPerInch"]), 72.0)
        self.assertEqual(qa.parse_resolution([]), 72.0)


class Jpeg(unittest.TestCase):
    def test_baseline_and_progressive(self):
        for marker in (0xC0, 0xC1, 0xC2):
            info = qa.jpeg_info(jpeg(jfif(), sof(marker, 640, 480, 3)))
            self.assertEqual((info["width"], info["height"], info["components"]), (640, 480, 3))
            self.assertTrue(qa.jpeg_embeddable(info))
        info = qa.jpeg_info(jpeg(sof(0xC0, 7, 9, 1)))
        self.assertEqual(info["components"], 1)
        self.assertTrue(qa.jpeg_embeddable(info))

    def test_not_embeddable(self):
        for data in (jpeg(sof(0xC0, 8, 8, 4)), jpeg(sof(0xC3, 8, 8, 3)), jpeg(sof(0xC9, 8, 8, 3)),
                     jpeg(sof(0xC0, 8, 8, 3, precision=12)), jpeg(sof(0xC0, 8, 0, 3)),
                     jpeg(exif(6), sof(0xC0, 8, 8, 3)), jpeg(exif(8, big=True), sof(0xC2, 8, 8, 3))):
            self.assertFalse(qa.jpeg_embeddable(qa.jpeg_info(data)))

    def test_exif_orientation_both_byte_orders(self):
        self.assertEqual(qa.jpeg_info(jpeg(exif(6), sof()))["orientation"], 6)
        self.assertEqual(qa.jpeg_info(jpeg(exif(3, big=True), sof()))["orientation"], 3)
        self.assertEqual(qa.jpeg_info(jpeg(exif(1), sof()))["orientation"], 1)
        self.assertEqual(qa.exif_orientation(b"II*\x00\xff\xff\xff\xff"), 1)
        self.assertEqual(qa.exif_orientation(b"junk"), 1)

    def test_icc_and_density(self):
        prof = icc_profile()
        info = qa.jpeg_info(jpeg(jfif(1, 300), icc_segments(prof, 3), sof()))
        self.assertEqual(info["icc"], prof)
        self.assertEqual(info["dpi"], 300.0)
        self.assertTrue(qa.icc_matches(info["icc"], 3))
        self.assertFalse(qa.icc_matches(info["icc"], 1))
        self.assertFalse(qa.icc_matches(icc_profile(b"CMYK"), 3))
        self.assertTrue(qa.icc_matches(icc_profile(b"GRAY"), 1))
        self.assertEqual(qa.jpeg_info(jpeg(jfif(2, 118), sof()))["dpi"], 118 * 2.54)

    def test_garbage(self):
        for data in (b"", b"\xff\xd8", b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff\xc0\x00", b"\xff\xd8\x00\x00\x00\x00",
                     b"\xff\xd8" + segment(0xE0, b"x") + b"\xff\xd9", b"\xff\xd8\xff\xc0\xff\xff"):
            self.assertIsNone(qa.jpeg_info(data), data)


class Pdf(unittest.TestCase):
    def test_writer_structure(self):
        prof = icc_profile()
        jp = jpeg(jfif(1, 144), icc_segments(prof), sof(0xC0, 288, 144, 3))
        raw = bytes(range(4 * 2 * 3))
        buf = io.BytesIO()
        w = qa.PdfWriter(buf)
        w.add_jpeg(jp, qa.jpeg_info(jp))
        w.add_rgb(4, 2, raw, prof, 72.0)
        w.add_rgb(4, 2, raw)
        w.add_jpeg(jpeg(sof(0xC0, 5, 5, 1)), qa.jpeg_info(jpeg(sof(0xC0, 5, 5, 1))))
        w.close("Scan (1)")
        data = buf.getvalue()
        self.assertEqual(check_pdf(self, data), 4)
        self.assertIn(jp, data)
        self.assertEqual(data.count(b"/N 3 /Alternate /DeviceRGB"), 1)
        self.assertEqual(data.count(b"[/ICCBased "), 2)
        self.assertIn(b"/MediaBox [0 0 144 72]", data)
        self.assertIn(b"/MediaBox [0 0 4 2]", data)
        self.assertIn(b"/ColorSpace /DeviceGray", data)
        self.assertIn(b"/Title (Scan \\(1\\))", data)
        flate = re.search(rb"/Filter /FlateDecode /Length (\d+) >>\nstream\n", data)
        self.assertEqual(zlib.decompress(data[flate.end():flate.end() + int(flate.group(1))]), raw)

    def test_writer_rejects_bad_input(self):
        w = qa.PdfWriter(io.BytesIO())
        with self.assertRaises(ValueError):
            w.add_rgb(4, 2, b"short")
        with self.assertRaises(ValueError):
            w.close()

    def test_page_size(self):
        self.assertEqual(qa.page_size(640, 480), (640.0, 480.0))
        self.assertEqual(qa.page_size(2550, 3300, 300), (612.0, 792.0))
        w, h = qa.page_size(40000, 20000)
        self.assertEqual((w, h), (14400.0, 7200.0))
        self.assertEqual(qa.pdf_num(612.0), b"612")
        self.assertEqual(qa.pdf_num(0.5), b"0.5")


STUB_MAGICK = r'''
import json, os, sys, time
args = sys.argv[1:]
def real(a):
    p = a[:-3] if a.endswith("[0]") else a
    return os.path.realpath(p) if os.path.islink(p) else None
with open(os.environ["QA_LOG"], "a", encoding="utf-8") as f:
    f.write(json.dumps({"tool": "magick", "args": args, "real": [real(a) for a in args]}) + "\n")
if args[:2] == ["-list", "format"]:
    print("     JPEG* JPEG      rw-   Joint\n      PNG* PNG       rw-   PNG\n     WEBP* WEBP      rw+   WebP\n     HEIC  HEIC      r--   HEIF\n      SVG  SVG       rw+   SVG")
    sys.exit(0)
src = real(args[0]) or ""
if "bad" in os.path.basename(src):
    sys.stderr.write("magick: improper image header `%s' @ error/png.c/ReadPNGImage/4092.\n" % args[0])
    sys.exit(1)
if os.environ.get("STUB_SLEEP") and args[-1].endswith(":-") and args[-1] != "rgb:-":
    sys.stdout.buffer.write(b"partial")
    sys.stdout.flush()
    time.sleep(float(os.environ["STUB_SLEEP"]))
ext = os.path.splitext(src)[1].lower()
fmt = {".png": "PNG", ".jpg": "JPEG", ".jpeg": "JPEG", ".svg": "SVG", ".webp": "WEBP"}.get(ext, "PNG")
last = args[-1]
if last == "info:":
    print("%s 4 2 72 72 PixelsPerInch" % fmt)
elif last == "rgb:-":
    sys.stdout.buffer.write(bytes(range(24)))
elif last == "icc:-":
    sys.exit(1)
elif last.endswith(":-"):
    sys.stdout.buffer.write(("IMG %s %s\n" % (last, os.path.basename(src))).encode())
'''

STUB_FFMPEG = r'''
import json, os, sys
args = sys.argv[1:]
with open(os.environ["QA_LOG"], "a", encoding="utf-8") as f:
    f.write(json.dumps({"tool": os.path.basename(sys.argv[0]), "args": args}) + "\n")
if os.path.basename(sys.argv[0]) == "ffprobe":
    sys.exit(0)
out = args[-1]
with open(out[5:] if out.startswith("file:") else out, "wb") as f:
    f.write(b"MEDIA")
'''

STUB_UNITE = r'''
import json, os, sys
args = sys.argv[1:]
with open(os.environ["QA_LOG"], "a", encoding="utf-8") as f:
    f.write(json.dumps({"tool": "pdfunite", "args": args, "heads": [open(a, "rb").read(8).decode("latin-1") for a in args[:-1]]}) + "\n")
with open(args[-1], "wb") as f:
    f.write(b"%PDF-1.4 united")
'''

STUB_NOTIFY = r'''
import json, os, sys
args = sys.argv[1:]
if args == ["--help"]:
    if os.environ.get("NOTIFY_IDS"):
        print("  -p, --print-id\n  -r, --replace-id=REPLACE_ID")
    sys.exit(0)
with open(os.environ["QA_LOG"], "a", encoding="utf-8") as f:
    f.write(json.dumps({"tool": "notify-send", "args": args}) + "\n")
if "--print-id" in args:
    print(42)
'''

STUB_DIALOG = r'''
import json, os, sys
args = sys.argv[1:]
name = os.path.basename(sys.argv[0])
with open(os.environ["QA_LOG"], "a", encoding="utf-8") as f:
    f.write(json.dumps({"tool": name, "args": args}) + "\n")
answers = os.environ.get("DIALOG_ANSWERS", "")
if answers == "CANCEL":
    sys.exit(1)
state = os.path.join(os.environ["QA_HOME"], "dialog-count")
n = int(open(state).read()) if os.path.exists(state) else 0
open(state, "w").write(str(n + 1))
parts = answers.split(";")
print(parts[n] if n < len(parts) else "")
'''


@unittest.skipUnless(POSIX, "stub binaries need a posix system")
class Cli(unittest.TestCase):
    def setUp(self):
        self.home = tempfile.mkdtemp(prefix="kwick-qa-test-")
        self.addCleanup(shutil.rmtree, self.home, True)
        self.bin = os.path.join(self.home, "bin")
        self.files = os.path.join(self.home, "files")
        self.runtime = os.path.join(self.home, "run")
        for d in (self.bin, self.files, self.runtime):
            os.makedirs(d)
        os.chmod(self.runtime, 0o700)
        self.log = os.path.join(self.home, "calls.log")
        self.env = {"HOME": self.home, "XDG_RUNTIME_DIR": self.runtime, "XDG_CONFIG_HOME": os.path.join(self.home, "config"),
                    "PATH": self.bin, "QA_LOG": self.log, "QA_HOME": self.home, "LANG": "C.UTF-8"}
        self.stub("magick", STUB_MAGICK)
        self.stub("notify-send", STUB_NOTIFY)

    def stub(self, name, body):
        p = os.path.join(self.bin, name)
        with open(p, "w", encoding="utf-8") as f:
            f.write("#!%s -I\n%s" % (sys.executable, body))
        os.chmod(p, 0o755)

    def touch(self, name, data=b"x"):
        p = os.path.join(self.files, name)
        with open(p, "wb") as f:
            f.write(data)
        return p

    def qa(self, *args, env=None):
        p = subprocess.run([sys.executable, "-I", SCRIPT] + list(args), capture_output=True, text=True,
                           env=dict(self.env, **(env or {})), cwd=self.files, timeout=60)
        return p.returncode, p.stdout, p.stderr

    def calls(self, tool=None):
        try:
            with open(self.log, encoding="utf-8") as f:
                rows = [json.loads(l) for l in f if l.strip()]
        except OSError:
            return []
        return [r for r in rows if tool is None or r["tool"] == tool]

    def listing(self):
        return sorted(os.listdir(self.files))

    def assertNoTemps(self):
        self.assertEqual([n for n in os.listdir(self.files) if n.startswith(".kwick-qa-")], [])
        self.assertEqual(os.listdir(self.runtime), [])

    def test_usage_exit_codes(self):
        self.assertEqual(self.qa()[0], 2)
        self.assertEqual(self.qa("explode", "a.png")[0], 2)
        self.assertEqual(self.qa("convert")[0], 2)
        code, out, err = self.qa("convert", "-weird.png")
        self.assertEqual(code, 2)
        self.assertIn("--", err)
        self.assertEqual(self.calls("magick"), [])

    def test_missing_and_non_regular_files(self):
        os.mkdir(os.path.join(self.files, "dir.png"))
        code, out, err = self.qa("rotate-left", "gone.png", "dir.png")
        self.assertEqual(code, 1)
        n = self.calls("notify-send")
        self.assertEqual(len(n), 1)
        self.assertIn("Couldn't rotate 2 of 2 images", n[0]["args"])
        self.assertIn("-a", n[0]["args"])
        self.assertEqual(n[0]["args"][n[0]["args"].index("-a") + 1], "Files")
        self.assertEqual(self.calls("magick"), [])

    def test_convert_flags_skip_dialogs_and_copy_naming(self):
        self.stub("kdialog", STUB_DIALOG)
        self.stub("zenity", STUB_DIALOG)
        src = self.touch("Holiday photo.png", b"original")
        env = {"DISPLAY": ":0", "XDG_CURRENT_DESKTOP": "KDE"}
        outs = []
        for _ in range(3):
            code, out, err = self.qa("convert", "--format", "jpeg", "--size", "medium", "--metadata", "keep", src, env=env)
            self.assertEqual(code, 0, err)
            outs.append(os.path.basename(out.strip()))
        self.assertEqual(outs, ["Holiday photo.jpg", "Holiday photo copy.jpg", "Holiday photo copy 2.jpg"])
        self.assertEqual(self.calls("kdialog") + self.calls("zenity"), [])
        with open(src, "rb") as f:
            self.assertEqual(f.read(), b"original")
        conv = [c for c in self.calls("magick") if c["args"][-1] == "JPEG:-"]
        self.assertEqual(len(conv), 3)
        a = conv[0]["args"]
        self.assertEqual(conv[0]["real"][0], os.path.realpath(src))
        self.assertIn("-auto-orient", a)
        self.assertEqual(a[a.index("-resize") + 1], "1280x1280>")
        self.assertNotIn("+profile", a)
        self.assertIn("remove", a)
        with open(os.path.join(self.files, "Holiday photo.jpg"), "rb") as f:
            self.assertTrue(f.read().startswith(b"IMG JPEG:-"))
        mask = os.umask(0)
        os.umask(mask)
        self.assertEqual(stat.S_IMODE(os.stat(os.path.join(self.files, "Holiday photo.jpg")).st_mode), 0o666 & ~mask)
        done = self.calls("notify-send")[-1]["args"]
        self.assertIn("Converted “Holiday photo.png”", done)
        self.assertNoTemps()

    def test_convert_keeps_jpeg_extension_and_strips(self):
        src = self.touch("IMG_1.JPEG")
        code, out, err = self.qa("convert", "--format", "jpg", "--size", "actual", "--strip-metadata", src)
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "IMG_1 copy.JPEG")
        a = self.calls("magick")[-1]["args"]
        self.assertNotIn("-resize", a)
        self.assertEqual(a[a.index("+profile") + 1], "!icc,*")

    def test_convert_refuses_unwritable_format(self):
        src = self.touch("a.png")
        code, out, err = self.qa("convert", "--format", "heic", "--size", "small", src)
        self.assertEqual(code, 1)
        self.assertEqual(self.listing(), ["a.png"])

    def test_kdialog_choices(self):
        self.stub("kdialog", STUB_DIALOG)
        self.stub("zenity", STUB_DIALOG)
        src = self.touch("a.png")
        code, out, err = self.qa("convert", src, env={"WAYLAND_DISPLAY": "wayland-0", "XDG_CURRENT_DESKTOP": "KDE",
                                                     "DIALOG_ANSWERS": "webp;small"})
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "a.webp")
        k = self.calls("kdialog")
        self.assertEqual(len(k), 2)
        self.assertEqual(k[0]["args"][:2], ["--title", "Convert Image"])
        self.assertIn("--radiolist", k[0]["args"])
        self.assertNotIn("heic", k[0]["args"])
        self.assertEqual(self.calls("zenity"), [])
        a = self.calls("magick")[-1]["args"]
        self.assertEqual(a[-1], "WEBP:-")
        self.assertEqual(a[a.index("-resize") + 1], "640x640>")

    def test_zenity_single_form(self):
        self.stub("zenity", STUB_DIALOG)
        src = self.touch("a.jpg")
        code, out, err = self.qa("convert", src, env={"DISPLAY": ":1", "XDG_CURRENT_DESKTOP": "GNOME",
                                                     "DIALOG_ANSWERS": "PNG|Large (2560 px)|Remove Metadata"})
        self.assertEqual(code, 0, err)
        z = self.calls("zenity")
        self.assertEqual(len(z), 1)
        self.assertIn("--forms", z[0]["args"])
        self.assertEqual(z[0]["args"].count("--add-combo"), 3)
        a = self.calls("magick")[-1]["args"]
        self.assertEqual(a[-1], "PNG:-")
        self.assertIn("2560x2560>", a)
        self.assertIn("+profile", a)

    def test_dialog_cancel(self):
        self.stub("zenity", STUB_DIALOG)
        src = self.touch("a.png")
        code, out, err = self.qa("convert", src, env={"DISPLAY": ":1", "DIALOG_ANSWERS": "CANCEL"})
        self.assertEqual(code, 1)
        self.assertEqual(self.listing(), ["a.png"])
        self.assertEqual(self.calls("notify-send"), [])

    def test_no_dialog_tool_uses_defaults(self):
        src = self.touch("a.png")
        code, out, err = self.qa("convert", src, env={"DISPLAY": ":1"})
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "a.jpg")
        self.assertNotIn("-resize", self.calls("magick")[-1]["args"])

    def test_rotate_in_place(self):
        src = self.touch("-scan 1.jpg", b"before")
        os.chmod(src, 0o640)
        code, out, err = self.qa("rotate-right", "--", "-scan 1.jpg")
        self.assertEqual(code, 0, err)
        self.assertEqual(self.listing(), ["-scan 1.jpg"])
        with open(src, "rb") as f:
            self.assertEqual(f.read(), b"IMG JPEG:- -scan 1.jpg\n")
        self.assertEqual(stat.S_IMODE(os.stat(src).st_mode), 0o640)
        a = self.calls("magick")[-1]["args"]
        self.assertEqual(a[a.index("-rotate") + 1], "90")
        self.assertEqual(a.index("-auto-orient"), 1)
        self.assertEqual(self.calls("notify-send"), [])
        code, out, err = self.qa("rotate-left", "./-scan 1.jpg")
        self.assertEqual(code, 0, err)
        a = self.calls("magick")[-1]["args"]
        self.assertEqual(a[a.index("-rotate") + 1], "-90")
        self.assertNoTemps()

    def test_rotate_through_symlink_keeps_link(self):
        src = self.touch("real.png", b"before")
        link = os.path.join(self.files, "link.png")
        os.symlink("real.png", link)
        self.assertEqual(self.qa("rotate-left", link)[0], 0)
        self.assertTrue(os.path.islink(link))
        with open(src, "rb") as f:
            self.assertTrue(f.read().startswith(b"IMG PNG:-"))

    def test_rotate_refuses_vector(self):
        src = self.touch("logo.svg", b"<svg/>")
        code, out, err = self.qa("rotate-left", src)
        self.assertEqual(code, 1)
        with open(src, "rb") as f:
            self.assertEqual(f.read(), b"<svg/>")

    def test_unicode_and_spaces(self):
        name = "été 写真 [1] $(x).png"
        src = self.touch(name)
        code, out, err = self.qa("remove-metadata", src)
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "été 写真 [1] $(x) copy.png")
        for c in self.calls("magick"):
            self.assertFalse(any(name in a for a in c["args"]))
        a = self.calls("magick")[-1]["args"]
        self.assertEqual(a[-1], "PNG:-")
        self.assertIn("!icc,*", a)

    def test_partial_failure(self):
        good = self.touch("good.png")
        bad = self.touch("bad.png")
        code, out, err = self.qa("convert", "--format", "png", "--size", "small", good, bad)
        self.assertEqual(code, 1)
        self.assertEqual(self.listing(), ["bad.png", "good copy.png", "good.png"])
        n = self.calls("notify-send")[-1]["args"]
        self.assertIn("Couldn't convert 1 of 2 images", n)
        self.assertTrue(any(x.startswith("bad.png: improper image header") for x in n), n)
        self.assertFalse(any("/run" in x or "kwick-qa-" in x for x in n), n)
        self.assertNoTemps()

    def test_create_pdf_natural_order(self):
        for n in ("p10.png", "p2.png", "p1.png"):
            self.touch(n)
        self.touch("p1.pdf", b"taken")
        code, out, err = self.qa("create-pdf", "p10.png", "p2.png", "p1.png")
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "p1 copy.pdf")
        order = [os.path.basename(c["real"][0]) for c in self.calls("magick") if c["args"][-1] == "rgb:-"]
        self.assertEqual(order, ["p1.png", "p2.png", "p10.png"])
        with open(os.path.join(self.files, "p1 copy.pdf"), "rb") as f:
            self.assertEqual(check_pdf(self, f.read()), 3)
        with open(os.path.join(self.files, "p1.pdf"), "rb") as f:
            self.assertEqual(f.read(), b"taken")
        self.assertNoTemps()

    def test_create_pdf_embeds_jpeg_directly(self):
        jp = jpeg(jfif(), sof(0xC0, 10, 20, 3))
        self.touch("a.jpg", jp)
        rot = self.touch("b.jpg", jpeg(exif(6), sof(0xC0, 10, 20, 3)))
        code, out, err = self.qa("create-pdf", "b.jpg", "a.jpg")
        self.assertEqual(code, 0, err)
        with open(os.path.join(self.files, "a.pdf"), "rb") as f:
            data = f.read()
        self.assertEqual(check_pdf(self, data), 2)
        self.assertIn(jp, data)
        self.assertEqual([c["real"][0] for c in self.calls("magick") if c["args"][-1] == "rgb:-"], [os.path.realpath(rot)])

    def test_create_pdf_with_pdfs(self):
        self.stub("pdfunite", STUB_UNITE)
        self.touch("2 cover.png")
        self.touch("10 appendix.pdf", b"%PDF-1.7 appendix")
        self.touch("3 body.png")
        self.touch("1 intro.pdf", b"%PDF-1.5 intro")
        code, out, err = self.qa("create-pdf", "3 body.png", "10 appendix.pdf", "1 intro.pdf", "2 cover.png")
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "1 intro copy.pdf")
        u = self.calls("pdfunite")
        self.assertEqual(len(u), 1)
        args = u[0]["args"]
        self.assertEqual(len(args), 4)
        self.assertEqual(args[0], os.path.join(self.files, "1 intro.pdf"))
        self.assertTrue(os.path.basename(args[1]).startswith(".kwick-qa-"))
        self.assertTrue(u[0]["heads"][1].startswith("%PDF-1.4"))
        self.assertEqual(args[2], os.path.join(self.files, "10 appendix.pdf"))
        order = [os.path.basename(c["real"][0]) for c in self.calls("magick") if c["args"][-1] == "rgb:-"]
        self.assertEqual(order, ["2 cover.png", "3 body.png"])
        self.assertNoTemps()

    def test_create_pdf_aborts_on_bad_file(self):
        self.touch("a.png")
        code, out, err = self.qa("create-pdf", "a.png", "nope.png")
        self.assertEqual(code, 1)
        self.assertEqual(self.listing(), ["a.png"])

    def test_create_pdf_reports_unreadable_image(self):
        self.touch("a.png")
        self.touch("bad.png")
        code, out, err = self.qa("create-pdf", "a.png", "bad.png")
        self.assertEqual(code, 1)
        self.assertEqual(self.listing(), ["a.png", "bad.png"])
        n = self.calls("notify-send")[-1]["args"]
        self.assertIn("Couldn't create a PDF from these files", n)
        self.assertNoTemps()

    def test_encode_progress_and_flags(self):
        self.stub("ffmpeg", STUB_FFMPEG)
        self.stub("ffprobe", STUB_FFMPEG)
        a = self.touch("clip.mp4")
        b = self.touch("-take 2.mov")
        code, out, err = self.qa("encode", "--quality", "720p", "--", a, "-take 2.mov", env={"NOTIFY_IDS": "1"})
        self.assertEqual(code, 0, err)
        self.assertEqual([os.path.basename(x) for x in out.split("\n") if x], ["clip copy.mp4", "-take 2.mp4"])
        f = self.calls("ffmpeg")
        self.assertEqual(len(f), 2)
        args = f[1]["args"]
        self.assertEqual(args[args.index("-i") + 1], "file:" + os.path.join(self.files, "-take 2.mov"))
        vf = args[args.index("-vf") + 1]
        self.assertIn("min(iw,1280)", vf)
        self.assertIn("min(ih,720)", vf)
        self.assertIn("force_divisible_by=2", vf)
        for flag, value in (("-movflags", "+faststart"), ("-pix_fmt", "yuv420p"), ("-c:v", "libx264"), ("-c:a", "aac"),
                            ("-f", "mp4")):
            self.assertEqual(args[args.index(flag) + 1], value)
        n = self.calls("notify-send")
        self.assertEqual(len(n), 3)
        self.assertIn("--print-id", n[0]["args"])
        self.assertNotIn("--replace-id", n[0]["args"])
        self.assertIn("Encoding 1 of 2…", n[0]["args"])
        for later in n[1:]:
            self.assertEqual(later["args"][later["args"].index("--replace-id") + 1], "42")
        self.assertIn("Encoded 2 videos", n[2]["args"])
        self.assertNoTemps()

    def test_encode_without_replace_support(self):
        self.stub("ffmpeg", STUB_FFMPEG)
        src = self.touch("clip.mkv")
        code, out, err = self.qa("encode", "--quality", "1080p", src)
        self.assertEqual(code, 0, err)
        n = self.calls("notify-send")
        self.assertEqual(len(n), 2)
        self.assertFalse(any("--replace-id" in c["args"] or "--print-id" in c["args"] for c in n))
        vf = self.calls("ffmpeg")[0]["args"]
        self.assertIn("min(iw,1920)", vf[vf.index("-vf") + 1])

    def test_make_gif_and_audio(self):
        self.stub("ffmpeg", STUB_FFMPEG)
        self.stub("ffprobe", STUB_FFMPEG)
        v = self.touch("clip.mov")
        code, out, err = self.qa("make-gif", v)
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "clip.gif")
        args = self.calls("ffmpeg")[-1]["args"]
        vf = args[args.index("-vf") + 1]
        self.assertIn("palettegen", vf)
        self.assertIn("paletteuse", vf)
        self.assertIn("min(iw,480)", vf)
        self.assertEqual(args[args.index("-f") + 1], "gif")
        s = self.touch("song.flac")
        code, out, err = self.qa("convert-audio", "--format", "mp3", s)
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "song.mp3")
        args = self.calls("ffmpeg")[-1]["args"]
        self.assertIn("libmp3lame", args)
        self.assertEqual(args[args.index("-map_metadata") + 1], "0")
        code, out, err = self.qa("convert-audio", s)
        self.assertEqual(os.path.basename(out.strip()), "song.m4a")
        self.assertIn("ipod", self.calls("ffmpeg")[-1]["args"])

    def test_missing_ffmpeg(self):
        src = self.touch("clip.mov")
        code, out, err = self.qa("encode", "--quality", "720p", src)
        self.assertEqual(code, 1)
        self.assertIn("ffmpeg isn't installed", json.dumps(self.calls("notify-send"), ensure_ascii=False))

    def test_stderr_when_notify_send_missing(self):
        os.unlink(os.path.join(self.bin, "notify-send"))
        src = self.touch("a.png")
        code, out, err = self.qa("convert", "--format", "png", "--size", "small", src)
        self.assertEqual(code, 0)
        self.assertIn("Converted", err)
        code, out, err = self.qa("rotate-left", "missing.png")
        self.assertEqual(code, 1)
        self.assertIn("Couldn't rotate", err)

    def test_sigterm_cleans_up(self):
        src = self.touch("a.png")
        p = subprocess.Popen([sys.executable, "-I", SCRIPT, "convert", "--format", "png", "--size", "small", src],
                             env=dict(self.env, STUB_SLEEP="30"), cwd=self.files, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        deadline = time.time() + 20
        while time.time() < deadline:
            temps = [n for n in os.listdir(self.files) if n.startswith(".kwick-qa-")]
            if temps and os.path.getsize(os.path.join(self.files, temps[0])) > 0:
                break
            time.sleep(0.05)
        else:
            p.kill()
            self.fail("no temp file appeared")
        p.send_signal(signal.SIGTERM)
        p.communicate(timeout=20)
        self.assertEqual(p.returncode, 128 + signal.SIGTERM)
        self.assertEqual(self.listing(), ["a.png"])
        self.assertNoTemps()


class Menus(unittest.TestCase):
    def read(self, name):
        groups = {}
        cur = None
        with open(os.path.join(MENUS, name), encoding="utf-8") as f:
            for line in f.read().splitlines():
                if line.startswith("["):
                    cur = groups.setdefault(line.strip("[]"), {})
                elif "=" in line:
                    k, v = line.split("=", 1)
                    cur[k] = v
        return groups

    def test_service_menus(self):
        want = {"kwick-quick-actions-image.desktop": ("image/*;", ["rotate-left", "rotate-right", "convert", "remove-metadata"]),
                "kwick-quick-actions-pdf.desktop": ("image/*;application/pdf;", ["create-pdf"]),
                "kwick-quick-actions-video.desktop": ("video/*;", ["encode", "make-gif"]),
                "kwick-quick-actions-audio.desktop": ("audio/*;", ["convert-audio"])}
        for name, (mime, actions) in want.items():
            g = self.read(name)
            e = g["Desktop Entry"]
            self.assertEqual(e["Type"], "Service")
            self.assertEqual(e["MimeType"], mime)
            self.assertEqual(e["X-KDE-Submenu"], "Quick Actions")
            self.assertEqual(e["X-KDE-Priority"], "TopLevel")
            ids = [a for a in e["Actions"].split(";") if a]
            got = []
            for a in ids:
                d = g["Desktop Action " + a]
                self.assertTrue(d["Name"] and d["Icon"])
                parts = d["Exec"].split()
                self.assertEqual(parts[0], "kwick-quick-action")
                self.assertEqual(parts[2:], ["--", "%F"])
                got.append(parts[1])
            self.assertEqual(got, actions)
            for a in got:
                self.assertIn(a, qa.ACTIONS)

    def test_nautilus_scripts(self):
        names = sorted(os.listdir(NAUTILUS))
        self.assertEqual(len(names), 8)
        seen = set()
        for n in names:
            with open(os.path.join(NAUTILUS, n), encoding="utf-8") as f:
                lines = f.read().splitlines()
            self.assertEqual(lines[0], "#!/bin/sh")
            m = re.fullmatch(r'exec kwick-quick-action ([a-z-]+) -- "\$@"', lines[1])
            self.assertIsNotNone(m, n)
            seen.add(m.group(1))
            if POSIX and shutil.which("sh"):
                self.assertEqual(subprocess.run(["sh", "-n", os.path.join(NAUTILUS, n)]).returncode, 0)
        self.assertEqual(seen, set(qa.ACTIONS))


def real_tools():
    return POSIX and all(shutil.which(t) for t in ("magick", "pdfinfo", "pdfunite", "pdftoppm"))


@unittest.skipUnless(real_tools(), "needs ImageMagick 7 and poppler-utils")
class RealImages(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="kwick-qa-real-")
        self.addCleanup(shutil.rmtree, self.d, True)
        self.env = dict(os.environ, XDG_RUNTIME_DIR=self.d)
        self.env.pop("DISPLAY", None)
        self.env.pop("WAYLAND_DISPLAY", None)

    def sh(self, *cmd):
        return subprocess.run(list(cmd), capture_output=True, cwd=self.d, timeout=120, check=True).stdout

    def qa(self, *args):
        p = subprocess.run([sys.executable, "-I", SCRIPT] + list(args), capture_output=True, text=True, cwd=self.d,
                           env=self.env, timeout=300)
        return p.returncode, p.stdout, p.stderr

    def path(self, name):
        return os.path.join(self.d, name)

    def size(self, name):
        return self.sh("magick", "identify", "-format", "%wx%h", self.path(name) + "[0]").decode()

    def test_convert_rotate_and_pdf(self):
        self.sh("magick", "-size", "3000x1500", "gradient:red-blue", self.path("wide.png"))
        self.sh("magick", "-size", "300x200", "xc:green", "-alpha", "set", "-channel", "A", "-evaluate", "set", "40%",
                self.path("alpha 2.png"))
        self.sh("magick", "-size", "120x80", "xc:orange", "-quality", "80", self.path("photo 10.jpg"))
        code, out, err = self.qa("convert", "--format", "jpeg", "--size", "medium", self.path("wide.png"))
        self.assertEqual(code, 0, err)
        self.assertEqual(self.size("wide.jpg"), "1280x640")
        code, out, err = self.qa("convert", "--format", "png", "--size", "large", self.path("photo 10.jpg"))
        self.assertEqual(code, 0, err)
        self.assertEqual(self.size("photo 10.png"), "120x80")
        os.chmod(self.path("photo 10.jpg"), 0o604)
        code, out, err = self.qa("rotate-left", self.path("photo 10.jpg"))
        self.assertEqual(code, 0, err)
        self.assertEqual(self.size("photo 10.jpg"), "80x120")
        self.assertEqual(stat.S_IMODE(os.stat(self.path("photo 10.jpg")).st_mode), 0o604)
        os.makedirs(self.path("sub"))
        self.sh("magick", "-size", "200x100", "xc:purple", self.path("sub/one.png"))
        code, out, err = self.qa("create-pdf", self.path("sub/one.png"))
        self.assertEqual(code, 0, err)
        shutil.move(self.path("sub/one.pdf"), self.path("alpha 3.pdf"))
        code, out, err = self.qa("create-pdf", self.path("photo 10.jpg"), self.path("alpha 3.pdf"), self.path("wide.png"),
                                 self.path("alpha 2.png"))
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "alpha 2.pdf")
        info = self.sh("pdfinfo", self.path("alpha 2.pdf")).decode()
        self.assertRegex(info, r"Pages:\s+4\n")
        r = subprocess.run(["pdftoppm", "-r", "4", "-png", self.path("alpha 2.pdf"), self.path("render")],
                           capture_output=True, text=True)
        self.assertEqual(r.returncode, 0)
        self.assertNotIn("Error", r.stderr)
        sizes = subprocess.run(["pdfinfo", "-f", "1", "-l", "4", self.path("alpha 2.pdf")], capture_output=True,
                               text=True).stdout
        self.assertEqual(re.findall(r"Page +\d+ size: +([\d.]+ x [\d.]+)", sizes),
                         ["300 x 200", "200 x 100", "80 x 120", "3000 x 1500"])

    def test_remove_metadata_keeps_icc(self):
        with open(self.path("p3.icc"), "wb") as f:
            f.write(icc_profile())
        self.sh("magick", "-size", "64x32", "gradient:red-blue", "-set", "comment", "secret comment",
                "-profile", self.path("p3.icc"), self.path("base.jpg"))
        with open(self.path("base.jpg"), "rb") as f:
            data = f.read()
        with open(self.path("geo.jpg"), "wb") as f:
            f.write(data[:2] + exif(6) + data[2:])
        self.assertEqual(qa.jpeg_info(data[:2] + exif(6) + data[2:])["orientation"], 6)
        code, out, err = self.qa("remove-metadata", self.path("geo.jpg"))
        self.assertEqual(code, 0, err)
        self.assertEqual(os.path.basename(out.strip()), "geo copy.jpg")
        with open(self.path("geo copy.jpg"), "rb") as f:
            clean = f.read()
        info = qa.jpeg_info(clean)
        self.assertEqual((info["width"], info["height"]), (32, 64))
        self.assertIsNotNone(info["icc"])
        self.assertEqual(info["icc"][36:40], b"acsp")
        self.assertNotIn(b"Exif\x00\x00", clean)
        self.assertNotIn(b"secret comment", clean)
        self.assertNotIn(b"Cam\x00", clean)
        code, out, err = self.qa("create-pdf", self.path("base.jpg"))
        self.assertEqual(code, 0, err)
        with open(self.path("base.pdf"), "rb") as f:
            pdf = f.read()
        self.assertEqual(check_pdf(self, pdf), 1)
        self.assertIn(b"/Filter /DCTDecode", pdf)
        self.assertIn(b"/ICCBased", pdf)

    def test_png_metadata_stripped(self):
        self.sh("magick", "-size", "16x16", "xc:red", "-set", "comment", "secret", self.path("a.png"))
        code, out, err = self.qa("convert", "--format", "png", "--size", "actual", "--strip-metadata", self.path("a.png"))
        self.assertEqual(code, 0, err)
        with open(self.path("a copy.png"), "rb") as f:
            data = f.read()
        self.assertNotIn(b"secret", data)
        self.assertNotIn(b"tEXt", data)
        self.assertNotIn(b"date:", data)


@unittest.skipUnless(POSIX and shutil.which("ffmpeg") and shutil.which("ffprobe"), "needs ffmpeg")
class RealMedia(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="kwick-qa-media-")
        self.addCleanup(shutil.rmtree, self.d, True)
        self.env = dict(os.environ, XDG_RUNTIME_DIR=self.d)
        self.env.pop("DISPLAY", None)
        self.env.pop("WAYLAND_DISPLAY", None)

    def ff(self, *args):
        subprocess.run(["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-y"] + list(args), cwd=self.d,
                       check=True, timeout=300)

    def probe(self, name, entries):
        out = subprocess.run(["ffprobe", "-v", "error", "-show_entries", entries, "-of", "json", os.path.join(self.d, name)],
                             capture_output=True, text=True, check=True).stdout
        return json.loads(out)

    def qa(self, *args):
        p = subprocess.run([sys.executable, "-I", SCRIPT] + list(args), capture_output=True, text=True, cwd=self.d,
                           env=self.env, timeout=600)
        return p.returncode, p.stdout, p.stderr

    def test_encode_gif_audio(self):
        self.ff("-f", "lavfi", "-i", "testsrc=size=1920x1080:rate=30:duration=2", "-f", "lavfi", "-i",
                "sine=frequency=440:duration=2", "-c:v", "mpeg4", "-c:a", "pcm_s16le", "-shortest", "big clip.mov")
        self.ff("-f", "lavfi", "-i", "testsrc=size=641x479:rate=25:duration=1", "-c:v", "mpeg4", "odd.avi")
        code, out, err = self.qa("encode", "--quality", "720p", os.path.join(self.d, "big clip.mov"), os.path.join(self.d, "odd.avi"))
        self.assertEqual(code, 0, err)
        s = self.probe("big clip.mp4", "stream=codec_name,width,height,pix_fmt")["streams"]
        self.assertEqual({x["codec_name"] for x in s}, {"h264", "aac"})
        v = [x for x in s if x["codec_name"] == "h264"][0]
        self.assertEqual((v["width"], v["height"], v["pix_fmt"]), (1280, 720, "yuv420p"))
        v = self.probe("odd.mp4", "stream=width,height")["streams"][0]
        self.assertLessEqual(v["width"], 641)
        self.assertEqual((v["width"] % 2, v["height"] % 2), (0, 0))
        with open(os.path.join(self.d, "big clip.mp4"), "rb") as f:
            head = f.read(4096)
        self.assertLess(head.find(b"moov"), head.find(b"mdat") if b"mdat" in head else 1 << 30)
        self.assertNotEqual(head.find(b"moov"), -1)
        code, out, err = self.qa("make-gif", os.path.join(self.d, "big clip.mov"))
        self.assertEqual(code, 0, err)
        g = self.probe("big clip.gif", "stream=codec_name,width,height")["streams"][0]
        self.assertEqual((g["codec_name"], g["width"]), ("gif", 480))
        self.ff("-f", "lavfi", "-i", "sine=frequency=330:duration=1", "-metadata", "title=Quick Test", "-metadata",
                "artist=Kwick", "song.wav")
        for fmt, codec in (("m4a", "aac"), ("mp3", "mp3")):
            code, out, err = self.qa("convert-audio", "--format", fmt, os.path.join(self.d, "song.wav"))
            self.assertEqual(code, 0, err)
            p = self.probe("song." + fmt, "stream=codec_name:format_tags=title,artist")
            self.assertEqual(p["streams"][0]["codec_name"], codec)
            tags = {k.lower(): v for k, v in p["format"].get("tags", {}).items()}
            self.assertEqual(tags.get("title"), "Quick Test")
            self.assertEqual(tags.get("artist"), "Kwick")


if __name__ == "__main__":
    unittest.main()
