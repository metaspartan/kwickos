import QtQuick

QtObject {
    id: bridge

    property string bin: "kwick-cellular"
    property var worker: null
    property var launcher: null
    property var queue: []
    property var activeJob: null
    property var chunks: []
    readonly property bool available: typeof KwickWorkers !== "undefined" && !!KwickWorkers

    function launch(program, args) {
        if (!bridge.available || !program)
            return false
        if (!bridge.launcher)
            bridge.launcher = KwickWorkers.create()
        if (!bridge.launcher)
            return false
        const list = Array.isArray(args) ? args : []
        const cmd = "if command -v setsid >/dev/null 2>&1; then setsid \"$@\" >/dev/null 2>&1 </dev/null & else \"$@\" >/dev/null 2>&1 </dev/null & fi"
        return bridge.launcher.start("sh", ["-c", cmd, "_", String(program)].concat(list))
    }

    function ensureWorker() {
        if (!bridge.available)
            return false
        if (!bridge.worker) {
            bridge.worker = KwickWorkers.create()
            if (!bridge.worker)
                return false
            bridge.worker.received.connect(bridge.onLine)
            bridge.worker.exited.connect(bridge.onExit)
        }
        return true
    }

    function run(args, cb) {
        bridge.queue.push({ args: args, cb: cb || null })
        bridge.pump()
    }

    function pump() {
        if (bridge.activeJob !== null || bridge.queue.length === 0)
            return
        if (!bridge.ensureWorker()) {
            const job = bridge.queue.shift()
            if (job.cb)
                job.cb(null, -2, "")
            bridge.pump()
            return
        }
        const next = bridge.queue.shift()
        bridge.activeJob = next
        bridge.chunks = []
        if (!bridge.worker.start(bridge.bin, next.args)) {
            bridge.activeJob = null
            if (next.cb)
                next.cb(null, -2, "")
            bridge.pump()
        }
    }

    function onLine(line) {
        bridge.chunks.push(line)
    }

    function onExit(code) {
        const job = bridge.activeJob
        const raw = bridge.chunks.join("\n").trim()
        bridge.activeJob = null
        bridge.chunks = []
        let parsed = null
        if (raw !== "") {
            try {
                parsed = JSON.parse(raw)
            } catch (e) {
                parsed = null
            }
        }
        if (job && job.cb)
            job.cb(parsed, code, raw)
        bridge.pump()
    }
}
