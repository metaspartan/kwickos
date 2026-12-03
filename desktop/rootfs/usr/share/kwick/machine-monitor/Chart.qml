import QtQuick

Item {
    id: chart

    property var series: []
    property real max: 100
    property real floor: 1
    property bool stacked: false
    property bool grid: true
    property bool curved: true
    property bool fillArea: true
    property real lineWidth: Look.win ? 1.2 : 1.6
    property real radius: Look.win ? 0 : Look.mac ? 6 : 8
    property color background: Look.chartBg
    property color gridColor: Look.chartGrid
    property color borderColor: Look.chartBorder
    property int samples: Mon.capacity
    property int rows: 4
    property int cols: Look.win ? 10 : 6
    property bool frame: true
    property real ceiling: max > 0 ? max : 1
    readonly property bool live: visible && width > 0 && height > 0 && !Mon.hidden
    property bool stale: true

    implicitWidth: 200
    implicitHeight: 100

    function values(s) {
        if (s.data)
            return s.data
        return Mon.series(s.key)
    }

    function onscreen() {
        const w = canvas.Window.window
        if (!w)
            return true
        const p = chart.mapToItem(null, 0, 0)
        return p.x < w.width && p.y < w.height && p.x + width > 0 && p.y + height > 0
    }

    function refresh() {
        if (!live || !onscreen()) {
            stale = true
            return
        }
        stale = false
        const top = computeTop()
        if (top !== ceiling)
            ceiling = top
        canvas.requestPaint()
    }

    function computeTop() {
        if (max > 0)
            return max
        let m = 0
        if (stacked) {
            const n = series.length ? values(series[0]).length : 0
            for (let i = 0; i < n; i++) {
                let sum = 0
                for (const s of series)
                    sum += values(s)[i] || 0
                if (sum > m) m = sum
            }
        } else {
            for (const s of series) {
                const a = values(s)
                for (let i = 0; i < a.length; i++)
                    if (a[i] > m) m = a[i]
            }
        }
        m = Math.max(m, floor)
        const p = Math.pow(10, Math.floor(Math.log(m) / Math.LN10))
        const steps = [1, 2, 2.5, 5, 10]
        for (const s of steps)
            if (m <= s * p)
                return s * p
        return 10 * p
    }

    Connections {
        target: Mon
        function onTicked() { chart.refresh() }
        function onScrolled() { if (chart.stale) chart.refresh() }
    }

    onLiveChanged: if (live && stale) refresh()
    onSeriesChanged: refresh()
    onMaxChanged: refresh()
    onFloorChanged: refresh()
    onStackedChanged: refresh()
    onSamplesChanged: refresh()
    onBackgroundChanged: refresh()
    onGridColorChanged: refresh()
    onBorderColorChanged: refresh()
    Component.onCompleted: refresh()

    Canvas {
        id: canvas
        anchors.fill: parent
        antialiasing: true
        renderStrategy: Canvas.Immediate
        onWidthChanged: chart.refresh()
        onHeightChanged: chart.refresh()

        function path(ctx, pts, close, base) {
            if (!pts.length)
                return
            ctx.moveTo(pts[0][0], pts[0][1])
            if (chart.curved && pts.length > 2) {
                for (let i = 1; i < pts.length - 1; i++) {
                    const mx = (pts[i][0] + pts[i + 1][0]) / 2
                    const my = (pts[i][1] + pts[i + 1][1]) / 2
                    ctx.quadraticCurveTo(pts[i][0], pts[i][1], mx, my)
                }
                ctx.lineTo(pts[pts.length - 1][0], pts[pts.length - 1][1])
            } else {
                for (let i = 1; i < pts.length; i++)
                    ctx.lineTo(pts[i][0], pts[i][1])
            }
            if (close) {
                if (base) {
                    for (let i = base.length - 1; i >= 0; i--)
                        ctx.lineTo(base[i][0], base[i][1])
                } else {
                    ctx.lineTo(pts[pts.length - 1][0], height)
                    ctx.lineTo(pts[0][0], height)
                }
                ctx.closePath()
            }
        }

        onPaint: {
            const ctx = getContext("2d")
            const w = width, h = height
            ctx.reset()
            if (w <= 0 || h <= 0)
                return
            const r = Math.min(chart.radius, w / 2, h / 2)
            ctx.save()
            ctx.beginPath()
            if (r > 0)
                ctx.roundedRect(0, 0, w, h, r, r)
            else
                ctx.rect(0, 0, w, h)
            ctx.closePath()
            ctx.fillStyle = chart.background
            ctx.fill()
            ctx.clip()
            if (chart.grid) {
                ctx.strokeStyle = chart.gridColor
                ctx.lineWidth = 1
                ctx.beginPath()
                for (let i = 1; i < chart.rows; i++) {
                    const y = Math.round(h * i / chart.rows) + 0.5
                    ctx.moveTo(0, y)
                    ctx.lineTo(w, y)
                }
                for (let i = 1; i < chart.cols; i++) {
                    const x = Math.round(w * i / chart.cols) + 0.5
                    ctx.moveTo(x, 0)
                    ctx.lineTo(x, h)
                }
                ctx.stroke()
            }
            const top = chart.ceiling > 0 ? chart.ceiling : 1
            const step = w / Math.max(1, chart.samples - 1)
            let below = null
            const sums = []
            for (let si = 0; si < chart.series.length; si++) {
                const s = chart.series[si]
                const a = chart.values(s)
                if (!a.length)
                    continue
                const n = Math.min(a.length, chart.samples)
                const off = a.length - n
                const pts = []
                const base = []
                for (let i = 0; i < n; i++) {
                    let v = Number(a[off + i]) || 0
                    const prev = chart.stacked ? (sums[i] || 0) : 0
                    v += prev
                    if (chart.stacked)
                        sums[i] = v
                    const x = w - (n - 1 - i) * step
                    pts.push([x, h - Math.min(1, v / top) * (h - 1)])
                    base.push([x, h - Math.min(1, prev / top) * (h - 1)])
                }
                const color = Qt.lighter(s.color, 1.0)
                if (chart.fillArea && s.fill !== false) {
                    ctx.beginPath()
                    path(ctx, pts, true, chart.stacked && si > 0 ? base : null)
                    ctx.fillStyle = Qt.rgba(color.r, color.g, color.b, s.alpha !== undefined ? s.alpha : (Look.win ? 0.12 : 0.28))
                    ctx.fill()
                }
                ctx.beginPath()
                path(ctx, pts, false)
                ctx.strokeStyle = color
                ctx.lineWidth = s.width || chart.lineWidth
                ctx.lineJoin = "round"
                ctx.lineCap = "round"
                ctx.stroke()
            }
            ctx.restore()
            if (chart.frame) {
                ctx.beginPath()
                if (r > 0)
                    ctx.roundedRect(0.5, 0.5, w - 1, h - 1, r, r)
                else
                    ctx.rect(0.5, 0.5, w - 1, h - 1)
                ctx.strokeStyle = chart.borderColor
                ctx.lineWidth = 1
                ctx.stroke()
            }
        }
    }
}
