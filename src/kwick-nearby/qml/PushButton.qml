import QtQuick

Rectangle {
    id: button
    property string text
    property bool primary: false
    property bool destructive: false
    property bool touch: false
    property string glyph: ""
    property Look pal
    signal clicked()

    implicitWidth: Math.max(touch ? 88 : 72, row.implicitWidth + (touch ? 32 : 26))
    implicitHeight: touch ? 44 : 32
    radius: Math.round(touch ? pal.small + 3 : pal.small)
    color: primary ? (area.pressed ? Qt.darker(pal.accent, 1.18) : area.containsMouse ? Qt.lighter(pal.accent, 1.08) : pal.accent)
                   : (area.pressed ? pal.controlPressed : area.containsMouse ? pal.controlHover : pal.control)
    border.width: !primary && !pal.dark ? 1 : 0
    border.color: Qt.rgba(0, 0, 0, 0.12)
    opacity: enabled ? 1 : 0.45

    Rectangle {
        anchors.fill: parent
        radius: parent.radius
        visible: button.primary
        gradient: Gradient {
            GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.14) }
            GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0) }
        }
    }

    Row {
        id: row
        anchors.centerIn: parent
        spacing: 6
        Glyph {
            visible: button.glyph !== ""
            anchors.verticalCenter: parent.verticalCenter
            name: button.glyph
            width: button.touch ? 16 : 14
            height: button.touch ? 16 : 14
            tint: button.primary ? "#ffffff" : button.pal.label
        }
        Text {
            anchors.verticalCenter: parent.verticalCenter
            text: button.text
            color: button.primary ? "#ffffff" : button.destructive ? button.pal.bad : button.pal.label
            font.family: button.pal.sans
            font.pixelSize: button.touch ? 14 : 13
            font.weight: Font.Medium
        }
    }

    MouseArea {
        id: area
        anchors.centerIn: parent
        width: Math.max(parent.width, 44)
        height: Math.max(parent.height, 44)
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: button.clicked()
    }
}
