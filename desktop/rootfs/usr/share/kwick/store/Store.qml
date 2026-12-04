pragma Singleton
import QtQuick
import QtCore
import org.kde.plasma.plasma5support as P5

QtObject {
    id: s

    readonly property string bin: "/usr/lib/kwick/store/backend"
    readonly property string pkg: "/usr/lib/kwick/store/kwick-store-pkg"
    property int counter: 0
    property var callbacks: ({})

    property var sources: ({})
    property bool sourcesLoaded: false
    property var marks: ({})
    property var ops: ({})
    property var queue: []
    property string active: ""
    property string toast: ""
    property bool toastBad: false
    property int revision: 0

    property var updates: ({ apps: [], system: [], arch: [] })
    property bool updatesLoaded: false
    property bool updatesLoading: false
    property var installed: []
    property bool installedLoaded: false
    property bool installedLoading: false
    property var job: ({})
    property bool checking: false
    property var downloads: ({})

    readonly property bool archOn: !!(sources.arch && sources.arch.installed && sources.arch.enabled)
    readonly property bool archInstalled: !!(sources.arch && sources.arch.installed)
    readonly property bool archAvailable: !!(sources.arch && !sources.arch.installed && sources.arch.available)
    readonly property bool agentsOn: !!(sources.agents && sources.agents.installed)
    readonly property bool nixOn: !!(sources.nix && sources.nix.installed && sources.nix.enabled)
    readonly property bool vendorOn: !!(sources.vendor && sources.vendor.installed)
    readonly property bool nixAvailable: !!(sources.nix && sources.nix.installed && sources.nix.supported && !sources.nix.enabled)
    readonly property int updateCount: (updates.apps || []).length + (updates.arch || []).length + (updates.nix || []).length + ((updates.system || []).length > (updates.apps || []).filter(function (a) { return a.src === "apt" || a.src === "vendor" }).length ? 1 : 0)
    readonly property bool busy: active !== "" || queue.length > 0

    signal changed(string key)
    signal resync()
    property string stateStamp: ""

    onAgentsOnChanged: { if (s.agentsOn) s.pollDownloads() }

    readonly property QtObject source: P5.DataSource {
        engine: "executable"
        onNewData: (src, data) => {
            disconnectSource(src)
            var f = s.callbacks[src]
            if (f) {
                delete s.callbacks[src]
                f(String(data["stdout"]), data["exit code"])
            }
        }
    }

    readonly property QtObject poll: Timer {
        interval: 600
        repeat: true
        running: s.active !== "" || s.checking
        onTriggered: s.call("job", function (j) { if (j) s.onJob(j) })
    }

    readonly property bool appActive: Qt.application.state === Qt.ApplicationActive
    onAppActiveChanged: {
        if (s.appActive) {
            s.pollState()
            if (s.agentsOn)
                s.pollDownloads()
        }
    }

    readonly property QtObject statePoll: Timer {
        interval: 5000
        repeat: true
        triggeredOnStart: true
        running: s.appActive && !!s.worker && s.worker.running
        onTriggered: s.pollState()
    }

    function pollState() {
        if (s.busy) return
        s.call("state", function (j) {
            if (!j || !j.stamp || s.busy) return
            var was = s.stateStamp
            s.stateStamp = j.stamp
            if (was !== "" && was !== j.stamp) s.externalChange()
        })
    }

    function externalChange() {
        s.marks = {}
        s.installedLoaded = false
        s.loadInstalled()
        s.loadUpdates()
        s.revision++
        s.resync()
    }

    readonly property QtObject downloadPoll: Timer {
        interval: Object.keys(s.downloads).length > 0 ? 1000 : 5000
        repeat: true
        running: s.appActive && s.agentsOn
        onTriggered: s.pollDownloads()
    }

    function fmtBytes(b) {
        if (b >= 1073741824) return (Math.round(b / 107374182.4) / 10) + " GB"
        return Math.round(b / 1048576) + " MB"
    }

    function fmtSpeed(r) {
        if (r >= 10485760) return Math.round(r / 1048576) + " MB/s"
        if (r >= 1048576) return (Math.round(r / 104857.6) / 10) + " MB/s"
        return Math.round(r / 1024) + " KB/s"
    }

    function downloadMessage(d) {
        if (d.state === "verifying") return "Checking the download…"
        var m = "Downloading " + s.fmtBytes(d.done) + " of " + s.fmtBytes(d.total)
        if (d.rate > 0) m += "  ·  " + s.fmtSpeed(d.rate)
        return m
    }

    function pollDownloads() {
        if (s.dlBusy) return
        s.dlBusy = true
        s.run("kwick-agents inference downloads --json 2>/dev/null", function (out) {
            s.dlBusy = false
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            var src = d.downloads || {}
            var next = {}
            for (var id in src)
                if (/^[A-Za-z0-9._:\/-]+$/.test(id) && src[id] && typeof src[id] === "object") next[id] = src[id]
            s.applyDownloads(next)
        })
    }

    property bool dlBusy: false

    function applyDownloads(next) {
        var prev = s.downloads
        s.downloads = next
        for (var id in next) {
            var d = next[id]
            var key = "model:" + id
            if (d.state !== "downloading" && d.state !== "verifying") continue
            var o = s.ops[key]
            var p = d.state === "downloading" && d.total > 0 ? Math.min(100, Math.floor(100 * d.done / d.total)) : -1
            if (o)
                s.setOp(key, Object.assign({}, o, { progress: p, message: s.downloadMessage(d), queued: false, auth: false }))
            else
                s.setOp(key, { kind: "install", app: { key: key, src: "model", id: id, name: id }, progress: p, message: s.downloadMessage(d), queued: false, auth: false, external: true })
        }
        for (var old in prev) {
            if (next[old] && (next[old].state === "downloading" || next[old].state === "verifying")) continue
            var k = "model:" + old
            var oo = s.ops[k]
            if (!oo || !oo.external) continue
            s.setOp(k, null)
            if (next[old] && next[old].state === "failed") s.say(old + ": the download failed. " + (next[old].error || ""), true)
            s.settleModel(k)
        }
    }

    function settleModel(key) {
        s.call("installed", function (j) {
            if (!j || !j.items) return
            s.installed = j.items
            s.installedLoaded = true
            s.mark(key, j.items.some(function (i) { return i.key === key }))
            s.revision++
            s.changed(key)
        })
    }

    function run(cmd, cb) {
        var src = cmd + " #" + (s.counter++)
        if (cb)
            s.callbacks[src] = cb
        s.source.connectSource(src)
    }

    function q(x) {
        return "'" + String(x).replace(/'/g, "'\\''") + "'"
    }

    readonly property var served: ["home", "sources", "browse", "search", "search-arch", "app", "installed", "updates", "job", "launch", "appearance", "state"]
    property var worker: null
    property int wseq: 0
    property var wpending: ({})
    property int wfails: 0

    function split(args) {
        var res = []
        var cur = ""
        var has = false
        var quote = false
        var str = String(args)
        for (var i = 0; i < str.length; i++) {
            var c = str[i]
            if (quote) {
                if (c === "'") quote = false
                else cur += c
            } else if (c === "'") {
                quote = true
                has = true
            } else if (c === "\\" && i + 1 < str.length) {
                cur += str[++i]
                has = true
            } else if (c === " ") {
                if (has) res.push(cur)
                cur = ""
                has = false
            } else {
                cur += c
                has = true
            }
        }
        if (has) res.push(cur)
        return res
    }

    function workerUp() {
        if (typeof KwickWorkers === "undefined" || !KwickWorkers) return false
        if (!s.worker) {
            s.worker = KwickWorkers.create()
            if (!s.worker) return false
            s.worker.received.connect(s.workerLine)
            s.worker.exited.connect(s.workerExit)
        }
        if (!s.worker.running && s.wfails < 5) s.worker.start(s.bin, ["serve"])
        return s.worker.running
    }

    function workerLine(line) {
        var j
        try { j = JSON.parse(line) } catch (e) { return }
        if (!j || j.id === undefined) return
        var p = s.wpending[j.id]
        if (!p) return
        delete s.wpending[j.id]
        if (j.cancelled) return
        s.wfails = 0
        if (p.cb) p.cb(j.out, j.rc, j.out === null || j.out === undefined ? "" : JSON.stringify(j.out))
    }

    function workerExit(code) {
        s.wfails++
        var left = s.wpending
        s.wpending = {}
        for (var id in left)
            s.cli(left[id].args, left[id].cb, left[id].save)
    }

    function cli(args, cb, save) {
        var cmd = s.bin + " " + args
        if (save) {
            var f = s.q(s.uiCache + args + ".json")
            cmd = "out=$(" + cmd + "); rc=$?; printf '%s\\n' \"$out\"; [ $rc = 0 ] && mkdir -p \"$(dirname " + f + ")\" && printf '%s\\n' \"$out\" > " + f + ".$$ && mv -f " + f + ".$$ " + f + "; exit $rc"
        }
        s.run(cmd, function (out, code) {
            var j = null
            try { j = JSON.parse(out) } catch (e) { j = null }
            if (cb) cb(j, code, out)
        })
    }

    readonly property string uiCache: StandardPaths.writableLocation(StandardPaths.GenericCacheLocation).toString().replace("file://", "") + "/kwick/store/ui-"

    function call(args, cb, group, save) {
        var argv = s.split(args)
        if (argv.length && s.served.indexOf(argv[0]) >= 0 && s.workerUp()) {
            var id = ++s.wseq
            s.wpending[id] = { args: args, cb: cb, save: !!save }
            var req = { id: id, cmd: argv[0], args: argv.slice(1) }
            if (group) req.group = group
            if (save) req.save = true
            if (s.worker.send(JSON.stringify(req))) return
            delete s.wpending[id]
        }
        s.cli(args, cb, save)
    }

    function invalidate() {
        if (s.worker && s.worker.running) s.worker.send(JSON.stringify({ id: 0, cmd: "invalidate", args: [] }))
    }

    function elevated(cmd) {
        return "if sudo -n true 2>/dev/null; then sudo -n " + cmd + " 2>&1; else pkexec " + cmd + " 2>&1; fi"
    }

    function say(msg, bad) {
        s.toastBad = !!bad
        s.toast = ""
        s.toast = msg
    }

    function isInstalled(app) {
        if (!app) return false
        if (s.marks[app.key] !== undefined) return s.marks[app.key]
        return !!app.installed
    }

    function op(key) {
        return s.ops[key] || null
    }

    function setOp(key, o) {
        var m = Object.assign({}, s.ops)
        if (o) m[key] = o
        else delete m[key]
        s.ops = m
    }

    function mark(key, v) {
        var m = Object.assign({}, s.marks)
        m[key] = v
        s.marks = m
    }

    function loadSources(cb) {
        s.call("sources", function (j) {
            if (j && !j.error) {
                s.sources = j
                s.sourcesLoaded = true
            }
            if (cb) cb()
        })
    }

    function loadInstalled() {
        if (s.installedLoading) return
        s.installedLoading = true
        s.call("installed", function (j) {
            s.installedLoading = false
            if (j && j.items) {
                s.installed = j.items
                s.installedLoaded = true
            }
        })
    }

    function loadUpdates() {
        if (s.updatesLoading) return
        s.updatesLoading = true
        s.call("updates", function (j) {
            s.updatesLoading = false
            if (j && !j.error) {
                s.updates = j
                s.updatesLoaded = true
            }
        })
    }

    function checkUpdates() {
        s.checking = true
        s.run(s.elevated("/usr/sbin/kwick-update check --quiet"), function (out, code) {
            s.checking = false
            if (code === 126 || code === 127) s.say("Authorization was cancelled.", true)
            else if (code !== 0) s.say(s.lastLine(out) || "Could not check for updates.", true)
            s.loadUpdates()
        })
    }

    function lastLine(out) {
        var l = String(out || "").split("\n").filter(function (x) { return x.trim() !== "" && !/^(sudo:|__rc|Error executing command)/.test(x) })
        return l.length ? l[l.length - 1].replace(/^kwick-(store|update|arch|agents|nix):\s*/, "") : ""
    }

    function command(o) {
        var a = o.app
        var src = a.src
        var id = a.src === "apt" || a.src === "nix" ? (a.pkg || a.id) : a.id
        if (o.kind === "updateall")
            return s.elevated("/usr/sbin/kwick-update upgrade all --quiet")
        if (o.kind === "updatesys")
            return s.elevated("/usr/sbin/kwick-update upgrade system --quiet")
        if (src === "flathub") {
            if (o.kind === "install") return s.elevated(s.pkg + " install flatpak " + s.q(a.remote || "flathub") + " " + s.q(id))
            if (a.scope === "user") return s.bin + " userjob flatpak " + (o.kind === "remove" ? "remove " : "update ") + s.q(id)
            return s.elevated(s.pkg + " " + o.kind + " flatpak " + s.q(id))
        }
        if (src === "apt")
            return s.elevated(s.pkg + " " + o.kind + " apt " + s.q(id))
        if (src === "vendor") {
            var vid = String(a.key || "").replace(/^vendor:/, "")
            if (!/^[a-z0-9][a-z0-9-]{0,31}$/.test(vid)) return "false"
            return s.elevated(s.pkg + " " + o.kind + " vendor " + s.q(vid) + (o.kind === "remove" && o.keepRepo ? " --keep-repo" : ""))
        }
        if (src === "model" || (src === "agent" && id === "inference")) {
            if (!/^[A-Za-z0-9._:\/-]+$/.test(String(id))) return "false"
            if (src === "agent") return "kwick-agents inference " + (o.kind === "remove" ? "remove" : "install")
            return "kwick-agents inference model " + (o.kind === "remove" ? "rm " : "pull ") + s.q(id)
        }
        if (src === "agent")
            return s.elevated(s.pkg + " " + (o.kind === "remove" ? "remove" : "install") + " agent " + s.q(id))
        if (src === "arch" || src === "aur") {
            if (o.kind === "update") return s.bin + " userjob arch upgrade"
            if (o.kind === "remove") return s.bin + " userjob arch remove " + s.q(id)
            return s.bin + " userjob arch install " + s.q(id) + (src === "aur" ? " --aur" : "") + (o.allowVulnerable ? " --allow-vulnerable" : "") + (src === "aur" && o.commit ? " " + s.q("--commit=" + o.commit) : "")
        }
        if (src === "nixsource")
            return s.elevated(s.pkg + " " + (o.kind === "remove" ? "disable" : "enable") + " nix")
        if (src === "nix") {
            if (o.kind === "update" && (id === "*" || !id)) return s.bin + " userjob nix upgrade"
            if (!/^[A-Za-z_][A-Za-z0-9_'+.-]*$/.test(String(id))) return "false"
            if (o.kind === "update") return s.bin + " userjob nix upgrade " + s.q(id)
            if (o.kind === "remove") return s.bin + " userjob nix remove " + s.q(id)
            return s.bin + " userjob nix install " + s.q(id) + (a.unfree ? " --unfree" : "")
        }
        return ""
    }

    function enqueue(kind, app, extra) {
        if (!app || !app.key) return
        if (s.ops[app.key]) return
        var o = Object.assign({ kind: kind, app: app, progress: -1, message: kind === "remove" ? "Waiting to remove…" : "Waiting…", queued: true }, extra || {})
        s.setOp(app.key, o)
        s.queue = s.queue.concat([app.key])
        s.next()
    }

    function install(app, extra) { s.enqueue("install", app, extra) }
    function remove(app) { s.enqueue("remove", app) }
    function update(app) { s.enqueue("update", app) }

    function updateAll() {
        var a = { key: "__all__", src: "system", name: "All updates" }
        s.enqueue("updateall", a)
        if ((s.updates.arch || []).length)
            s.enqueue("update", { key: "__arch__", src: "arch", id: "*", name: "Arch packages" })
        if ((s.updates.nix || []).length)
            s.enqueue("update", { key: "__nix__", src: "nix", id: "*", name: "Nix packages" })
    }

    function next() {
        if (s.active !== "" || s.queue.length === 0) return
        var key = s.queue[0]
        s.queue = s.queue.slice(1)
        var o = s.ops[key]
        if (!o) { s.next(); return }
        s.active = key
        var cmd = s.command(o)
        s.setOp(key, Object.assign({}, o, { queued: false, auth: cmd.indexOf("pkexec") >= 0, message: o.kind === "remove" ? "Removing…" : o.kind === "install" ? "Installing…" : "Updating…" }))
        s.run(cmd, function (out, code) {
            var done = s.ops[key] || o
            s.active = ""
            s.setOp(key, null)
            var uj = null
            if (cmd.indexOf(s.bin + " userjob") === 0) {
                try { uj = JSON.parse(out) } catch (e) { uj = { ok: false, message: out } }
                if (!uj.ok) { code = uj.rc && uj.rc !== 126 && uj.rc !== 127 ? uj.rc : 1; out = uj.message || uj.error || "" }
            }
            if (code === 126 || code === 127) {
                s.say("Authorization was cancelled.", true)
            } else if (code !== 0) {
                s.say((done.app.name || key) + ": " + (s.lastLine(out) || "the task failed"), true)
            } else {
                if (done.kind === "install") { s.mark(key, true); s.say(done.app.name + " is installed.") }
                else if (done.kind === "remove") { s.mark(key, false); s.say(done.app.name + " was removed.") }
                else s.say((done.kind === "updateall" || done.kind === "updatesys") ? "Updates are installed." : (done.app.name + " is up to date."))
            }
            if (done.after) done.after(code === 0)
            else if (key === "__nixsource__") s.loadSources()
            s.invalidate()
            s.stateStamp = ""
            s.call("state", function (j) { if (j && j.stamp && s.stateStamp === "") s.stateStamp = j.stamp })
            s.revision++
            s.changed(key)
            s.installedLoaded = false
            s.loadUpdates()
            if (s.installedLoaded === false) s.loadInstalled()
            s.next()
        })
    }

    function onJob(j) {
        s.job = j
        if (s.active === "") return
        var o = s.ops[s.active]
        if (!o) return
        var p = -1
        var msg = o.message
        if (j.update && j.update.running && (o.kind === "updateall" || o.kind === "updatesys")) {
            p = j.update.progress
            msg = j.update.message || msg
        } else if (j.running) {
            p = j.progress
            msg = j.message || msg
        }
        if (j.running || (j.update && j.update.running)) s.setOp(s.active, Object.assign({}, o, { progress: p, message: msg, auth: false }))
    }

    function launch(app) {
        s.call("launch " + s.q(app.key) + (app.desktop ? " " + s.q(app.desktop) : ""), function (j) {
            if (!j || !j.ok) s.say("Could not open " + app.name + ".", true)
        })
    }

    function archEnable(cb) {
        s.run(s.bin + " userjob arch enable", function (out, code) {
            s.loadSources(cb)
        })
    }

    function nixEnable(cb) {
        s.enqueue("install", { key: "__nixsource__", src: "nixsource", id: "nix", name: "Nix" }, { after: function (ok) {
            s.loadSources(cb)
            if (ok) s.call("refresh", function () { s.revision++ })
        } })
    }

    function archGet(cb) {
        s.install({ key: "apt:kwick-arch", src: "apt", id: "kwick-arch", pkg: "kwick-arch", name: "Arch Linux support" }, { after: function (ok) {
            if (!ok) { if (cb) cb(); return }
            s.loadSources(function () {
                if (s.archInstalled) s.archEnable(cb)
                else if (cb) cb()
            })
        } })
    }

}
