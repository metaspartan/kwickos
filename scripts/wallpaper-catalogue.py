#!/usr/bin/env python3
import argparse
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
SOURCE = os.path.join(REPO, "wallpapers")
SCHEMA = os.path.join(SOURCE, "manifest.schema.json")
KINDS = ("builtin", "community")

PLUGIN_ID = "org.kwickos.procedural"
PLUGIN_DIR = "usr/share/plasma/wallpapers/" + PLUGIN_ID
FALLBACK_DIR = "usr/share/wallpapers"
FALLBACK_PREFIX = "KwickLive-"
GNOME_XML = "usr/share/gnome-background-properties/kwickos-live.xml"

MAX_SHADER_BYTES = 16384
MAX_SHADER_LINES = 400
MAX_PREVIEW_BYTES = 1048576
MAX_LOOP_BOUND = 64
MAX_LOOPS = 8
ALLOWED_FILES = {"manifest.json", "shader.frag", "preview.png"}
DEFAULT_TIME = 20.0
PERF_BUDGET_MS = 120.0

ACCENT_DARK = "#0a84ff"
ACCENT_LIGHT = "#007aff"
THUMB = (480, 270)
FALLBACK = (2560, 1440)
PERF = (960, 540)
PERF_FRAMES = 12

UNIFORM_BLOCK = """layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float time;
    float intensity;
    float dark;
    vec2 resolution;
    vec2 mouse;
    vec4 accent;
};"""

HEADER = """#version 440

layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;

""" + UNIFORM_BLOCK + "\n"

FORBIDDEN = [
    (r"\bsampler\w*\b", "texture samplers are not allowed; only the provided uniforms are available"),
    (r"\b(texture|textureLod|texelFetch|textureSize|textureGrad|textureProj)\s*\(", "texture lookups are not allowed"),
    (r"\b(image\w*D|imageLoad|imageStore)\b", "images are not allowed"),
    (r"\bbuffer\b", "storage buffers are not allowed"),
    (r"\bshared\b", "shared memory is not allowed"),
    (r"#\s*(include|extension|pragma|line)\b", "preprocessor includes, extensions and pragmas are not allowed"),
    (r"\bwhile\b", "while loops are not allowed; use a for loop with a constant bound"),
    (r"\bdiscard\b", "discard is not allowed; wallpapers must be opaque"),
    (r"\bgl_FragDepth\b", "writing depth is not allowed"),
    (r"\b(dFdx|dFdy|fwidth)\b", "derivatives are not allowed; they break at reduced internal resolution"),
]


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", lambda m: "\n" * m.group(0).count("\n"), text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def squash(text):
    return re.sub(r"\s+", " ", re.sub(r"\s*([{};,()=])\s*", r"\1", text)).strip()


def type_ok(value, kind):
    if kind == "object":
        return isinstance(value, dict)
    if kind == "array":
        return isinstance(value, list)
    if kind == "string":
        return isinstance(value, str)
    if kind == "number":
        return isinstance(value, (int, float)) and not isinstance(value, bool)
    if kind == "integer":
        return isinstance(value, int) and not isinstance(value, bool)
    if kind == "boolean":
        return isinstance(value, bool)
    return True


def resolve(schema, root):
    while "$ref" in schema:
        ref = schema["$ref"]
        if not ref.startswith("#/"):
            raise ValueError("unsupported $ref " + ref)
        node = root
        for part in ref[2:].split("/"):
            node = node[part]
        schema = node
    return schema


