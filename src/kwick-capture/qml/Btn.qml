import QtQuick
import KwickCapture

Rectangle {
    id: button
    property string text
    property string icon
    property bool primary: false
    property bool destructive: false
    property bool flat: false
    property bool busy: false
    property bool enabled: true
    property bool touch: look.touch
    property real iconSize: 16
    property string tip
    readonly property bool hovered: area.containsMouse
    signal clicked()

    Look { id: look }

    readonly property color ink: primary ? look.accentInk : destructive ? look.bad : look.text
    implicitWidth: Math.max(touch ? 44 : look.controlHeight, row.implicitWidth + (text !== "" ? (touch ? 28 : look.win ? 24 : 22) : 12))
    implicitHeight: touch ? 44 : look.controlHeight
    radius: touch ? look.controlRadius + 2 : look.controlRadius
    opacity: enabled ? 1 : 0.45
    color: primary ? (area.pressed ? Qt.darker(look.accent, 1.18) : area.containsMouse ? Qt.lighter(look.accent, 1.08) : look.accent)
         : flat ? (area.pressed ? look.pressed : area.containsMouse ? look.hover : "transparent")
         : (area.pressed ? Qt.darker(look.control, look.light ? 1.06 : 0.9) : area.containsMouse ? Qt.lighter(look.control, look.light ? 1.0 : 1.12) : look.control)
    border.width: primary || flat ? 0 : (look.gnu ? 0 : 1)
    border.color: look.controlStroke

    Rectangle {
        visible: look.win && !button.flat
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.leftMargin: button.radius
        anchors.rightMargin: button.radius
        height: 1
        color: button.primary ? Qt.darker(look.accent, 1.3) : (look.light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.04))
    }

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 6
        Glyph {
            visible: button.icon !== ""
            name: button.icon
            width: button.iconSize
            height: button.iconSize
            anchors.verticalCenter: parent.verticalCenter
            tint: button.ink
        }
        Text {
            visible: button.text !== ""
            text: button.busy ? button.text + "…" : button.text
            anchors.verticalCenter: parent.verticalCenter
            color: button.ink
            font.family: look.sans
            font.pixelSize: look.uiSize
            font.weight: look.win ? Font.Normal : Font.Medium
        }
    }

    MouseArea {
        id: area
        anchors.centerIn: parent
        width: button.width
        height: Math.max(button.height, 44)
        hoverEnabled: true
        enabled: button.enabled && !button.busy
        cursorShape: Qt.PointingHandCursor
        onClicked: button.clicked()
    }
}
