pragma Singleton
import QtQuick
import QtCore

QtObject {
    id: look

    property bool light: false
    property var colors: ({})
    property string seenColors: ""

    readonly property bool dark: !light
    readonly property var scheme: colors[light ? "light" : "dark"] || ({})

    readonly property string sansFont: "Inter"
    readonly property string monoFont: "JetBrains Mono"

    readonly property color systemAccent: scheme.accent || (light ? "#ff9500" : "#ff9f0a")
    readonly property color accent: systemAccent
    readonly property color accentFill: scheme.fill || (light ? "#d97f00" : "#d28308")
    readonly property color accentText: scheme.text || (light ? "#9c5b00" : "#ff9f0a")
    readonly property color accentFg: "#ffffff"

    readonly property color window: light ? "#f5f5f7" : "#131316"
    readonly property color chrome: light ? "#ededf0" : "#18181b"
    readonly property color tabBar: light ? "#e5e5ea" : "#121215"
    readonly property color tabActive: light ? "#ffffff" : "#1e1e21"
    readonly property color tabInactive: "transparent"
    readonly property color tabHover: light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.06)

    readonly property color editorBg: light ? "#ffffff" : "#1e1e21"
    readonly property color gutterBg: light ? "#f7f7f9" : "#18181b"
    readonly property color gutterText: light ? "#8a8a92" : "#5e5e66"
    readonly property color gutterActive: light ? "#1d1d1f" : "#d8d8de"
    readonly property color currentLine: light ? Qt.rgba(accent.r, accent.g, accent.b, 0.06) : Qt.rgba(1, 1, 1, 0.045)
    readonly property color selection: Qt.rgba(accent.r, accent.g, accent.b, light ? 0.22 : 0.28)

    readonly property color card: light ? "#ffffff" : "#242428"
    readonly property color cardStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)
    readonly property color field: light ? "#ffffff" : "#26262a"
    readonly property color fieldStroke: light ? "#d1d1d6" : "#3a3a40"
    readonly property color popup: light ? "#ffffff" : "#232327"
    readonly property color popupStroke: light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.12)
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.055) : Qt.rgba(1, 1, 1, 0.08)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.10) : Qt.rgba(1, 1, 1, 0.13)
    readonly property color line: light ? "#dfe0e5" : "#2c2c31"

    readonly property color text: light ? "#1d1d1f" : "#ececf0"
    readonly property color sub: light ? "#636369" : "#98989f"
    readonly property color faint: light ? "#8e8e95" : "#6b6b72"

    readonly property color good: light ? "#15803d" : "#3fb950"
    readonly property color warn: light ? "#b45309" : "#f59e0b"
    readonly property color bad: light ? "#dc2626" : "#f85149"

    readonly property int radius: 10
    readonly property int controlRadius: 7
    readonly property int uiSize: 13
    readonly property int smallSize: 12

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

    function reload() {
        const lt = readCfg("appearance").trim() === "light"
        if (lt !== light)
            light = lt
        const c = readCfg("colors.json")
        if (c !== seenColors) {
            seenColors = c
            try {
                const parsed = JSON.parse(c)
                if (parsed && typeof parsed === "object")
                    colors = parsed
            } catch (e) {
            }
        }
    }

    property Connections configWatcher: Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onConfigChanged() { look.reload() }
    }

    Component.onCompleted: reload()
}