def schema_errors(value, schema, root=None, path="manifest"):
    root = root if root is not None else schema
    schema = resolve(schema, root)
    errs = []
    kind = schema.get("type")
    if kind and not type_ok(value, kind):
        return [f"{path}: expected {kind}"]
    if "enum" in schema and value not in schema["enum"]:
        errs.append(f"{path}: must be one of {', '.join(map(str, schema['enum']))}")
    if isinstance(value, str):
        if len(value) < schema.get("minLength", 0):
            errs.append(f"{path}: shorter than {schema['minLength']} characters")
        if "maxLength" in schema and len(value) > schema["maxLength"]:
            errs.append(f"{path}: longer than {schema['maxLength']} characters")
        if "pattern" in schema and (not re.search(schema["pattern"], value) or schema["pattern"].endswith("$") and value.endswith("\n")):
            errs.append(f"{path}: does not match {schema['pattern']}")
    if type_ok(value, "number"):
        if "minimum" in schema and value < schema["minimum"]:
            errs.append(f"{path}: below {schema['minimum']}")
        if "maximum" in schema and value > schema["maximum"]:
            errs.append(f"{path}: above {schema['maximum']}")
    if isinstance(value, list):
        if len(value) < schema.get("minItems", 0):
            errs.append(f"{path}: needs at least {schema['minItems']} items")
        if "maxItems" in schema and len(value) > schema["maxItems"]:
            errs.append(f"{path}: allows at most {schema['maxItems']} items")
        if schema.get("uniqueItems") and len({json.dumps(v, sort_keys=True) for v in value}) != len(value):
            errs.append(f"{path}: items must be unique")
        if "items" in schema:
            for i, v in enumerate(value):
                errs += schema_errors(v, schema["items"], root, f"{path}[{i}]")
    if isinstance(value, dict):
        props = schema.get("properties", {})
        for key in schema.get("required", []):
            if key not in value:
                errs.append(f"{path}: missing {key}")
        for key, v in value.items():
            if key in props:
                errs += schema_errors(v, props[key], root, f"{path}.{key}")
            elif schema.get("additionalProperties") is False:
                errs.append(f"{path}: unknown key {key}")
    return errs


def load_schema(path=SCHEMA):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def manifest_errors(manifest, schema):
    errs = schema_errors(manifest, schema)
    if errs:
        return errs
    for key, rng in manifest["parameters"].items():
        if not rng["min"] <= rng["default"] <= rng["max"]:
            errs.append(f"manifest.parameters.{key}: default must lie between min and max")
        if rng["max"] - rng["min"] <= 0:
            errs.append(f"manifest.parameters.{key}: max must be greater than min")
    return errs


def shader_errors(text):
    errs = []
    raw = text.encode("utf-8")
    if len(raw) > MAX_SHADER_BYTES:
        errs.append(f"shader.frag: {len(raw)} bytes, the limit is {MAX_SHADER_BYTES}")
    if text.count("\n") + 1 > MAX_SHADER_LINES:
        errs.append(f"shader.frag: more than {MAX_SHADER_LINES} lines")
    if not all(32 <= ord(c) < 127 or c in "\n\t\r" for c in text):
        errs.append("shader.frag: only printable ASCII is allowed")
    code = strip_comments(text)
    lines = [ln.strip() for ln in code.splitlines() if ln.strip()]
    if not lines or lines[0] != "#version 440":
        errs.append("shader.frag: the first line must be #version 440")
    flat = squash(code)
    if squash(UNIFORM_BLOCK) not in flat:
        errs.append("shader.frag: the uniform block must be exactly the KwickOS block (qt_Matrix, qt_Opacity, time, intensity, dark, resolution, mouse, accent)")
    if len(re.findall(r"\buniform\b", code)) != 1:
        errs.append("shader.frag: declare no uniforms other than the KwickOS block")
    if len(re.findall(r"\bbinding\s*=", code)) != 1:
        errs.append("shader.frag: only binding 0 is allowed")
    ins = re.findall(r"^\s*(?:layout\s*\([^)]*\)\s*)?(?:flat\s+|smooth\s+)?in\s+\w+\s+(\w+)\s*;", code, re.M)
    if ins != ["qt_TexCoord0"]:
        errs.append("shader.frag: the only input must be layout(location = 0) in vec2 qt_TexCoord0")
    outs = re.findall(r"^\s*(?:layout\s*\([^)]*\)\s*)?out\s+vec4\s+(\w+)\s*;", code, re.M)
    if outs != ["fragColor"] or len(re.findall(r"^\s*(?:layout\s*\([^)]*\)\s*)?out\s+", code, re.M)) != 1:
        errs.append("shader.frag: the only output must be layout(location = 0) out vec4 fragColor")
    if not re.search(r"\bvoid\s+main\s*\(\s*(void)?\s*\)", code):
        errs.append("shader.frag: no void main()")
    for pattern, message in FORBIDDEN:
        if re.search(pattern, code):
            errs.append("shader.frag: " + message)
    loops = re.findall(r"\bfor\s*\(([^;]*);([^;]*);", code)
    if len(loops) > MAX_LOOPS:
        errs.append(f"shader.frag: {len(loops)} loops, the limit is {MAX_LOOPS}")
    for init, cond in loops:
        m = re.fullmatch(r"\s*int\s+(\w+)\s*=\s*(-?\d+)\s*", init)
        c = re.fullmatch(r"\s*(\w+)\s*(<|<=)\s*(\d+)\s*", cond)
        if not m or not c or c.group(1) != m.group(1):
            errs.append(f"shader.frag: loop 'for ({init.strip()}; {cond.strip()}; ...)' needs an int counter and a constant bound")
            continue
        count = int(c.group(3)) - int(m.group(2)) + (1 if c.group(2) == "<=" else 0)
        if count > MAX_LOOP_BOUND:
            errs.append(f"shader.frag: a loop runs {count} times, the limit is {MAX_LOOP_BOUND}")
    if not re.search(r"\bfragColor\s*=", code):
        errs.append("shader.frag: fragColor is never written")
    if "qt_Opacity" not in flat.replace(squash(UNIFORM_BLOCK), ""):
        errs.append("shader.frag: multiply the result by qt_Opacity")
    return errs


