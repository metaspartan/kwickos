import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

Item {
    id: tile

    property string label
    property string icon
    property string fallbackIcon: ""
    property bool on: false
    property bool split: false
    property bool available: true
    property bool pillMode: Touch.active
    readonly property int splitWidth: Math.min(Math.floor(width * 0.42), Touch.pick(36, 44))
    signal toggled()
    signal expand()

    implicitWidth: pillMode ? 148 : 96
    implicitHeight: pillMode ? plate.height : plate.height + 8 + Math.max(16, caption.implicitHeight)
    Layout.fillWidth: true
    Layout.preferredWidth: 1

    Rectangle {
        id: plate
        width: parent.width
        height: Touch.hit(tile.pillMode ? 52 : 48)
        radius: tile.pillMode ? 16 : Touch.pick(Fluent.radius, 14)
        opacity: tile.available ? 1 : 0.5
        scale: main.pressed || more.pressed ? 0.96 : 1.0
        color: tile.on ? (main.pressed || more.pressed ? Fluent.accentPressed : main.containsMouse || more.containsMouse ? Fluent.accentHover : Fluent.accent)
                       : (main.pressed || more.pressed ? Fluent.controlPressed : main.containsMouse || more.containsMouse ? Fluent.controlHover : Fluent.control)
        border.width: tile.on ? 0 : 1
        border.color: Fluent.controlStroke
        Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

        MouseArea {
            id: main
            width: tile.split ? parent.width - tile.splitWidth : parent.width
            height: parent.height
            enabled: tile.available
            hoverEnabled: true
            onClicked: tile.toggled()

            Kirigami.Icon {
                id: mainIcon
                visible: !tile.pillMode
                anchors.centerIn: parent
                width: Touch.pick(16, 20)
                height: width
                source: tile.icon
                fallback: tile.fallbackIcon
                isMask: true
                color: tile.on ? Fluent.onAccent : Fluent.text
            }

            RowLayout {
                visible: tile.pillMode
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: tile.split ? 6 : 12
                spacing: 8

                Kirigami.Icon {
                    Layout.preferredWidth: 20
                    Layout.preferredHeight: 20
                    source: tile.icon
                    fallback: tile.fallbackIcon
                    isMask: true
                    color: tile.on ? Fluent.onAccent : Fluent.text
                }

                FluentText {
                    Layout.fillWidth: true
                    text: tile.label
                    font.pixelSize: 13
                    font.weight: tile.on ? Font.DemiBold : Font.Medium
                    color: tile.on ? Fluent.onAccent : Fluent.text
                    maximumLineCount: 1
                    elide: Text.ElideRight
                }
            }
        }

        Rectangle {
            visible: tile.split
            x: main.width
            y: 12
            width: 1
            height: parent.height - 24
            color: tile.on ? Qt.rgba(0, 0, 0, 0.2) : Fluent.divider
        }

        MouseArea {
            id: more
            visible: tile.split
            x: main.width + 1
            width: parent.width - x
            height: parent.height
            enabled: tile.available
            hoverEnabled: true
            onClicked: tile.expand()

            Kirigami.Icon {
                anchors.centerIn: parent
                width: 12
                height: 12
                source: "arrow-right"
                isMask: true
                color: tile.on ? Fluent.onAccent : Fluent.text
            }
        }
    }

    FluentText {
        id: caption
        visible: !tile.pillMode
        anchors.top: plate.bottom
        anchors.topMargin: 8
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        font.pixelSize: Fluent.caption
        text: tile.label
        maximumLineCount: 1
        elide: Text.ElideRight
        opacity: tile.available ? 1 : 0.5
    }
}
