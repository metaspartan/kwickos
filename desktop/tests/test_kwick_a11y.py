import json
import os
import re
import subprocess
import unittest

from devstubs import LOGGER, ROOT, Base

SHADERS = os.path.join(ROOT, "usr", "share", "kwick", "a11y")
FONT = "Inter,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"


class A11yTest(Base):
    script = "kwick-a11y"

    def setUp(self):
        super().setUp()
        self.env["KWICK_A11Y_SHADERS"] = SHADERS

    def status(self):
        return json.loads(self.run_tool("status", "--json").stdout)

    def put_k(self, file, group, key, value):
        self.run_tool("--file", file, "--group", group, "--key", key, value, script=os.path.join(self.bin, "kwriteconfig6"))

    def set_k(self, file, group, key, value):
        d = os.path.join(self.store, "kcfg", file, group)
        os.makedirs(d, exist_ok=True)
        with open(os.path.join(d, key), "w") as f:
            f.write(value)

    def test_kde_color_filters(self):
        self.session("kde")
        self.run_tool("filter", "deuteranopia")
        self.assertEqual(self.kcfg("kwinrc", "Effect-colorblindnesscorrection", "Mode"), "1")
        self.assertEqual(self.kcfg("kwinrc", "Plugins", "colorblindnesscorrectionEnabled"), "true")
        self.assertIn("loadEffect colorblindnesscorrection", self.calls())
        self.assertIn("reconfigureEffect colorblindnesscorrection", self.calls())
        self.run_tool("filter", "invert")
        self.assertEqual(self.kcfg("kwinrc", "Plugins", "colorblindnesscorrectionEnabled"), "false")
        self.assertEqual(self.kcfg("kwinrc", "Plugins", "invertEnabled"), "true")
        self.assertEqual(self.calls().count("invokeShortcut Invert"), 1)
        self.run_tool("apply")
        self.assertEqual(self.calls().count("invokeShortcut Invert"), 1)
        self.run_tool("filter", "none")
        self.assertEqual(self.calls().count("invokeShortcut Invert"), 2)
        p = self.run_tool("filter", "grayscale", check=False)
        self.assertNotEqual(p.returncode, 0)
        self.assertIn("not available", p.stderr)
        self.assertEqual(self.status()["filter"], "none")

    def test_kde_reduce_motion_restores_the_effects_speed(self):
        self.session("kde")
        self.set_k("kdeglobals", "KDE", "AnimationDurationFactor", "0.8")
        self.run_tool("motion", "reduced")
        self.assertEqual(self.kcfg("kdeglobals", "KDE", "AnimationDurationFactor"), "0")
        self.run_tool("pointer", "large")
        self.assertEqual(self.kcfg("kdeglobals", "KDE", "AnimationDurationFactor"), "0")
        self.run_tool("motion", "full")
        self.assertEqual(self.kcfg("kdeglobals", "KDE", "AnimationDurationFactor"), "0.8")
        self.set_k("kdeglobals", "KDE", "AnimationDurationFactor", "0")
        self.run_tool("text", "large")
        self.assertEqual(self.kcfg("kdeglobals", "KDE", "AnimationDurationFactor"), "0")

    def test_kde_text_size_follows_layout_fonts(self):
        self.session("kde")
        self.set_k("kdeglobals", "General", "font", FONT)
        self.set_k("kdeglobals", "WM", "activeFont", "Inter,10,-1,5,600,0,0,0,0,0,0,0,0,0,0,1")
        self.run_tool("text", "larger")
        self.assertEqual(self.kcfg("kdeglobals", "General", "font"), FONT.replace(",10,", ",13,", 1))
        self.assertEqual(self.kcfg("kdeglobals", "WM", "activeFont").split(",")[1], "13")
        self.run_tool("apply")
        self.assertEqual(self.kcfg("kdeglobals", "General", "font"), FONT.replace(",10,", ",13,", 1))
        self.set_k("kdeglobals", "General", "font", "Selawik,9,-1,5,400,0,0,0,0,0,0,0,0,0,0,1")
        self.run_tool("apply")
        self.assertEqual(self.kcfg("kdeglobals", "General", "font").split(",")[:2], ["Selawik", "11.7"])
        self.run_tool("text", "default")
        self.assertEqual(self.kcfg("kdeglobals", "General", "font").split(",")[:2], ["Selawik", "9"])
        self.assertNotIn("font_General_font_base", self.conf("a11y"))

    def test_kde_pointer_sticky_and_zoom(self):
        self.session("kde")
        self.run_tool("pointer", "large")
        self.assertEqual(self.kcfg("kcminputrc", "Mouse", "cursorSize"), "36")
        self.run_tool("pointer", "default")
        self.assertIsNone(self.kcfg("kcminputrc", "Mouse", "cursorSize"))
        self.run_tool("sticky", "on")
        self.assertEqual(self.kcfg("kaccessrc", "Keyboard", "StickyKeys"), "true")
        self.assertTrue(self.status()["zoom"])
        self.run_tool("zoom", "off")
        self.assertEqual(self.kcfg("kwinrc", "Plugins", "zoomEnabled"), "false")
        self.assertIn("unloadEffect zoom", self.calls())
        self.run_tool("zoom", "in")
        self.assertIn("invokeShortcut view_zoom_in", self.calls())

    def test_gnome(self):
        self.session("gnome")
        mag = "org.gnome.desktop.a11y.magnifier"
        self.run_tool("filter", "grayscale")
        self.assertEqual(self.gs(mag, "color-saturation"), "0.0")
        self.assertEqual(self.gs(mag, "mag-factor"), "1.0")
        self.assertEqual(self.gs("org.gnome.desktop.a11y.applications", "screen-magnifier-enabled"), "true")
        self.run_tool("filter", "invert")
        self.assertEqual(self.gs(mag, "invert-lightness"), "true")
        self.assertEqual(self.gs(mag, "color-saturation"), "1.0")
        self.run_tool("filter", "none")
        self.assertEqual(self.gs("org.gnome.desktop.a11y.applications", "screen-magnifier-enabled"), "false")
        self.assertNotEqual(self.run_tool("filter", "protanopia", check=False).returncode, 0)
        self.run_tool("motion", "reduced")
        self.assertEqual(self.gs("org.gnome.desktop.interface", "enable-animations"), "false")
        self.run_tool("motion", "full")
        self.assertEqual(self.gs("org.gnome.desktop.interface", "enable-animations"), "true")
        self.run_tool("text", "large")
        self.assertEqual(self.gs("org.gnome.desktop.interface", "text-scaling-factor"), "1.15")
        self.run_tool("pointer", "largest")
        self.assertEqual(self.gs("org.gnome.desktop.interface", "cursor-size"), "64")
        self.run_tool("zoom", "off")
        self.assertEqual(self.gs("org.gnome.settings-daemon.plugins.media-keys", "magnifier"), "[]")
        self.run_tool("zoom", "on")
        self.assertIsNone(self.gs("org.gnome.settings-daemon.plugins.media-keys", "magnifier"))
        self.run_tool("sticky", "on")
        self.assertEqual(self.gs("org.gnome.desktop.a11y.keyboard", "stickykeys-enable"), "true")

    def test_gnome_reduce_motion_keeps_animations_off_when_they_were_off(self):
        self.session("gnome")
        self.env["KWICK_TEST_GS_DEFAULT"] = "false"
        self.run_tool("motion", "reduced")
        self.run_tool("motion", "full")
        self.assertEqual(self.gs("org.gnome.desktop.interface", "enable-animations"), "false")

    def test_hyprland_writes_its_include(self):
        self.session("hyprland")
        self.assertFalse(self.status()["zoom"])
        self.run_tool("filter", "tritanopia")
        self.run_tool("motion", "reduced")
        self.run_tool("pointer", "larger")
        self.run_tool("zoom", "on")
        with open(os.path.join(self.home, ".config", "hypr", "kwick-a11y.conf")) as f:
            conf = f.read()
        self.assertIn("screen_shader = %s/tritanopia.frag" % SHADERS, conf)
        self.assertIn("animations {\n  enabled = false\n}", conf)
        self.assertIn("env = XCURSOR_SIZE,48", conf)
        self.assertIn("bind = SUPER ALT, equal, exec, kwick-a11y zoom in", conf)
        self.assertIn("hyprctl reload", self.calls())
        self.assertIn("hyprctl setcursor breeze_cursors 48", self.calls())
        self.run_tool("zoom", "in")
        self.assertIn("hyprctl keyword cursor:zoom_factor 1.50", self.calls())
        self.run_tool("filter", "none")
        self.run_tool("motion", "full")
        self.run_tool("pointer", "default")
        self.run_tool("zoom", "off")
        with open(os.path.join(self.home, ".config", "hypr", "kwick-a11y.conf")) as f:
            self.assertEqual(f.read(), "")

    def test_sway_supports_pointer_and_text_only(self):
        self.session("sway")
        self.run_tool("pointer", "largest")
        with open(os.path.join(self.home, ".config", "sway", "kwick-a11y.conf")) as f:
            self.assertEqual(f.read(), "seat * xcursor_theme breeze_cursors 64\n")
        self.assertIn("swaymsg seat * xcursor_theme breeze_cursors 64", self.calls())
        for args in (("zoom", "on"), ("filter", "invert"), ("sticky", "on")):
            self.assertNotEqual(self.run_tool(*args, check=False).returncode, 0, args)
        s = self.status()
        self.assertEqual(s["supported"]["filters"], ["none"])
        self.assertFalse(s["supported"]["zoom"])
        self.assertFalse(s["supported"]["sticky_keys"])
        self.assertTrue(s["supported"]["text"])

    def test_status_json_and_validation(self):
        self.session("kde")
        s = self.status()
        self.assertEqual(s["filter"], "none")
        self.assertEqual(s["text_percent"], 100)
        self.assertEqual(s["pointer_px"], 28)
        self.assertEqual(s["supported"]["filters"], ["none", "invert", "protanopia", "deuteranopia", "tritanopia"])
        for args in (("filter", "sepia"), ("text", "200"), ("pointer", "huge"), ("motion", "slow"), ("zoom", "maybe")):
            self.assertNotEqual(self.run_tool(*args, check=False).returncode, 0, args)
        self.run_tool("text", "130")
        self.assertEqual(self.status()["text"], "larger")

    def test_shaders(self):
        for name in ("grayscale", "invert", "protanopia", "deuteranopia", "tritanopia"):
            with open(os.path.join(SHADERS, name + ".frag")) as f:
                src = f.read()
            self.assertTrue(src.startswith("#version 300 es\n"), name)
            self.assertIn("uniform sampler2D tex;", src)
            self.assertIn("in vec2 v_texcoord;", src)
            self.assertRegex(src, r"fragColor = vec4\(.*c\.a\);")
            self.assertEqual(src.count("{"), src.count("}"))

    def test_daltonize_matrices_are_inverse_and_keep_grey(self):
        def rows(src, var):
            body = re.search(r"return vec3\((dot\(%s, .*?)\);\n" % var, src).group(1)
            return [[float(x) for x in m.split(",")] for m in re.findall(r"vec3\(([^()]*)\)", body)]

        def mul(m, v):
            return [sum(a * b for a, b in zip(r, v)) for r in m]

        for name in ("protanopia", "deuteranopia", "tritanopia"):
            with open(os.path.join(SHADERS, name + ".frag")) as f:
                src = f.read()
            lms, rgb = rows(src, "c"), rows(src, "l")
            for v in ([1, 0, 0], [0, 1, 0], [0, 0, 1], [0.3, 0.6, 0.9]):
                back = mul(rgb, mul(lms, v))
                for a, b in zip(back, v):
                    self.assertAlmostEqual(a, b, places=3)
            sim = re.search(r"vec3 sim = toRgb\((vec3\(.*\))\);", src).group(1)
            expr = sim.replace("vec3", "").replace("lms.r", "L").replace("lms.g", "M").replace("lms.b", "S")
            for grey in (0.2, 0.5, 1.0):
                L, M, S = mul(lms, [grey] * 3)
                out = mul(rgb, list(eval(expr, {}, {"L": L, "M": M, "S": S})))
                for x in out:
                    self.assertAlmostEqual(x, grey, delta=0.02, msg=name)


