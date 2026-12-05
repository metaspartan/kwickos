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

    readonly property color systemAccent: scheme.accent || (light ? "#1f6feb" : "#2f8cff")
    readonly property color accent: systemAccent
    readonly property color accentSoft: light ? Qt.rgba(0.12, 0.44, 0.92, 0.12) : Qt.rgba(0.18, 0.55, 1.0, 0.20)
    readonly property color accentFg: "#ffffff"

    readonly property color window: light ? "#f2f4f8" : "#0e1116"
    readonly property color surface: light ? "#ffffff" : "#161a22"
    readonly property color surfaceAlt: light ? "#f7f9fc" : "#1c212b"
    readonly property color card: light ? "#ffffff" : "#1a1f29"
    readonly property color cardStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)
    readonly property color navBar: light ? "#f8f9fc" : "#13171f"
    readonly property color navStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)

    readonly property color dialKey: light ? Qt.rgba(0, 0, 0, 0.055) : Qt.rgba(1, 1, 1, 0.085)
    readonly property color dialKeyHover: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.13)
    readonly property color dialKeyPressed: light ? Qt.rgba(0, 0, 0, 0.15) : Qt.rgba(1, 1, 1, 0.22)
    readonly property color dialKeyStroke: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.11)

    readonly property color field: light ? "#ebeff5" : "#212733"
    readonly property color fieldStroke: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.10)
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.045) : Qt.rgba(1, 1, 1, 0.065)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.11)
    readonly property color line: light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)

    readonly property color text: light ? "#151921" : "#f2f5fa"
    readonly property color sub: light ? "#596375" : "#97a1b3"
    readonly property color faint: light ? "#8a94a6" : "#677185"

    readonly property color callGreen: "#26c95c"
    readonly property color callGreenPressed: "#1ba84a"
    readonly property color endRed: "#ff453a"
    readonly property color endRedPressed: "#d93025"
    readonly property color missedRed: "#ff453a"
    readonly property color good: light ? "#15803d" : "#30d158"
    readonly property color warn: light ? "#b45309" : "#ff9f0a"

    readonly property color bubbleOut: light ? "#1f6feb" : "#257cff"
    readonly property color bubbleOutText: "#ffffff"
    readonly property color bubbleIn: light ? "#e6eaf2" : "#252b37"
    readonly property color bubbleInText: light ? "#151921" : "#eef2f8"

    readonly property color callTop: "#11222e"
    readonly property color callMid: "#0d1622"
    readonly property color callBot: "#080b12"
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
