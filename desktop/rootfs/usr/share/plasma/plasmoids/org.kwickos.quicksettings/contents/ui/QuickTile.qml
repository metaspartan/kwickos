import QtQuick
import QtQuick.Controls as QQC2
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
    property bool iconOnly: false
    property bool reduceMotion: false
    property color activeColor: "#0A84FF"
    readonly property int splitWidth: Math.min(Math.floor(width * 0.34), Touch.pick(32, 34))
    readonly property color activeFill: main.pressed || more.pressed
        ? Qt.darker(activeColor, 1.14)
        : main.containsMouse || more.containsMouse ? Qt.lighter(activeColor, 1.07) : activeColor
    readonly property color inactiveFill: Fluent.dark
        ? (main.pressed || more.pressed ? Qt.rgba(1, 1, 1, 0.16)
           : main.containsMouse || more.containsMouse ? Qt.rgba(1, 1, 1, 0.12)
           : Qt.rgba(1, 1, 1, 0.085))
        : (main.pressed || more.pressed ? Fluent.controlPressed
           : main.containsMouse || more.containsMouse ? Fluent.controlHover : Fluent.control)
    readonly property color inactiveStroke: Fluent.dark ? Qt.rgba(1, 1, 1, 0.1) : Fluent.controlStroke
    signal toggled()
    signal expand()

    implicitWidth: iconOnly ? 58 : pillMode ? 148 : 96
    implicitHeight: iconOnly || pillMode ? plate.height : plate.height + 8 + Math.max(16, caption.implicitHeight)
    Layout.fillWidth: true
    Layout.preferredWidth: 1
    Accessible.role: Accessible.Button
    Accessible.name: tile.label
    Accessible.checked: tile.on
    QQC2.ToolTip.visible: tile.iconOnly && main.containsMouse && tile.label !== ""
    QQC2.ToolTip.delay: 450
    QQC2.ToolTip.text: tile.label

    Rectangle {
        id: plate
        width: parent.width
        height: tile.iconOnly ? Touch.hit(54) : Touch.hit(tile.pillMode ? 52 : 48)
        radius: tile.iconOnly ? 18 : tile.pillMode ? 16 : Touch.pick(Fluent.radius, 14)
        opacity: tile.available ? 1 : 0.45
        scale: main.pressed || more.pressed ? (tile.iconOnly ? 0.92 : 0.96) : 1.0
        color: tile.on ? tile.activeFill : tile.inactiveFill
        border.width: tile.on ? 0 : 1
        border.color: tile.inactiveStroke

        Behavior on scale {
            enabled: !tile.reduceMotion
            NumberAnimation { duration: 90; easing.type: Easing.OutCubic }
        }

        Behavior on color {
            enabled: !tile.reduceMotion
            ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
        }

        MouseArea {
            id: main
            width: tile.split && !tile.iconOnly ? parent.width - tile.splitWidth : parent.width
            height: parent.height
            enabled: tile.available
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: tile.toggled()

            Kirigami.Icon {
                id: mainIcon
                visible: tile.iconOnly || !tile.pillMode
                anchors.centerIn: parent
                width: tile.iconOnly ? 22 : Touch.pick(18, 20)
                height: width
                source: tile.icon
                fallback: tile.fallbackIcon
                isMask: true
                color: tile.on ? "#ffffff" : Fluent.text
            }

            RowLayout {
                visible: tile.pillMode && !tile.iconOnly
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: tile.split ? 5 : 12
                spacing: 8

                Kirigami.Icon {
                    Layout.preferredWidth: 20
                    Layout.preferredHeight: 20
                    Layout.alignment: Qt.AlignVCenter
                    source: tile.icon
                    fallback: tile.fallbackIcon
                    isMask: true
                    color: tile.on ? "#ffffff" : Fluent.text
                }

                FluentText {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    text: tile.label
                    font.pixelSize: 13
                    font.weight: tile.on ? Font.DemiBold : Font.Medium
                    color: tile.on ? "#ffffff" : Fluent.text
                    maximumLineCount: 1
                    elide: Text.ElideRight
                }
            }
        }

        Rectangle {
            visible: tile.split && !tile.iconOnly
            x: main.width
            y: 13
            width: 1
            height: parent.height - 26
            color: tile.on ? Qt.rgba(1, 1, 1, 0.28) : Fluent.divider
        }

        MouseArea {
            id: more
            visible: tile.split && !tile.iconOnly
            x: main.width + 1
            width: parent.width - x
            height: parent.height
            enabled: tile.available
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: tile.expand()

            Kirigami.Icon {
                anchors.centerIn: parent
                width: 12
                height: 12
                source: "arrow-right"
                isMask: true
                color: tile.on ? "#ffffff" : Fluent.text2
                opacity: tile.on ? 0.92 : 0.72
            }
        }
    }

    FluentText {
        id: caption
        visible: !tile.pillMode && !tile.iconOnly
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