class EffectsReduceMotionTest(Base):
    def test_effects_preset_keeps_reduced_motion(self):
        self.session("kde")
        cfg = os.path.join(self.home, ".config", "kwick")
        os.makedirs(cfg)
        with open(os.path.join(cfg, "a11y"), "w") as f:
            f.write("motion=reduced\n")
        for name in ("kbuildsycoca6", "kquitapp6", "kstart", "plasmashell", "systemctl", "dbus-send", "gdbus"):
            self.stub(name, LOGGER % (name, ""))
        self.run_tool("fluid", script="kwick-effects", check=False)
        self.assertEqual(self.kcfg("kdeglobals", "KDE", "AnimationDurationFactor"), "0")
        self.assertEqual(self.conf("a11y").get("motion_factor"), "0.8")


class SessionSettingsTest(Base):
    def setUp(self):
        super().setUp()
        for name in ("kwick-night", "kwick-a11y", "kwick-focus"):
            self.stub(name, LOGGER % (name, ""))
        self.cfg = os.path.join(self.home, ".config", "kwick")
        os.makedirs(self.cfg)

    def write(self, name, text):
        with open(os.path.join(self.cfg, name), "w") as f:
            f.write(text)

    def start(self, *args):
        p = subprocess.run(["sh", os.path.join(ROOT, "usr", "lib", "kwick", "session-settings")] + list(args), env=self.env, capture_output=True, text=True, timeout=30)
        self.assertEqual(p.returncode, 0, p.stderr)

    def test_nothing_configured_runs_nothing(self):
        self.session("kde")
        self.start()
        self.session("hyprland")
        self.start("hyprland")
        self.assertEqual(self.calls(), "")

    def test_tiling_starts_night_shift_and_accessibility(self):
        self.write("night", "schedule=sunset\n")
        self.write("a11y", "filter=grayscale\n")
        self.start("sway")
        self.assertIn("kwick-night session", self.calls())
        self.assertIn("kwick-a11y session", self.calls())
        self.assertNotIn("kwick-focus", self.calls())

    def test_focus_schedule_and_kde_invert(self):
        self.session("kde")
        self.write("focus", "schedule=on\nfrom=22:00\n")
        self.write("a11y", "filter=invert\n")
        self.write("night", "schedule=always\n")
        self.start()
        self.assertIn("kwick-a11y session", self.calls())
        self.assertIn("kwick-focus session", self.calls())
        self.assertNotIn("kwick-night", self.calls())


if __name__ == "__main__":
    unittest.main()
