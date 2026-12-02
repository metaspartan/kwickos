import QtQuick

Rectangle {
    id: q
    property var rows: []
    readonly property int n: rows ? rows.length : 0
    implicitWidth: 168
    implicitHeight: 168
    radius: 10
    color: "#ffffff"
    border.width: Theme.light ? 1 : 0
    border.color: Theme.line
    onRowsChanged: canvas.requestPaint()

    Canvas {
        id: canvas
        anchors.fill: parent
        anchors.margins: 10
        onWidthChanged: requestPaint()
        onPaint: {
            var g = getContext("2d")
            g.reset()
            if (q.n === 0)
                return
            var side = Math.min(width, height)
            var m = Math.max(1, Math.floor(side / q.n))
            var off = Math.floor((side - m * q.n) / 2)
            g.fillStyle = "#000000"
            for (var y = 0; y < q.n; y++) {
                var r = q.rows[y]
                var x = 0
                while (x < r.length) {
                    if (r.charAt(x) === "1") {
                        var s = x
                        while (x < r.length && r.charAt(x) === "1")
                            x++
                        g.fillRect(off + s * m, off + y * m, (x - s) * m, m)
                    } else {
                        x++
                    }
                }
            }
        }
    }
}
