import QtQuick
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: seg
    property var options: []
    property string current
    signal picked(string id)
    readonly property bool tight: width > 0 && width < row.implicitWidth + 6
    readonly property bool compact: width > 0 && width < 360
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
                    width: label.implicitWidth + (seg.compact ? Touch.pick(14, 18) : Touch.pick(22, 30))
                    height: Touch.pick(24, 38)
                    radius: Touch.pick(7, 9)
                    color: on ? Theme.control : "transparent"
                    Text {
                        id: label
                        anchors.centerIn: parent
                        text: item.modelData.label
                        color: item.on ? Theme.controlText : Theme.text
                        font.family: Theme.sans
                        font.pixelSize: seg.compact ? 12 : Touch.pick(12, 13)
                        font.weight: item.on ? Font.Medium : Font.Normal
                    }
                    MouseArea { anchors.fill: parent; anchors.topMargin: Touch.pick(-10, -3); anchors.bottomMargin: Touch.pick(-10, -3); cursorShape: Qt.PointingHandCursor; onClicked: seg.picked(item.modelData.id) }
                }
            }
        }
    }
}
