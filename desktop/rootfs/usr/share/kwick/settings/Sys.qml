pragma Singleton
import QtQuick
import QtCore
import org.kde.plasma.plasma5support as P5

QtObject {
    id: sys

    readonly property string dir: Qt.resolvedUrl(".").toString().replace("file://", "")
    property int counter: 0
    property var callbacks: ({})

    property string layout: "macos"
    property string preset: "automatic"
    property string tier: "standard"
    property string backend: "kde"
    property string switchMode: "slide"
    property string tabboxMode: "windows"
    property var fx: ({})
    property var openCloseList: []
    property string openClose: "scale"
    property int openCloseDuration: 0
    property string compositor: ""
    property string compositorType: ""
    property string gpuInfo: ""
    property var sessions: ({})
    property var fonts: []
    property var apps: []
    property var gaming: ({})
    property string loginShell: "zsh"
    property string accentName: "orange"
    property int radius: 10
    property int radiusDefault: 10

    property bool dockAvailable: false
    property bool dockFloatingSupported: false
    property string dockPosition: "bottom"
    property int dockSize: 48
    property bool dockAutohide: false
    property bool dockFloating: true
    property bool dockMagnify: true
    property string appsStyle: "window"
    property var pinned: []

    property bool hasBattery: false

    property bool hotSupported: false
    property var hotCorners: ({})
    property var hotValues: ({})
    property var hotLabels: ({})

    property var accents: []
    property string highlightName: "accent"
    property string sidebarIcons: "neutral"
    property bool tint: false

    readonly property QtObject source: P5.DataSource {
        engine: "executable"
        onNewData: (src, data) => {
            disconnectSource(src)
            var f = sys.callbacks[src]
            if (f) {
                delete sys.callbacks[src]
                f(String(data["stdout"]), data["exit code"])
            }
        }
    }

    function run(cmd, cb) {
        var src = cmd + " #" + (sys.counter++)
        if (cb)
            sys.callbacks[src] = cb
        sys.source.connectSource(src)
    }

    function elevated(cmd) {
        return "if sudo -n true 2>/dev/null; then sudo -n " + cmd + " 2>&1; else pkexec " + cmd + "; fi"
    }

    function terminal(cmd, cb) {
        run("kwick-terminal -e sh -c '" + (cmd + "; echo; printf \"Press Enter to close\"; read -r _").replace(/'/g, "'\\''") + "'", cb)
    }

    function sections(text) {
        var out = {}
        var cur = ""
        text.split("\n").forEach(function (l) {
            var m = /^\[([a-z]+)\]$/.exec(l)
            if (m) {
                cur = m[1]
                out[cur] = []
            } else if (cur !== "" && l.trim() !== "") {
                out[cur].push(l)
            }
        })
        return out
    }

    function parseState(text, cached) {
        var s = sections(text)
        if (s.layout && s.layout.length) sys.layout = s.layout[0].trim()
        if (s.preset && s.preset.length) sys.preset = s.preset[0].trim()
        if (s.tier && s.tier.length) sys.tier = s.tier[0].trim()
        if (!cached && s.appearance && s.appearance.length) Theme.light = s.appearance[0].trim() === "light"
        var f = {}
        ;(s.status || []).forEach(function (l) {
            var p = l.trim().split(/\s+/)
            if (p.length === 2) f[p[0]] = p[1]
        })
        sys.fx = f
        var oc = []
        ;(s.openclose || []).forEach(function (l) {
            var p = l.split("|")
            if (p.length < 4) return
            if (p[1] === "on") sys.openClose = p[0]
            if (p[1] !== "na") oc.push({ id: p[0], label: p[2], sub: p[3] })
        })
        sys.openCloseList = oc
        sys.openCloseDuration = s.duration && s.duration.length ? (parseInt(s.duration[0]) || 0) : 0
        if (s.backend && s.backend.length) sys.backend = s.backend[0].trim()
        if (s.switch && s.switch.length) sys.switchMode = s.switch[0].trim()
        if (s.tabbox && s.tabbox.length) sys.tabboxMode = s.tabbox[0].trim()
        if (s.check && s.check.length) sys.compositor = s.check[0].trim()
        if (s.type && s.type.length) sys.compositorType = s.type[0].trim()
        sys.gpuInfo = (s.gpu || []).join("\n")
        var ss = {}
        ;(s.sessions || []).forEach(function (l) {
            var p = l.trim().split(/\s+/)
            if (p.length >= 2) ss[p[0]] = p.slice(1).join(" ")
        })
        sys.sessions = ss
        if (s.shell && s.shell.length) sys.loginShell = s.shell[0].trim()
        if (s.radius && s.radius.length) {
            var rp = s.radius[0].trim().split(/\s+/)
            if (rp.length === 2) {
                sys.radius = parseInt(rp[0])
                sys.radiusDefault = parseInt(rp[1])
            }
        }
        if (s.accent && s.accent.length) sys.accentName = s.accent[0].trim()
        if (s.accents && s.accents.length) {
            var al = []
            s.accents.forEach(function (l) {
                var p = l.trim().split(/\s+/)
                if (p.length === 4) al.push({ name: p[0], label: p[1].replace(/_/g, " "), hex: p[2], lhex: p[3] })
            })
            sys.accents = al
        }
        if (s.highlight && s.highlight.length) sys.highlightName = s.highlight[0].trim()
        if (s.sidebar && s.sidebar.length) sys.sidebarIcons = s.sidebar[0].trim()
        if (s.tint && s.tint.length) sys.tint = s.tint[0].trim() === "on"
        if (!cached && s.colors && s.colors.length) applyColors(s.colors.join(""))
        if (s.battery) sys.hasBattery = s.battery.indexOf("yes") >= 0
    }

    function applyColors(text) {
        try {
            Theme.colors = JSON.parse(text)
        } catch (e) {
        }
    }

    function reloadColors() {
        run("kwick-layout colors --json", function (out) { applyColors(out); refresh() })
    }

    function parseDock(text) {
        var s = sections(text)
        sys.dockAvailable = !!(s.have && s.have.length)
        var help = (s.help || []).join(" ")
        sys.dockFloatingSupported = /floating/i.test(help)
        ;(s.conf || []).forEach(function (l) {
            var i = l.indexOf("=")
            if (i < 0) return
            var k = l.slice(0, i).trim().toLowerCase()
            var v = l.slice(i + 1).trim().replace(/^"|"$/g, "")
            if (k === "position") sys.dockPosition = v
            else if (k === "size" || k === "iconsize") sys.dockSize = parseInt(v) || 48
            else if (k === "autohide") sys.dockAutohide = /^(on|true|1|yes)$/i.test(v)
            else if (k === "floating") { sys.dockFloating = /^(on|true|1|yes)$/i.test(v); sys.dockFloatingSupported = true }
            else if (k === "magnify") sys.dockMagnify = /^(on|true|1|yes)$/i.test(v)
        })
        var ids = (s.list || []).join(" ").match(/[A-Za-z0-9_.\-]+\.desktop/g)
        sys.pinned = ids ? ids : []
    }

    function parseHot(text) {
        try {
            var h = JSON.parse(text)
            sys.hotSupported = h.supported === true
            sys.hotCorners = h.corners || {}
            sys.hotValues = h.values || {}
            sys.hotLabels = h.labels || {}
        } catch (e) {
            sys.hotSupported = false
        }
    }

    function refreshHot() {
        run("kwick-hotcorners --json", parseHot)
    }

    function hotLabel(a) {
        if (a === "launcher")
            return sys.layout === "windows" ? "Start Menu" : sys.layout === "macos" ? "Apps" : "Application Launcher"
        if (a === "mission-control" && sys.layout === "windows" && sys.hotLabels[a] === "Mission Control")
            return "Task View"
        return sys.hotLabels[a] || a
    }

    function setHotCorner(corner, action) {
        var c = Object.assign({}, sys.hotCorners)
        c[corner] = action
        sys.hotCorners = c
        run("kwick-hotcorners set " + corner + " " + action, refreshHot)
    }

    function parseApps(text) {
        var out = []
        text.split("\n").forEach(function (l) {
            var p = l.split("|")
            if (p.length >= 2 && p[0] !== "")
                out.push({ id: p[0], name: p[1], icon: p[2] || "" })
        })
        sys.apps = out
    }

    function parseFonts(text) {
        var out = []
        text.split("\n").forEach(function (l) {
            var p = l.split("|")
            if (p.length >= 5 && p[1].length < 40 && p[2].length < 40)
                out.push({ layout: p[0], ui: p[1], mono: p[2], uiOk: p[3] === "yes", monoOk: p[4] === "yes" })
        })
        sys.fonts = out
    }

    function parseGaming(text) {
        var g = {}
        text.split("\n").forEach(function (l) {
            var p = l.split("|")
            if (p.length === 2) g[p[0]] = p[1].trim() === "yes"
        })
        sys.gaming = g
    }

    readonly property string stateCache: StandardPaths.writableLocation(StandardPaths.GenericCacheLocation).toString().replace("file://", "") + "/kwick/settings-state"
    property bool refreshBusy: false
    property bool refreshAgain: false

    function loadCache() {
        const req = new XMLHttpRequest()
        req.open("GET", "file://" + stateCache, false)
        try {
            req.send()
            if (req.responseText.indexOf("[layout]") === 0)
                parseState(req.responseText, true)
        } catch (e) {
        }
    }

    function refresh() {
        if (sys.refreshBusy) {
            sys.refreshAgain = true
            return
        }
        sys.refreshBusy = true
        const c = "'" + stateCache.replace(/'/g, "'\\''") + "'"
        run("out=$(sh " + dir + "helpers/state.sh; echo '[battery]'; kwick-power has-battery >/dev/null 2>&1 && echo yes); printf '%s\\n' \"$out\"; mkdir -p \"$(dirname " + c + ")\" 2>/dev/null && printf '%s\\n' \"$out\" > " + c + ".$$ 2>/dev/null && mv -f " + c + ".$$ " + c + " 2>/dev/null", function (out) {
            sys.refreshBusy = false
            parseState(out)
            if (sys.refreshAgain) {
                sys.refreshAgain = false
                refresh()
            }
        })
    }

    property string stamp: ""

    function checkStale() {
        run("c=${XDG_CONFIG_HOME:-$HOME/.config}; stat -L -c '%n %Y %s' \"$c\"/kwick/* \"$c\"/kwinrc \"$c\"/kdeglobals \"$c\"/kwinrulesrc /etc/passwd /usr/share/wayland-sessions /usr/share/xsessions 2>/dev/null; qdbus6 org.kde.KWin /Compositor org.kde.kwin.Compositing.active 2>/dev/null", function (out) {
            if (out === sys.stamp)
                return
            const first = sys.stamp === ""
            sys.stamp = out
            if (!first)
                refresh()
        })
    }

    property string seenLayout: ""

    function layoutFile() {
        const req = new XMLHttpRequest()
        req.open("GET", StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/layout", false)
        try {
            req.send()
            return req.responseText.trim()
        } catch (e) {
            return ""
        }
    }

    property Timer layoutWatcher: Timer {
        interval: 1500
        repeat: true
        running: true
        onTriggered: {
            const l = sys.layoutFile()
            if (l !== sys.seenLayout) {
                const first = sys.seenLayout === ""
                sys.seenLayout = l
                if (!first && l !== sys.layout)
                    sys.refresh()
            }
        }
    }

    function refreshAll() {
        refresh()
        checkStale()
        run("sh " + dir + "helpers/dock.sh", parseDock)
        refreshHot()
        run("sh " + dir + "helpers/apps.sh", parseApps)
        run("sh " + dir + "helpers/fonts.sh", parseFonts)
        run("sh " + dir + "helpers/gaming.sh", parseGaming)
    }

    function setLayout(l) {
        sys.layout = l
        run("kwick-layout " + l, refresh)
    }

    function setAppearance(m) {
        Theme.light = m === "light"
        run("kwick-layout appearance " + m, refresh)
    }

    function setRadius(n) {
        sys.radius = n
        run("kwick-layout radius " + n, refresh)
    }

    function resetRadius() {
        run("kwick-layout radius default", refresh)
    }

    function setAccent(name) {
        sys.accentName = name
        run("kwick-layout accent '" + name + "'", reloadColors)
    }

    function setHighlight(name) {
        sys.highlightName = name
        run("kwick-layout highlight '" + name + "'", reloadColors)
    }

    function setSidebarIcons(v) {
        sys.sidebarIcons = v
        run("kwick-layout sidebar " + v, reloadColors)
    }

    function setTint(on) {
        sys.tint = on
        run("kwick-layout tint " + (on ? "on" : "off"), reloadColors)
    }

    function setPreset(p) {
        sys.preset = p
        run("kwick-effects " + p, refresh)
    }

    function setSwitch(m) {
        sys.switchMode = m
        sys.preset = "custom"
        run("kwick-effects switch " + m, refresh)
    }

    function setOpenClose(id, cb) {
        sys.openClose = id
        sys.preset = "custom"
        run("kwick-effects open-close " + id, function () { refresh(); if (cb) cb() })
    }

    function setOpenCloseDuration(ms) {
        sys.openCloseDuration = ms
        run("kwick-effects param duration " + ms, refresh)
    }

    function setTabbox(m) {
        sys.tabboxMode = m
        run("kwick-effects tabbox " + m, refresh)
    }

    function has(name) {
        return (sys.fx[name] || "na") !== "na"
    }

    function setEffect(name, on) {
        var f = Object.assign({}, sys.fx)
        f[name] = on ? "on" : "off"
        sys.fx = f
        sys.preset = "custom"
        run("kwick-effects set " + name + " " + (on ? "on" : "off"), refresh)
    }

    function dockRun(args) {
        run("kwick-dock " + args + " && kwick-dock apply", function () { run("sh " + dir + "helpers/dock.sh", parseDock) })
    }

    function setDockPosition(p) { sys.dockPosition = p; dockRun("position " + p) }
    function setDockSize(n) { sys.dockSize = n; dockRun("size " + n) }
    function setDockAutohide(on) { sys.dockAutohide = on; dockRun("autohide " + (on ? "on" : "off")) }
    function setDockFloating(on) { sys.dockFloating = on; dockRun("floating " + (on ? "on" : "off")) }
    function setDockMagnify(on) { sys.dockMagnify = on; dockRun("magnify " + (on ? "on" : "off")) }
    function refreshAppsStyle() {
        run("kwick-apps style", function (out) {
            var v = String(out).trim()
            if (v === "window" || v === "fullscreen")
                sys.appsStyle = v
        })
    }
    function setAppsStyle(v) { sys.appsStyle = v; run("kwick-apps style " + v, refreshAppsStyle) }
    function pin(id) {
        if (sys.pinned.indexOf(id) < 0) sys.pinned = sys.pinned.concat([id])
        dockRun("pin " + id)
    }
    function unpin(id) {
        sys.pinned = sys.pinned.filter(function (x) { return x !== id })
        dockRun("unpin " + id)
    }
    function movePinned(i, delta) {
        var j = i + delta
        if (j < 0 || j >= sys.pinned.length) return
        var l = sys.pinned.slice()
        var t = l[i]; l[i] = l[j]; l[j] = t
        var old = sys.pinned
        sys.pinned = l
        var cmd = old.map(function (x) { return "kwick-dock unpin " + x }).concat(l.map(function (x) { return "kwick-dock pin " + x })).join("; ")
        run(cmd + "; kwick-dock apply", function () { run("sh " + dir + "helpers/dock.sh", parseDock) })
    }

    function appInfo(id) {
        for (var i = 0; i < sys.apps.length; i++)
            if (sys.apps[i].id === id) return sys.apps[i]
        return { id: id, name: id.replace(/\.desktop$/, ""), icon: "" }
    }

    function shellInstall(name) {
        return "if sudo -n true 2>/dev/null; then sudo -n kwick-shell install " + name + " 2>&1; else pkexec /usr/lib/kwick/shell-helper install " + name + "; fi"
    }

    function setLoginShell(name) {
        var set = "pkexec /usr/lib/kwick/shell-helper set \"$(id -un)\" " + name
        var inst = "{ [ \"$(kwick-shell list --json | grep -o '\"name\":\"" + name + "\"[^}]*\"installed\":true')\" ] || " + shellInstall(name) + "; }"
        run("if command -v pkexec >/dev/null; then " + inst + " && " + set + "; else kwick-shell " + name + "; fi", refresh)
    }

    function setDefaultSession(d) {
        run(elevated("kwick-desktop switch " + d), refresh)
    }
}