def png_size(path):
    with open(path, "rb") as f:
        head = f.read(24)
    if len(head) < 24 or head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
        return None
    return struct.unpack(">II", head[16:24])


def check_entry(path, kind, schema):
    folder = os.path.basename(os.path.normpath(path))
    res = {"dir": path, "kind": kind, "folder": folder, "errors": [], "warnings": [], "manifest": None}
    errs = res["errors"]
    if not os.path.isdir(path):
        errs.append("not a directory")
        return res
    for name in sorted(os.listdir(path)):
        full = os.path.join(path, name)
        if os.path.islink(full):
            errs.append(f"{name}: symbolic links are not allowed")
        elif name not in ALLOWED_FILES:
            errs.append(f"{name}: unexpected file; a submission holds only {', '.join(sorted(ALLOWED_FILES))}")
    mpath = os.path.join(path, "manifest.json")
    try:
        with open(mpath, encoding="utf-8") as f:
            manifest = json.load(f)
    except FileNotFoundError:
        errs.append("manifest.json: missing")
        manifest = None
    except (ValueError, UnicodeDecodeError) as e:
        errs.append(f"manifest.json: not valid JSON ({e})")
        manifest = None
    if manifest is not None:
        merrs = manifest_errors(manifest, schema)
        errs += merrs
        if not merrs:
            res["manifest"] = manifest
            if manifest["id"] != folder:
                errs.append(f"manifest.json: id {manifest['id']} must match the folder name {folder}")
    spath = os.path.join(path, "shader.frag")
    try:
        with open(spath, encoding="utf-8", newline="") as f:
            res["shader"] = f.read()
        errs += shader_errors(res["shader"])
    except FileNotFoundError:
        errs.append("shader.frag: missing")
    except UnicodeDecodeError:
        errs.append("shader.frag: not UTF-8 text")
    ppath = os.path.join(path, "preview.png")
    if os.path.exists(ppath):
        if os.path.getsize(ppath) > MAX_PREVIEW_BYTES:
            errs.append(f"preview.png: larger than {MAX_PREVIEW_BYTES} bytes")
        size = png_size(ppath)
        if size is None:
            errs.append("preview.png: not a PNG image")
        elif size[0] > 1920 or size[1] > 1080:
            errs.append("preview.png: at most 1920x1080")
    return res


def discover(src=SOURCE):
    found = []
    for kind in KINDS:
        base = os.path.join(src, kind)
        if not os.path.isdir(base):
            continue
        for name in sorted(os.listdir(base)):
            if name.startswith(".") or not os.path.isdir(os.path.join(base, name)):
                continue
            found.append((kind, os.path.join(base, name)))
    return found


