import QtQuick

Rectangle {
    id: button
    required property var theme
    property string icon
    property string tip
    property bool enabled: true
    property bool tipAbove: false
    property bool active: false
    property bool touch: theme && (theme.touch === true || theme.compact === true)
    signal clicked()

    width: touch ? 44 : 30
    height: touch ? 44 : 28
    radius: touch ? Math.round(theme.small + 3) : theme.small
    opacity: enabled ? 1 : 0.35
    color: area.pressed || active ? theme.pressed : area.containsMouse ? theme.hover : "transparent"

    Image {
        anchors.centerIn: parent
        width: button.touch ? 20 : 18
        height: button.touch ? 20 : 18
        sourceSize: Qt.size(40, 40)
        source: button.theme.glyph(button.icon, button.theme.label)
        asynchronous: true
        cache: true
        smooth: true
    }

    MouseArea {
        id: area
        anchors.centerIn: parent
        width: button.width
        height: Math.max(button.height, 44)
        hoverEnabled: true
        enabled: button.enabled
        cursorShape: Qt.PointingHandCursor
        onClicked: button.clicked()
    }

    Rectangle {
        visible: area.containsMouse && button.tip !== ""
        y: button.tipAbove ? -height - 6 : parent.height + 6
        anchors.horizontalCenter: parent.horizontalCenter
        width: tipText.implicitWidth + 14
        height: 22
        radius: 5
        z: 10
        color: button.theme.dark ? "#3a3a3c" : "#ffffff"
        border.width: 1
        border.color: button.theme.hairline
        Text {
            id: tipText
            anchors.centerIn: parent
            text: button.tip
            color: button.theme.label
            font.family: button.theme.sans
            font.pixelSize: 11
            renderType: Text.NativeRendering
        }
    }
}
