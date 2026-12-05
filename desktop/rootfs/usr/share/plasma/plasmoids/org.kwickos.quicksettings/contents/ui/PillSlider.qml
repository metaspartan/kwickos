import QtQuick
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

Item {
    id: pill

    property real value: 0
    property string icon: ""
    property bool iconAction: false
    property bool reduceMotion: false
    property color fillColor: "#0A84FF"
    readonly property real clamped: Math.max(0, Math.min(1, value))

    signal moved(real value)
    signal iconClicked()

    implicitHeight: Touch.hit(46)
    implicitWidth: 200

    function setFrom(x) {
        pill.moved(Math.max(0, Math.min(1, (x - height / 2) / Math.max(1, width - height))))
    }

    Rectangle {
        anchors.fill: parent
        radius: height / 2
        color: Fluent.dark ? Qt.rgba(1, 1, 1, 0.085) : Fluent.control
        border.width: 1
        border.color: Fluent.dark ? Qt.rgba(1, 1, 1, 0.1) : Fluent.controlStroke
    }

    Rectangle {
        height: parent.height
        width: height + (parent.width - height) * pill.clamped
        radius: height / 2
        color: area.pressed ? Qt.darker(pill.fillColor, 1.12) : pill.fillColor

        Behavior on width {
            enabled: !area.pressed && !pill.reduceMotion
            NumberAnimation { duration: 110; easing.type: Easing.OutCubic }
        }
    }

    Kirigami.Icon {
        x: Math.round((pill.height - width) / 2)
        anchors.verticalCenter: parent.verticalCenter
        width: 20
        height: 20
        scale: area.pressed ? 0.92 : 1.0
        source: pill.icon
        isMask: true
        color: "#ffffff"

        Behavior on scale {
            enabled: !pill.reduceMotion
            NumberAnimation { duration: 90; easing.type: Easing.OutCubic }
        }
    }

    FluentText {
        anchors.right: parent.right
        anchors.rightMargin: 15
        anchors.verticalCenter: parent.verticalCenter
        text: Math.round(pill.clamped * 100) + "%"
        font.pixelSize: 12
        font.weight: Font.DemiBold
        color: Fluent.dark || pill.clamped > 0.78 ? "#ffffff" : Fluent.text
        opacity: area.pressed ? 1.0 : 0.9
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
        onCanceled: dragging = false
        onWheel: wheel => pill.moved(Math.max(0, Math.min(1, pill.value + (wheel.angleDelta.y > 0 ? 0.05 : -0.05))))
    }
}
