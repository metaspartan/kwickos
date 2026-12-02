import QtQuick
import org.kde.plasma.plasma5support as P5

P5.DataSource {
    id: ex
    engine: "executable"
    property int counter: 0
    property var callbacks: ({})
    property var running: ({})

    function run(cmd, cb) {
        var src = cmd + " #" + (ex.counter++)
        if (cb)
            ex.callbacks[src] = cb
        ex.running[src] = true
        connectSource(src)
        return src
    }

    function stop(src) {
        if (!src || !ex.running[src])
            return
        delete ex.callbacks[src]
        delete ex.running[src]
        disconnectSource(src)
    }

    onNewData: (src, data) => {
        disconnectSource(src)
        delete ex.running[src]
        var f = ex.callbacks[src]
        if (f) {
            delete ex.callbacks[src]
            f(String(data["stdout"]), data["exit code"], String(data["stderr"] || ""))
        }
    }

    Component.onDestruction: {
        ex.callbacks = {}
        Object.keys(ex.running).forEach(function (s) { ex.disconnectSource(s) })
    }
}
