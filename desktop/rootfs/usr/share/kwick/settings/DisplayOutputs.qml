import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: box
    spacing: 10

    property var outputs: []
    property bool busy: false

    readonly property var scales: [1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 3]
    readonly property var rotations: [
        { id: "normal", code: 1, label: "Standard" },
        { id: "left", code: 2, label: "90°" },
        { id: "inverted", code: 4, label: "180°" },
        { id: "right", code: 8, label: "270°" }
    ]

    function load() {
        Sys.run("kscreen-doctor -j 2>/dev/null", function (out) {
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            box.outputs = (d.outputs || []).filter(function (o) { return o.connected && o.enabled })
        })
    }

    function apply(args) {
        busy = true
        Sys.run("kscreen-doctor " + args + " >/dev/null 2>&1", function () {
            box.busy = false
            box.load()
        })
    }

    function currentMode(o) {
        var m = (o.modes || []).filter(function (x) { return x.id === o.currentModeId })
        return m.length ? m[0] : null
    }

    function sideways(o) { return o.rotation === 2 || o.rotation === 8 }

    function pixels(o) {
        var m = currentMode(o)
        if (!m)
            return { w: 0, h: 0 }
        return sideways(o) ? { w: m.size.height, h: m.size.width } : { w: m.size.width, h: m.size.height }
    }

    function round2(v) { return Math.round(v * 100) / 100 }

    function looksLike(o) {
        var px = pixels(o)
        var list = []
        var cur = round2(o.scale || 1)
        var picks = scales.slice()
        if (picks.indexOf(cur) < 0)
            picks.push(cur)
        picks.sort(function (a, b) { return b - a })
        for (var i = 0; i < picks.length; i++) {
            var s = picks[i]
            var w = Math.round(px.w / s), h = Math.round(px.h / s)
            if ((w < 800 || h < 500) && s !== cur)
                continue
            list.push({ id: String(s), label: "Looks like " + w + " × " + h, sub: Math.round(s * 100) + "% scale" })
        }
        if (list.length > 1) {
            list[0].sub += " · Larger text"
            list[list.length - 1].sub += " · More space"
        }
        return list
    }

    function resolutions(o) {
        var seen = {}, list = []
        var modes = (o.modes || []).slice().sort(function (a, b) {
            return b.size.width * b.size.height - a.size.width * a.size.height || b.refreshRate - a.refreshRate
        })
        var pref = (o.preferredModes || [])[0]
        for (var i = 0; i < modes.length; i++) {
            var m = modes[i]
            var k = m.size.width + "x" + m.size.height
            if (seen[k])
                continue
            seen[k] = true
            var w = sideways(o) ? m.size.height : m.size.width
            var h = sideways(o) ? m.size.width : m.size.height
            list.push({ id: k, label: w + " × " + h, sub: m.id === pref ? "Native" : "" })
        }
        return list
    }

    function rates(o) {
        var m = currentMode(o)
        if (!m)
            return []
        return (o.modes || []).filter(function (x) {
            return x.size.width === m.size.width && x.size.height === m.size.height
        }).sort(function (a, b) { return b.refreshRate - a.refreshRate }).map(function (x) {
            return { id: x.id, label: Math.round(x.refreshRate) + " Hz" }
        })
    }

    function pickSize(o, key) {
        var best = null
        var modes = o.modes || []
        for (var i = 0; i < modes.length; i++) {
            var m = modes[i]
            if (m.size.width + "x" + m.size.height === key && (!best || m.refreshRate > best.refreshRate))
                best = m
        }
        if (best)
            apply("output." + o.name + ".mode." + best.id)
    }

    Component.onCompleted: load()

    Repeater {
        model: box.outputs
        delegate: ColumnLayout {
            id: row
            required property var modelData
            readonly property var o: modelData
            readonly property var mode: box.currentMode(o)
            Layout.fillWidth: true
            spacing: 10

            SectionTitle {
                text: (row.o.name || "DISPLAY").toUpperCase()
            }
            Card {
                Cell {
                    title: "Display size"
                    subtitle: "Changes how big text and controls look without changing the resolution."
                    Pick {
                        enabled: !box.busy
                        menuWidth: 300
                        options: box.looksLike(row.o)
                        current: String(box.round2(row.o.scale || 1))
                        onPicked: function (id) { box.apply("output." + row.o.name + ".scale." + id) }
                    }
                }
                Cell {
                    title: "Resolution"
                    Pick {
                        enabled: !box.busy
                        menuWidth: 260
                        options: box.resolutions(row.o)
                        current: row.mode ? row.mode.size.width + "x" + row.mode.size.height : ""
                        onPicked: function (id) { box.pickSize(row.o, id) }
                    }
                }
                Cell {
                    title: "Refresh rate"
                    visible: box.rates(row.o).length > 1
                    Pick {
                        enabled: !box.busy
                        menuWidth: 200
                        options: box.rates(row.o)
                        current: row.o.currentModeId || ""
                        onPicked: function (id) { box.apply("output." + row.o.name + ".mode." + id) }
                    }
                }
                Cell {
                    last: true
                    title: "Rotation"
                    Pick {
                        enabled: !box.busy
                        menuWidth: 200
                        options: box.rotations
                        current: (box.rotations.filter(function (r) { return r.code === row.o.rotation })[0] || box.rotations[0]).id
                        onPicked: function (id) { box.apply("output." + row.o.name + ".rotation." + id) }
                    }
                }
            }
        }
    }
}
