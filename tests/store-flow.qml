import QtQuick

Item {
    id: f
    property int step: 0
    property double t0: Date.now()
    property var log: []
    property int fails: 0
    property int searchHits: 0
    property bool resynced: false
    property var app: ({ key: "apt:galculator", src: "apt", id: "galculator", pkg: "galculator", name: "Galculator" })

    function ok(c, m) { console.log((c ? "FLOW ok    " : "FLOW FAIL  ") + m); if (!c) f.fails++ }

    Connections {
        target: Store
        function onResync() { f.resynced = true }
    }

    Timer {
        id: tick
        interval: 250
        repeat: true
        running: true
        property double since: Date.now()
        onTriggered: f.advance()
    }

    function next() { f.step++; tick.since = Date.now() }
    function waited() { return Date.now() - tick.since }

    function advance() {
        if (f.step === 0) {
            Store.loadSources(function () {})
            Store.call("ping", function () {})
            f.next()
        } else if (f.step === 1) {
            if (!Store.sourcesLoaded) return
            ok(!!Store.worker && Store.worker.running, "warm backend is running")
            Store.install(f.app)
            Store.install(f.app)
            ok(Object.keys(Store.ops).length === 1 && Store.queue.length === 0, "a double click queues one install")
            f.next()
        } else if (f.step === 2) {
            if (Store.busy && waited() < 120000) return
            ok(Store.toast === "Galculator is installed.", "install toast: " + Store.toast)
            ok(Store.isInstalled(f.app), "marked installed")
            f.resynced = false
            Store.run("sleep 4; apt-get remove -y galculator >/dev/null 2>&1")
            f.next()
        } else if (f.step === 3) {
            if (!f.resynced && waited() < 30000) return
            ok(f.resynced, "an outside removal triggers a resync in " + waited() + " ms")
            ok(!Store.isInstalled(f.app), "no longer marked installed")
            Store.run("touch /tmp/pkexec-cancel")
            f.next()
        } else if (f.step === 4) {
            if (waited() < 500) return
            Store.install(f.app)
            f.next()
        } else if (f.step === 5) {
            if (Store.busy && waited() < 60000) return
            ok(Store.toast === "Authorization was cancelled.", "cancelled password: " + Store.toast)
            ok(!Store.isInstalled(f.app), "still not installed")
            Store.run("rm -f /tmp/pkexec-cancel")
            var first = false
            Store.call("search 'a'", function () { first = true }, "search")
            Store.call("search 'calculator'", function (j) { f.searchHits = j && j.items ? j.items.length : -1 }, "search")
            f.next()
        } else if (f.step === 6) {
            if (f.searchHits === 0 && waited() < 5000) return
            ok(f.searchHits > 0, "the newest search answers (" + f.searchHits + " results)")
            Store.run("pkill -f 'store/backend serve'")
            f.next()
        } else if (f.step === 7) {
            if (waited() < 1500) return
            var t = Date.now()
            Store.call("app 'flathub:org.gimp.GIMP'", function (j) {
                ok(!!j && j.name === "GNU Image Manipulation Program", "after a backend crash the next call still answers in " + (Date.now() - t) + " ms")
                ok(!!Store.worker && Store.worker.running, "the backend was restarted")
                f.next()
            })
            f.step = 100
        } else if (f.step === 101) {
            console.log("FLOW done fails=" + f.fails)
            Qt.quit()
        }
    }
}
