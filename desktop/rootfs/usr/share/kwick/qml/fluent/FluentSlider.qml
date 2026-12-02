import QtQuick
import "file:///usr/share/kwick/qml/touch"

MouseArea {
    id: slider

    property real value: 0
    readonly property real clamped: Math.max(0, Math.min(1, value))
    readonly property real knob: Math.round(20 * Touch.knob)
    signal moved(real value)

    implicitHeight: Touch.hit(32)
    implicitWidth: 200
    hoverEnabled: true
    preventStealing: true

    function emitAt(x) {
        slider.moved(Math.max(0, Math.min(1, (x - knob / 2) / (width - knob))))
    }

    onPressed: mouse => emitAt(mouse.x)
    onPositionChanged: mouse => {
        if (pressed)
            emitAt(mouse.x)
    }
    onWheel: wheel => slider.moved(Math.max(0, Math.min(1, value + (wheel.angleDelta.y > 0 ? 0.02 : -0.02))))

    Rectangle {
        x: slider.knob / 2
        width: parent.width - slider.knob
        height: Touch.pick(4, 6)
        radius: Touch.pick(2, 3)
        anchors.verticalCenter: parent.verticalCenter
        color: Fluent.sliderTrack

        Rectangle {
            width: parent.width * slider.clamped
            height: parent.height
            radius: Touch.pick(2, 3)
            color: Fluent.accent
        }
    }

    Rectangle {
        width: slider.knob
        height: slider.knob
        radius: slider.knob / 2
        x: (parent.width - slider.knob) * slider.clamped
        anchors.verticalCenter: parent.verticalCenter
        color: Fluent.thumb
        border.width: 1
        border.color: Fluent.dark ? Qt.rgba(1, 1, 1, 0.094) : Qt.rgba(0, 0, 0, 0.06)

        Rectangle {
            readonly property int size: Math.round((slider.pressed ? 10 : slider.containsMouse ? 14 : 12) * Touch.knob)
            anchors.centerIn: parent
            width: size
            height: size
            radius: size / 2
            color: Fluent.accent
            Behavior on width { NumberAnimation { duration: 100 } }
            Behavior on height { NumberAnimation { duration: 100 } }
        }
    }
}
