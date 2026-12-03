pragma ComponentBehavior: Bound
import QtQuick
import "file:///usr/share/kwick/qml/touch"

Item {
    id: pv
    property var spec: null
    property real cx: 0
    property real cy: 0
    property real unit: 40
    property bool fitted: false
    readonly property var fns: compile(spec)
    implicitHeight: 300

    function compile(s) {
        var out = []
        if (!s || !s.items)
            return out
        for (var i = 0; i < s.items.length; i++) {
            var it = s.items[i]
            var o = { kind: it.kind, label: it.label, color: Look.series[i % Look.series.length] }
            try {
                if (it.kind === "fn" && it.code)
                    o.f = new Function("x", "return " + it.code)
                else if (it.kind === "implicit")
                    o.f = new Function("x", "y", "return " + it.code)
                else if (it.kind === "param") {
                    o.fx = new Function("t", "return " + it.x)
                    o.fy = new Function("t", "return " + it.y)
                    o.t = it.t
                }
            } catch (e) {
                o.f = null
            }
            if (it.points)
                o.points = it.points
            out.push(o)
        }
        return out
    }

    function fit() {
        var s = pv.spec
        var w = Math.max(100, pv.width)
        var h = Math.max(100, pv.height)
        var x0 = -10, x1 = 10
        if (s && s.x) {
            x0 = s.x[0]
            x1 = s.x[1]
        }
        var ys = []
        var xs = []
        for (var i = 0; i < pv.fns.length; i++) {
            var o = pv.fns[i]
            if (o.kind === "param" && o.fx) {
                for (var k = 0; k <= 200; k++) {
                    var t = o.t[0] + (o.t[1] - o.t[0]) * k / 200
                    var px = Number(o.fx(t)), py = Number(o.fy(t))
                    if (isFinite(px) && isFinite(py)) {
                        xs.push(px)
                        ys.push(py)
                    }
                }
            } else if (o.kind === "fn") {
                for (var m = 0; m <= 200; m++) {
                    var xv = x0 + (x1 - x0) * m / 200
                    var yv = o.f ? Number(o.f(xv)) : NaN
                    if (isFinite(yv))
                        ys.push(yv)
                }
                if (o.points)
                    for (var q = 0; q < o.points.length; q++)
                        if (o.points[q][1] !== null)
                            ys.push(o.points[q][1])
            } else if (o.kind === "implicit") {
                xs.push(-3, 3)
                ys.push(-3, 3)
            }
        }
        if (xs.length) {
            x0 = Math.min.apply(null, xs)
            x1 = Math.max.apply(null, xs)
            var pad = (x1 - x0) * 0.1 || 1
            x0 -= pad
            x1 += pad
        }
        var unitX = w / (x1 - x0)
        pv.cx = (x0 + x1) / 2
        ys.sort(function (a, b) { return a - b })
        if (xs.length && ys.length) {
            var lo = ys[0], hi = ys[ys.length - 1]
            if (hi - lo < 1e-9) {
                lo -= 1
                hi += 1
            }
            pv.unit = Math.min(unitX, h / ((hi - lo) * 1.2))
            pv.cy = (lo + hi) / 2
        } else if (ys.length) {
            pv.unit = unitX
            var med = ys[Math.floor(ys.length / 2)]
            pv.cy = Math.abs(med) * unitX > h * 0.4 ? med : 0
        } else {
            pv.unit = unitX
            pv.cy = 0
        }
        pv.fitted = true
        canvas.requestPaint()
    }

    function zoom(f, mx, my) {
        mx = mx === undefined ? pv.width / 2 : mx
        my = my === undefined ? pv.height / 2 : my
        var wx = pv.cx + (mx - pv.width / 2) / pv.unit
        var wy = pv.cy - (my - pv.height / 2) / pv.unit
        pv.unit = Math.max(1e-6, Math.min(1e7, pv.unit * f))
        pv.cx = wx - (mx - pv.width / 2) / pv.unit
        pv.cy = wy + (my - pv.height / 2) / pv.unit
        canvas.requestPaint()
    }

    function niceStep(px) {
        var raw = px / pv.unit
        var p = Math.pow(10, Math.floor(Math.log(raw) / Math.LN10))
        var n = raw / p
        return (n < 1.5 ? 1 : n < 3.5 ? 2 : n < 7.5 ? 5 : 10) * p
    }

    function label(v, step) {
        if (Math.abs(v) < step * 1e-6)
            return "0"
        var d = Math.max(0, -Math.floor(Math.log(step) / Math.LN10 + 1e-9))
        var a = Math.abs(v)
        if (a >= 1e6 || a < 1e-4)
            return v.toExponential(1).replace("e+", "e")
        return v.toFixed(Math.min(d, 8)).replace("-", "−")
    }

    onSpecChanged: {
        pv.fitted = false
        if (width > 0)
            fit()
    }
    onWidthChanged: if (!fitted && width > 0) fit(); else canvas.requestPaint()
    onHeightChanged: canvas.requestPaint()
    Component.onCompleted: if (width > 0) fit()

    Connections {
        target: Look
        function onLightChanged() { canvas.requestPaint() }
        function onLayoutChanged() { canvas.requestPaint() }
    }

    Rectangle {
        anchors.fill: parent
        radius: Look.radius
        color: Look.code
        border.width: 1
        border.color: Look.cardStroke
    }

    Canvas {
        id: canvas
        anchors.fill: parent
        anchors.margins: 1
        renderStrategy: Canvas.Cooperative
        onPaint: {
            var ctx = getContext("2d")
            var w = width, h = height
            ctx.reset()
            ctx.save()
            ctx.beginPath()
            ctx.roundedRect(0, 0, w, h, Look.radius - 1, Look.radius - 1)
            ctx.clip()
            var u = pv.unit
            var ox = w / 2 - pv.cx * u
            var oy = h / 2 + pv.cy * u
            var step = pv.niceStep(80)
            ctx.lineWidth = 1
            ctx.strokeStyle = Look.plotGrid
            ctx.beginPath()
            var gx0 = Math.floor((0 - ox) / u / step) * step
            for (var gx = gx0; gx * u + ox <= w; gx += step) {
                var sx = Math.round(gx * u + ox) + 0.5
                ctx.moveTo(sx, 0)
                ctx.lineTo(sx, h)
            }
            var gy0 = Math.floor((oy - h) / u / step) * step
            for (var gy = gy0; oy - gy * u >= 0; gy += step) {
                var sy = Math.round(oy - gy * u) + 0.5
                ctx.moveTo(0, sy)
                ctx.lineTo(w, sy)
            }
            ctx.stroke()
            ctx.strokeStyle = Look.plotAxis
            ctx.beginPath()
            var axX = Math.round(Math.min(Math.max(ox, 0), w)) + 0.5
            var axY = Math.round(Math.min(Math.max(oy, 0), h)) + 0.5
            if (ox >= 0 && ox <= w) {
                ctx.moveTo(axX, 0)
                ctx.lineTo(axX, h)
            }
            if (oy >= 0 && oy <= h) {
                ctx.moveTo(0, axY)
                ctx.lineTo(w, axY)
            }
            ctx.stroke()
            ctx.fillStyle = Look.sub
            ctx.font = "11px '" + Look.sans + "'"
            var ly = Math.min(Math.max(oy + 14, 14), h - 6)
            for (gx = gx0; gx * u + ox <= w; gx += step) {
                if (Math.abs(gx) < step / 2)
                    continue
                var tx = gx * u + ox
                if (tx < 18 || tx > w - 18)
                    continue
                var s1 = pv.label(gx, step)
                ctx.fillText(s1, tx - ctx.measureText(s1).width / 2, ly)
            }
            var lx = Math.min(Math.max(ox + 6, 6), w - 40)
            for (gy = gy0; oy - gy * u >= 0; gy += step) {
                if (Math.abs(gy) < step / 2)
                    continue
                var ty = oy - gy * u
                if (ty < 12 || ty > h - 12)
                    continue
                ctx.fillText(pv.label(gy, step), lx, ty + 4)
            }
            ctx.lineWidth = 2.2
            ctx.lineJoin = "round"
            ctx.lineCap = "round"
            for (var i = 0; i < pv.fns.length; i++) {
                var o = pv.fns[i]
                ctx.strokeStyle = o.color
                ctx.beginPath()
                if (o.kind === "fn" && o.f) {
                    var pen = false
                    var prevY = 0
                    for (var px = 0; px <= w; px += 1) {
                        var xv = (px - ox) / u
                        var yv
                        try {
                            yv = Number(o.f(xv))
                        } catch (e) {
                            yv = NaN
                        }
                        var py = oy - yv * u
                        if (!isFinite(py) || Math.abs(py) > h * 50) {
                            pen = false
                            continue
                        }
                        if (pen && Math.abs(py - prevY) > h * 1.5) {
                            ctx.lineTo(px, py < prevY ? -h : 2 * h)
                            pen = false
                        }
                        if (pen)
                            ctx.lineTo(px, py)
                        else
                            ctx.moveTo(px, py)
                        pen = true
                        prevY = py
                    }
                } else if (o.points) {
                    var down = false
                    for (var k = 0; k < o.points.length; k++) {
                        var p = o.points[k]
                        if (p[1] === null) {
                            down = false
                            continue
                        }
                        var qx = ox + p[0] * u, qy = oy - p[1] * u
                        if (down)
                            ctx.lineTo(qx, qy)
                        else
                            ctx.moveTo(qx, qy)
                        down = true
                    }
                } else if (o.kind === "param" && o.fx) {
                    var n = 1200
                    var on = false
                    for (var j = 0; j <= n; j++) {
                        var t = o.t[0] + (o.t[1] - o.t[0]) * j / n
                        var X = ox + Number(o.fx(t)) * u, Y = oy - Number(o.fy(t)) * u
                        if (!isFinite(X) || !isFinite(Y)) {
                            on = false
                            continue
                        }
                        if (on)
                            ctx.lineTo(X, Y)
                        else
                            ctx.moveTo(X, Y)
                        on = true
                    }
                } else if (o.kind === "implicit" && o.f) {
                    var cell = 5
                    var cols = Math.ceil(w / cell) + 1, rows = Math.ceil(h / cell) + 1
                    var grid = new Float64Array(cols * rows)
                    for (var r = 0; r < rows; r++)
                        for (var c = 0; c < cols; c++) {
                            var v
                            try {
                                v = Number(o.f((c * cell - ox) / u, (oy - r * cell) / u))
                            } catch (e2) {
                                v = NaN
                            }
                            grid[r * cols + c] = v
                        }
                    for (r = 0; r < rows - 1; r++)
                        for (c = 0; c < cols - 1; c++) {
                            var a = grid[r * cols + c], b = grid[r * cols + c + 1]
                            var d = grid[(r + 1) * cols + c], e = grid[(r + 1) * cols + c + 1]
                            if (!(isFinite(a) && isFinite(b) && isFinite(d) && isFinite(e)))
                                continue
                            var pts = []
                            var x0 = c * cell, y0 = r * cell
                            if ((a > 0) !== (b > 0))
                                pts.push([x0 + cell * a / (a - b), y0])
                            if ((b > 0) !== (e > 0))
                                pts.push([x0 + cell, y0 + cell * b / (b - e)])
                            if ((d > 0) !== (e > 0))
                                pts.push([x0 + cell * d / (d - e), y0 + cell])
                            if ((a > 0) !== (d > 0))
                                pts.push([x0, y0 + cell * a / (a - d)])
                            if (Math.abs(a) + Math.abs(b) + Math.abs(d) + Math.abs(e) > 1e6 * u)
                                continue
                            if (pts.length >= 2) {
                                ctx.moveTo(pts[0][0], pts[0][1])
                                ctx.lineTo(pts[1][0], pts[1][1])
                                if (pts.length === 4) {
                                    ctx.moveTo(pts[2][0], pts[2][1])
                                    ctx.lineTo(pts[3][0], pts[3][1])
                                }
                            }
                        }
                }
                ctx.stroke()
            }
            ctx.restore()
        }
    }

    Column {
        x: 12
        y: 10
        spacing: 2
        Repeater {
            model: pv.fns
            delegate: Row {
                id: legendRow
                required property var modelData
                spacing: 6
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 14
                    height: 3
                    radius: 1.5
                    color: legendRow.modelData.color
                }
                MathView {
                    latex: legendRow.modelData.label || ""
                    size: 14
                    display: false
                    color: Look.sub
                }
            }
        }
    }

    MouseArea {
        id: drag
        anchors.fill: parent
        preventStealing: true
        acceptedButtons: Qt.LeftButton
        cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        property real lx: 0
        property real ly: 0
        onPressed: (m) => {
            lx = m.x
            ly = m.y
        }
        onPositionChanged: (m) => {
            if (!pressed)
                return
            pv.cx -= (m.x - lx) / pv.unit
            pv.cy += (m.y - ly) / pv.unit
            lx = m.x
            ly = m.y
            canvas.requestPaint()
        }
        onDoubleClicked: pv.fit()
        onWheel: (wh) => {
            if (wh.modifiers & Qt.ControlModifier) {
                pv.zoom(Math.pow(1.0015, wh.angleDelta.y), wh.x, wh.y)
                wh.accepted = true
            } else {
                wh.accepted = false
            }
        }
    }

    PinchHandler {
        target: null
        property real last: 1
        onActiveChanged: last = 1
        onActiveScaleChanged: {
            pv.zoom(activeScale / last, centroid.position.x, centroid.position.y)
            last = activeScale
        }
    }

    Row {
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 8
        spacing: 4
        Repeater {
            model: [{ g: "zoomin", f: 1.5 }, { g: "zoomout", f: 1 / 1.5 }, { g: "reset", f: 0 }]
            delegate: Rectangle {
                id: zoomButton
                required property var modelData
                width: Touch.hit(28)
                height: Touch.hit(28)
                radius: Look.controlRadius
                color: zm.containsMouse ? Look.hover : Qt.rgba(Look.code.r, Look.code.g, Look.code.b, 0.85)
                border.width: 1
                border.color: Look.cardStroke
                Glyph {
                    anchors.centerIn: parent
                    name: zoomButton.modelData.g
                    size: 16
                    color: Look.sub
                }
                MouseArea {
                    id: zm
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: zoomButton.modelData.f ? pv.zoom(zoomButton.modelData.f) : pv.fit()
                }
            }
        }
    }
}
