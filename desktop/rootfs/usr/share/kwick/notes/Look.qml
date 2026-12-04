pragma Singleton
import QtQuick
import QtCore

QtObject {
    id: look

    property string layout: "macos"
    property bool light: false
    property color systemAccent: "#0a84ff"
    property string systemAccentText: ""
    property string fontName: ""
    property string monoName: ""

    readonly property bool mac: layout === "macos"
    readonly property bool win: layout === "windows"
    readonly property bool gnu: layout === "linux"

    readonly property string sans: fontName !== "" ? fontName : win ? "Selawik" : gnu ? "Ubuntu Sans" : "Inter"
    readonly property string display: win ? sans : gnu ? sans : "Inter Display"
    readonly property string mono: monoName !== "" ? monoName : win ? "Cascadia Code" : gnu ? "Ubuntu Sans Mono" : "JetBrains Mono"

    readonly property color notesYellow: light ? "#e5a800" : "#ffd60a"
    readonly property color accent: mac ? notesYellow : win ? (light ? "#005fb8" : "#60cdff") : "#3584e4"
    readonly property color accentText: mac ? (light ? "#b07f00" : "#ffd60a") : win ? (light ? "#005fb8" : "#60cdff") : (light ? "#1c71d8" : "#78aeed")
    readonly property color onAccent: win && !light ? "#000000" : mac ? "#1d1d1f" : "#ffffff"
    readonly property color checkFill: mac ? (light ? "#f2b400" : "#ffd60a") : accent
    readonly property color checkMark: mac ? (light ? "#ffffff" : "#1d1d1f") : onAccent

    readonly property color window: mac ? (light ? "#ffffff" : "#1e1e1e") : win ? (light ? "#f3f3f3" : "#202020") : (light ? "#fafafb" : "#222226")
    readonly property color sidebar: mac ? (light ? "#e9e8ea" : "#2a2a2c") : win ? window : (light ? "#ebebed" : "#2e2e32")
    readonly property color listBg: mac ? (light ? "#ffffff" : "#1e1e1e") : win ? window : (light ? "#f4f4f5" : "#28282c")
    readonly property color editorBg: mac ? (light ? "#ffffff" : "#1e1e1e") : win ? (light ? "#fbfbfb" : "#272727") : (light ? "#ffffff" : "#1e1e20")
    readonly property color editorStroke: win ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(0, 0, 0, 0.25)) : "transparent"
    readonly property color header: mac ? editorBg : win ? window : (light ? "#ebebed" : "#2e2e32")
    readonly property color headerStroke: mac ? (light ? "#e3e3e5" : "#000000") : gnu ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(0, 0, 0, 0.36)) : "transparent"
    readonly property color card: mac ? (light ? "#f5f5f7" : "#2c2c2e") : win ? (light ? "#ffffff" : "#2d2d2d") : (light ? "#ffffff" : "#353539")
    readonly property color cardStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.06)) : win ? (light ? Qt.rgba(0, 0, 0, 0.07) : Qt.rgba(0, 0, 0, 0.3)) : (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(0, 0, 0, 0.35))
    readonly property color field: mac ? (light ? "#e3e3e5" : "#3a3a3c") : win ? (light ? "#ffffff" : "#2d2d2d") : (light ? "#e6e6e8" : "#3a3a3e")
    readonly property color fieldStroke: win ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.08)) : "transparent"
    readonly property color popup: mac ? (light ? "#f6f6f6" : "#2e2e2e") : win ? (light ? "#f9f9f9" : "#2c2c2c") : (light ? "#ffffff" : "#36363a")
    readonly property color popupStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.12)) : win ? (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(0, 0, 0, 0.4))
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.07)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.11)
    readonly property color selected: mac ? (light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.1)) : win ? (light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.07)) : (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color rowActive: mac ? (light ? "#fbd955" : "#7a6420") : win ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0.21, 0.52, 0.89, 0.16) : Qt.rgba(0.21, 0.52, 0.89, 0.3))
    readonly property color rowActiveText: mac ? (light ? "#1d1d1f" : "#ffffff") : text
    readonly property color rowActiveSub: mac ? (light ? Qt.rgba(0, 0, 0, 0.62) : Qt.rgba(1, 1, 1, 0.72)) : sub
    readonly property color rowIdle: mac ? (light ? "#e4e4e6" : "#3a3a3c") : selected
    readonly property color line: mac ? (light ? "#e5e5e7" : "#323234") : win ? (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color selection: mac ? (light ? Qt.rgba(1, 0.8, 0, 0.38) : Qt.rgba(1, 0.84, 0.04, 0.32)) : Qt.rgba(accent.r, accent.g, accent.b, light ? 0.28 : 0.4)

    readonly property color text: mac ? (light ? "#1d1d1f" : "#f5f5f7") : win ? (light ? "#1b1b1b" : "#ffffff") : (light ? Qt.rgba(0, 0, 0.02, 0.8) : "#ffffff")
    readonly property color body: mac ? (light ? "#1d1d1f" : "#e9e9eb") : text
    readonly property color sub: mac ? (light ? "#6e6e73" : "#98989d") : win ? (light ? "#5d5d5d" : "#c5c5c5") : (light ? Qt.rgba(0, 0, 0.02, 0.55) : Qt.rgba(1, 1, 1, 0.6))
    readonly property color faint: mac ? (light ? "#a1a1a6" : "#6e6e73") : win ? (light ? "#8a8a8a" : "#9d9d9d") : (light ? Qt.rgba(0, 0, 0.02, 0.4) : Qt.rgba(1, 1, 1, 0.4))
    readonly property color glyph: mac ? (light ? "#6e6e73" : "#a1a1a6") : text
    readonly property color folderGlyph: mac ? accentText : win ? text : sub
    readonly property color code: mac ? (light ? "#f4f4f6" : "#2a2a2d") : win ? (light ? "#f1f1f1" : "#2f2f2f") : (light ? "#f0f0f2" : "#2b2b2f")
    readonly property color codeStroke: light ? Qt.rgba(0, 0, 0, 0.07) : Qt.rgba(1, 1, 1, 0.07)
    readonly property color inlineCode: light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.09)
    readonly property color link: mac ? (light ? "#c48a00" : "#ffd60a") : accentText
    readonly property color uncheck: mac ? (light ? "#c7c7cc" : "#5a5a5e") : win ? (light ? "#8a8a8a" : "#9d9d9d") : (light ? Qt.rgba(0, 0, 0, 0.35) : Qt.rgba(1, 1, 1, 0.4))
    readonly property color bad: light ? "#d70015" : "#ff453a"
    readonly property color good: light ? "#248a3d" : "#30d158"
    readonly property color banner: mac ? (light ? "#fff6d6" : "#3a3218") : win ? (light ? "#fff4ce" : "#433519") : (light ? "#fdf2d0" : "#3d3418")

    readonly property int radius: mac ? 10 : win ? 8 : 12
    readonly property int controlRadius: mac ? 6 : win ? 4 : 6
    readonly property int bodySize: win ? 15 : mac ? 15 : 15
    readonly property int uiSize: win ? 14 : 13
    readonly property int small: win ? 12 : 12
    readonly property int sidebarWidth: mac ? 210 : win ? 240 : 230
    readonly property int listWidth: mac ? 290 : win ? 320 : 320
    readonly property int headerHeight: mac ? 52 : win ? 52 : 47

    function readCfg(name) {
        if (typeof Platform !== "undefined")
            return Platform.readConfig(name).trim()
        const req = new XMLHttpRequest()
        req.open("GET", StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/" + name, false)
        try {
            req.send()
            return req.responseText.trim()
        } catch (e) {
            return ""
        }
    }

    function reload() {
        const l = readCfg("layout")
        const nl = ["macos", "windows", "linux"].indexOf(l) >= 0 ? l : "macos"
        if (nl !== layout)
            layout = nl
        const lt = readCfg("appearance") === "light"
        if (lt !== light)
            light = lt
    }

    function apply(j) {
        if (!j)
            return
        if (["macos", "windows", "linux"].indexOf(j.layout) >= 0)
            layout = j.layout
        light = j.appearance === "light"
        if (j.accent)
            systemAccent = j.accent
        if (j.accentText)
            systemAccentText = j.accentText
        if (j.font)
            fontName = j.font
        if (j.mono)
            monoName = j.mono
    }

    property Connections configWatcher: Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onConfigChanged() { look.reload() }
    }

    Component.onCompleted: reload()
}
