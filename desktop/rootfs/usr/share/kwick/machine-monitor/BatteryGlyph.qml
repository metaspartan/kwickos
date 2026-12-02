import QtQuick

Item {
    id: bg
    property int level: 0
    property bool charging: false
    implicitWidth: 28
    implicitHeight: 13

    Rectangle {
        id: shell
        width: parent.width - parent.height * 0.16 - 1
        height: parent.height
        radius: height * 0.28
        color: "transparent"
        border.width: Math.max(1, height / 12)
        border.color: Look.sub
        Rectangle {
            readonly property real pad: shell.border.width + Math.max(1, shell.height / 12)
            x: pad
            y: pad
            height: shell.height - pad * 2
            width: Math.max(0, (shell.width - pad * 2) * Math.max(0, Math.min(100, bg.level)) / 100)
            radius: Math.max(1, shell.radius - pad)
            color: bg.charging ? Look.batteryColor : bg.level <= 10 ? Look.bad : bg.level <= 20 ? Look.warn : Look.text
        }
    }
    Rectangle {
        anchors.left: shell.right
        anchors.leftMargin: 1
        anchors.verticalCenter: shell.verticalCenter
        width: bg.height * 0.16
        height: bg.height * 0.38
        radius: width / 2
        color: Look.sub
    }
}
