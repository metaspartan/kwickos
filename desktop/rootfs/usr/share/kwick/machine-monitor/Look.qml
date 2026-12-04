pragma Singleton
import QtQuick
import QtCore

QtObject {
    id: look

    property string layout: "macos"
    property string systemLayout: "macos"
    property string style: ""
    onStyleChanged: apply(systemLayout, light ? "light" : "dark", null)
    property bool light: false
    property var colors: ({})
    property string seenColors: ""

    readonly property bool mac: layout === "macos"
    readonly property bool win: layout === "windows"
    readonly property bool gnu: layout === "linux"
    readonly property var scheme: colors[light ? "light" : "dark"] || ({})

    readonly property string sans: win ? "Selawik" : gnu ? "Ubuntu Sans" : "Inter"
    readonly property string display: win ? "Selawik" : gnu ? "Ubuntu Sans" : "Inter Display"
    readonly property string mono: win ? "Cascadia Code" : gnu ? "Ubuntu Sans Mono" : "JetBrains Mono"

    readonly property color systemAccent: scheme.accent || (light ? "#007aff" : "#0a84ff")
    readonly property color accent: win ? (light ? "#005fb8" : "#60cdff") : gnu ? "#3584e4" : systemAccent
    readonly property color accentText: win ? (light ? "#005fb8" : "#60cdff") : gnu ? (light ? "#1c71d8" : "#78aeed") : (scheme.text || (light ? Qt.darker(systemAccent, 1.08) : Qt.lighter(systemAccent, 1.12)))
    readonly property color fill: mac && scheme.fill ? scheme.fill : accent
    readonly property color onAccent: win && !light ? "#000000" : "#ffffff"
    readonly property color selection: mac ? (scheme.selected || fill) : win ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0.21, 0.52, 0.89, 0.16) : Qt.rgba(0.21, 0.52, 0.89, 0.3))
    readonly property color selectionText: mac ? (scheme.selectedtext || "#ffffff") : text

    readonly property color window: mac ? (light ? "#ffffff" : "#1e1e1e") : win ? (light ? "#f3f3f3" : "#202020") : (light ? "#fafafb" : "#222226")
    readonly property color toolbar: mac ? (light ? "#f6f6f6" : "#2c2c2e") : win ? window : (light ? "#ebebed" : "#2e2e32")
    readonly property color sidebar: mac ? (light ? "#ebebeb" : "#2b2b2b") : win ? window : (light ? "#ebebed" : "#2e2e32")
    readonly property color content: mac ? window : win ? (light ? "#f9f9f9" : "#272727") : (light ? "#fafafb" : "#222226")
    readonly property color contentStroke: win ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(0, 0, 0, 0.3)) : "transparent"
    readonly property color card: mac ? (light ? "#f5f5f7" : "#2c2c2e") : win ? (light ? "#ffffff" : "#2d2d2d") : (light ? "#ffffff" : "#353539")
    readonly property color cardHover: mac ? (light ? "#ececf0" : "#363638") : win ? (light ? "#f6f6f6" : "#323232") : (light ? "#f4f4f6" : "#3d3d41")
    readonly property color selected: mac ? (light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.1)) : win ? (light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.07)) : (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color cardStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.07)) : win ? (light ? Qt.rgba(0, 0, 0, 0.07) : Qt.rgba(0, 0, 0, 0.3)) : (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(0, 0, 0, 0.35))
    readonly property color field: mac ? (light ? "#e3e3e5" : "#3a3a3c") : win ? (light ? "#ffffff" : "#2d2d2d") : (light ? "#e6e6e8" : "#3a3a3e")
    readonly property color fieldStroke: win ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.08)) : "transparent"
    readonly property color popup: mac ? (light ? "#f6f6f6" : "#2e2e2e") : win ? (light ? "#f9f9f9" : "#2c2c2c") : (light ? "#ffffff" : "#36363a")
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.07)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.11)
    readonly property color stripe: mac ? (light ? "#f4f5f5" : "#262626") : "transparent"
    readonly property color line: mac ? (light ? "#e0e0e3" : "#3a3a3c") : win ? (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color track: mac ? (light ? "#e3e3e6" : "#3a3a3c") : win ? (light ? "#e5e5e5" : "#3b3b3b") : (light ? "#dedee2" : "#3f3f44")

    readonly property color text: mac ? (light ? "#1d1d1f" : "#f5f5f7") : win ? (light ? "#1b1b1b" : "#ffffff") : (light ? Qt.rgba(0, 0, 0.02, 0.8) : "#ffffff")
    readonly property color sub: mac ? (light ? "#6e6e73" : "#98989d") : win ? (light ? "#5d5d5d" : "#c5c5c5") : (light ? Qt.rgba(0, 0, 0.02, 0.55) : Qt.rgba(1, 1, 1, 0.6))
    readonly property color faint: mac ? (light ? "#a1a1a6" : "#6e6e73") : win ? (light ? "#8a8a8a" : "#9d9d9d") : (light ? Qt.rgba(0, 0, 0.02, 0.4) : Qt.rgba(1, 1, 1, 0.4))

    readonly property color good: light ? "#248a3d" : "#30d158"
    readonly property color warn: light ? "#c27c00" : "#ffd60a"
    readonly property color bad: light ? "#d70015" : "#ff453a"
    readonly property color badBg: light ? "#fde4e2" : "#41201d"
    readonly property color warnBg: light ? "#fff2df" : "#3a2a12"

    readonly property color chartBg: mac ? (light ? "#ffffff" : "#161616") : win ? (light ? "#ffffff" : "#1c1c1c") : (light ? "#ffffff" : "#1b1b1e")
    readonly property color chartGrid: mac ? (light ? Qt.rgba(0, 0, 0, 0.07) : Qt.rgba(1, 1, 1, 0.07)) : win ? (light ? "#e6eef6" : "#2a3440") : (light ? Qt.rgba(0, 0, 0, 0.07) : Qt.rgba(1, 1, 1, 0.08))
    readonly property color chartBorder: mac ? (light ? "#d1d1d6" : "#3a3a3c") : win ? (light ? "#b9cfe4" : "#3c4b5c") : (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.12))

    readonly property color cpuColor: win ? (light ? "#117dbb" : "#3a9ad9") : gnu ? "#3584e4" : (light ? "#007aff" : "#0a84ff")
    readonly property color sysColor: win ? (light ? "#0a4f7a" : "#7fc1ec") : gnu ? "#e66100" : (light ? "#ff3b30" : "#ff453a")
    readonly property color memColor: win ? (light ? "#8b12ae" : "#c06ad8") : gnu ? "#9141ac" : (light ? "#34c759" : "#30d158")
    readonly property color swapColor: win ? (light ? "#c47fd8" : "#a855c4") : gnu ? "#2ec27e" : (light ? "#ff9500" : "#ff9f0a")
    readonly property color diskColor: win ? (light ? "#4da60c" : "#6cc531") : gnu ? "#26a269" : (light ? "#007aff" : "#0a84ff")
    readonly property color diskWriteColor: win ? (light ? "#2b6b05" : "#a6e47a") : gnu ? "#c64600" : (light ? "#ff3b30" : "#ff453a")
    readonly property color netColor: win ? (light ? "#a74f01" : "#e0883a") : gnu ? "#3584e4" : (light ? "#007aff" : "#0a84ff")
    readonly property color netSendColor: win ? (light ? "#d78a3d" : "#f4b57a") : gnu ? "#e01b24" : (light ? "#ff3b30" : "#ff453a")
    readonly property color gpuColor: win ? (light ? "#0e6ab8" : "#4aa3f0") : gnu ? "#c061cb" : (light ? "#af52de" : "#bf5af2")
    readonly property color batteryColor: light ? "#28a745" : "#30d158"
    readonly property color energyColor: win ? (light ? "#1f8a70" : "#4cc2a0") : gnu ? "#2ec27e" : (light ? "#34c759" : "#30d158")
    readonly property var corePalette: gnu ? ["#3584e4", "#e66100", "#2ec27e", "#c061cb", "#f5c211", "#e01b24", "#1c71d8", "#986a44", "#63452c", "#26a269", "#813d9c", "#c64600"] : [cpuColor]

    readonly property int radius: mac ? 10 : win ? 8 : 12
    readonly property int controlRadius: mac ? 6 : win ? 4 : 6
    readonly property int body: win ? 14 : 13
    readonly property int small: win ? 12 : 11
    readonly property int titleSize: mac ? 15 : win ? 20 : 15
    readonly property int pageTitle: mac ? 22 : win ? 28 : 20

    function heat(f) {
        f = Math.max(0, Math.min(1, f))
        if (f < 0.005)
            return "transparent"
        return light ? Qt.rgba(1, 0.82 - f * 0.25, 0.3 - f * 0.25, 0.22 + f * 0.6) : Qt.rgba(0.62 + f * 0.25, 0.45 - f * 0.25, 0.08, 0.16 + f * 0.5)
    }

    function readCfg(name) {
        if (typeof Platform !== "undefined")
            return Platform.readConfig(name)
        const req = new XMLHttpRequest()
        req.open("GET", StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/" + name, false)
        try {
            req.send()
            return req.responseText
        } catch (e) {
            return ""
        }
    }

    function apply(l, appearance, c) {
        const known = ["macos", "windows", "linux"]
        systemLayout = known.indexOf(l) >= 0 ? l : "macos"
        const nl = known.indexOf(style) >= 0 ? style : systemLayout
        if (nl !== layout)
            layout = nl
        const lt = appearance === "light"
        if (lt !== light)
            light = lt
        if (c && typeof c === "object")
            colors = c
    }

    function reload() {
        const c = readCfg("colors.json")
        let parsed = null
        if (c !== seenColors) {
            seenColors = c
            try { parsed = JSON.parse(c) } catch (e) { parsed = null }
        }
        apply(readCfg("layout").trim(), readCfg("appearance").trim(), parsed)
    }

    property Connections configWatcher: Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onConfigChanged() { look.reload() }
    }

    Component.onCompleted: reload()
}
