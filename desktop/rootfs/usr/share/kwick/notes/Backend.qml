pragma Singleton
import QtQuick

QtObject {
    id: b

    readonly property string bin: "/usr/lib/kwick/notes/backend"
    property var worker: null
    property int seq: 0
    property var pending: ({})
    property int fails: 0
    readonly property bool available: typeof KwickWorkers !== "undefined" && !!KwickWorkers
    readonly property bool busy: Object.keys(pending).length > 0
    signal restarted()

    function up() {
        if (!b.available)
            return false
        if (!b.worker) {
            b.worker = KwickWorkers.create()
            if (!b.worker)
                return false
            b.worker.received.connect(b.received)
            b.worker.exited.connect(b.exited)
        }
        if (!b.worker.running && b.fails < 6)
            b.worker.start(b.bin, ["serve"])
        return b.worker.running
    }

    function call(cmd, args, cb) {
        if (!b.up()) {
            if (cb)
                cb(null, "Notes couldn’t start its storage helper.")
            return
        }
        const id = ++b.seq
        const p = Object.assign({}, b.pending)
        p[id] = cb || null
        b.pending = p
        if (!b.worker.send(JSON.stringify({ id: id, cmd: cmd, args: args || {} }))) {
            const q = Object.assign({}, b.pending)
            delete q[id]
            b.pending = q
            if (cb)
                cb(null, "Notes couldn’t reach its storage helper.")
        }
    }

    function received(line) {
        let j
        try {
            j = JSON.parse(line)
        } catch (e) {
            return
        }
        if (!j || j.id === undefined || !(j.id in b.pending))
            return
        const cb = b.pending[j.id]
        const p = Object.assign({}, b.pending)
        delete p[j.id]
        b.pending = p
        b.fails = 0
        if (cb)
            cb(j.rc === 0 ? j.out : null, j.rc === 0 ? "" : (j.out && j.out.error ? j.out.error : "Something went wrong."))
    }

    function exited(code) {
        b.fails++
        const left = b.pending
        b.pending = {}
        for (const id in left) {
            if (left[id])
                left[id](null, "The storage helper stopped.")
        }
        if (b.fails < 6 && b.up())
            b.restarted()
    }
}
