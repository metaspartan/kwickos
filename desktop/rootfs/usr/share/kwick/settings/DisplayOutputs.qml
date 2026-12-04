import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: box
    spacing: 10

    property string nightText: ""
    signal nightRequested()
    signal advancedRequested()

    property var outputs: []
    property var info: ({})
    property var models: ({})
    property string wallpaper: ""
    property bool lightSensor: false
    property bool autoBright: false
    property var iccFiles: []
    property string raw: ""
    property string sig: ""
    property bool loaded: false
    property int failures: 0
    property bool busy: false
    property string selectedName: ""
    property var override: ({})
    property var showAllFor: ({})
    property string hoverLook: ""
    property var pending: null
    property int pendingLeft: 0

    readonly property string look: Sys.layout === "windows" ? "windows" : Sys.layout === "linux" ? "linux" : "macos"
    readonly property var active: outputs.filter(function (o) { return o.enabled })
    readonly property var idle: outputs.filter(function (o) { return !o.enabled })
    readonly property var sel: {
        var a = active
        for (var i = 0; i < a.length; i++)
            if (a[i].name === selectedName)
                return a[i]
        for (var j = 0; j < a.length; j++)
            if (a[j].priority === 1)
                return a[j]
        return a.length ? a[0] : null
    }
    readonly property var selInfo: sel ? (info[sel.name] || ({})) : ({})
    readonly property var selOptions: sel ? options(sel) : []
    readonly property var selLooks: sel ? looks(sel, selOptions) : []
    readonly property string selCurrent: sel ? currentId(sel) : ""
    readonly property bool selShowAll: sel ? (showAllFor[sel.name] !== undefined ? showAllFor[sel.name] : !selLooks.some(function (x) { return x.id === selCurrent })) : false

    readonly property var words: ({
        macos: { main: "Main display", extend: "Extended display", mirror: "Mirror for ", off: "Turn off", larger: "Larger Text", more: "More Space", all: "Show all resolutions", useAs: "Use as", hdr: "High Dynamic Range", rotation: "Rotation" },
        windows: { main: "Main display", extend: "Extend desktop", mirror: "Duplicate ", off: "Disconnect this display", larger: "Larger", more: "Smaller", all: "Show all resolutions", useAs: "Multiple displays", hdr: "Use HDR", rotation: "Display orientation" },
        linux: { main: "Primary display", extend: "Join displays", mirror: "Mirror ", off: "Turn off", larger: "Larger", more: "More space", all: "Show all resolutions", useAs: "Use as", hdr: "HDR", rotation: "Orientation" }
    })[look]

    readonly property var commonSizes: [[1280, 720], [1280, 800], [1366, 768], [1440, 900], [1600, 900], [1680, 1050], [1920, 1080], [1920, 1200], [2048, 1152], [2560, 1440], [2560, 1600], [1024, 768], [1280, 960], [1600, 1200]]
    readonly property var baseScales: [1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75, 3]

    function q(s) { return "'" + String(s).replace(/'/g, "'\\''") + "'" }
    function r4(v) { return Math.round(v * 10000) / 10000 }
    function out(o) { return "output." + o.name + "." }

    function load() {
        Sys.run("sh " + Sys.dir + "helpers/displays.sh state", function (text) {
            var s = Sys.sections(text)
            var json = (s.json || []).join("")
            var d
            try { d = JSON.parse(json) } catch (e) { d = null }
            if (!d || !d.outputs) {
                box.failures += 1
                retry.restart()
                return
            }
            box.failures = 0
            var key = json + "|" + (s.info || []).join("\n")
            if (key !== box.raw) {
                box.raw = key
                box.override = ({})
                box.info = parseInfo(s.info || [])
                box.outputs = (d.outputs || []).filter(function (o) { return o.connected })
            }
            var m = {}
            ;(s.edid || []).forEach(function (l) {
                var i = l.indexOf("|")
                if (i > 0)
                    m[l.slice(0, i)] = l.slice(i + 1).trim()
            })
            box.models = m
            box.wallpaper = (s.wallpaper || [""])[0].trim()
            box.lightSensor = (s.light || [""])[0].trim() === "yes"
            box.autoBright = (s.auto || [""])[0].trim() === "on"
            box.iccFiles = (s.icc || []).map(function (l) { return l.trim() }).filter(function (l) { return l !== "" })
            box.loaded = true
        })
    }

    function parseInfo(lines) {
        var res = {}, cur = null
        lines.forEach(function (l) {
            var m = /^Output:\s+\S+\s+(\S+)/.exec(l)
            if (m) {
                cur = res[m[1]] = { vrr: "incapable", hdr: "incapable", sdr: 0, brightness: -1, source: "", icc: "", colors: false }
                return
            }
            if (!cur)
                return
            var t = l.trim(), i = t.indexOf(":")
            if (i < 0)
                return
            var k = t.slice(0, i).toLowerCase(), v = t.slice(i + 1).trim()
            if (k === "vrr")
                cur.vrr = v.toLowerCase()
            else if (k === "hdr")
                cur.hdr = v.toLowerCase()
            else if (k === "sdr brightness")
                cur.sdr = parseInt(v, 10) || 0
            else if (k === "icc profile")
                cur.icc = v === "none" ? "" : v
            else if (k === "color profile source") {
                cur.source = v
                cur.colors = true
            } else if (k === "brightness control") {
                var b = /set to (\d+)/.exec(v)
                cur.brightness = v.indexOf("unsupported") < 0 && b ? parseInt(b[1], 10) : -1
            }
        })
        return res
    }

    function patchInfo(name, key, value) {
        var all = Object.assign({}, info)
        var one = Object.assign({}, all[name] || {})
        one[key] = value
        all[name] = one
        info = all
    }

    function run(args, after) {
        busy = true
        Sys.run("timeout 30 kscreen-doctor " + args + " >/dev/null 2>&1", function () {
            box.busy = false
            if (after)
                after()
            box.load()
        })
    }

    function builtin(o) { return o.type === 7 || /^(eDP|LVDS|DSI)/.test(o.name) }
    function sideways(o) { return o.rotation === 2 || o.rotation === 8 }

    function modeById(o, id) {
        var ms = o.modes || []
        for (var i = 0; i < ms.length; i++)
            if (ms[i].id === id)
                return ms[i]
        return null
    }

    function nativeMode(o) {
        var m = modeById(o, (o.preferredModes || [])[0] || "")
        if (m)
            return m
        var best = null
        ;(o.modes || []).forEach(function (x) {
            if (!best || x.size.width * x.size.height > best.size.width * best.size.height || (x.size.width * x.size.height === best.size.width * best.size.height && x.refreshRate > best.refreshRate))
                best = x
        })
        return best
    }

    function orient(o, m) {
        if (!m)
            return { w: 0, h: 0 }
        return sideways(o) ? { w: m.size.height, h: m.size.width } : { w: m.size.width, h: m.size.height }
    }

    function pixels(o) { return orient(o, modeById(o, o.currentModeId)) }

    function logical(o) {
        var p = pixels(o), s = o.scale || 1
        return { w: Math.round(p.w / s), h: Math.round(p.h / s) }
    }

    function label(o) {
        if (builtin(o))
            return "Built-in Display"
        var m = models[o.name] || ""
        if (m !== "")
            return m
        if (/^HDMI/.test(o.name) || o.type === 6)
            return "HDMI Display"
        if (/^DP/.test(o.name) || o.type === 14)
            return "DisplayPort Display"
        if (/^Virtual/.test(o.name))
            return "Virtual Display"
        return "Display"
    }

    function uniqueLabel(o) {
        var l = label(o)
        var same = outputs.filter(function (x) { return label(x) === l })
        if (same.length < 2)
            return l
        return l + " " + (same.indexOf(same.filter(function (x) { return x.name === o.name })[0]) + 1)
    }

    function inches(o) {
        var mm = o.sizeMM || {}
        if (!mm.width || !mm.height)
            return ""
        var d = Math.sqrt(mm.width * mm.width + mm.height * mm.height) / 25.4
        return (d < 10 ? Math.round(d * 10) / 10 : Math.round(d)) + "-inch"
    }

    function defaultScale(o) {
        var nm = nativeMode(o)
        var mm = o.sizeMM || {}
        if (!nm || !mm.width)
            return 1
        var p = orient(o, nm)
        var wmm = sideways(o) ? mm.height : mm.width
        var ppi = p.w / (wmm / 25.4)
        if (builtin(o))
            return ppi > 250 ? 2 : ppi > 190 ? 1.75 : ppi > 160 ? 1.5 : ppi > 130 ? 1.25 : 1
        return ppi > 200 ? 2 : ppi > 160 ? 1.5 : ppi > 125 ? 1.25 : 1
    }

    function mirrorSource(o) {
        var best = null
        active.forEach(function (x) {
            if (x.name === o.name || x.pos.x !== o.pos.x || x.pos.y !== o.pos.y)
                return
            if (x.priority < o.priority && (!best || x.priority < best.priority))
                best = x
        })
        return best
    }

    function mirroredBy(o) {
        return active.filter(function (x) { return x.name !== o.name && x.pos.x === o.pos.x && x.pos.y === o.pos.y && x.priority > o.priority })
    }

    function layoutRects() {
        return active.map(function (o) {
            var l = logical(o)
            var p = override[o.name] || o.pos
            var src = mirrorSource(o)
            return { name: o.name, x: p.x, y: p.y, w: l.w, h: l.h, main: o.priority === 1, mirrorOf: src ? src.name : "", label: uniqueLabel(o) }
        })
    }

    function overlaps(a, b) {
        return a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5
    }

    function align(v, len, ov, olen, thr) {
        if (Math.abs(v - ov) < thr)
            return ov
        if (Math.abs(v + len - ov - olen) < thr)
            return ov + olen - len
        if (Math.abs(v + len / 2 - ov - olen / 2) < thr)
            return ov + olen / 2 - len / 2
        return v
    }

    function snap(d, others, thr) {
        var cands = []
        others.forEach(function (o) {
            var mo = Math.min(64, d.h / 2, o.h / 2), mv = Math.min(64, d.w / 2, o.w / 2)
            var yy = align(Math.max(o.y - d.h + mo, Math.min(o.y + o.h - mo, d.y)), d.h, o.y, o.h, thr)
            var xx = align(Math.max(o.x - d.w + mv, Math.min(o.x + o.w - mv, d.x)), d.w, o.x, o.w, thr)
            cands.push({ x: o.x + o.w, y: yy })
            cands.push({ x: o.x - d.w, y: yy })
            cands.push({ x: xx, y: o.y + o.h })
            cands.push({ x: xx, y: o.y - d.h })
        })
        var best = null, bd = 1e18
        cands.forEach(function (c) {
            var r = { x: c.x, y: c.y, w: d.w, h: d.h }
            if (others.some(function (o) { return overlaps(r, o) }))
                return
            var dist = (c.x - d.x) * (c.x - d.x) + (c.y - d.y) * (c.y - d.y)
            if (dist < bd) {
                bd = dist
                best = c
            }
        })
        return best
    }

    function dropAt(name, x, y, fit) {
        var rs = layoutRects()
        var me = rs.filter(function (r) { return r.name === name })[0]
        if (!me)
            return false
        var group = rs.filter(function (r) { return r.x === me.x && r.y === me.y }).map(function (r) { return r.name })
        var others = rs.filter(function (r) { return group.indexOf(r.name) < 0 })
        if (!others.length)
            return false
        var c = snap({ x: x, y: y, w: me.w, h: me.h }, others, 16 / fit)
        if (!c)
            return false
        var ddx = c.x - me.x, ddy = c.y - me.y
        var pos = {}
        rs.forEach(function (r) {
            var g = group.indexOf(r.name) >= 0
            pos[r.name] = { x: r.x + (g ? ddx : 0), y: r.y + (g ? ddy : 0) }
        })
        var mx = 1e9, my = 1e9
        for (var k in pos) {
            mx = Math.min(mx, pos[k].x)
            my = Math.min(my, pos[k].y)
        }
        var args = [], changed = false
        for (var n in pos) {
            pos[n] = { x: Math.round(pos[n].x - mx), y: Math.round(pos[n].y - my) }
            var r0 = rs.filter(function (r) { return r.name === n })[0]
            if (pos[n].x !== r0.x || pos[n].y !== r0.y)
                changed = true
            args.push("output." + n + ".position." + pos[n].x + "," + pos[n].y)
        }
        if (!changed)
            return false
        override = pos
        run(args.join(" "))
        return true
    }

    function rightEdge(except) {
        var x = 0
        active.forEach(function (o) {
            if (except.indexOf(o.name) >= 0)
                return
            x = Math.max(x, o.pos.x + logical(o).w)
        })
        return x
    }

    function useAsOptions(o) {
        if (active.length < 2)
            return []
        var list = [{ id: "main", label: words.main }, { id: "extend", label: words.extend }]
        active.forEach(function (x) {
            if (x.name !== o.name)
                list.push({ id: "mirror:" + x.name, label: words.mirror + uniqueLabel(x) })
        })
        list.push({ id: "off", label: words.off })
        return list
    }

    function useAsCurrent(o) {
        var src = mirrorSource(o)
        if (src)
            return "mirror:" + src.name
        return o.priority === 1 ? "main" : "extend"
    }

    function mirrorArgs(o, x) {
        var t = logical(x)
        var nat = nativeMode(o)
        var limit = nat ? nat.size.width * nat.size.height : 1e12
        var best = null, ba = 0
        ;(o.modes || []).forEach(function (m) {
            var p = orient(o, m)
            if (Math.abs(p.w / p.h - t.w / t.h) > 0.015 * (t.w / t.h))
                return
            var a = p.w * p.h
            if (a > limit)
                return
            if (!best || a > ba || (a === ba && m.refreshRate > best.refreshRate)) {
                best = m
                ba = a
            }
        })
        var m = best || modeById(o, o.currentModeId)
        var p = orient(o, m)
        var s = Math.max(0.25, r4(p.w / t.w))
        var a = []
        if (m && m.id !== o.currentModeId)
            a.push(out(o) + "mode." + m.id)
        a.push(out(o) + "scale." + s)
        a.push(out(o) + "position." + x.pos.x + "," + x.pos.y)
        return a
    }

    function setUseAs(o, id) {
        if (id === useAsCurrent(o))
            return
        if (id === "main") {
            run(out(o) + "priority.1")
        } else if (id === "off") {
            if (o.priority === 1) {
                var next = active.filter(function (x) { return x.name !== o.name })[0]
                run(out(next) + "priority.1 " + out(o) + "disable")
            } else {
                run(out(o) + "disable")
            }
        } else if (id === "extend") {
            var src = mirrorSource(o)
            var movers = src ? [o] : mirroredBy(o)
            if (movers.length) {
                var a = []
                var x = rightEdge(movers.map(function (m) { return m.name }))
                movers.forEach(function (m) {
                    var y = (src || o).pos.y
                    var nm = nativeMode(m)
                    var ds = defaultScale(m)
                    if (nm && nm.id !== m.currentModeId)
                        a.push(out(m) + "mode." + nm.id)
                    a.push(out(m) + "scale." + ds)
                    a.push(out(m) + "position." + x + "," + y)
                    x += Math.round(orient(m, nm).w / ds)
                })
                run(a.join(" "))
            } else if (o.priority === 1) {
                var other = active.filter(function (x) { return x.name !== o.name })[0]
                run(out(other) + "priority.1")
            }
        } else if (id.indexOf("mirror:") === 0) {
            var target = active.filter(function (x) { return x.name === id.slice(7) })[0]
            if (!target)
                return
            var args = mirrorArgs(o, target)
            if (o.priority === 1)
                args.push(out(target) + "priority.1")
            run(args.join(" "))
        }
    }

    function enableOutput(o) {
        var nm = nativeMode(o)
        run(out(o) + "enable " + (nm ? out(o) + "mode." + nm.id + " " : "") + out(o) + "position." + rightEdge([]) + ",0")
    }

    function options(o) {
        var nat = nativeMode(o)
        if (!nat)
            return []
        var np = orient(o, nat)
        var natKey = nat.size.width + "x" + nat.size.height
        var cm = modeById(o, o.currentModeId)
        var curKey = cm ? cm.size.width + "x" + cm.size.height : ""
        var cur = currentId(o)
        var list = [], seen = {}
        function add(key, pw, ph, s, kind) {
            var lw = Math.round(pw / s), lh = Math.round(ph / s)
            var id = key + "@" + r4(s)
            var dim = lw + "x" + lh
            if ((seen[dim] || lw < 640 || lh < 480) && id !== cur)
                return
            if (list.some(function (x) { return x.id === id }))
                return
            seen[dim] = true
            list.push({ id: id, mode: key, scale: r4(s), lw: lw, lh: lh, kind: kind })
        }
        var scales = baseScales.slice()
        commonSizes.forEach(function (c) {
            var tw = np.w >= np.h ? c[0] : c[1], th = np.w >= np.h ? c[1] : c[0]
            var s = np.w / tw
            if (Math.abs(tw / th - np.w / np.h) < 0.02 * (np.w / np.h) && s > 1.01 && s <= 3)
                scales.push(r4(s))
        })
        if (curKey === natKey)
            scales.push(r4(o.scale || 1))
        scales.sort(function (a, b) { return a - b })
        scales.forEach(function (s) { add(natKey, np.w, np.h, s, "scaled") })
        var sizes = {}
        ;(o.modes || []).forEach(function (m) {
            var k = m.size.width + "x" + m.size.height
            if (k !== natKey && !sizes[k])
                sizes[k] = m
        })
        Object.keys(sizes).forEach(function (k) {
            var p = orient(o, sizes[k])
            add(k, p.w, p.h, 1, p.w * p.h > np.w * np.h ? "above" : "mode")
        })
        if (curKey !== natKey && cm) {
            var cp = orient(o, cm)
            add(curKey, cp.w, cp.h, o.scale || 1, "mode")
        }
        var rank = { scaled: 0, mode: 1, above: 2 }
        list.sort(function (a, b) { return rank[a.kind] - rank[b.kind] || b.lw * b.lh - a.lw * a.lh || a.scale - b.scale })
        return list
    }

    function currentId(o) {
        var cm = modeById(o, o.currentModeId)
        return cm ? cm.size.width + "x" + cm.size.height + "@" + r4(o.scale || 1) : ""
    }

    function looks(o, opts) {
        var scaled = opts.filter(function (x) { return x.kind === "scaled" })
        var good = scaled.filter(function (x) { return Math.min(x.lw, x.lh) >= 600 && Math.max(x.lw, x.lh) >= 960 })
        if (good.length < 2)
            good = scaled.filter(function (x) { return Math.min(x.lw, x.lh) >= 480 })
        good.sort(function (a, b) { return a.lw - b.lw })
        var n = good.length
        if (n <= 5)
            return good
        var idx = [0, Math.round((n - 1) / 4), Math.round((n - 1) / 2), Math.round(3 * (n - 1) / 4), n - 1]
        var cur = currentId(o)
        var ci = -1
        for (var i = 0; i < n; i++)
            if (good[i].id === cur)
                ci = i
        if (ci >= 0 && idx.indexOf(ci) < 0) {
            var near = 1
            for (var j = 1; j < 4; j++)
                if (Math.abs(idx[j] - ci) < Math.abs(idx[near] - ci))
                    near = j
            idx[near] = ci
            idx.sort(function (a, b) { return a - b })
        }
        return idx.map(function (k) { return good[k] })
    }

    function optionSub(o, x) {
        var pct = Math.round(x.scale * 100) + "% scale"
        if (x.kind === "scaled") {
            if (x.scale === 1)
                return "Native resolution"
            return Math.abs(x.scale - Math.round(x.scale)) < 0.001 ? "Sharpest text · " + pct : pct
        }
        if (x.kind === "above")
            return "Above the native resolution"
        return "Lower resolution, may look soft" + (x.scale !== 1 ? " · " + pct : "")
    }

    function bestMode(o, key) {
        var cm = modeById(o, o.currentModeId)
        var want = cm ? cm.refreshRate : 60
        var best = null
        ;(o.modes || []).forEach(function (m) {
            if (m.size.width + "x" + m.size.height !== key)
                return
            if (!best || Math.abs(m.refreshRate - want) < Math.abs(best.refreshRate - want) - 0.01 || (Math.abs(Math.abs(m.refreshRate - want) - Math.abs(best.refreshRate - want)) <= 0.01 && m.refreshRate > best.refreshRate))
                best = m
        })
        return best
    }

    function positionsNow() {
        return active.map(function (x) { return "output." + x.name + ".position." + x.pos.x + "," + x.pos.y }).join(" ")
    }

    function reflow(o, w, h) {
        var old = logical(o)
        var dw = w - old.w, dh = h - old.h
        if (active.length < 2 || (dw === 0 && dh === 0))
            return []
        var pos = {}
        active.forEach(function (x) {
            var p = { x: x.pos.x, y: x.pos.y }
            if (x.name !== o.name && !(x.pos.x === o.pos.x && x.pos.y === o.pos.y)) {
                if (x.pos.x >= o.pos.x + old.w - 1)
                    p.x += dw
                if (x.pos.y >= o.pos.y + old.h - 1)
                    p.y += dh
            }
            pos[x.name] = p
        })
        var mx = 1e9, my = 1e9
        for (var k in pos) {
            mx = Math.min(mx, pos[k].x)
            my = Math.min(my, pos[k].y)
        }
        var a = []
        active.forEach(function (x) {
            var p = pos[x.name]
            var nx = Math.round(p.x - mx), ny = Math.round(p.y - my)
            if (nx !== x.pos.x || ny !== x.pos.y)
                a.push("output." + x.name + ".position." + nx + "," + ny)
        })
        return a
    }

    function pickOption(o, x) {
        var cm = modeById(o, o.currentModeId)
        var cmKey = cm ? cm.size.width + "x" + cm.size.height : ""
        var args = []
        var revert = out(o) + "mode." + o.currentModeId + " " + out(o) + "scale." + r4(o.scale || 1) + " " + positionsNow()
        var modeChange = x.mode !== cmKey
        if (modeChange) {
            var m = bestMode(o, x.mode)
            if (!m)
                return
            args.push(out(o) + "mode." + m.id)
        }
        args.push(out(o) + "scale." + x.scale)
        args = args.concat(reflow(o, x.lw, x.lh))
        if (modeChange)
            confirm(o, args.join(" "), revert, x.lw + " × " + x.lh)
        else
            run(args.join(" "))
    }

    function confirm(o, args, revert, what) {
        run(args, function () {
            box.pending = { revert: revert, what: what, name: uniqueLabel(o) }
            box.pendingLeft = 15
            countdown.restart()
        })
    }

    function keep() {
        countdown.stop()
        pending = null
    }

    function revertNow() {
        countdown.stop()
        var r = pending ? pending.revert : ""
        pending = null
        if (r !== "")
            run(r)
    }

    function rates(o) {
        var m = modeById(o, o.currentModeId)
        if (!m)
            return []
        var seen = {}
        return (o.modes || []).filter(function (x) {
            return x.size.width === m.size.width && x.size.height === m.size.height
        }).sort(function (a, b) { return b.refreshRate - a.refreshRate }).map(function (x) {
            var r = x.refreshRate
            return { id: x.id, label: (Math.abs(r - Math.round(r)) < 0.05 ? Math.round(r) : r.toFixed(2)) + " Hz" }
        }).filter(function (x) {
            if (seen[x.label] && x.id !== o.currentModeId)
                return false
            seen[x.label] = true
            return true
        })
    }

    function rotations(o) {
        var nat = nativeMode(o)
        var portrait = nat && nat.size.height > nat.size.width
        if (look === "windows") {
            var a = portrait ? "Portrait" : "Landscape", b = portrait ? "Landscape" : "Portrait"
            return [{ id: "normal", code: 1, label: a }, { id: "left", code: 2, label: b }, { id: "inverted", code: 4, label: a + " (flipped)" }, { id: "right", code: 8, label: b + " (flipped)" }]
        }
        if (look === "linux")
            return [{ id: "normal", code: 1, label: "Normal" }, { id: "left", code: 2, label: "Left" }, { id: "inverted", code: 4, label: "Upside down" }, { id: "right", code: 8, label: "Right" }]
        return [{ id: "normal", code: 1, label: "Standard" }, { id: "left", code: 2, label: "90°" }, { id: "inverted", code: 4, label: "180°" }, { id: "right", code: 8, label: "270°" }]
    }

    function setRotation(o, id) {
        var list = rotations(o)
        var cur = list.filter(function (r) { return r.code === o.rotation })[0] || list[0]
        if (cur.id === id)
            return
        var next = list.filter(function (r) { return r.id === id })[0]
        var l = logical(o)
        var swap = (next.code === 2 || next.code === 8) !== sideways(o)
        var args = [out(o) + "rotation." + id].concat(reflow(o, swap ? l.h : l.w, swap ? l.w : l.h))
        confirm(o, args.join(" "), out(o) + "rotation." + cur.id + " " + positionsNow(), next.label)
    }

    function profileOptions(o) {
        var list = [{ id: "srgb", label: "Standard (sRGB)", sub: "Colors as most apps expect" }, { id: "edid", label: "From the display", sub: "Uses the color data the display reports" }]
        iccFiles.forEach(function (f) {
            list.push({ id: "icc:" + f, label: f.split("/").pop().replace(/\.ic[cm]$/i, ""), sub: f })
        })
        var i = info[o.name] || {}
        if (i.icc && !iccFiles.some(function (f) { return f === i.icc }))
            list.push({ id: "icc:" + i.icc, label: i.icc.split("/").pop().replace(/\.ic[cm]$/i, ""), sub: i.icc })
        return list
    }

    function profileCurrent(o) {
        var i = info[o.name] || {}
        var s = (i.source || "").toLowerCase()
        if (s === "edid")
            return "edid"
        if (s === "icc" && i.icc)
            return "icc:" + i.icc
        return "srgb"
    }

    function setProfile(o, id) {
        if (id === "srgb")
            run(out(o) + "colorProfileSource.sRGB")
        else if (id === "edid")
            run(out(o) + "colorProfileSource.EDID")
        else
            run(q(out(o) + "iccprofile." + id.slice(4)) + " " + out(o) + "colorProfileSource.ICC")
    }

    function identify() {
        var map = {}
        active.forEach(function (o) {
            var p = pixels(o), l = logical(o)
            var sub = p.w + " × " + p.h
            if (l.w !== p.w)
                sub = "Looks like " + l.w + " × " + l.h
            if (active.length > 1 && o.priority === 1)
                sub += " · " + words.main
            map[o.name] = { title: uniqueLabel(o), sub: sub }
        })
        Sys.run("sh " + Sys.dir + "helpers/displays.sh identify " + q(JSON.stringify(map)))
    }

    Component.onCompleted: load()

    Timer {
        interval: 5000
        repeat: true
        running: box.visible && Qt.application.state === Qt.ApplicationActive && !box.busy && box.pending === null
        onTriggered: Sys.run("sh " + Sys.dir + "helpers/displays.sh sig", function (text) {
            var t = text.trim()
            if (t !== box.sig) {
                var first = box.sig === ""
                box.sig = t
                if (!first)
                    box.load()
            }
        })
    }

    Timer {
        id: retry
        interval: 3000
        onTriggered: box.load()
    }

    Timer {
        id: countdown
        interval: 1000
        repeat: true
        onTriggered: {
            box.pendingLeft -= 1
            if (box.pendingLeft <= 0)
                box.revertNow()
        }
    }

    Card {
        visible: !box.loaded
        Cell {
            last: true
            title: box.failures > 1 ? "Display settings are not responding" : "Looking for displays…"
            subtitle: box.failures > 1 ? "Trying again…" : ""
        }
    }

    Card {
        visible: box.loaded
        DisplayArrange {
            id: arrange
            box: box
            Layout.fillWidth: true
            Layout.preferredHeight: Math.round(Math.max(150, Math.min(250, width * (box.active.length > 1 ? 0.36 : 0.3))))
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 16
            Layout.rightMargin: 16
            implicitHeight: 1
            color: Theme.line
        }
        Item {
            Layout.fillWidth: true
            implicitHeight: Math.max(Touch.hit(52), footer.implicitHeight + 20)
            RowLayout {
                id: footer
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                spacing: 12
                Text {
                    Layout.fillWidth: true
                    text: box.active.length > 1
                          ? "Drag displays to arrange them. The " + (Sys.layout === "windows" ? "taskbar" : "bar") + " marks the main display."
                          : box.active.length === 1 ? "Connect another display to extend or mirror your desktop." : "No displays found."
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
                Btn {
                    visible: box.active.length > 0
                    text: "Identify"
                    onClicked: box.identify()
                }
            }
        }
        Repeater {
            model: box.idle
            delegate: Cell {
                required property var modelData
                required property int index
                last: index === box.idle.length - 1
                title: box.uniqueLabel(modelData)
                subtitle: "Connected, not in use"
                Btn {
                    text: "Use"
                    onClicked: box.enableOutput(modelData)
                }
            }
        }
    }

    Banner {
        visible: box.pending !== null
        tone: "warn"
        title: box.pending ? "Keep " + box.pending.what + " on " + box.pending.name + "?" : ""
        text: "The previous setting comes back in " + box.pendingLeft + " s unless you keep this one."
        Btn { text: "Revert"; onClicked: box.revertNow() }
        Btn { text: "Keep"; primary: true; onClicked: box.keep() }
    }

    Card {
        id: panel
        visible: box.sel !== null
        readonly property var o: box.sel
        readonly property var i: box.selInfo
        readonly property bool hdrCapable: !!i.hdr && i.hdr !== "incapable"
        readonly property bool hdrOn: i.hdr === "enabled" || i.hdr === "on" || i.hdr === "yes"

        Item {
            Layout.fillWidth: true
            implicitHeight: Math.max(64, head.implicitHeight + 24)
            RowLayout {
                id: head
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                spacing: 12
                Item {
                    implicitWidth: 40
                    implicitHeight: 32
                    readonly property bool laptop: panel.o ? box.builtin(panel.o) : false
                    Rectangle {
                        x: parent.laptop ? 5 : 2
                        y: 3
                        width: parent.laptop ? 30 : 36
                        height: parent.laptop ? 20 : 23
                        radius: 3
                        color: Theme.light ? "#e9e9ee" : "#3a3a3e"
                        border.width: 2
                        border.color: Theme.sub
                    }
                    Rectangle {
                        visible: parent.laptop
                        x: 1
                        y: 24
                        width: 38
                        height: 3
                        radius: 1.5
                        color: Theme.sub
                    }
                    Rectangle {
                        visible: !parent.laptop
                        x: 17
                        y: 26
                        width: 6
                        height: 3
                        color: Theme.sub
                    }
                    Rectangle {
                        visible: !parent.laptop
                        x: 12
                        y: 29
                        width: 16
                        height: 2
                        radius: 1
                        color: Theme.sub
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Text {
                        Layout.fillWidth: true
                        text: panel.o ? box.uniqueLabel(panel.o) : ""
                        color: Theme.text
                        elide: Text.ElideRight
                        font.family: Theme.sans
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                    }
                    Text {
                        Layout.fillWidth: true
                        text: {
                            if (!panel.o)
                                return ""
                            var p = box.pixels(panel.o)
                            var bits = []
                            var inch = box.inches(panel.o)
                            if (inch !== "")
                                bits.push(inch)
                            bits.push(p.w + " × " + p.h)
                            bits.push(panel.o.name)
                            return bits.join(" · ")
                        }
                        color: Theme.sub
                        elide: Text.ElideRight
                        font.family: Theme.sans
                        font.pixelSize: 12
                    }
                }
            }
            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.bottom: parent.bottom
                height: 1
                color: Theme.line
            }
        }

        Cell {
            visible: box.active.length > 1
            title: box.words.useAs
            Pick {
                enabled: !box.busy
                menuWidth: 300
                options: panel.o ? box.useAsOptions(panel.o) : []
                current: panel.o ? box.useAsCurrent(panel.o) : ""
                onPicked: (id) => box.setUseAs(panel.o, id)
            }
        }

        Cell {
            title: "Resolution"
            subtitle: {
                if (!panel.o)
                    return ""
                var sh = box.selLooks.filter(function (x) { return x.id === box.hoverLook })[0]
                if (sh)
                    return "Looks like " + sh.lw + " × " + sh.lh
                var l = box.logical(panel.o), p = box.pixels(panel.o)
                if (l.w === p.w && l.h === p.h)
                    return "Looks like " + l.w + " × " + l.h + ", the native size"
                return "Looks like " + l.w + " × " + l.h
            }
            last: !box.selShowAll && box.selLooks.length < 2
            RowLayout {
                spacing: 8
                Text {
                    text: box.words.all
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    visible: box.selLooks.length > 1
                }
                Toggle {
                    visible: box.selLooks.length > 1
                    checked: box.selShowAll
                    onToggled: (v) => {
                        var m = Object.assign({}, box.showAllFor)
                        m[panel.o.name] = v
                        box.showAllFor = m
                    }
                }
            }
        }

        Item {
            id: looksRow
            visible: !box.selShowAll && box.selLooks.length > 1
            Layout.fillWidth: true
            readonly property int n: box.selLooks.length
            readonly property real gap: width < 520 ? 8 : 12
            readonly property real minTile: 104
            readonly property real fitTile: (width - 32 - gap * (n - 1)) / Math.max(1, n)
            readonly property bool scroll: width > 0 && fitTile < minTile
            readonly property real tile: scroll ? minTile : Math.min(132, fitTile)
            implicitHeight: lookRow.implicitHeight + (scroll ? 24 : 16)
            Flickable {
                id: looksFlick
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                height: lookRow.implicitHeight + (looksRow.scroll ? 10 : 0)
                contentWidth: Math.max(width, lookRow.implicitWidth + 32)
                contentHeight: lookRow.implicitHeight
                interactive: looksRow.scroll
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.horizontal: ScrollBar { policy: looksRow.scroll ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }
                Row {
                    id: lookRow
                    x: looksRow.scroll ? 16 : Math.round((looksFlick.width - implicitWidth) / 2)
                    spacing: looksRow.gap
                    Repeater {
                        model: box.selLooks
                        delegate: DisplayLook {
                            required property var modelData
                            required property int index
                            width: looksRow.tile
                            lw: modelData.lw
                            lh: modelData.lh
                            wallpaper: box.wallpaper
                            on: modelData.id === box.selCurrent
                            caption: index === 0 ? box.words.larger : index === box.selLooks.length - 1 ? box.words.more : ""
                            onClicked: if (!box.busy) box.pickOption(panel.o, modelData)
                            onHovered: (inside) => box.hoverLook = inside ? modelData.id : (box.hoverLook === modelData.id ? "" : box.hoverLook)
                        }
                    }
                }
            }
            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.bottom: parent.bottom
                height: 1
                color: Theme.line
            }
        }

        Item {
            visible: box.selShowAll
            Layout.fillWidth: true
            implicitHeight: allCol.implicitHeight + 12
            ColumnLayout {
                id: allCol
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                y: 2
                spacing: 0
                Repeater {
                    model: box.selShowAll ? box.selOptions : []
                    delegate: Rectangle {
                        id: optRow
                        required property var modelData
                        required property int index
                        readonly property bool on: modelData.id === box.selCurrent
                        readonly property var prev: index > 0 ? box.selOptions[index - 1] : null
                        readonly property bool header: !prev || (prev.kind === "scaled") !== (modelData.kind === "scaled")
                        Layout.fillWidth: true
                        implicitHeight: Touch.hit(40) + (header ? 26 : 0)
                        color: "transparent"
                        Text {
                            visible: optRow.header
                            x: 8
                            y: 10
                            text: optRow.modelData.kind === "scaled" ? "SCALED FROM THE NATIVE RESOLUTION" : "OTHER RESOLUTIONS"
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                        }
                        Rectangle {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                            height: Touch.hit(40)
                            radius: 7
                            color: optArea.containsMouse ? Theme.hover : "transparent"
                            Text {
                                x: 10
                                anchors.verticalCenter: parent.verticalCenter
                                text: optRow.on ? "✓" : ""
                                color: Theme.accentText
                                font.family: Theme.sans
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                            }
                            ColumnLayout {
                                anchors.left: parent.left
                                anchors.leftMargin: 30
                                anchors.right: parent.right
                                anchors.rightMargin: 10
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 1
                                Text {
                                    Layout.fillWidth: true
                                    text: optRow.modelData.lw + " × " + optRow.modelData.lh
                                    color: Theme.text
                                    font.family: Theme.sans
                                    font.pixelSize: 13
                                    font.weight: optRow.on ? Font.Medium : Font.Normal
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: box.optionSub(panel.o, optRow.modelData)
                                    color: Theme.sub
                                    elide: Text.ElideRight
                                    font.family: Theme.sans
                                    font.pixelSize: 11
                                }
                            }
                            MouseArea {
                                id: optArea
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: if (!box.busy && !optRow.on) box.pickOption(panel.o, optRow.modelData)
                            }
                        }
                    }
                }
            }
            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.bottom: parent.bottom
                height: 1
                color: Theme.line
            }
        }

        Cell {
            visible: panel.i.brightness !== undefined && panel.i.brightness >= 0 && !box.autoBright
            title: "Brightness"
            Sld {
                id: brightSld
                Layout.fillWidth: panel.width < 520
                Layout.preferredWidth: panel.width < 520 ? Math.max(180, panel.width - 64) : Math.min(220, Math.max(120, panel.width * 0.32))
                from: 0
                to: 100
                step: 1
                Binding on value {
                    when: !brightSld.pressed
                    value: panel.i.brightness !== undefined ? Math.max(0, panel.i.brightness) : 100
                    restoreMode: Binding.RestoreNone
                }
                onValueChanged: if (pressed) brightThrottle.restart()
                onReleased: (v) => { box.patchInfo(panel.o.name, "brightness", Math.round(v)); box.run(box.out(panel.o) + "brightness." + Math.round(v)) }
                Timer {
                    id: brightThrottle
                    interval: 120
                    onTriggered: Sys.run("timeout 10 kscreen-doctor " + box.out(panel.o) + "brightness." + Math.round(brightSld.value) + " >/dev/null 2>&1")
                }
            }
        }

        Cell {
            visible: panel.o !== null && box.builtin(panel.o) && box.lightSensor
            title: "Automatically adjust brightness"
            subtitle: "Follows the light in the room using the light sensor."
            Toggle {
                checked: box.autoBright
                onToggled: (v) => {
                    box.autoBright = v
                    Sys.run("sh " + Sys.dir + "helpers/displays.sh auto " + (v ? "on" : "off"))
                }
            }
        }

        Cell {
            visible: panel.o !== null && box.rates(panel.o).length > 1
            title: "Refresh rate"
            Pick {
                enabled: !box.busy
                implicitWidth: 150
                menuWidth: 200
                options: panel.o ? box.rates(panel.o) : []
                current: panel.o ? panel.o.currentModeId : ""
                onPicked: (id) => {
                    if (id === panel.o.currentModeId)
                        return
                    var m = box.modeById(panel.o, id)
                    box.confirm(panel.o, box.out(panel.o) + "mode." + id, box.out(panel.o) + "mode." + panel.o.currentModeId, Math.round(m.refreshRate) + " Hz")
                }
            }
        }

        Cell {
            visible: !!panel.i.vrr && panel.i.vrr !== "incapable"
            title: "Variable refresh rate"
            subtitle: "Matches the refresh rate to games and videos for smoother motion."
            Pick {
                enabled: !box.busy
                implicitWidth: 150
                menuWidth: 260
                options: [
                    { id: "automatic", label: "Automatic", sub: "In full-screen games and videos" },
                    { id: "always", label: "Always" },
                    { id: "never", label: "Never" }
                ]
                current: panel.i.vrr || "never"
                onPicked: (id) => box.run(box.out(panel.o) + "vrrpolicy." + id)
            }
        }

        Cell {
            visible: panel.hdrCapable
            title: box.words.hdr
            subtitle: "Brighter highlights and deeper colors in HDR videos, games and photos."
            Toggle {
                enabled: !box.busy
                checked: panel.hdrOn
                onToggled: (v) => box.run(box.out(panel.o) + "hdr." + (v ? "enable" : "disable"))
            }
        }

        Cell {
            visible: panel.hdrCapable && panel.hdrOn
            title: "Brightness of everyday content"
            subtitle: (panel.i.sdr || 200) + " nits for windows and text that are not HDR"
            Sld {
                id: sdrSld
                Layout.fillWidth: panel.width < 520
                Layout.preferredWidth: panel.width < 520 ? Math.max(180, panel.width - 64) : Math.min(220, Math.max(120, panel.width * 0.32))
                from: 80
                to: 600
                step: 10
                Binding on value {
                    when: !sdrSld.pressed
                    value: panel.i.sdr || 200
                    restoreMode: Binding.RestoreNone
                }
                onReleased: (v) => { box.patchInfo(panel.o.name, "sdr", Math.round(v)); box.run(box.out(panel.o) + "sdr-brightness." + Math.round(v)) }
            }
        }

        Cell {
            visible: panel.o !== null
            title: box.words.rotation
            Pick {
                enabled: !box.busy
                implicitWidth: 170
                menuWidth: 220
                options: panel.o ? box.rotations(panel.o) : []
                current: {
                    if (!panel.o)
                        return ""
                    var list = box.rotations(panel.o)
                    return (list.filter(function (r) { return r.code === panel.o.rotation })[0] || list[0]).id
                }
                onPicked: (id) => box.setRotation(panel.o, id)
            }
        }

        Cell {
            visible: !!panel.i.colors
            title: "Color profile"
            Pick {
                enabled: !box.busy
                menuWidth: 320
                options: panel.o ? box.profileOptions(panel.o) : []
                current: panel.o ? box.profileCurrent(panel.o) : ""
                onPicked: (id) => box.setProfile(panel.o, id)
            }
        }

        Cell {
            last: true
            title: "Night Light"
            subtitle: box.nightText
            Btn {
                text: "Options…"
                onClicked: box.nightRequested()
            }
        }
    }

    RowLayout {
        visible: box.loaded
        Layout.fillWidth: true
        spacing: 8
        Item { Layout.fillWidth: true }
        Btn {
            text: "Advanced…"
            onClicked: box.advancedRequested()
        }
    }
}
