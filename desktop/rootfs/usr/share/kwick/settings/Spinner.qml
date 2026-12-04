import QtQuick

Canvas {
    id: c
    property color ink: Theme.sub
    property bool running: visible && Qt.application.state === Qt.ApplicationActive
    implicitWidth: 14
    implicitHeight: 14
    onInkChanged: requestPaint()
    onPaint: {
        var g = getContext("2d")
        g.reset()
        var cx = width / 2, cy = height / 2
        g.lineCap = "round"
        g.lineWidth = Math.max(1.4, width / 9)
        g.strokeStyle = String(c.ink)
        for (var i = 0; i < 8; i++) {
            var a = i * Math.PI / 4
            g.globalAlpha = 0.2 + 0.8 * i / 7
            g.beginPath()
            g.moveTo(cx + Math.cos(a) * width * 0.22, cy + Math.sin(a) * height * 0.22)
            g.lineTo(cx + Math.cos(a) * width * 0.44, cy + Math.sin(a) * height * 0.44)
            g.stroke()
        }
    }
    RotationAnimator on rotation {
        running: c.running && c.visible && Qt.application.state === Qt.ApplicationActive
        from: 0
        to: 360
        duration: 900
        loops: Animation.Infinite
    }
}