def kind_of(path, src=SOURCE):
    parent = os.path.basename(os.path.dirname(os.path.abspath(path)))
    return parent if parent in KINDS else "community"


def validate(paths=None, src=SOURCE, schema=None):
    schema = schema or load_schema()
    targets = [(kind_of(p, src), p) for p in paths] if paths else discover(src)
    results = [check_entry(p, k, schema) for k, p in targets]
    seen = {}
    for kind, path in discover(src):
        seen.setdefault(os.path.basename(path), []).append(path)
    for r in results:
        if r["manifest"]:
            others = [p for p in seen.get(r["manifest"]["id"], []) if os.path.abspath(p) != os.path.abspath(r["dir"])]
            if others:
                r["errors"].append(f"id {r['manifest']['id']} is already used by {os.path.relpath(others[0], src)}")
    return results


def find_tool(names, env=None):
    if env and os.environ.get(env):
        return os.environ[env]
    for n in names:
        for cand in (shutil.which(n), os.path.join("/usr/lib/qt6/bin", n), os.path.join("/usr/libexec/qt6", n)):
            if cand and os.path.isfile(cand) and os.access(cand, os.X_OK):
                return cand
    return None


def compile_shader(qsb, src_path, out_path):
    p = subprocess.run([qsb, "--glsl", "100 es,300 es,120,150", "-o", out_path, src_path], capture_output=True, text=True)
    return p.returncode == 0 and os.path.isfile(out_path), (p.stdout + p.stderr).strip()


def scale_value(rng, pos):
    pos = min(max(pos, 0.0), 1.0)
    if pos <= 0.5:
        return rng["min"] + (rng["default"] - rng["min"]) * pos * 2
    return rng["default"] + (rng["max"] - rng["default"]) * (pos - 0.5) * 2


def entry_record(r):
    m = r["manifest"]
    i = m["id"]
    return {
        "id": i,
        "name": m["name"],
        "description": m.get("description", ""),
        "author": m["author"],
        "url": m.get("url", ""),
        "license": m["license"],
        "tags": m["tags"],
        "builtin": r["kind"] == "builtin",
        "speed": m["parameters"]["speed"],
        "intensity": m["parameters"]["intensity"],
        "time": m.get("time", DEFAULT_TIME),
        "shader": "../shaders/" + i + ".frag.qsb",
        "thumbDark": "../previews/" + i + "-dark.png",
        "thumbLight": "../previews/" + i + "-light.png",
        "fallback": "/" + FALLBACK_DIR + "/" + FALLBACK_PREFIX + i + "/",
    }


def catalogue_js(records):
    body = json.dumps(records, indent=1, sort_keys=True, ensure_ascii=True)
    return ".pragma library\n\nvar entries = " + body + "\n\nfunction find(id) {\n    for (var i = 0; i < entries.length; i++) {\n        if (entries[i].id === id)\n            return entries[i]\n    }\n    return entries.length ? entries[0] : null\n}\n"


