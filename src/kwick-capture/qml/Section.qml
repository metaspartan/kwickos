import QtQuick
import KwickCapture

Column {
    id: section
    property string title
    property string note
    default property alias rows: card.data
    width: parent ? parent.width : 400
    spacing: 7

    Look { id: look }

    Text {
        visible: section.title !== ""
        x: look.mac ? 10 : 2
        text: look.mac ? section.title : section.title
        color: look.mac ? look.sub : look.text
        font.family: look.sans
        font.pixelSize: look.mac ? 12 : look.win ? 14 : 13
        font.weight: look.mac ? Font.Medium : Font.DemiBold
    }

    Rectangle {
        width: parent.width
        height: card.implicitHeight
        radius: look.radius
        color: look.card
        border.width: 1
        border.color: look.cardStroke
        Column {
            id: card
            width: parent.width
        }
    }

    Text {
        visible: section.note !== ""
        x: look.mac ? 10 : 2
        width: parent.width - 2 * x
        text: section.note
        color: look.sub
        font.family: look.sans
        font.pixelSize: look.small
        wrapMode: Text.Wrap
        lineHeight: 1.1
    }
}
