import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    property string name
    property int index: 0
    property bool compact: false
    readonly property var d: {
        for (const x of Mon.disks)
            if (x.name === name) return x
        return { name: name, model: "", size: 0, kind: "", r: 0, w: 0, busy: 0, resp: 0, rt: 0, wt: 0 }
    }
    readonly property var vols: Mon.volumes.filter(v => v.disk === name)
    spacing: 14

    PerfHead {
        visible: !page.compact
        Layout.fillWidth: true
        title: Mon.diskTitle(page.index, page.d)
        subtitle: page.d.model || page.d.kind
    }

    ChartBox {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 110
        title: "Active time"
        max: 100
        series: [{ key: "disk.busy." + page.name, color: Look.diskColor }]
    }

    ChartBox {
        id: rates
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 90
        title: "Disk transfer rate"
        topLabel: (Mon.revision, Mon.diskRate(rates.chart.ceiling))
        max: 0
        chart.floor: 1048576
        timeAxis: false
        series: [{ key: "disk.r." + page.name, color: Look.diskColor }, { key: "disk.w." + page.name, color: Look.diskWriteColor, fill: false }]
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 28
        GridLayout {
            Layout.alignment: Qt.AlignTop
            columns: 2
            columnSpacing: 28
            rowSpacing: 10
            Stat { inline: false; label: "Active time"; value: Mon.pct(page.d.busy, 0) }
            Stat { inline: false; label: "Average response time"; value: page.d.resp.toFixed(1) + " ms" }
            Stat { inline: false; label: "Read speed"; value: Mon.diskRate(page.d.r); swatch: Look.diskColor }
            Stat { inline: false; label: "Write speed"; value: Mon.diskRate(page.d.w); swatch: Look.diskWriteColor }
            Stat { inline: false; label: "Data read"; value: Mon.bytes(page.d.rt, 1) }
            Stat { inline: false; label: "Data written"; value: Mon.bytes(page.d.wt, 1) }
        }
        Item { Layout.fillWidth: true }
        ColumnLayout {
            Layout.alignment: Qt.AlignTop
            Layout.preferredWidth: 260
            spacing: 6
            Text { text: "Capacity  " + Mon.bytes(page.d.size, 1); color: Look.text; font.family: Look.sans; font.pixelSize: 12 }
            Text { text: "Type  " + page.d.kind; color: Look.text; font.family: Look.sans; font.pixelSize: 12 }
            Repeater {
                model: page.vols.length
                delegate: ColumnLayout {
                    required property int index
                    readonly property var modelData: page.vols[index] || ({ point: "", free: 0, total: 0, used: 0 })
                    Layout.fillWidth: true
                    spacing: 3
                    RowLayout {
                        Layout.fillWidth: true
                        Text {
                            Layout.fillWidth: true
                            text: modelData.point
                            color: Look.text
                            elide: Text.ElideMiddle
                            font.family: Look.sans
                            font.pixelSize: 12
                        }
                        Text {
                            text: Mon.bytes(modelData.free, 1) + " free"
                            color: Look.sub
                            font.family: Look.sans
                            font.pixelSize: 11
                        }
                    }
                    StackBar {
                        Layout.fillWidth: true
                        implicitHeight: 6
                        total: modelData.total
                        parts: [{ v: modelData.used, c: modelData.used / modelData.total > 0.9 ? Look.bad : Look.diskColor }]
                    }
                }
            }
        }
    }
}
