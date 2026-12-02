import QtQuick
import QtQuick.Shapes

Item {
    id: glyph

    property real percent: 0
    property bool charging: false
    property bool plugged: false
    property bool lowPower: false
    property color ink: "white"

    readonly property real s: height / 13
    readonly property string mark: charging ? "M13.28 1.74 L8.4 7.2 L12 7.2 L10.72 11.26 L15.6 5.8 L12 5.8 Z"
                                 : plugged ? "M10 1.6 L10.9 1.6 L10.9 4.2 L13.1 4.2 L13.1 1.6 L14 1.6 L14 4.2 L15 4.2 L15 6.6 Q15 8.6 12.6 9.1 L12.6 11.4 L11.4 11.4 L11.4 9.1 Q9 8.6 9 6.6 L9 4.2 L10 4.2 Z"
                                 : ""
    readonly property string halo: charging ? "M15.01 0.08 L13.83 -0.60 L6.21 7.93 L6.39 8.35 L10.43 8.35 L8.99 12.92 L10.17 13.60 L17.79 5.07 L17.61 4.65 L13.57 4.65 Z"
                                 : plugged ? "M8 6.75 L8.53 8.46 L9.9 9.69 L10.4 9.84 L10.4 12.4 L13.6 12.4 L13.6 9.84 L14.1 9.69 L15.47 8.46 L16 6.75 L16 3.2 L15 3.2 L15 0.6 L12.1 0.6 L12.1 3.2 L11.9 3.2 L11.9 0.6 L9 0.6 L9 3.2 L8 3.2 Z"
                                 : ""
    readonly property color level: lowPower ? "#ffcc00" : (!charging && !plugged && percent <= 10) ? "#ff3b30" : ink

    implicitHeight: 13
    implicitWidth: 27 * s

    Rectangle {
        x: 0.5 * glyph.s
        y: 0.5 * glyph.s
        width: 23 * glyph.s
        height: 12 * glyph.s
        radius: 3.6 * glyph.s
        color: "transparent"
        border.width: Math.max(1, glyph.s)
        border.color: Qt.rgba(glyph.ink.r, glyph.ink.g, glyph.ink.b, 0.42)
    }

    Rectangle {
        x: 24.3 * glyph.s
        y: 4.5 * glyph.s
        width: 1.6 * glyph.s
        height: 4 * glyph.s
        radius: 0.8 * glyph.s
        color: Qt.rgba(glyph.ink.r, glyph.ink.g, glyph.ink.b, 0.42)
    }

    Item {
        x: 2.5 * glyph.s
        y: 2.5 * glyph.s
        height: 8 * glyph.s
        width: glyph.percent <= 0 ? 0 : Math.max(2 * glyph.s, 19 * glyph.s * Math.min(100, glyph.percent) / 100)
        clip: true

        Shape {
            x: -2.5 * glyph.s
            y: -2.5 * glyph.s
            width: glyph.width
            height: glyph.height
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                scale: Qt.size(glyph.s, glyph.s)
                fillColor: glyph.level
                strokeColor: "transparent"
                fillRule: ShapePath.OddEvenFill
                PathSvg { path: "M4.1 2.5 L19.9 2.5 Q21.5 2.5 21.5 4.1 L21.5 8.9 Q21.5 10.5 19.9 10.5 L4.1 10.5 Q2.5 10.5 2.5 8.9 L2.5 4.1 Q2.5 2.5 4.1 2.5 Z " + glyph.halo }
            }
        }
    }

    Shape {
        anchors.fill: parent
        visible: glyph.mark !== ""
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            scale: Qt.size(glyph.s, glyph.s)
            fillColor: glyph.ink
            strokeColor: "transparent"
            PathSvg { path: glyph.mark }
        }
    }
}
