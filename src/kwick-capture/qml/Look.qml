import QtQuick
import KwickCapture

QtObject {
    readonly property string layout: Capture.layout
    readonly property bool mac: layout === "macos"
    readonly property bool win: layout === "windows"
    readonly property bool gnu: layout === "linux"
    readonly property bool light: !Capture.dark
    readonly property bool efficient: Capture.efficient
    readonly property bool reduceMotion: Capture.reduceMotion
    readonly property bool touch: Capture.touchMode

    readonly property string sans: win ? "Selawik" : gnu ? "Ubuntu Sans" : "Inter"
    readonly property string mono: win ? "Cascadia Code" : gnu ? "Ubuntu Sans Mono" : "JetBrains Mono"

    readonly property color accent: Capture.accent
    readonly property color accentText: win ? (light ? Qt.darker(accent, 1.25) : Qt.lighter(accent, 1.35)) : (light ? Qt.darker(accent, 1.12) : Qt.lighter(accent, 1.12))
    readonly property color accentInk: "#ffffff"

    readonly property color window: mac ? (light ? "#ececec" : "#1e1e1e") : win ? (light ? "#f3f3f3" : "#202020") : (light ? "#fafafb" : "#222226")
    readonly property color sidebar: mac ? (light ? "#e3e3e5" : "#2a2a2c") : win ? window : (light ? "#ebebed" : "#2e2e32")
    readonly property color content: mac ? (light ? "#f5f5f7" : "#1e1e1e") : win ? (light ? "#f9f9f9" : "#272727") : (light ? "#fafafb" : "#242428")
    readonly property color header: mac ? content : win ? (light ? "#f3f3f3" : "#202020") : (light ? "#ebebed" : "#2e2e32")
    readonly property color card: mac ? (light ? "#ffffff" : "#2c2c2e") : win ? (light ? "#ffffff" : "#2d2d2d") : (light ? "#ffffff" : "#353539")
    readonly property color cardStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.07)) : win ? (light ? Qt.rgba(0, 0, 0, 0.07) : Qt.rgba(0, 0, 0, 0.3)) : (light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(0, 0, 0, 0.35))
    readonly property color field: mac ? (light ? "#ffffff" : "#3a3a3c") : win ? (light ? "#ffffff" : "#2d2d2d") : (light ? "#e6e6e8" : "#3a3a3e")
    readonly property color fieldStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.14) : Qt.rgba(1, 1, 1, 0.1)) : win ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.08)) : "transparent"
    readonly property color control: mac ? (light ? "#ffffff" : "#58585a") : win ? (light ? "#fbfbfb" : "#373737") : (light ? "#e4e4e7" : "#434347")
    readonly property color controlStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.08)) : win ? (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.07)) : "transparent"
    readonly property color popup: mac ? (light ? "#f6f6f6" : "#2e2e2e") : win ? (light ? "#f9f9f9" : "#2c2c2c") : (light ? "#ffffff" : "#36363a")
    readonly property color popupStroke: mac ? (light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.12)) : win ? (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(0, 0, 0, 0.4))
    readonly property color hover: light ? Qt.rgba(0, 0, 0, 0.05) : Qt.rgba(1, 1, 1, 0.07)
    readonly property color pressed: light ? Qt.rgba(0, 0, 0, 0.09) : Qt.rgba(1, 1, 1, 0.11)
    readonly property color selected: mac ? Qt.rgba(accent.r, accent.g, accent.b, light ? 0.18 : 0.32) : win ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color sideSelected: mac ? (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.12)) : win ? (light ? Qt.rgba(0, 0, 0, 0.06) : Qt.rgba(1, 1, 1, 0.07)) : (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color line: mac ? (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)) : win ? (light ? Qt.rgba(0, 0, 0, 0.08) : Qt.rgba(1, 1, 1, 0.08)) : (light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.1))
    readonly property color text: mac ? (light ? "#1d1d1f" : "#f5f5f7") : win ? (light ? "#1b1b1b" : "#ffffff") : (light ? Qt.rgba(0, 0, 0.02, 0.82) : "#ffffff")
    readonly property color sub: mac ? (light ? "#6e6e73" : "#98989d") : win ? (light ? "#5d5d5d" : "#c5c5c5") : (light ? Qt.rgba(0, 0, 0.02, 0.55) : Qt.rgba(1, 1, 1, 0.6))
    readonly property color faint: mac ? (light ? "#a1a1a6" : "#6e6e73") : win ? (light ? "#8a8a8a" : "#9d9d9d") : (light ? Qt.rgba(0, 0, 0.02, 0.4) : Qt.rgba(1, 1, 1, 0.4))
    readonly property color bad: light ? "#d70015" : "#ff453a"
    readonly property color good: light ? "#248a3d" : "#30d158"
    readonly property color track: mac ? (light ? "#e1e1e3" : "#3a3a3c") : win ? "transparent" : (light ? "#d9d9dc" : "#4a4a4f")
    readonly property color shade: light ? Qt.rgba(0, 0, 0, 0.18) : Qt.rgba(0, 0, 0, 0.5)

    readonly property int radius: mac ? 10 : win ? 8 : 12
    readonly property int controlRadius: mac ? 6 : win ? 4 : 6
    readonly property int uiSize: win ? 14 : 13
    readonly property int small: 12
    readonly property int titleSize: win ? 20 : gnu ? 18 : 20
    readonly property int rowHeight: win ? 52 : gnu ? 52 : 46
    readonly property int controlHeight: win ? 32 : gnu ? 34 : 28
    readonly property int sidebarWidth: mac ? 210 : win ? 240 : 220
    readonly property int headerHeight: mac ? 52 : win ? 48 : 47

    function icon(name, tint) {
        return "image://capture/icon/" + name + "/" + tint.toString().substring(1)
    }
}
