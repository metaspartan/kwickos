import QtQuick
import QtQuick.Layouts

RowLayout {
    id: head
    property string title
    property string subtitle
    default property alias extra: tail.data
    spacing: 12

    Text {
        text: head.title
        color: Look.text
        font.family: Look.display
        font.pixelSize: Look.win ? 28 : 20
        font.weight: Look.win ? Font.DemiBold : Font.Bold
    }
    Text {
        Layout.fillWidth: true
        Layout.alignment: Qt.AlignBottom
        Layout.bottomMargin: Look.win ? 4 : 2
        horizontalAlignment: Text.AlignRight
        text: head.subtitle
        color: Look.text
        elide: Text.ElideLeft
        font.family: Look.sans
        font.pixelSize: Look.win ? 16 : 13
    }
    RowLayout {
        id: tail
        spacing: 8
    }
}
