import QtQuick
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: t
    property string glyph
    property string label
    property string tip
    property bool on: false
    property bool enabled: true
    property bool menu: false
    property real glyphSize: Look.mac ? 17 : 18
    property color tint: Look.glyph
    signal clicked()
    implicitWidth: Touch.hit((Look.mac ? 32 : Look.win ? 36 : 34) + (menu && Look.mac ? 10 : 0) + (label !== "" && glyph === "" ? 4 : 0))
    implicitHeight: Touch.hit(Look.mac ? 28 : Look.win ? 32 : 34)
    radius: Look.controlRadius
    color: !enabled ? "transparent" : on ? Look.selected : area.pressed ? Look.pressed : area.containsMouse ? Look.hover : "transparent"
    opacity: enabled ? 1 : 0.35

    Row {
        anchors.centerIn: parent
        spacing: 2
        Glyph {
            visible: t.glyph !== ""
            anchors.verticalCenter: parent.verticalCenter
            name: t.glyph
            size: t.glyphSize
            stroke: Look.mac ? 1.6 : 1.7
            color: t.on && Look.mac ? Look.accentText : t.tint
        }
        Text {
            visible: t.label !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: t.label
            color: t.on && Look.mac ? Look.accentText : t.tint
            font.family: Look.sans
            font.pixelSize: 15
            font.weight: Font.Medium
        }
        Glyph {
            visible: t.menu && Look.mac
            anchors.verticalCenter: parent.verticalCenter
            name: "down"
            size: 9
            stroke: 2.2
            color: t.tint
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        hoverEnabled: true
        enabled: t.enabled
        cursorShape: Qt.PointingHandCursor
        onClicked: t.clicked()
    }

    Accessible.role: Accessible.Button
    Accessible.name: tip !== "" ? tip : label
    ToolTip.visible: tip !== "" && area.containsMouse && !area.pressed
    ToolTip.delay: 700
    ToolTip.text: tip
}
