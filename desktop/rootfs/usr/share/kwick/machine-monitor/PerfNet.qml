import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    property string name
    property bool compact: false
    readonly property var n: {
        for (const x of Mon.net)
            if (x.name === name) return x
        return { name: name, kind: "", rx: 0, tx: 0, rxt: 0, txt: 0, ip: "", mac: "", speed: null, up: false }
    }
    spacing: 14

    PerfHead {
        visible: !page.compact
        Layout.fillWidth: true
        title: Mon.netName(page.n)
        subtitle: page.n.name
    }

    ChartBox {
        id: box
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 160
        title: "Throughput"
        topLabel: (Mon.revision, Mon.rate(box.chart.ceiling))
        max: 0
        chart.floor: 12500
        series: [{ key: "net.rx." + page.name, color: Look.netColor }, { key: "net.tx." + page.name, color: Look.netSendColor, fill: false }]
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 28
        GridLayout {
            Layout.alignment: Qt.AlignTop
            columns: 2
            columnSpacing: 28
            rowSpacing: 10
            Stat { inline: false; label: "Receive"; value: Mon.rate(page.n.rx); swatch: Look.netColor }
            Stat { inline: false; label: "Send"; value: Mon.rate(page.n.tx); swatch: Look.netSendColor }
            Stat { inline: false; label: "Received"; value: Mon.bytes(page.n.rxt, 1) }
            Stat { inline: false; label: "Sent"; value: Mon.bytes(page.n.txt, 1) }
        }
        Item { Layout.fillWidth: true }
        GridLayout {
            Layout.alignment: Qt.AlignTop
            columns: 2
            columnSpacing: 18
            rowSpacing: 4
            Repeater {
                id: facts
                readonly property var cells: ["Adapter name", page.n.name, "Connection type", Mon.netName(page.n), "Status", page.n.up ? "Connected" : "Not connected",
                        "IPv4 address", page.n.ip || "—", "Hardware address", page.n.mac || "—", "Link speed", page.n.speed ? (page.n.speed >= 1000 ? page.n.speed / 1000 + " Gbps" : page.n.speed + " Mbps") : "—"]
                model: cells.length
                delegate: Text {
                    required property int index
                    text: String(facts.cells[index])
                    color: index % 2 ? Look.text : Look.sub
                    font.family: Look.sans
                    font.pixelSize: 12
                }
            }
        }
    }
}