def xml_escape(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace('"', "&quot;")


def gnome_xml(records):
    out = ['<?xml version="1.0" encoding="UTF-8"?>', '<!DOCTYPE wallpapers SYSTEM "gnome-wp-list.dtd">', "<wallpapers>"]
    for r in records:
        base = r["fallback"] + "contents/"
        out += ["  <wallpaper deleted=\"false\">",
                f"    <name>{xml_escape(r['name'])}</name>",
                f"    <filename>{base}images/{FALLBACK[0]}x{FALLBACK[1]}.png</filename>",
                f"    <filename-dark>{base}images_dark/{FALLBACK[0]}x{FALLBACK[1]}.png</filename-dark>",
                "    <options>zoom</options>",
                "    <shade_type>solid</shade_type>",
                "    <pcolor>#000000</pcolor>",
                "    <scolor>#000000</scolor>",
                "  </wallpaper>"]
    out.append("</wallpapers>")
    return "\n".join(out) + "\n"


def fallback_metadata(r):
    return json.dumps({"KPlugin": {"Authors": [{"Name": r["author"]}], "Id": FALLBACK_PREFIX + r["id"], "License": r["license"],
                                   "Name": r["name"]}}, indent=4) + "\n"


def render_qml(jobs, perf_jobs, size=FALLBACK):
    return """import QtQuick
import QtTest

Item {
    id: root
    width: %d
    height: %d

    ShaderEffect {
        id: fx
        property real time: 0
        property real intensity: 0.5
        property real dark: 1
        property point resolution: Qt.point(width, height)
        property point mouse: Qt.point(0.5, 0.5)
        property color accent: "#0a84ff"
        width: 16
        height: 16
    }

    TestCase {
        name: "render"
        when: windowShown

        function load(job) {
            fx.fragmentShader = job.shader
            fx.width = job.w
            fx.height = job.h
            fx.time = job.time
            fx.intensity = job.intensity
            fx.dark = job.dark
            fx.accent = job.accent
            waitForRendering(fx, 20000)
            wait(20)
            if (fx.status === ShaderEffect.Error) {
                console.log("KWICKWP|error|" + job.id + "|" + String(fx.log).replace(/\\n/g, " "))
                return false
            }
            return true
        }

        function test_render() {
            var jobs = %s
            for (var i = 0; i < jobs.length; i++) {
                if (!load(jobs[i]))
                    continue
                var img = grabImage(fx)
                img.save(jobs[i].out)
                console.log("KWICKWP|saved|" + jobs[i].id + "|" + jobs[i].out)
            }
            var perf = %s
            for (var j = 0; j < perf.length; j++) {
                if (!load(perf[j]))
                    continue
                var start = Date.now()
                for (var k = 0; k < perf[j].frames; k++) {
                    fx.time = perf[j].time + k / 30
                    grabImage(fx)
                }
                console.log("KWICKWP|perf|" + perf[j].id + "|" + ((Date.now() - start) / perf[j].frames).toFixed(2))
            }
        }
    }
}
""" % (size[0], size[1], json.dumps(jobs, indent=1), json.dumps(perf_jobs, indent=1))


def render(records, shaders_dir, previews_dir, fallback_root, perf=True, fallbacks=True, log=print):
    runner = find_tool(["qmltestrunner6", "qmltestrunner"], "KWICK_QMLTESTRUNNER")
    xvfb = shutil.which("xvfb-run")
    if not runner:
        return {"ok": False, "reason": "qmltestrunner not found", "perf": {}, "errors": {}}
    jobs, perf_jobs = [], []
    for r in records:
        shader = "file://" + os.path.abspath(os.path.join(shaders_dir, r["id"] + ".frag.qsb"))
        mid = scale_value(r["intensity"], 0.5)
        for dark, accent, suffix in ((1, ACCENT_DARK, "dark"), (0, ACCENT_LIGHT, "light")):
            base = dict(id=r["id"], shader=shader, time=r["time"], intensity=mid, dark=dark, accent=accent)
            jobs.append(dict(base, w=THUMB[0], h=THUMB[1], out=os.path.abspath(os.path.join(previews_dir, f"{r['id']}-{suffix}.png"))))
            if fallbacks:
                d = os.path.join(fallback_root, FALLBACK_PREFIX + r["id"], "contents", "images" if suffix == "light" else "images_dark")
                os.makedirs(d, exist_ok=True)
                jobs.append(dict(base, w=FALLBACK[0], h=FALLBACK[1], out=os.path.abspath(os.path.join(d, f"{FALLBACK[0]}x{FALLBACK[1]}.png"))))
        if perf:
            perf_jobs.append(dict(id=r["id"], shader=shader, time=r["time"], intensity=mid, dark=1, accent=ACCENT_DARK, w=PERF[0], h=PERF[1], frames=PERF_FRAMES))
    with tempfile.TemporaryDirectory(prefix="kwick-wp-render-") as tmp:
        qsb = find_tool(["qsb6", "qsb"], "KWICK_QSB")
        if perf_jobs and qsb:
            frag = os.path.join(tmp, "baseline.frag")
            with open(frag, "w", encoding="utf-8") as f:
                f.write(HEADER + "\nvoid main()\n{\n    fragColor = vec4(qt_TexCoord0, dark * intensity, 1.0) * qt_Opacity;\n}\n")
            ok, _ = compile_shader(qsb, frag, frag + ".qsb")
            if ok:
                perf_jobs.insert(0, dict(perf_jobs[0], id=":baseline", shader="file://" + frag + ".qsb"))
        env = dict(os.environ, QSG_RHI_BACKEND="opengl", LIBGL_ALWAYS_SOFTWARE="1", QSG_RENDER_LOOP="basic", QT_QUICK_BACKEND="")
        env.setdefault("LP_NUM_THREADS", "4")
        t0 = time.time()
        out, codes = "", []
        passes = [(jobs, [], FALLBACK if fallbacks else THUMB), ([], perf_jobs, PERF)]
        for n, (pj, pp, size) in enumerate(passes):
            if not pj and not pp:
                continue
            qml = os.path.join(tmp, f"tst_render{n}.qml")
            with open(qml, "w", encoding="utf-8") as f:
                f.write(render_qml(pj, pp, size))
            cmd = [runner, "-input", qml]
            if xvfb and not os.environ.get("DISPLAY"):
                cmd = [xvfb, "-a", "-s", f"-screen 0 {size[0]}x{size[1]}x24"] + cmd
                env["QT_QPA_PLATFORM"] = "xcb"
            p = subprocess.run(cmd, capture_output=True, text=True, env=env, timeout=3600)
            out += p.stdout + p.stderr
            codes.append(p.returncode)
    result = {"ok": True, "perf": {}, "errors": {}, "saved": set(), "seconds": round(time.time() - t0, 1)}
    for line in out.splitlines():
        m = re.search(r"KWICKWP\|(\w+)\|([^|]+)\|(.*)$", line)
        if not m:
            continue
        what, ident, rest = m.groups()
        if what == "perf":
            result["perf"][ident] = float(rest)
        elif what == "error":
            result["errors"][ident] = rest.strip()
        elif what == "saved":
            result["saved"].add(rest.strip())
    base = result["perf"].pop(":baseline", None)
    if base is not None:
        result["baseline"] = base
        result["perf"] = {k: max(0.0, v - base) for k, v in result["perf"].items()}
    missing = [j["out"] for j in jobs if j["out"] not in result["saved"] or not os.path.isfile(j["out"])]
    if missing or any(codes) and not result["saved"] and not result["perf"]:
        result["ok"] = False
        result["reason"] = f"{len(missing)} images were not rendered"
        result["log"] = out[-4000:]
    return result


def build(dest, src=SOURCE, render_images=True, fallbacks=True, perf=False, strict=True, log=print):
    results = validate(src=src)
    bad = [r for r in results if r["errors"]]
    for r in bad:
        log(f"skip {os.path.relpath(r['dir'], src)}: " + "; ".join(r["errors"]))
    if bad and strict:
        return {"ok": False, "results": results, "records": []}
    good = [r for r in results if not r["errors"]]
    good.sort(key=lambda r: (r["kind"] != "builtin", r["manifest"]["name"].lower()))
    plugin = os.path.join(dest, PLUGIN_DIR)
    shaders = os.path.join(plugin, "contents", "shaders")
    previews = os.path.join(plugin, "contents", "previews")
    ui = os.path.join(plugin, "contents", "ui")
    for d in (shaders, previews):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
    os.makedirs(ui, exist_ok=True)
    qsb = find_tool(["qsb6", "qsb"], "KWICK_QSB")
    if not qsb:
        log("qsb not found: install qt6-shader-baker")
        return {"ok": False, "results": results, "records": [], "reason": "qsb not found"}
    records = []
    for r in good:
        ok, msg = compile_shader(qsb, os.path.join(r["dir"], "shader.frag"), os.path.join(shaders, r["manifest"]["id"] + ".frag.qsb"))
        if not ok:
            r["errors"].append("qsb: " + (msg or "compile failed"))
            log(f"skip {r['manifest']['id']}: qsb failed: {msg}")
            if strict:
                return {"ok": False, "results": results, "records": []}
            continue
        records.append(entry_record(r))
    fallback_root = os.path.join(dest, FALLBACK_DIR)
    if os.path.isdir(fallback_root):
        for name in os.listdir(fallback_root):
            if name.startswith(FALLBACK_PREFIX):
                shutil.rmtree(os.path.join(fallback_root, name))
    rendered = None
    if render_images and records:
        rendered = render(records, shaders, previews, fallback_root, perf=perf, fallbacks=fallbacks, log=log)
        if not rendered["ok"]:
            log("render failed: " + rendered.get("reason", "") + "\n" + rendered.get("log", ""))
            if strict:
                return {"ok": False, "results": results, "records": records, "render": rendered}
        for ident, err in rendered["errors"].items():
            for r in good:
                if r["manifest"]["id"] == ident:
                    r["errors"].append("render: " + err)
        for ident, ms in rendered["perf"].items():
            if ms > PERF_BUDGET_MS:
                for r in good:
                    if r["manifest"]["id"] == ident:
                        r["errors"].append(f"perf: {ms:.1f} ms per {PERF[0]}x{PERF[1]} frame on the software renderer, the budget is {PERF_BUDGET_MS:.0f} ms")
    for r in good:
        if r["errors"] and strict:
            return {"ok": False, "results": results, "records": records, "render": rendered}
    for rec in records:
        d = os.path.join(fallback_root, FALLBACK_PREFIX + rec["id"])
        if os.path.isdir(os.path.join(d, "contents")):
            with open(os.path.join(d, "metadata.json"), "w", encoding="utf-8", newline="\n") as f:
                f.write(fallback_metadata(rec))
    with open(os.path.join(ui, "Catalogue.js"), "w", encoding="utf-8", newline="\n") as f:
        f.write(catalogue_js(records))
    with open(os.path.join(plugin, "contents", "catalogue.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps({"plugin": PLUGIN_ID, "entries": records}, indent=1, sort_keys=True) + "\n")
    if fallbacks and render_images:
        gx = os.path.join(dest, GNOME_XML)
        os.makedirs(os.path.dirname(gx), exist_ok=True)
        with open(gx, "w", encoding="utf-8", newline="\n") as f:
            f.write(gnome_xml([rec for rec in records if os.path.isdir(os.path.join(fallback_root, FALLBACK_PREFIX + rec["id"], "contents"))]))
    return {"ok": True, "results": results, "records": records, "render": rendered}


def report(results, rendered=None, src=SOURCE):
    lines = ["## Live wallpaper check", ""]
    if not results:
        lines.append("No wallpaper submissions changed.")
        return "\n".join(lines) + "\n"
    perf = (rendered or {}).get("perf", {})
    lines += ["| Wallpaper | Result | Software frame time | Notes |", "|---|---|---|---|"]
    for r in results:
        name = r["manifest"]["name"] if r["manifest"] else r["folder"]
        ident = r["manifest"]["id"] if r["manifest"] else r["folder"]
        status = "fail" if r["errors"] else "pass"
        ms = f"{perf[ident]:.1f} ms" if ident in perf else "not measured"
        notes = "<br>".join(e.replace("|", "\\|") for e in r["errors"]) or "ok"
        lines.append(f"| {name} (`{os.path.relpath(r['dir'], src)}`) | {status} | {ms} | {notes} |")
    lines += ["", f"Frame time is measured at {PERF[0]}x{PERF[1]} on Mesa's software renderer; the budget is {PERF_BUDGET_MS:.0f} ms. "
              "A GPU draws the same frame in well under a millisecond."]
    return "\n".join(lines) + "\n"


def changed_dirs(paths, src=SOURCE):
    out = []
    for p in paths:
        rel = os.path.relpath(os.path.abspath(p), src).replace(os.sep, "/").split("/")
        if len(rel) >= 2 and rel[0] in KINDS:
            d = os.path.join(src, rel[0], rel[1])
            if d not in out:
                out.append(d)
    return out


def main(argv=None):
    ap = argparse.ArgumentParser(prog="wallpaper-catalogue", description="validate, build and package KwickOS live wallpapers")
    ap.add_argument("--src", default=SOURCE)
    sub = ap.add_subparsers(dest="cmd", required=True)
    v = sub.add_parser("validate", help="check manifests and shaders")
    v.add_argument("paths", nargs="*")
    v.add_argument("--changed", help="file with changed paths, one per line; validates only the submissions they touch")
    v.add_argument("--compile", action="store_true", help="also compile with qsb")
    v.add_argument("--render", metavar="DIR", help="also render previews and measure frame time into DIR")
    v.add_argument("--report", metavar="FILE", help="write a Markdown report")
    v.add_argument("--json", action="store_true")
    b = sub.add_parser("build", help="build the plugin catalogue into a root directory")
    b.add_argument("--dest", required=True)
    b.add_argument("--no-render", action="store_true")
    b.add_argument("--no-fallbacks", action="store_true")
    b.add_argument("--perf", action="store_true")
    b.add_argument("--keep-going", action="store_true", help="leave out broken submissions instead of failing")
    sub.add_parser("header", help="print the required shader header")
    a = ap.parse_args(argv)
    src = os.path.abspath(a.src)
    if a.cmd == "header":
        sys.stdout.write(HEADER)
        return 0
    if a.cmd == "build":
        res = build(os.path.abspath(a.dest), src, render_images=not a.no_render, fallbacks=not a.no_fallbacks, perf=a.perf, strict=not a.keep_going)
        for rec in res["records"]:
            print(f"{rec['id']}: {rec['name']}")
        if res.get("render") and res["render"].get("perf"):
            for k, ms in sorted(res["render"]["perf"].items()):
                print(f"perf {k}: {ms:.1f} ms")
        return 0 if res["ok"] else 1
    paths = list(a.paths)
    if a.changed:
        with open(a.changed, encoding="utf-8") as f:
            paths += changed_dirs([ln.strip() for ln in f if ln.strip()], src)
        paths = [p for p in paths if os.path.isdir(p)]
        if not paths:
            if a.report:
                with open(a.report, "w", encoding="utf-8") as f:
                    f.write(report([], None, src))
            print("no wallpaper submissions changed")
            return 0
    results = validate(paths or None, src)
    rendered = None
    if (a.compile or a.render) and not any(r["errors"] for r in results):
        qsb = find_tool(["qsb6", "qsb"], "KWICK_QSB")
        work = a.render or tempfile.mkdtemp(prefix="kwick-wp-")
        shaders = os.path.join(work, "shaders")
        os.makedirs(shaders, exist_ok=True)
        records = []
        for r in results:
            if not qsb:
                r["errors"].append("qsb not found: install qt6-shader-baker")
                continue
            ok, msg = compile_shader(qsb, os.path.join(r["dir"], "shader.frag"), os.path.join(shaders, r["manifest"]["id"] + ".frag.qsb"))
            if ok:
                records.append(entry_record(r))
            else:
                r["errors"].append("qsb: " + msg)
        if a.render and records:
            previews = os.path.join(work, "previews")
            os.makedirs(previews, exist_ok=True)
            rendered = render(records, shaders, previews, os.path.join(work, "fallbacks"), perf=True, fallbacks=False)
            if not rendered["ok"]:
                for r in results:
                    r["errors"].append("render: " + rendered.get("reason", "failed"))
            for ident, err in rendered["errors"].items():
                for r in results:
                    if r["manifest"] and r["manifest"]["id"] == ident:
                        r["errors"].append("render: " + err)
            for ident, ms in rendered["perf"].items():
                for r in results:
                    if r["manifest"] and r["manifest"]["id"] == ident and ms > PERF_BUDGET_MS:
                        r["errors"].append(f"perf: {ms:.1f} ms per frame, the budget is {PERF_BUDGET_MS:.0f} ms")
    if a.report:
        with open(a.report, "w", encoding="utf-8") as f:
            f.write(report(results, rendered, src))
    if a.json:
        print(json.dumps([{"dir": os.path.relpath(r["dir"], src), "errors": r["errors"], "id": r["manifest"]["id"] if r["manifest"] else None} for r in results], indent=1))
    else:
        for r in results:
            rel = os.path.relpath(r["dir"], src)
            print(("FAIL " if r["errors"] else "ok   ") + rel)
            for e in r["errors"]:
                print("     " + e)
    return 1 if any(r["errors"] for r in results) else 0


if __name__ == "__main__":
    sys.exit(main())
