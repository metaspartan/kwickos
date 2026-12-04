import QtQuick
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

Item {
    id: bar

    property real value: 0
    property string icon
    property bool active: true
    readonly property real clamped: Math.max(0, Math.min(1, value))

    signal moved(real value)
    signal iconClicked()

    implicitHeight: Touch.active ? Touch.hit(44) : 24
    opacity: active ? 1 : 0.4

    function setFrom(x) {
        const v = Math.max(0, Math.min(1, (x - height / 2) / Math.max(1, width - height)))
        bar.moved(v)
    }

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, Touch.pick(0.14, 0.16))
        border.width: Touch.active ? 1 : 0
        border.color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.08)
    }

    Rectangle {
        height: parent.height
        width: height + (parent.width - height) * bar.clamped
        radius: height / 2
        color: Touch.active ? (dragArea.pressed ? "#ffffff" : "#f5f5f7") : "#f2f2f2"

        Behavior on width {
            enabled: !dragArea.pressed
            NumberAnimation { duration: 110; easing.type: Easing.OutCubic }
        }
    }

    Rectangle {
        visible: !Touch.active
        x: Math.round((bar.width - bar.height) * bar.clamped)
        width: bar.height
        height: bar.height
        radius: width / 2
        color: "#ffffff"
        border.width: 0.5
        border.color: Qt.rgba(0, 0, 0, 0.12)
    }

    MouseArea {
        id: dragArea
        property bool dragging: false
        property real startX: 0
        anchors.fill: parent
        anchors.topMargin: Touch.pick(0, -6)
        anchors.bottomMargin: Touch.pick(0, -6)
        enabled: bar.active
        preventStealing: true
        cursorShape: Qt.PointingHandCursor
        onPressed: mouse => {
            startX = mouse.x
            if (mouse.x < bar.height * 0.9 && bar.value > 0.08) {
                dragging = false
            } else {
                dragging = true
                bar.setFrom(mouse.x)
            }
        }
        onPositionChanged: mouse => {
            if (!pressed)
                return
            if (!dragging && Math.abs(mouse.x - startX) > 6)
                dragging = true
            if (dragging)
                bar.setFrom(mouse.x)
        }
        onReleased: mouse => {
            if (!dragging && mouse.x < bar.height * 0.9)
                bar.iconClicked()
            dragging = false
        }
        onWheel: wheel => bar.moved(Math.max(0, Math.min(1, bar.value + (wheel.angleDelta.y > 0 ? 0.05 : -0.05))))
    }

    Kirigami.Icon {
        x: Math.round((bar.height - width) / 2) + Touch.pick(1, 0)
        anchors.verticalCenter: parent.verticalCenter
        width: Touch.pick(16, 20)
        height: width
        source: bar.icon
        isMask: true
        color: "#1d1d1f"
    }
}
