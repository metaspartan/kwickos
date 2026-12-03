import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    property string card
    property int index: 0
    property bool compact: false
    readonly property var g: {
        for (const x of Mon.gpus)
            if (x.card === card) return x
        for (const y of (Mon.info.gpus || []))
            if (y.card === card) return Object.assign({ busy: null }, y)
        return { card: card, name: "GPU", busy: null }
    }
    readonly property bool hasBusy: g.busy !== null && g.busy !== undefined
    readonly property bool hasVram: !!g.vram_total
    readonly property var engines: {
        const e = g.engines || {}
        return Object.keys(e).sort().map(k => ({ name: k, v: e[k] }))
    }
    function val(v, unit, digits) {
        return v === null || v === undefined ? "Not available" : Number(v).toFixed(digits || 0) + unit
    }
    spacing: 14

    PerfHead {
        visible: !page.compact
        Layout.fillWidth: true
        title: Mon.gpuTitle(page.index)
        subtitle: page.g.name
    }

    ChartBox {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.minimumHeight: 140
        title: "Utilization"
        max: 100
        series: page.hasBusy ? [{ key: "gpu." + page.card, color: Look.gpuColor }] : []
        empty: page.hasBusy ? "" : page.g.driver === "nvidia" || page.g.vendor === "NVIDIA" ? "GPU usage needs the NVIDIA driver’s nvidia-smi tool." : "This GPU doesn’t report its usage" + (page.g.driver ? " (" + page.g.driver + ")" : "") + "."
    }

    ChartBox {
        visible: page.hasVram
        Layout.fillWidth: true
        Layout.preferredHeight: 110
        title: "Dedicated GPU memory"
        topLabel: Mon.bytes(page.g.vram_total || 0, 1)
        max: 100
        timeAxis: false
        series: [{ key: "vram." + page.card, color: Qt.darker(Look.gpuColor, 1.2) }]
    }

    Flow {
        visible: page.engines.length > 0
        Layout.fillWidth: true
        spacing: 16
        Repeater {
            model: page.engines.length
            delegate: ColumnLayout {
                required property int index
                readonly property var modelData: page.engines[index] || ({ name: "", v: 0 })
                spacing: 3
                Text {
                    text: modelData.name.charAt(0).toUpperCase() + modelData.name.slice(1) + "  " + Mon.pct(modelData.v, 0)
                    color: Look.sub
                    font.family: Look.sans
                    font.pixelSize: 11
                }
                StackBar {
                    Layout.preferredWidth: 110
                    implicitHeight: 5
                    total: 100
                    parts: [{ v: modelData.v, c: Look.gpuColor }]
                }
            }
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: page.width > 620 ? 4 : 2
        columnSpacing: 28
        rowSpacing: 10
        Stat { inline: false; label: "Utilization"; value: page.hasBusy ? Mon.pct(page.g.busy, 0) : "Not available"; swatch: Look.gpuColor }
        Stat { inline: false; label: "Dedicated memory"; value: page.hasVram ? Mon.bytes(page.g.vram_used, 1) + " / " + Mon.bytes(page.g.vram_total, 1) : "Shared with system" }
        Stat { inline: false; label: "Shared memory"; value: page.g.gtt_used !== null && page.g.gtt_used !== undefined ? Mon.bytes(page.g.gtt_used, 1) + (page.g.gtt_total ? " / " + Mon.bytes(page.g.gtt_total, 1) : "") : "—" }
        Stat { inline: false; label: "Clock"; value: page.g.freq ? Mon.mhz(page.g.freq) + (page.g.max_freq ? " of " + Mon.mhz(page.g.max_freq) : "") : "Not available" }
        Stat { inline: false; label: "Temperature"; value: page.val(page.g.temp, " °C") }
        Stat { inline: false; label: "Power"; value: page.val(page.g.power, " W", 1) }
        Stat { inline: false; label: "Driver"; value: page.g.driver || "—" }
        Stat { inline: false; label: "Apps using it"; value: page.g.clients !== undefined ? String(page.g.clients) : "—" }
    }
}
