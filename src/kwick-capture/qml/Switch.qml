import QtQuick
import KwickCapture

Item {
    id: toggle
    property bool checked: false
    property bool enabled: true
    signal toggled(bool on)

    Look { id: look }

    implicitWidth: look.win ? 40 : look.gnu ? 46 : 38
    implicitHeight: look.win ? 20 : look.gnu ? 26 : 22
    opacity: enabled ? 1 : 0.45

    Rectangle {
        id: track
        anchors.fill: parent
        radius: height / 2
        color: toggle.checked ? look.accent : look.win ? "transparent" : look.track
        border.width: look.win && !toggle.checked ? 1 : 0
        border.color: look.light ? Qt.rgba(0, 0, 0, 0.6) : Qt.rgba(1, 1, 1, 0.7)
        Behavior on color { ColorAnimation { duration: look.efficient || look.reduceMotion ? 0 : 140 } }
    }

    Rectangle {
        readonly property real size: look.win ? (area.pressed ? 14 : 12) : toggle.height - 4
        width: look.win && area.pressed ? size + 3 : size
        height: size
        radius: size / 2
        y: (toggle.height - height) / 2
        x: toggle.checked ? toggle.width - width - (look.win ? 4 : 2) : (look.win ? 4 : 2)
        color: look.win ? (toggle.checked ? (look.light ? "#ffffff" : "#000000") : (look.light ? Qt.rgba(0, 0, 0, 0.6) : Qt.rgba(1, 1, 1, 0.75))) : "#ffffff"
        border.width: look.mac ? 0.5 : 0
        border.color: Qt.rgba(0, 0, 0, 0.12)
        Behavior on x { NumberAnimation { duration: look.efficient || look.reduceMotion ? 0 : 140; easing.type: Easing.OutCubic } }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        anchors.margins: -10
        enabled: toggle.enabled
        cursorShape: Qt.PointingHandCursor
        onClicked: toggle.toggled(!toggle.checked)
    }
}
