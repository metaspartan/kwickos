import QtQuick

Canvas {
    id: c
    property color ink: Theme.sub
    implicitWidth: 10
    implicitHeight: 13
    onInkChanged: requestPaint()
    onPaint: {
        var g = getContext("2d")
        g.reset()
        g.strokeStyle = String(c.ink)
        g.fillStyle = String(c.ink)
        g.lineWidth = 1.5
        g.beginPath()
        g.moveTo(2.6, 6)
        g.lineTo(2.6, 4.2)
        g.arc(5, 4.2, 2.4, Math.PI, 0, false)
        g.lineTo(7.4, 6)
        g.stroke()
        g.beginPath()
        g.moveTo(1.5, 6)
        g.lineTo(8.5, 6)
        g.quadraticCurveTo(9.6, 6, 9.6, 7.1)
        g.lineTo(9.6, 11.4)
        g.quadraticCurveTo(9.6, 12.5, 8.5, 12.5)
        g.lineTo(1.5, 12.5)
        g.quadraticCurveTo(0.4, 12.5, 0.4, 11.4)
        g.lineTo(0.4, 7.1)
        g.quadraticCurveTo(0.4, 6, 1.5, 6)
        g.closePath()
        g.fill()
    }
}
