import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    property bool compact: false
    readonly property var c: Mon.cpu
    readonly property var ci: Mon.info.cpu || ({})
    readonly property int n: Math.max(1, (c.cores || []).length)
    readonly property bool logical: Mon.prefs.logical && n > 1
    readonly property int gridCols: Math.max(1, Math.ceil(Math.sqrt(n * Math.max(1, width / Math.max(1, chartArea.height)))))
    spacing: 14

    PerfHead {
        visible: !page.compact
        Layout.fillWidth: true
        title: "CPU"
        subtitle: page.ci.model || ""
    }

    RowLayout {
        Layout.fillWidth: true
        Text {
            Layout.fillWidth: true
            text: Look.gnu ? "CPU History" : "% Utilization over " + Math.round(Mon.capacity * Mon.interval) + " seconds"
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 12
        }
        Seg {
            visible: page.n > 1 && !Look.gnu
            options: [{ id: "overall", label: "Overall" }, { id: "logical", label: "Logical processors" }]
            current: page.logical ? "logical" : "overall"
            onPicked: function (id) { Mon.prefs.logical = id === "logical" }
        }
    }

    Item {
        id: chartArea
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: page.compact ? 140 : 180

        Chart {
            anchors.fill: parent
            visible: !page.logical || Look.gnu
            max: 100
            fillArea: !Look.gnu
            series: {
                if (Look.gnu) {
                    const out = []
                    for (let i = 0; i < page.n; i++)
                        out.push({ key: "core" + i, color: Look.corePalette[i % Look.corePalette.length], fill: false })
                    return out
                }
                return [{ key: "cpu", color: Look.cpuColor }]
            }
        }

        Grid {
            anchors.fill: parent
            visible: page.logical && !Look.gnu
            columns: page.gridCols
            spacing: 4
            readonly property int rowsN: Math.ceil(page.n / page.gridCols)
            Repeater {
                model: page.logical && !Look.gnu ? page.n : 0
                delegate: Chart {
                    required property int index
                    width: (chartArea.width - (page.gridCols - 1) * 4) / page.gridCols
                    height: (chartArea.height - (parent.rowsN - 1) * 4) / parent.rowsN
                    max: 100
                    grid: true
                    rows: 2
                    cols: 3
                    series: [{ key: "core" + index, color: Look.cpuColor }]
                }
            }
        }
    }

    Flow {
        visible: Look.gnu
        Layout.fillWidth: true
        spacing: 14
        Repeater {
            model: Look.gnu ? page.n : 0
            delegate: Row {
                required property int index
                spacing: 6
                Rectangle {
                    width: 10
                    height: 10
                    radius: 5
                    anchors.verticalCenter: parent.verticalCenter
                    color: Look.corePalette[index % Look.corePalette.length]
                }
                Text {
                    text: "CPU" + (index + 1) + "  " + Mon.pct((page.c.cores || [])[index] || 0)
                    color: Look.text
                    font.family: Look.sans
                    font.pixelSize: 12
                    font.features: { "tnum": 1 }
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 28
        GridLayout {
            Layout.alignment: Qt.AlignTop
            columns: 2
            columnSpacing: 28
            rowSpacing: 10
            Stat { inline: false; label: "Utilization"; value: Mon.pct(page.c.total, 0); swatch: Look.cpuColor }
            Stat { inline: false; label: "Speed"; value: Mon.mhz(page.c.freq) }
            Stat { inline: false; label: "User"; value: Mon.pct(page.c.user) }
            Stat { inline: false; label: "System"; value: Mon.pct(page.c.system) }
            Stat { inline: false; label: "Processes"; value: String(page.c.procs || Mon.procs.length) }
            Stat { inline: false; label: "Threads"; value: String(page.c.threads || 0) }
            Stat { inline: false; label: "Up time"; value: Mon.duration(page.c.uptime) }
            Stat { inline: false; label: "Temperature"; value: page.c.temp !== null && page.c.temp !== undefined ? Math.round(page.c.temp) + " °C" : "Not available" }
        }
        Item { Layout.fillWidth: true }
        GridLayout {
            Layout.alignment: Qt.AlignTop
            columns: 2
            columnSpacing: 18
            rowSpacing: 4
            Repeater {
                id: specs
                readonly property var cells: {
                    const cc = page.ci.caches || {}
                    const rows = [["Base speed", page.ci.max_mhz ? Mon.mhz(page.ci.max_mhz) : page.ci.mhz ? Mon.mhz(page.ci.mhz) : "—"],
                                  ["Sockets", String(page.ci.sockets || 1)], ["Cores", String(page.ci.cores || page.n)],
                                  ["Logical processors", String(page.ci.logical || page.n)],
                                  ["Virtual machine", page.ci.vm ? "Yes" : "No"],
                                  ["Load average", (page.c.load || [0, 0, 0]).map(v => v.toFixed(2)).join("  ")]]
                    for (const k of ["L1", "L2", "L3"])
                        if (cc[k]) rows.push([k + " cache", Mon.bytes(cc[k], 1)])
                    const out = []
                    for (const r of rows) out.push(r[0], r[1])
                    return out
                }
                model: cells.length
                delegate: Text {
                    required property int index
                    text: specs.cells[index] || ""
                    color: index % 2 ? Look.text : Look.sub
                    font.family: Look.sans
                    font.pixelSize: 12
                    font.features: { "tnum": 1 }
                }
            }
        }
    }
}
