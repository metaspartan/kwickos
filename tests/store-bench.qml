import QtQuick

Item {
    id: b
    property var steps: [
        ["sources", 1], ["appearance", 1], ["home", 1],
        ["appearance", 5], ["sources", 5], ["home", 5],
        ["search 'firefox'", 5], ["search 'zzqxv'", 5], ["search 'a'", 5],
        ["browse 'create'", 5], ["browse 'play'", 5],
        ["app 'flathub:org.gimp.GIMP'", 5], ["app 'apt:org.gnome.Calculator.desktop'", 5], ["app 'nix:hello'", 5], ["app 'vendor:chrome'", 5],
        ["installed", 5], ["updates", 5], ["job", 5]
    ]
    property int si: 0
    property int rep: 0
    property var times: []
    property double t0: 0
    property double boot: Date.now()

    function next() {
        if (b.si >= b.steps.length) {
            console.log("BENCH done")
            Qt.quit()
            return
        }
        var st = b.steps[b.si]
        b.t0 = Date.now()
        Store.call(st[0], function (j, code, out) {
            var d = Date.now() - b.t0
            b.times.push(d)
            if (b.times.length >= st[1]) {
                var t = b.times.slice().sort(function (x, y) { return x - y })
                console.log("BENCH " + st[0] + (st[1] === 1 ? " (first)" : "") + " median " + t[Math.floor(t.length / 2)] + " ms best " + t[0] + " ms bytes " + String(out).length + (j && j.error ? " ERROR " + j.error : ""))
                b.times = []
                b.si++
            }
            Qt.callLater(b.next)
        })
    }

    Component.onCompleted: {
        if (Qt.application.arguments.indexOf("--cli") >= 0) Store.wfails = 5
        console.log("BENCH mode " + (Qt.application.arguments.indexOf("--cli") >= 0 ? "cli" : "warm") + " workers " + (typeof KwickWorkers !== "undefined"))
        next()
    }
}
