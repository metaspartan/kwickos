import QtQuick
import "file:///usr/share/kwick/qml/touch"

Item {
    id: seg
    property var options: []
    property string current
    property bool compact: false
    signal picked(string id)
    implicitHeight: Touch.hit(Look.mac ? 26 : Look.win ? 32 : 34)
    implicitWidth: row.implicitWidth + (Look.win ? 0 : 6)
    clip: true

    Rectangle {
        visible: !Look.win
        anchors.fill: parent
        radius: Look.mac ? 9 : 8
        color: Look.mac ? (Look.light ? "#e3e3e6" : "#323234") : Look.hover
    }

    Flickable {
        anchors.fill: parent
        anchors.leftMargin: Look.win ? 0 : 3
        anchors.rightMargin: Look.win ? 0 : 3
        contentWidth: row.implicitWidth
        contentHeight: height
        interactive: contentWidth > width + 1
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        Row {
            id: row
            anchors.verticalCenter: parent.verticalCenter
            spacing: Look.win ? 8 : 2
            Repeater {
                model: seg.options
                delegate: Rectangle {
                    id: item
                    required property var modelData
                    readonly property bool on: seg.current === modelData.id
                    width: label.implicitWidth + (Look.win ? 26 : seg.compact ? 16 : 22)
                    height: Look.win ? Touch.hit(32) : seg.height - 6
                    radius: Look.win ? 16 : Look.mac ? 6 : 6
                    color: Look.win ? (on ? Look.accent : ma.containsMouse ? Look.cardHover : Look.card) : on ? (Look.mac ? (Look.light ? "#ffffff" : "#5a5a5e") : Look.selected) : ma.containsMouse ? Look.hover : "transparent"
                    border.width: Look.win && !on ? 1 : 0
                    border.color: Look.cardStroke
                    Text {
                        id: label
                        anchors.centerIn: parent
                        text: item.modelData.label
                        color: Look.win && item.on ? Look.onAccent : Look.text
                        font.family: Look.sans
                        font.pixelSize: seg.compact ? 12 : 13
                        font.weight: item.on ? Font.DemiBold : Font.Normal
                    }
                    MouseArea { id: ma; anchors.fill: parent; anchors.topMargin: (item.height - Touch.hit(item.height)) / 2; anchors.bottomMargin: (item.height - Touch.hit(item.height)) / 2; anchors.leftMargin: (item.width - Touch.hit(item.width)) / 2; anchors.rightMargin: (item.width - Touch.hit(item.width)) / 2; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: seg.picked(item.modelData.id) }
                }
            }
        }
    }
}
