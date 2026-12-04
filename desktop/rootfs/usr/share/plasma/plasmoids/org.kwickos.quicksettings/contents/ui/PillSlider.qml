import QtQuick
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

Item {
    id: pill

    property real value: 0
    property string icon: ""
    property bool iconAction: false
    readonly property real clamped: Math.max(0, Math.min(1, value))

    signal moved(real value)
    signal iconClicked()

    implicitHeight: Touch.hit(44)
    implicitWidth: 200

    function setFrom(x) {
        pill.moved(Math.max(0, Math.min(1, (x - height / 2) / Math.max(1, width - height))))
    }

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: Fluent.control
        border.width: 1
        border.color: Fluent.controlStroke
    }

    Rectangle {
        height: parent.height
        width: height + (parent.width - height) * pill.clamped
        radius: height / 2
        color: area.pressed ? Fluent.accentPressed : Fluent.accent

        Behavior on width {
            enabled: !area.pressed
            NumberAnimation { duration: 110; easing.type: Easing.OutCubic }
        }
    }

    Kirigami.Icon {
        x: Math.round((pill.height - width) / 2)
        anchors.verticalCenter: parent.verticalCenter
        width: 20
        height: 20
        source: pill.icon
        isMask: true
        color: Fluent.onAccent
    }

    FluentText {
        anchors.right: parent.right
        anchors.rightMargin: 14
        anchors.verticalCenter: parent.verticalCenter
        text: Math.round(pill.clamped * 100) + "%"
        font.pixelSize: Fluent.caption
        font.weight: Font.DemiBold
        color: pill.clamped > 0.82 ? Fluent.onAccent : Fluent.text
        opacity: area.pressed ? 0.92 : 0.72
    }

    MouseArea {
        id: area
        property bool dragging: false
        property real startX: 0
        anchors.fill: parent
        anchors.topMargin: -4
        anchors.bottomMargin: -4
        preventStealing: true
        cursorShape: Qt.PointingHandCursor
        onPressed: mouse => {
            startX = mouse.x
            if (pill.iconAction && mouse.x < pill.height * 0.9 && pill.value > 0.08) {
                dragging = false
            } else {
                dragging = true
                pill.setFrom(mouse.x)
            }
        }
        onPositionChanged: mouse => {
            if (!pressed)
                return
            if (!dragging && Math.abs(mouse.x - startX) > 6)
                dragging = true
            if (dragging)
                pill.setFrom(mouse.x)
        }
        onReleased: mouse => {
            if (!dragging && pill.iconAction && mouse.x < pill.height * 0.9)
                pill.iconClicked()
            dragging = false
        }
        onWheel: wheel => pill.moved(Math.max(0, Math.min(1, pill.value + (wheel.angleDelta.y > 0 ? 0.05 : -0.05))))
    }
}
