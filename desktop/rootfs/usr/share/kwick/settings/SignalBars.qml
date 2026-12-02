import QtQuick

Canvas {
    id: c
    property int level: 3
    property color ink: Theme.text
    property color dim: Theme.faint
    implicitWidth: 18
    implicitHeight: 14
    onLevelChanged: requestPaint()
    onInkChanged: requestPaint()
    onDimChanged: requestPaint()
    onWidthChanged: requestPaint()
    onPaint: {
        var g = getContext("2d")
        g.reset()
        var s = Math.min(width / 18, height / 14)
        g.save()
        g.translate((width - 18 * s) / 2, (height - 14 * s) / 2)
        g.scale(s, s)
        var cx = 9, cy = 12.6
        var a0 = Math.PI * 1.25, a1 = Math.PI * 1.75
        for (var i = 0; i < 3; i++) {
            var r0 = 3.3 + i * 3.6
            var r1 = r0 + 2.3
            g.beginPath()
            g.arc(cx, cy, r1, a0, a1, false)
            g.arc(cx, cy, r0, a1, a0, true)
            g.closePath()
            g.fillStyle = String(i < c.level ? c.ink : c.dim)
            g.fill()
        }
        g.beginPath()
        g.moveTo(cx, cy + 0.6)
        g.arc(cx, cy, 2.2, a0, a1, false)
        g.closePath()
        g.fillStyle = String(c.ink)
        g.fill()
        g.restore()
    }
}
