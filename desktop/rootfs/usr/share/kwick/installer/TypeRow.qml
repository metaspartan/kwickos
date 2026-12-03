import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Item {
    id: row
    property string title
    property string subtitle
    property string note
    property bool selected: false
    property bool available: true
    property bool last: false
    property bool focused: false
    property color noteColor: Theme.sub
    signal picked()
    Layout.fillWidth: true
    implicitHeight: Math.max(Touch.hit(58), col.implicitHeight + 24)

    Accessible.role: Accessible.RadioButton
    Accessible.name: title
    Accessible.description: available ? subtitle : note
    Accessible.checked: selected

    Rectangle {
        anchors.fill: parent
        anchors.margins: 4
        radius: Theme.radius - 4
        color: ma.pressed && row.available ? Theme.pressed : ma.containsMouse && row.available ? Theme.hover : "transparent"
        border.width: row.focused ? 2 : 0
        border.color: Theme.focusRing
    }

    Rectangle {
        id: radio
        x: 16
        y: col.y + 1
        width: 20
        height: 20
        radius: 10
        opacity: row.available ? 1 : 0.45
        color: row.selected ? Theme.accent : "transparent"
        border.width: row.selected ? 0 : 1.5
        border.color: Theme.faint
        Behavior on color { ColorAnimation { duration: 140 } }
        Rectangle {
            anchors.centerIn: parent
            width: 8
            height: 8
            radius: 4
            color: "#ffffff"
            visible: row.selected
        }
    }

    ColumnLayout {
        id: col
        anchors.left: radio.right
        anchors.leftMargin: 12
        anchors.right: parent.right
        anchors.rightMargin: 16
        anchors.verticalCenter: parent.verticalCenter
        spacing: 3
        Text {
            Layout.fillWidth: true
            text: row.title
            color: row.available ? Theme.text : Theme.faint
            font.family: Theme.sans
            font.pixelSize: Theme.bodySize
            font.weight: row.selected ? Font.DemiBold : Font.Medium
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            visible: text !== ""
            text: row.subtitle
            color: row.available ? Theme.sub : Theme.faint
            font.family: Theme.sans
            font.pixelSize: Theme.smallSize
            lineHeight: 1.12
            wrapMode: Text.WordWrap
        }
        Text {
            Layout.fillWidth: true
            Layout.topMargin: 2
            visible: text !== ""
            text: row.note
            color: row.noteColor
            font.family: Theme.sans
            font.pixelSize: Theme.smallSize
            lineHeight: 1.12
            wrapMode: Text.WordWrap
        }
    }

    Rectangle {
        visible: !row.last
        height: 1
        color: Theme.line
        anchors.left: parent.left
        anchors.leftMargin: 48
        anchors.right: parent.right
        anchors.bottom: parent.bottom
    }

    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        enabled: row.available
        cursorShape: row.available ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: row.picked()
    }
}
