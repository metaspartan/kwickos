import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Item {
    id: chart

    property var history: ({})
    property bool days: false
    property string kind: "level"
    readonly property var buckets: history.buckets || []
    readonly property real from: history.from || 0
    readonly property real to: history.to || 0
    readonly property int slots: days ? buckets.length : 96
    readonly property real ceiling: kind === "level" ? 100 : Math.max(10, Math.ceil(peak() / 10) * 10)
    property int hover: -1

    implicitHeight: 150
    Layout.fillWidth: true

    function peak() {
        var m = 0
        for (var i = 0; i < buckets.length; i++)
            m = Math.max(m, buckets[i].used || 0)
        return m
    }

    function levels() {
        var pts = history.points || []
        var out = []
        if (to <= from)
            return out
        var step = (to - from) / slots
        var j = 0
        var last = null
        var now = Date.now() / 1000
        for (var i = 0; i < slots; i++) {
            var end = from + (i + 1) * step
            var charging = false
            while (j < pts.length && pts[j][0] < end) {
                last = pts[j]
                if (pts[j][2] === 1)
                    charging = true
                j++
            }
            var start = from + i * step
            if (last === null || start > now)
                out.push(null)
            else
                out.push({ v: last[1], c: charging || last[2] === 1 })
        }
        return out
    }

    function values() {
        if (kind === "level")
            return levels()
        return buckets.map(function (b) { return { v: b.used || 0, c: false } })
    }

    function label(i) {
        if (days) {
            var d = new Date((from + i * 86400 + 43200) * 1000)
            return Qt.formatDate(d, "ddd")
        }
        return Qt.formatTime(new Date((from + i * 3600) * 1000), "h AP")
    }

    readonly property var series: values()
    readonly property real plotLeft: 0
    readonly property real plotRight: width - 40
    readonly property real plotTop: 6
    readonly property real plotBottom: height - 22

    onSeriesChanged: canvas.requestPaint()
    onWidthChanged: canvas.requestPaint()
    onHoverChanged: canvas.requestPaint()

    Connections {
        target: Theme
        function onLightChanged() { canvas.requestPaint() }
        function onColorsChanged() { canvas.requestPaint() }
    }

    Canvas {
        id: canvas
        anchors.fill: parent
        onPaint: {
            var ctx = getContext("2d")
            ctx.reset()
            var L = chart.plotLeft, R = chart.plotRight, T = chart.plotTop, B = chart.plotBottom
            ctx.strokeStyle = Theme.line
            ctx.lineWidth = 1
            ctx.setLineDash([2, 3])
            for (var g = 0; g <= 2; g++) {
                var y = Math.round(T + (B - T) * g / 2) + 0.5
                ctx.beginPath()
                ctx.moveTo(L, y)
                ctx.lineTo(R, y)
                ctx.stroke()
            }
            ctx.setLineDash([])
            var s = chart.series
            var n = s.length
            if (n === 0)
                return
            var slot = (R - L) / n
            var gap = chart.days ? Math.min(14, slot * 0.35) : Math.max(1, Math.min(2, slot * 0.25))
            for (var i = 0; i < n; i++) {
                if (!s[i] || s[i].v <= 0)
                    continue
                var h = (B - T) * Math.min(1, s[i].v / chart.ceiling)
                var x = L + i * slot + gap / 2
                var w = Math.max(1, slot - gap)
                var base = chart.kind === "level" ? Theme.good : Theme.accent
                ctx.globalAlpha = (chart.hover >= 0 && chart.hover !== i) ? 0.55 : 1
                ctx.fillStyle = base
                if (chart.kind === "level" && s[i].c)
                    ctx.globalAlpha *= 0.5
                var r = Math.min(chart.days ? 4 : 1.5, w / 2, h / 2)
                ctx.beginPath()
                ctx.moveTo(x, B)
                ctx.lineTo(x, B - h + r)
                ctx.arcTo(x, B - h, x + r, B - h, r)
                ctx.lineTo(x + w - r, B - h)
                ctx.arcTo(x + w, B - h, x + w, B - h + r, r)
                ctx.lineTo(x + w, B)
                ctx.closePath()
                ctx.fill()
            }
            ctx.globalAlpha = 1
        }
    }

    Repeater {
        model: 3
        delegate: Text {
            required property int index
            x: chart.plotRight + 8
            y: chart.plotTop + (chart.plotBottom - chart.plotTop) * index / 2 - height / 2
            text: chart.kind === "level" ? (100 - index * 50) + "%" : Math.round(chart.ceiling * (1 - index / 2)) + "%"
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 10
        }
    }

    Repeater {
        model: chart.days ? chart.slots : 4
        delegate: Text {
            required property int index
            readonly property real slot: (chart.plotRight - chart.plotLeft) / (chart.days ? chart.slots : 4)
            x: chart.days ? chart.plotLeft + slot * index + slot / 2 - width / 2 : chart.plotLeft + slot * index
            y: chart.plotBottom + 5
            text: chart.days ? chart.label(index) : chart.label(index * 6)
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 10
        }
    }

    MouseArea {
        id: area
        x: chart.plotLeft
        width: chart.plotRight - chart.plotLeft
        height: chart.plotBottom
        hoverEnabled: true
        onPositionChanged: mouse => chart.hover = Math.max(0, Math.min(chart.series.length - 1, Math.floor(mouse.x / (width / Math.max(1, chart.series.length)))))
        onPressed: mouse => { if (Touch.active) chart.hover = Math.max(0, Math.min(chart.series.length - 1, Math.floor(mouse.x / (width / Math.max(1, chart.series.length))))) }
        onExited: if (!Touch.active) chart.hover = -1
    }

    Rectangle {
        visible: chart.hover >= 0 && chart.series.length > 0 && !!chart.series[chart.hover]
        readonly property real slot: (chart.plotRight - chart.plotLeft) / Math.max(1, chart.series.length)
        x: Math.max(0, Math.min(chart.plotRight - width, chart.plotLeft + slot * chart.hover + slot / 2 - width / 2))
        y: -24
        width: tip.implicitWidth + 16
        height: 22
        radius: 6
        color: Theme.popup
        border.width: 1
        border.color: Theme.lineStrong
        Text {
            id: tip
            anchors.centerIn: parent
            text: {
                var v = chart.series[chart.hover]
                if (!v)
                    return ""
                var t = chart.from + (chart.to - chart.from) / chart.series.length * chart.hover
                var when = chart.days ? Qt.formatDate(new Date(t * 1000 + 43200000), "ddd d MMM") : Qt.formatTime(new Date(t * 1000), "h:mm AP")
                return when + "  ·  " + (chart.kind === "level" ? Math.round(v.v) + "%" + (v.c ? " charging" : "") : v.v.toFixed(1) + "% used")
            }
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: 11
        }
    }
}
