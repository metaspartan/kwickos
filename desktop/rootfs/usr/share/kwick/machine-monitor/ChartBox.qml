import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: box
    property string title
    property string topLabel: chart.max > 0 ? "100%" : ""
    property bool timeAxis: true
    property string empty: ""
    property alias chart: chart
    property alias series: chart.series
    property alias max: chart.max
    property alias stacked: chart.stacked
    spacing: 4

    RowLayout {
        visible: box.title !== "" || box.topLabel !== ""
        Layout.fillWidth: true
        Text {
            Layout.fillWidth: true
            text: box.title
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 12
            elide: Text.ElideRight
        }
        Text {
            text: box.topLabel
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 12
        }
    }

    Chart {
        id: chart
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 60
        Text {
            visible: box.empty !== ""
            anchors.centerIn: parent
            width: parent.width - 32
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.WordWrap
            text: box.empty
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: Look.body
        }
    }

    RowLayout {
        visible: box.timeAxis
        Layout.fillWidth: true
        Text {
            Layout.fillWidth: true
            text: Math.round(Mon.capacity * Mon.interval) + " seconds"
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 11
        }
        Text {
            text: "0"
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 11
        }
    }
}
