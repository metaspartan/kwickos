import QtQuick

QtObject {
    id: be

    property var worker: null
    property bool ready: false
    property string error: ""
    property string versions: ""
    property bool casAvailable: true
    property int seq: 0
    property var pending: ({})
    property int fails: 0
    readonly property string engine: "/usr/lib/kwick/kwick-math-engine"
    signal started()
    signal updated(var lines)

    function start() {
        if (typeof KwickWorkers === "undefined" || !KwickWorkers) {
            be.error = "Math needs the KwickOS app host (kwick-settings-app)."
            return false
        }
        if (!be.worker) {
            be.worker = KwickWorkers.create()
            if (!be.worker)
                return false
            be.worker.received.connect(be.line)
            be.worker.exited.connect(be.exit)
        }
        if (!be.worker.running)
            be.worker.start(be.engine, [])
        return be.worker.running
    }

    function send(op, payload, cb, progress) {
        if (!be.worker || !be.worker.running) {
            if (!be.start())
                return 0
        }
        var id = ++be.seq
        var msg = Object.assign({ id: id, op: op }, payload || {})
        be.pending[id] = { cb: cb || null, progress: progress || null }
        if (!be.worker.send(JSON.stringify(msg))) {
            delete be.pending[id]
            return 0
        }
        return id
    }

    function line(text) {
        var j
        try {
            j = JSON.parse(text)
        } catch (e) {
            return
        }
        if (!j)
            return
        if (j.ready !== undefined && j.id === undefined) {
            be.ready = !!j.ready
            be.error = j.ready ? "" : (j.error || "The math engine couldn't start.")
            be.versions = j.engine || ""
            be.fails = 0
            if (be.ready)
                be.started()
            return
        }
        if (j.op === "cas") {
            be.casAvailable = !!j.available
            if (j.id === undefined)
                return
        }
        if (j.op === "update" && j.id === undefined) {
            be.updated(j.lines || [])
            return
        }
        var p = be.pending[j.id]
        if (!p)
            return
        var isProgress = j.progress !== undefined && j.done === undefined && j.ok === undefined && j.lines === undefined
        if (isProgress) {
            if (p.progress)
                p.progress(j)
            return
        }
        delete be.pending[j.id]
        if (p.cb)
            p.cb(j)
    }

    function exit(code) {
        be.ready = false
        be.fails++
        var left = be.pending
        be.pending = {}
        for (var id in left) {
            if (left[id].cb)
                left[id].cb({ id: Number(id), error: "The math engine stopped.", done: true, ok: false })
        }
        if (be.fails < 4)
            restart.start()
        else
            be.error = "The math engine keeps stopping."
    }

    property Timer restart: Timer {
        interval: 400
        onTriggered: be.start()
    }
}
