import QtQuick
import QtQuick.Layouts

Item {
    id: stat
    property string label
    property string value
    property color swatch: "transparent"
    property bool big: Look.win
    property bool inline: Look.mac
    implicitWidth: inline ? row.implicitWidth : col.implicitWidth
    implicitHeight: inline ? row.implicitHeight : col.implicitHeight

    RowLayout {
        id: row
        visible: stat.inline
        width: parent.width
        spacing: 6
        Rectangle {
            visible: stat.swatch.a > 0
            implicitWidth: 9
            implicitHeight: 9
            radius: 2
            color: stat.swatch
        }
        Text {
            Layout.fillWidth: true
            text: stat.label + ":"
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 12
            elide: Text.ElideRight
        }
        Text {
            text: stat.value
            color: stat.swatch.a > 0 ? stat.swatch : Look.text
            font.family: Look.sans
            font.pixelSize: 12
            font.weight: Font.DemiBold
            font.features: { "tnum": 1 }
        }
    }

    Column {
        id: col
        visible: !stat.inline
        spacing: 0
        Row {
            spacing: 6
            Rectangle {
                visible: stat.swatch.a > 0
                width: 3
                height: 12
                radius: 1.5
                anchors.verticalCenter: parent.verticalCenter
                color: stat.swatch
            }
            Text {
                text: stat.label
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 12
            }
        }
        Text {
            text: stat.value
            color: Look.text
            font.family: Look.sans
            font.pixelSize: stat.big ? 20 : 15
            font.weight: Look.gnu ? Font.Medium : Font.Normal
            font.features: { "tnum": 1 }
        }
    }
}
