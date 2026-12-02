import QtQuick

Canvas {
    id: bar
    property var parts: []
    property real total: 1
    property real radius: Look.win ? 2 : height / 2 > 6 ? 6 : height / 2
    property color track: Look.track
    property color stroke: Look.win ? Look.chartBorder : "transparent"
    implicitHeight: 8
    antialiasing: true
    renderStrategy: Canvas.Cooperative

    onPartsChanged: requestPaint()
    onTotalChanged: requestPaint()
    onTrackChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    onPaint: {
        const ctx = getContext("2d")
        ctx.reset()
        const w = width, h = height
        if (w <= 0 || h <= 0)
            return
        const r = Math.min(radius, h / 2, w / 2)
        ctx.save()
        ctx.beginPath()
        ctx.roundedRect(0, 0, w, h, r, r)
        ctx.closePath()
        ctx.fillStyle = track
        ctx.fill()
        ctx.clip()
        let x = 0
        const t = Math.max(1, total)
        for (const p of parts) {
            const pw = w * Math.max(0, Math.min(1, (Number(p.v) || 0) / t))
            if (pw <= 0)
                continue
            ctx.fillStyle = Qt.lighter(p.c, 1.0)
            ctx.fillRect(x, 0, Math.min(pw, w - x), h)
            x += pw
            if (x >= w)
                break
        }
        ctx.restore()
        if (stroke.a > 0) {
            ctx.beginPath()
            ctx.roundedRect(0.5, 0.5, w - 1, h - 1, r, r)
            ctx.strokeStyle = stroke
            ctx.lineWidth = 1
            ctx.stroke()
        }
    }
}
