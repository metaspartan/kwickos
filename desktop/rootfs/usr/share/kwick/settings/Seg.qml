import QtQuick
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: seg
    property var options: []
    property string current
    signal picked(string id)
    implicitHeight: Touch.hit(30)
    implicitWidth: row.implicitWidth + 6
    radius: Touch.pick(9, 11)
    color: Theme.line
    clip: true

    Flickable {
        id: segFlick
        anchors.fill: parent
        anchors.margins: 3
        contentWidth: row.implicitWidth
        contentHeight: height
        interactive: contentWidth > width + 1
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        Row {
            id: row
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            Repeater {
                model: seg.options
                delegate: Rectangle {
                    id: item
                    required property var modelData
                    readonly property bool on: seg.current === modelData.id
                    width: label.implicitWidth + Touch.pick(22, 32)
                    height: Touch.pick(24, 38)
                    radius: Touch.pick(7, 9)
                    color: on ? Theme.control : "transparent"
                    Text {
                        id: label
                        anchors.centerIn: parent
                        text: item.modelData.label
                        color: item.on ? Theme.controlText : Theme.text
                        font.family: Theme.sans
                        font.pixelSize: Touch.pick(12, 13)
                        font.weight: item.on ? Font.Medium : Font.Normal
                    }
                    MouseArea { anchors.fill: parent; anchors.topMargin: Touch.pick(-10, -3); anchors.bottomMargin: Touch.pick(-10, -3); cursorShape: Qt.PointingHandCursor; onClicked: seg.picked(item.modelData.id) }
                }
            }
        }
    }
}
