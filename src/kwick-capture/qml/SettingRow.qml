import QtQuick
import KwickCapture

Item {
    id: row
    property string title
    property string subtitle
    property string icon
    property color iconTint: look.accent
    property bool last: false
    property bool stacked: false
    property bool clickable: false
    default property alias trailing: slot.data
    signal clicked()

    Look { id: look }

    readonly property bool isStacked: stacked || (width < 460 && slot.childrenRect.width > width * 0.42)

    width: parent ? parent.width : 400
    implicitHeight: Math.max(look.rowHeight, isStacked ? texts.implicitHeight + slot.childrenRect.height + 30 : Math.max(texts.implicitHeight, slot.childrenRect.height) + 18)

    Rectangle {
        anchors.fill: parent
        color: row.clickable && hit.containsMouse ? look.hover : "transparent"
        radius: look.radius
    }

    Rectangle {
        visible: row.icon !== ""
        id: badge
        x: 14
        y: row.isStacked ? 14 : (row.height - height) / 2
        width: 28
        height: 28
        radius: look.mac ? 7 : look.win ? 4 : 14
        color: Qt.rgba(row.iconTint.r, row.iconTint.g, row.iconTint.b, look.light ? 0.13 : 0.22)
        Glyph {
            anchors.centerIn: parent
            name: row.icon
            width: 17
            height: 17
            tint: row.iconTint
        }
    }

    Column {
        id: texts
        x: row.icon !== "" ? 54 : 16
        y: row.isStacked ? 14 : (row.height - implicitHeight) / 2
        width: row.isStacked ? row.width - x - 16 : Math.max(80, row.width - x - slot.childrenRect.width - 32)
        spacing: 2
        Text {
            width: parent.width
            text: row.title
            color: look.text
            font.family: look.sans
            font.pixelSize: look.uiSize
            wrapMode: Text.Wrap
        }
        Text {
            width: parent.width
            visible: row.subtitle !== ""
            text: row.subtitle
            color: look.sub
            font.family: look.sans
            font.pixelSize: look.small
            wrapMode: Text.Wrap
            lineHeight: 1.08
        }
    }

    Item {
        id: slot
        x: row.isStacked ? texts.x : row.width - childrenRect.width - 16
        y: row.isStacked ? texts.y + texts.implicitHeight + 10 : (row.height - childrenRect.height) / 2
        width: row.isStacked ? row.width - texts.x - 16 : childrenRect.width
        height: childrenRect.height
    }

    Rectangle {
        visible: !row.last
        x: texts.x
        anchors.bottom: parent.bottom
        width: row.width - x
        height: 1
        color: look.line
    }

    MouseArea {
        id: hit
        anchors.fill: parent
        z: -1
        hoverEnabled: row.clickable
        enabled: row.clickable
        onClicked: row.clicked()
    }
}
