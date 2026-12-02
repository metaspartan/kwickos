import QtQuick

Canvas {
    id: g
    property string kind: "speakers"
    property color ink: Theme.text
    property real weight: 1.6
    implicitWidth: 20
    implicitHeight: 20
    antialiasing: true
    onKindChanged: requestPaint()
    onInkChanged: requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()

    function rr(c, x, y, w, h, r) {
        c.beginPath()
        c.moveTo(x + r, y)
        c.lineTo(x + w - r, y)
        c.arcTo(x + w, y, x + w, y + r, r)
        c.lineTo(x + w, y + h - r)
        c.arcTo(x + w, y + h, x + w - r, y + h, r)
        c.lineTo(x + r, y + h)
        c.arcTo(x, y + h, x, y + h - r, r)
        c.lineTo(x, y + r)
        c.arcTo(x, y, x + r, y, r)
        c.closePath()
    }

    function mic(c, y0) {
        rr(c, 9, y0, 6, 10.5, 3)
        c.stroke()
        c.beginPath()
        c.arc(12, y0 + 6.5, 6, 0.15 * Math.PI, 0.85 * Math.PI)
        c.stroke()
        c.beginPath()
        c.moveTo(12, y0 + 12.6)
        c.lineTo(12, y0 + 16)
        c.moveTo(9, y0 + 16)
        c.lineTo(15, y0 + 16)
        c.stroke()
    }

    function phones(c) {
        c.beginPath()
        c.arc(12, 13, 8, Math.PI, 0)
        c.stroke()
        rr(c, 3, 12.5, 4.2, 7.5, 1.6)
        c.stroke()
        rr(c, 16.8, 12.5, 4.2, 7.5, 1.6)
        c.stroke()
    }

    onPaint: {
        var c = getContext("2d")
        c.reset()
        var s = Math.min(width, height) / 24
        c.scale(s, s)
        c.translate((width / s - 24) / 2, (height / s - 24) / 2)
        c.strokeStyle = String(g.ink)
        c.fillStyle = String(g.ink)
        c.lineWidth = g.weight / s
        c.lineCap = "round"
        c.lineJoin = "round"
        switch (g.kind) {
        case "headphones":
            phones(c)
            break
        case "headset":
            phones(c)
            c.beginPath()
            c.moveTo(5, 20)
            c.quadraticCurveTo(6, 22.2, 11, 22)
            c.stroke()
            c.beginPath()
            c.arc(12.4, 22, 1.4, 0, 2 * Math.PI)
            c.fill()
            break
        case "display":
            rr(c, 2.5, 4, 19, 12.5, 1.8)
            c.stroke()
            c.beginPath()
            c.moveTo(12, 16.5)
            c.lineTo(12, 19.8)
            c.moveTo(8, 20)
            c.lineTo(16, 20)
            c.stroke()
            break
        case "digital":
        case "line":
            c.beginPath()
            c.arc(7, 12, 3.6, 0, 2 * Math.PI)
            c.stroke()
            rr(c, 10.6, 10.2, 7, 3.6, 1)
            c.stroke()
            c.beginPath()
            c.moveTo(17.6, 12)
            c.lineTo(21, 12)
            c.stroke()
            break
        case "usb":
            rr(c, 5, 6, 14, 13, 2.4)
            c.stroke()
            c.beginPath()
            c.arc(12, 14.5, 2.6, 0, 2 * Math.PI)
            c.stroke()
            c.beginPath()
            c.moveTo(9, 3)
            c.lineTo(9, 6)
            c.moveTo(15, 3)
            c.lineTo(15, 6)
            c.stroke()
            break
        case "network":
            c.beginPath()
            c.arc(12, 19, 1.5, 0, 2 * Math.PI)
            c.fill()
            for (var i = 1; i <= 3; i++) {
                c.beginPath()
                c.arc(12, 19, 4 * i, 1.25 * Math.PI, 1.75 * Math.PI)
                c.stroke()
            }
            break
        case "virtual":
            c.beginPath()
            var pts = [[3, 12], [6, 12], [8, 6], [11, 18], [14, 4], [16.5, 16], [18.5, 12], [21, 12]]
            c.moveTo(pts[0][0], pts[0][1])
            for (var k = 1; k < pts.length; k++)
                c.lineTo(pts[k][0], pts[k][1])
            c.stroke()
            break
        case "microphone":
        case "internal-mic":
        case "usb-mic":
            mic(c, 3)
            break
        case "webcam":
            c.beginPath()
            c.arc(12, 10, 6.5, 0, 2 * Math.PI)
            c.stroke()
            c.beginPath()
            c.arc(12, 10, 2.4, 0, 2 * Math.PI)
            c.stroke()
            c.beginPath()
            c.moveTo(8, 21)
            c.lineTo(16, 21)
            c.moveTo(12, 16.5)
            c.lineTo(12, 21)
            c.stroke()
            break
        default:
            rr(c, 6, 2.5, 12, 19, 2.6)
            c.stroke()
            c.beginPath()
            c.arc(12, 14.6, 3.6, 0, 2 * Math.PI)
            c.stroke()
            c.beginPath()
            c.arc(12, 7, 1.3, 0, 2 * Math.PI)
            c.fill()
        }
    }
}
