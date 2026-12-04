import QtQuick
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

MouseArea {
    id: glyph

    property bool on: false
    property string icon
    property string fallback: ""
    property int size: Touch.pick(28, 32)

    implicitWidth: size
    implicitHeight: size
    cursorShape: Qt.PointingHandCursor

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        scale: glyph.pressed || touchArea.pressed ? 0.94 : 1.0
        color: glyph.on ? Kirigami.Theme.focusColor : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, glyph.pressed || touchArea.pressed ? 0.22 : 0.14)
        Behavior on color { ColorAnimation { duration: Kirigami.Units.shortDuration } }
        Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }
    }

    Kirigami.Icon {
        anchors.centerIn: parent
        width: Math.round(glyph.size * 0.6)
        height: width
        source: glyph.icon
        fallback: glyph.fallback
        isMask: true
        color: glyph.on ? "#ffffff" : Kirigami.Theme.textColor
    }

    MouseArea {
        id: touchArea
        anchors.fill: parent
        anchors.margins: -Math.max(0, (Touch.target - glyph.size) / 2)
        enabled: Touch.active
        onClicked: mouse => glyph.clicked(mouse)
    }
}
