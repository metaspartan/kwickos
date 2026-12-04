pragma Singleton
import QtQuick
import QtCore

QtObject {
    id: mon

    readonly property string backend: "/usr/bin/kwick-machine-stats"
    readonly property int capacity: 120
    property var worker: null
    property int fails: 0
    property bool ready: false
    property bool failed: false
    property var info: ({ cpu: { model: "", logical: 1, cores: 0, caches: {} }, gpus: [], battery: false, mem_total: 0, host: "", os: "" })
    property var cur: ({})
    property var procs: []
    property bool named: false
    property var hist: ({})
    property int revision: 0
    property real interval: prefs.interval
    property var view: ({ procs: false, gpu: true, gpuprocs: false, io: false, battery: false })
    property var batteryHistory: null
    property int seq: 0
    property var pending: ({})
    property real energyTotal: 0
    property bool hidden: false

    readonly property var cpu: cur.cpu || ({ total: 0, user: 0, system: 0, idle: 100, cores: [], load: [0, 0, 0], threads: 0, uptime: 0 })
    readonly property var mem: cur.mem || ({ total: 0, used: 0, app: 0, wired: 0, cached: 0, compressed: 0, swap_total: 0, swap_used: 0, pressure: 0, level: "normal" })
    readonly property var disks: cur.disks || []
    readonly property var net: cur.net || []
    readonly property var gpus: cur.gpus || []
    readonly property var battery: cur.battery || null
    property var volumes: []

    signal ticked()
    signal scrolled()
    signal signalled(var reply)

    readonly property Settings prefs: Settings {
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/machine-monitor.conf"
        property real interval: 1.0
        property string macTab: "cpu"
        property string winPage: "processes"
        property string perfItem: "cpu"
        property string gnuPage: "processes"
        property string filter: ""
        property string style: ""
        property bool logical: false
        property real panel: 214
    }

    onIntervalChanged: if (!hidden) send({ cmd: "interval", value: interval })
    onHiddenChanged: {
        if (hidden) {
            send({ cmd: "view", procs: false, gpu: false, gpuprocs: false, io: false, detail: false, battery: false })
            send({ cmd: "interval", value: 5.0 })
        } else {
            send({ cmd: "interval", value: interval })
            send(Object.assign({ cmd: "view" }, view))
        }
    }

    function start() {
        if (typeof KwickWorkers === "undefined" || !KwickWorkers) {
            failed = true
            return
        }
        if (!worker) {
            worker = KwickWorkers.create()
            if (!worker) {
                failed = true
                return
            }
            worker.received.connect(mon.line)
            worker.exited.connect(mon.exit)
        }
        if (!worker.running && fails < 5) {
            if (!worker.start(backend, ["serve"]))
                failed = true
            else if (hidden) {
                send({ cmd: "interval", value: 5.0 })
                send({ cmd: "view", procs: false, gpu: false, gpuprocs: false, io: false, detail: false, battery: false })
            } else {
                send({ cmd: "interval", value: interval })
                send(Object.assign({ cmd: "view" }, view))
            }
        }
    }

    function exit(code) {
        fails++
        if (fails < 5)
            restart.start()
        else
            failed = true
    }

    property Timer restart: Timer {
        interval: 800
        onTriggered: mon.start()
    }

    function send(obj) {
        if (worker && worker.running)
            return worker.send(JSON.stringify(obj))
        return false
    }

    function setView(v) {
        const n = Object.assign({}, view, v)
        if (JSON.stringify(n) === JSON.stringify(view))
            return
        view = n
        if (!hidden)
            send(Object.assign({ cmd: "view" }, n))
    }

    function series(key) {
        return hist[key] || []
    }

    function push(key, v) {
        let a = hist[key]
        if (!a) {
            a = []
            hist[key] = a
        }
        a.push(v)
        if (a.length > capacity)
            a.splice(0, a.length - capacity)
    }

    function peak(key) {
        const a = hist[key] || []
        let m = 0
        for (let i = 0; i < a.length; i++)
            if (a[i] > m) m = a[i]
        return m
    }

    function line(text) {
        let j
        try { j = JSON.parse(text) } catch (e) { return }
        if (!j || !j.type)
            return
        if (j.type === "hello") {
            info = j.info || info
            if (j.layout)
                Look.apply(j.layout, j.appearance, j.colors)
            ready = true
            fails = 0
        } else if (j.type === "tick") {
            record(j)
        } else if (j.type === "signal") {
            const cb = pending[j.id]
            delete pending[j.id]
            if (cb)
                cb(j)
            signalled(j)
        } else if (j.type === "battery-history") {
            batteryHistory = j.history
        }
    }

    function record(j) {
        const c = j.cpu || {}
        push("cpu", c.total || 0)
        push("cpu.user", c.user || 0)
        push("cpu.system", c.system || 0)
        const cores = c.cores || []
        for (let i = 0; i < cores.length; i++)
            push("core" + i, cores[i])
        const m = j.mem || {}
        push("mem", m.total ? m.used * 100 / m.total : 0)
        push("mem.bytes", m.used || 0)
        push("mem.cached", m.total ? m.cached * 100 / m.total : 0)
        push("pressure", m.pressure || 0)
        push("swap", m.swap_total ? m.swap_used * 100 / m.swap_total : 0)
        let dr = 0, dw = 0
        for (const d of (j.disks || [])) {
            push("disk.r." + d.name, d.r)
            push("disk.w." + d.name, d.w)
            push("disk.busy." + d.name, d.busy)
            dr += d.r
            dw += d.w
        }
        push("disk.r", dr)
        push("disk.w", dw)
        let rx = 0, tx = 0, rxp = 0, txp = 0
        for (const n of (j.net || [])) {
            push("net.rx." + n.name, n.rx)
            push("net.tx." + n.name, n.tx)
            if (n.kind !== "virtual") {
                rx += n.rx
                tx += n.tx
                rxp += n.rxp
                txp += n.txp
            }
        }
        push("net.rx", rx)
        push("net.tx", tx)
        push("net.rxp", rxp)
        push("net.txp", txp)
        for (const g of (j.gpus || [])) {
            push("gpu." + g.card, g.busy === null || g.busy === undefined ? 0 : g.busy)
            push("vram." + g.card, g.vram_total ? g.vram_used * 100 / g.vram_total : 0)
        }
        if (j.battery)
            push("battery", j.battery.level)
        if (j.volumes)
            volumes = j.volumes
        if (j.procs) {
            let e = 0
            for (const p of j.procs)
                e += p.e || 0
            energyTotal = e
            push("energy", e)
            procs = j.procs
            named = !!j.named
        } else if (!hidden && procs.length) {
            procs = []
        }
        cur = j
        revision++
        ticked()
    }

    function endProcesses(tokens, force, cb) {
        const targets = []
        for (const t of tokens) {
            const p = String(t).split(":")
            if (p.length === 2 && Number(p[0]) > 1)
                targets.push([Number(p[0]), p[1]])
        }
        const id = ++seq
        if (cb)
            pending[id] = cb
        if (!send({ cmd: "signal", id: id, force: !!force, targets: targets })) {
            delete pending[id]
            if (cb)
                cb({ error: "The monitor service isn’t running.", perm: false, results: [] })
        }
    }

    property var admin: null
    signal adminDone(int code)

    function endAsAdmin(tokens, force) {
        if (typeof KwickWorkers === "undefined" || !KwickWorkers)
            return false
        if (!admin) {
            admin = KwickWorkers.create()
            if (!admin)
                return false
            admin.exited.connect(function (code) { mon.adminDone(code) })
        }
        if (admin.running)
            return false
        return admin.start("pkexec", [backend, "signal"].concat(force ? ["--force"] : []).concat(tokens))
    }

    function bytes(n, digits) {
        n = Number(n) || 0
        if (n === 0 && Look.mac)
            return "Zero KB"
        const base = Look.win ? 1024 : 1000
        const units = Look.win ? ["B", "KB", "MB", "GB", "TB"] : ["bytes", "KB", "MB", "GB", "TB"]
        let i = 0
        while (Math.abs(n) >= base && i < units.length - 1) {
            n /= base
            i++
        }
        if (i === 0)
            return Math.round(n) + " " + units[0]
        const d = digits !== undefined ? digits : (n >= 100 ? 0 : n >= 10 ? 1 : 2)
        return n.toFixed(d) + " " + units[i]
    }

    function mb(n) {
        n = Number(n) || 0
        if (Look.win)
            return (n / 1048576).toFixed(1) + " MB"
        return bytes(n)
    }

    function rate(n) {
        n = Number(n) || 0
        if (Look.win) {
            const kb = n * 8 / 1000
            if (kb < 1000)
                return Math.round(kb) + " Kbps"
            return (kb / 1000).toFixed(kb < 10000 ? 1 : 0) + " Mbps"
        }
        return bytes(n) + "/s"
    }

    function diskRate(n) {
        n = Number(n) || 0
        if (Look.win) {
            if (n < 1024 * 1024)
                return (n / 1024).toFixed(n < 10240 ? 1 : 0) + " KB/s"
            return (n / 1048576).toFixed(1) + " MB/s"
        }
        return bytes(n) + "/s"
    }

    function pct(v, digits) {
        v = Number(v) || 0
        return v.toFixed(digits === undefined ? 1 : digits) + "%"
    }

    function duration(s) {
        s = Math.max(0, Math.floor(Number(s) || 0))
        const d = Math.floor(s / 86400)
        const h = Math.floor(s % 86400 / 3600)
        const m = Math.floor(s % 3600 / 60)
        const sec = s % 60
        if (Look.win)
            return d + ":" + String(h).padStart(2, "0") + ":" + String(m).padStart(2, "0") + ":" + String(sec).padStart(2, "0")
        if (d > 0)
            return d + "d " + h + "h " + m + "m"
        if (h > 0)
            return h + "h " + m + "m"
        return m + "m " + sec + "s"
    }

    function cpuTime(s) {
        s = Math.max(0, Math.floor(Number(s) || 0))
        const h = Math.floor(s / 3600)
        const m = Math.floor(s % 3600 / 60)
        const sec = s % 60
        return (h > 0 ? h + ":" + String(m).padStart(2, "0") : String(m)) + ":" + String(sec).padStart(2, "0")
    }

    function remaining(s) {
        if (s === null || s === undefined)
            return ""
        const h = Math.floor(s / 3600)
        const m = Math.floor(s % 3600 / 60)
        return h > 0 ? h + " hr " + m + " min" : m + " min"
    }

    function mhz(v) {
        if (!v)
            return "—"
        return v >= 1000 ? (v / 1000).toFixed(2) + " GHz" : Math.round(v) + " MHz"
    }

    function netName(n) {
        if (!n)
            return ""
        return n.kind === "wifi" ? "Wi-Fi" : n.kind === "ethernet" ? "Ethernet" : n.kind === "cellular" ? "Cellular" : n.kind === "vpn" ? "VPN" : "Virtual"
    }

    function diskTitle(i, d) {
        return "Disk " + i + " (" + d.name + ")"
    }

    function gpuTitle(i) {
        return "GPU " + i
    }

    Component.onCompleted: start()
}
