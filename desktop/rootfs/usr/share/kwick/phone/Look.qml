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
    readonly property color accentSoft: Qt.rgba(accent.r, accent.g, accent.b, light ? 0.12 : 0.18)
    readonly property color accentFg: "#ffffff"

    readonly property color window: light ? "#f5f5f7" : "#111113"
    readonly property color surface: light ? "#ffffff" : "#18181b"
    readonly property color surfaceAlt: light ? "#f7f7f9" : "#202024"
    readonly property color card: light ? "#ffffff" : "#1e1e21"
    readonly property color cardStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)
    readonly property color navBar: light ? "#f8f8fa" : "#151518"
    readonly property color navStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)

    readonly property color dialKey: light ? Qt.rgba(0, 0, 0, 0.055) : Qt.rgba(1, 1, 1, 0.085)
    readonly property color dialKeyHover: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.13)
    readonly property color dialKeyPressed: light ? Qt.rgba(0, 0, 0, 0.15) : Qt.rgba(1, 1, 1, 0.22)
    readonly property color dialKeyStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.10)

    readonly property color field: light ? "#ececef" : "#26262a"
    readonly property color fieldStroke: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.10)
    readonly property color chipBg: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.14)
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.045) : Qt.rgba(1, 1, 1, 0.065)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.11)
    readonly property color line: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)

    readonly property color text: light ? "#1d1d1f" : "#f5f5f7"
    readonly property color sub: light ? "#636369" : "#98989f"
    readonly property color faint: light ? "#8e8e95" : "#6b6b72"

    readonly property color callGreen: "#26c95c"
    readonly property color callGreenPressed: "#1ba84a"
    readonly property color endRed: "#ff453a"
    readonly property color endRedPressed: "#d93025"
    readonly property color missedRed: "#ff453a"
    readonly property color good: light ? "#15803d" : "#30d158"
    readonly property color goodSoft: Qt.rgba(good.r, good.g, good.b, light ? 0.14 : 0.18)
    readonly property color warn: light ? "#b45309" : "#ff9f0a"

    readonly property color bubbleOut: accentFill
    readonly property color bubbleOutText: "#ffffff"
    readonly property color bubbleIn: light ? "#e8e8ed" : "#27272b"
    readonly property color bubbleInText: light ? "#1d1d1f" : "#f2f2f5"

    readonly property color callTop: "#222226"
    readonly property color callMid: "#161619"
    readonly property color callBot: "#0b0b0d"
    readonly property color callBtn: Qt.rgba(1, 1, 1, 0.12)
    readonly property color callBtnActive: "#ffffff"

    readonly property int radius: 14
    readonly property int cardRadius: 16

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
