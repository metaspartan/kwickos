import os
import re
import unittest

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))

BANNED = [
    r"macOS", r"Mac OS", r"\bOS X\b", r"\bTahoe\b", r"\bSonoma\b", r"\bSequoia\b",
    r"Windows ?1[01]\b", r"Windows (?:layout|style|Terminal|Hello|logo)", r"\b(?:like|on|as in) Windows\b",
    r"(?<!Kwick)(?:macOS|Windows|Mac)[- ](?:like|style)\b", r"\blike (?:macOS|Windows|a Mac)\b", r"\bKwickMac\b",
    r"(?i:liquid glass)", r"(?i:night shift)", r"\bSpotlight\b", r"Launchpad", r"Mission Control", r"\bFinder\b",
    r"Quick Look", r"AirDrop", r"Time Machine", r"Stage Manager", r"\bSiri\b", r"App Store", r"Activity Monitor",
    r"Control Cent(?:er|re)", r"Task Manager", r"Start [Mm]enu", r"(?<!Kwick )Snap Layouts", r"Task [Vv]iew", r"Windows Hello",
    r"\bAero\b", r"Copilot", r"Segoe", r"SF Pro", r"SF Mono", r"San Francisco", r"\bRetina\b", r"Magic (?:Mouse|Trackpad)",
    r"(?<![-\w])Fluent\b(?![.(\w])", r"KwickOS (?:macOS|Windows|Linux)\b", r"name: \"(?:Linux|Windows|macOS)\"",
    r"Photoshop", r"Force Quit", r"Cover Flow", r"\biOS\b", r"\biPadOS\b",
]
PATTERN = re.compile("|".join("(?:%s)" % b for b in BANNED))

ALLOW_LINES = (
    "LocalSend", "Darling", "darling", "Samba", "macOS clients", "Apple Silicon", "Asahi", "recoveryOS", "macOS firmware",
    "asahi", "Windows, macOS and Linux", "Campbell", "test(ua)",
    "Keywords=", "\"keywords\"", "keys: \"", "kwick-spotlight", "org.kwickos.spotlight",
    "STYLES = {", "class Fluent(", "widgetStyle=Kwick(",
    "echo \"Windows 11\"", "shows what is on it (Windows 11",
)

ALLOW_FILES = {
    "desktop/rootfs/etc/fonts/conf.d/45-kwick-aliases.conf",
    "desktop/rootfs/usr/local/share/plasma/plasmoids/org.kde.plasma.notifications/contents/ui/NotificationPopup.qml",
    "desktop/rootfs/usr/share/plasma/plasmoids/org.kwickos.menubar/contents/ui/LayoutManager.js",
    "docs/DARLING.md",
    "desktop/rootfs/usr/share/kwick/qml/fluent/qmldir",
}

TEXT_EXT = {".qml", ".js", ".json", ".desktop", ".theme", ".colorscheme", ".profile", ".colors", ".xml", ".md", ".html",
            ".css", ".conf", ".rc", ".sh", ".txt", ""}


def user_facing():
    for name in ("README.md",):
        yield name
    for top in ("site",):
        for f in sorted(os.listdir(os.path.join(REPO, top))):
            yield top + "/" + f
    for f in sorted(os.listdir(os.path.join(REPO, "docs"))):
        if f.endswith(".md"):
            yield "docs/" + f
    notes = os.path.join(REPO, "docs", "notes")
    if os.path.isdir(notes):
        for f in sorted(os.listdir(notes)):
            m = re.match(r"^(\d+)\.(\d+)\.(\d+)\.md$", f)
            if m and tuple(int(x) for x in m.groups()) >= (0, 7, 9):
                yield "docs/notes/" + f
    for top in ("desktop/rootfs", "rootfs"):
        for dirpath, dirs, files in os.walk(os.path.join(REPO, top)):
            dirs[:] = sorted(d for d in dirs if d not in ("vendor", "node_modules"))
            for f in sorted(files):
                if os.path.splitext(f)[1] in TEXT_EXT:
                    yield os.path.relpath(os.path.join(dirpath, f), REPO).replace(os.sep, "/")
    for dirpath, dirs, files in os.walk(os.path.join(REPO, "src")):
        dirs[:] = sorted(d for d in dirs if d not in ("vendor", "node_modules", "target"))
        for f in sorted(files):
            if f.endswith((".qml", ".desktop", ".metainfo.xml", ".appdata.xml")) or f == "metadata.json" or re.match(r"^settings.*\.go$", f) and not f.endswith("_test.go"):
                yield os.path.relpath(os.path.join(dirpath, f), REPO).replace(os.sep, "/")
    for f in sorted(os.listdir(os.path.join(REPO, "scripts"))):
        if f.startswith("mk") and f.endswith(".sh"):
            yield "scripts/" + f
    for f in ("desktop/gen-theme.py", "desktop/gen-wallpapers.py", "tools/icons/gen-icons.py", "tools/icons/gen-lookandfeel.py"):
        yield f


class TrademarkNames(unittest.TestCase):
    def test_no_apple_or_microsoft_names_in_user_facing_text(self):
        hits = []
        seen = 0
        for rel in user_facing():
            if rel in ALLOW_FILES:
                continue
            path = os.path.join(REPO, rel)
            if not os.path.isfile(path):
                continue
            try:
                with open(path, encoding="utf-8") as f:
                    lines = f.read().splitlines()
            except (UnicodeDecodeError, OSError):
                continue
            seen += 1
            for n, line in enumerate(lines, 1):
                m = PATTERN.search(line)
                if m and not any(a in line for a in ALLOW_LINES):
                    hits.append("%s:%d: %s" % (rel, n, m.group(0)))
        self.assertGreater(seen, 500)
        self.assertEqual(hits, [], "\n".join(hits))

    def test_layout_names_are_the_neutral_ones(self):
        for rel in ("desktop/rootfs/usr/share/kwick/settings/PageAppearance.qml", "desktop/rootfs/usr/share/kwick/installer/PLook.qml"):
            with open(os.path.join(REPO, rel), encoding="utf-8") as f:
                text = f.read()
            for name in ("Cupertino", "Redmond", "Helsinki"):
                self.assertIn('name: "%s"' % name, text, rel)


if __name__ == "__main__":
    unittest.main()
