import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: b
    property string text
    property string glyph
    property bool primary: false
    property bool danger: false
    property bool enabled: true
    signal clicked()
    implicitWidth: Math.max(Look.win ? 96 : 72, row.implicitWidth + (Look.win ? 24 : 26))
    implicitHeight: Touch.hit(Look.mac ? 28 : Look.win ? 32 : 34)
    radius: Look.controlRadius
    opacity: enabled ? 1 : 0.45
    readonly property color base: primary ? (danger ? Look.bad : Look.accent) : Look.mac ? (Look.light ? "#e3e3e6" : "#4a4a4d") : Look.win ? (Look.light ? "#fbfbfb" : "#373737") : (Look.light ? Qt.rgba(0, 0, 0.02, 0.08) : Qt.rgba(1, 1, 1, 0.1))
    color: area.pressed ? Qt.darker(base, 1.12) : area.containsMouse ? (primary ? Qt.darker(base, 1.05) : Qt.tint(base, Look.hover)) : base
    border.width: Look.win && !primary ? 1 : 0
    border.color: Look.fieldStroke

    RowLayout {
        id: row
        anchors.centerIn: parent
        spacing: 6
        Glyph {
            visible: b.glyph !== ""
            name: b.glyph
            size: 16
            color: lbl.color
        }
        Text {
            id: lbl
            visible: b.text !== ""
            text: b.text
            color: b.primary ? (b.danger ? "#ffffff" : Look.onAccent) : b.danger ? Look.bad : Look.text
            font.family: Look.sans
            font.pixelSize: Look.uiSize
            font.weight: Look.mac ? Font.Medium : Look.win ? Font.Normal : Font.Bold
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        anchors.topMargin: (b.height - Touch.hit(b.height)) / 2
        anchors.bottomMargin: (b.height - Touch.hit(b.height)) / 2
        hoverEnabled: true
        enabled: b.enabled
        cursorShape: Qt.PointingHandCursor
        onClicked: b.clicked()
    }
}
