import QtQuick
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: t
    property bool checked: false
    property bool enabled: true
    signal toggled(bool value)
    implicitWidth: Touch.pick(44, 56)
    implicitHeight: Touch.pick(26, 32)
    radius: height / 2
    opacity: enabled ? 1 : Theme.light ? 0.55 : 0.4
    color: checked ? Theme.accent : Theme.track
    Behavior on color { ColorAnimation { duration: 140 } }

    Rectangle {
        width: Touch.pick(22, 28)
        height: width
        radius: width / 2
        y: 2
        x: t.checked ? parent.width - width - 2 : 2
        color: "#ffffff"
        border.width: Theme.light ? 1 : 0
        border.color: "#1f000000"
        Behavior on x { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
    }

    MouseArea {
        anchors.fill: parent
        anchors.topMargin: Touch.pick(-9, -6)
        anchors.bottomMargin: Touch.pick(-9, -6)
        anchors.leftMargin: -6
        anchors.rightMargin: -6
        enabled: t.enabled
        cursorShape: Qt.PointingHandCursor
        onClicked: t.toggled(!t.checked)
    }
}
