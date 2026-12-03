import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    property bool compact: false
    readonly property var m: Mon.mem
    readonly property real total: Math.max(1, m.total || 1)
    spacing: 14

    PerfHead {
        visible: !page.compact
        Layout.fillWidth: true
        title: "Memory"
        subtitle: Mon.bytes(Mon.info.mem_total || page.m.total, 1)
    }

    ChartBox {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 140
        title: Look.gnu ? "Memory and Swap History" : "Memory usage"
        topLabel: Look.gnu ? "100%" : Mon.bytes(page.m.total, 1)
        max: 100
        series: Look.gnu ? [{ key: "mem", color: Look.memColor, fill: false, width: 2 }, { key: "swap", color: Look.swapColor, fill: false, width: 2 }]
                         : [{ key: "mem", color: Look.memColor }]
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 6
        Text {
            text: "Memory composition"
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 12
        }
        Item {
            id: bar
            Layout.fillWidth: true
            implicitHeight: 22
            readonly property var parts: [
                { v: page.m.app || 0, c: Look.memColor, l: "App memory" },
                { v: page.m.wired || 0, c: Qt.darker(Look.memColor, 1.4), l: "Wired" },
                { v: page.m.compressed || 0, c: Look.swapColor, l: "Compressed" },
                { v: page.m.cached || 0, c: Qt.rgba(Look.memColor.r, Look.memColor.g, Look.memColor.b, 0.35), l: "Cached" }
            ]
            StackBar {
                anchors.fill: parent
                total: page.total
                parts: bar.parts
            }
        }
        Flow {
            Layout.fillWidth: true
            spacing: 16
            Repeater {
                id: legend
                readonly property var items: bar.parts.concat([{ v: page.m.avail || 0, c: Look.track, l: "Available" }])
                model: items.length
                delegate: Row {
                    required property int index
                    readonly property var modelData: legend.items[index]
                    spacing: 6
                    Rectangle {
                        width: 10
                        height: 10
                        radius: 3
                        anchors.verticalCenter: parent.verticalCenter
                        color: modelData.c
                    }
                    Text {
                        text: modelData.l + " " + Mon.bytes(modelData.v, 1)
                        color: Look.sub
                        font.family: Look.sans
                        font.pixelSize: 12
                    }
                }
            }
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: page.width > 620 ? 4 : 2
        columnSpacing: 28
        rowSpacing: 10
        Stat { inline: false; label: "In use"; value: Mon.bytes(page.m.used, 1); swatch: Look.memColor }
        Stat { inline: false; label: "Available"; value: Mon.bytes(page.m.avail, 1) }
        Stat { inline: false; label: "Committed"; value: Mon.bytes(page.m.committed, 1) + " / " + Mon.bytes(page.m.commit_limit, 1) }
        Stat { inline: false; label: "Cached"; value: Mon.bytes(page.m.cached, 1) }
        Stat { inline: false; label: "Swap used"; value: page.m.swap_total ? Mon.bytes(page.m.swap_used, 1) + " / " + Mon.bytes(page.m.swap_total, 1) : "No swap"; swatch: Look.gnu ? Look.swapColor : "transparent" }
        Stat { inline: false; label: page.m.zram ? "Compressed (zram)" : "Compressed"; value: page.m.zram ? Mon.bytes(page.m.compressed, 1) + " for " + Mon.bytes(page.m.zram_orig, 1) : "Not in use" }
        Stat { inline: false; label: "Memory pressure"; value: page.m.level === "critical" ? "High" : page.m.level === "warning" ? "Elevated" : "Normal" }
        Stat { inline: false; label: "Wired"; value: Mon.bytes(page.m.wired, 1) }
    }
}
