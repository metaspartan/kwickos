import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    property bool compact: false
    readonly property var b: Mon.battery || ({ level: 0, status: "Unknown", plugged: false })
    readonly property var dayPoints: {
        const h = Mon.batteryHistory
        if (!h || !h.points || !h.points.length)
            return []
        return h.points.map(p => p[1])
    }
    spacing: 14

    Component.onCompleted: Mon.send({ cmd: "battery-history" })

    PerfHead {
        visible: !page.compact
        Layout.fillWidth: true
        title: "Battery"
        subtitle: page.b.model || ""
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 16
        BatteryGlyph {
            level: page.b.level
            charging: page.b.status === "Charging"
            implicitWidth: 64
            implicitHeight: 30
        }
        ColumnLayout {
            spacing: 2
            Text {
                text: page.b.level + "%"
                color: Look.text
                font.family: Look.display
                font.pixelSize: 26
                font.weight: Font.DemiBold
            }
            Text {
                text: page.b.status === "Charging" ? (page.b.remaining ? Mon.remaining(page.b.remaining) + " until full" : "Charging")
                    : page.b.status === "Discharging" ? (page.b.remaining ? Mon.remaining(page.b.remaining) + " remaining" : "On battery")
                    : page.b.plugged ? "Power adapter connected" : page.b.status
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 13
            }
        }
    }

    ChartBox {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 120
        title: page.dayPoints.length > 1 ? "Battery level, last 24 hours" : "Battery level"
        max: 100
        timeAxis: page.dayPoints.length < 2
        series: page.dayPoints.length > 1 ? [{ data: page.dayPoints, color: Look.batteryColor }] : [{ key: "battery", color: Look.batteryColor }]
        chart.samples: page.dayPoints.length > 1 ? page.dayPoints.length : Mon.capacity
    }

    GridLayout {
        Layout.fillWidth: true
        columns: page.width > 620 ? 4 : 2
        columnSpacing: 28
        rowSpacing: 10
        Stat { inline: false; label: "Power draw"; value: page.b.power ? page.b.power.toFixed(1) + " W" : "—" }
        Stat { inline: false; label: "Health"; value: page.b.health ? page.b.health + "%" : "—" }
        Stat { inline: false; label: "Cycle count"; value: page.b.cycles ? String(page.b.cycles) : "—" }
        Stat { inline: false; label: "Capacity"; value: page.b.full ? page.b.full.toFixed(1) + " Wh" + (page.b.design ? " of " + page.b.design.toFixed(1) + " Wh" : "") : "—" }
    }
}
