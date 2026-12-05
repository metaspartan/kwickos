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

    readonly property color systemAccent: scheme.accent || (light ? "#2563eb" : "#3b82f6")
    readonly property color accent: systemAccent
    readonly property color accentText: scheme.text || (light ? "#1d4ed8" : "#60a5fa")
    readonly property color accentFg: "#ffffff"

    readonly property color window: light ? "#f3f4f6" : "#14161a"
    readonly property color chrome: light ? "#eef0f4" : "#181a20"
    readonly property color tabBar: light ? "#e6e8ee" : "#13151a"
    readonly property color tabActive: light ? "#ffffff" : "#1e2027"
    readonly property color tabInactive: "transparent"
    readonly property color tabHover: light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.06)

    readonly property color editorBg: light ? "#ffffff" : "#1e2027"
    readonly property color gutterBg: light ? "#f7f8fa" : "#191b22"
    readonly property color gutterText: light ? "#8a919e" : "#5c6370"
    readonly property color gutterActive: light ? "#1f2328" : "#d8dee9"
    readonly property color currentLine: light ? Qt.rgba(0.15, 0.39, 0.92, 0.06) : Qt.rgba(1, 1, 1, 0.045)
    readonly property color selection: light ? Qt.rgba(0.15, 0.39, 0.92, 0.22) : Qt.rgba(0.38, 0.65, 0.98, 0.30)

    readonly property color card: light ? "#ffffff" : "#252832"
    readonly property color cardStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)
    readonly property color field: light ? "#ffffff" : "#262933"
    readonly property color fieldStroke: light ? "#d1d5db" : "#383d4a"
    readonly property color popup: light ? "#ffffff" : "#242731"
    readonly property color popupStroke: light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.12)
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.055) : Qt.rgba(1, 1, 1, 0.08)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.10) : Qt.rgba(1, 1, 1, 0.13)
    readonly property color line: light ? "#dfe2e8" : "#2c303a"

    readonly property color text: light ? "#1d2026" : "#e6eaf2"
    readonly property color sub: light ? "#5c6473" : "#9aa2b1"
    readonly property color faint: light ? "#8e96a4" : "#676f7e"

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
