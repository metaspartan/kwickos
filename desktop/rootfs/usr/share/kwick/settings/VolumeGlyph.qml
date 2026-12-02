import QtQuick

Canvas {
    id: g
    property int waves: 3
    property bool muted: false
    property bool mic: false
    property color ink: Theme.sub
    implicitWidth: 18
    implicitHeight: 18
    antialiasing: true
    onWavesChanged: requestPaint()
    onMutedChanged: requestPaint()
    onInkChanged: requestPaint()
    onMicChanged: requestPaint()

    onPaint: {
        var c = getContext("2d")
        c.reset()
        var s = Math.min(width, height) / 18
        c.scale(s, s)
        c.strokeStyle = String(g.ink)
        c.fillStyle = String(g.ink)
        c.lineWidth = 1.5
        c.lineCap = "round"
        c.lineJoin = "round"
        if (g.mic) {
            c.beginPath()
            c.moveTo(7.2, 2.5)
            c.arcTo(10.8, 2.5, 10.8, 6, 1.8)
            c.lineTo(10.8, 8.8)
            c.arc(9, 8.8, 1.8, 0, Math.PI)
            c.lineTo(7.2, 4.3)
            c.arc(9, 4.3, 1.8, Math.PI, 2 * Math.PI)
            c.fill()
            c.beginPath()
            c.arc(9, 8.4, 4.4, 0.1 * Math.PI, 0.9 * Math.PI)
            c.stroke()
            c.beginPath()
            c.moveTo(9, 12.9)
            c.lineTo(9, 15.5)
            c.stroke()
        } else {
            c.beginPath()
            c.moveTo(2, 6.6)
            c.lineTo(4.8, 6.6)
            c.lineTo(8.6, 3.2)
            c.lineTo(8.6, 14.8)
            c.lineTo(4.8, 11.4)
            c.lineTo(2, 11.4)
            c.closePath()
            c.fill()
            if (!g.muted) {
                for (var i = 1; i <= g.waves; i++) {
                    c.beginPath()
                    c.arc(8.2, 9, 2.6 * i + 0.4, -0.3 * Math.PI, 0.3 * Math.PI)
                    c.stroke()
                }
            }
        }
        if (g.muted) {
            c.beginPath()
            if (g.mic) {
                c.moveTo(3.5, 2.5)
                c.lineTo(14.5, 15.5)
            } else {
                c.moveTo(11.5, 6.5)
                c.lineTo(16.5, 11.5)
                c.moveTo(16.5, 6.5)
                c.lineTo(11.5, 11.5)
            }
            c.stroke()
        }
    }
}
