import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property bool available: true
    property bool loaded: false
    property var st: null
    property var models: []
    property var pulling: ({})
    property var downloads: ({})
    property bool pollBusy: false
    property bool benching: false
    property var benchRun: null
    property bool copied: false
    property string hfError: ""
    property string askCmd: ""
    property string engSel: ""
    property bool checking: false

    readonly property bool supported: st !== null
    readonly property var engine: (st && st.engine) || ({})
    readonly property bool installed: supported && !!engine.installed
    readonly property var hw: (st && st.hardware) || ({})
    readonly property var devices: hw.devices || []
    readonly property var bk: (st && st.backend) || ({})
    readonly property var svc: (st && st.service) || ({})
    readonly property var cur: (st && st.model) || null
    readonly property var issues: (st && st.issues) || []
    readonly property bool running: !!svc.running
    readonly property var serverCodes: ["service-crashed", "service-oom", "service-restarting", "port-conflict"]
    readonly property var serverIssue: issues.filter(function (i) { return serverCodes.indexOf(i.code) >= 0 })[0] || null
    readonly property var otherIssues: issues.filter(function (i) { return serverCodes.indexOf(i.code) < 0 })
    readonly property var health: svc.health || null
    property bool restarting: false
    readonly property var idRe: /^[A-Za-z0-9._:\/-]+$/
    readonly property var hfRe: /^hf:\/\/[A-Za-z0-9._-]+\/[A-Za-z0-9._-]+(:[A-Za-z0-9._-]+)?$/
    readonly property var nameRe: /^[A-Za-z0-9._-]+$/
    readonly property var backendTitles: ({ "auto": "Automatic", "cpu": "CPU only", "vulkan": "Vulkan", "cuda12": "NVIDIA CUDA 12", "cuda13": "NVIDIA CUDA 13", "cuda": "NVIDIA CUDA", "rocm": "AMD ROCm", "universal": "Universal" })
    readonly property var backendSubs: ({ "auto": "The best engine for this hardware", "cpu": "Slower, works everywhere", "vulkan": "AMD, Intel and NVIDIA GPUs", "cuda12": "NVIDIA drivers 525 to 579", "cuda13": "NVIDIA drivers 580 and newer", "cuda": "NVIDIA GPUs", "rocm": "Radeon GPUs with ROCm", "universal": "Finds CUDA or ROCm when it starts" })
    readonly property var engRe: /^[a-z0-9.]+$/
    readonly property var engineList: ((st && st.engines) || []).filter(function (e) { return engRe.test(String(e.id)) })
    readonly property string selEngine: engSel !== "" ? engSel : (st && st.active_engine) || "llama.cpp"
    readonly property var selInfo: engineList.filter(function (e) { return e.id === page.selEngine })[0] || ({})
    readonly property var engineOptions: engineList.map(function (e) { return { id: e.id, label: e.title } })
    readonly property string activeTitle: (engineList.filter(function (e) { return e.active })[0] || { title: "llama.cpp" }).title
    readonly property bool router: !st || !st.active_engine || st.active_engine === "llama.cpp"
    readonly property var channels: [{ id: "pinned", label: "Tested" }, { id: "latest", label: "Latest" }]
    readonly property var backendOptions: ["auto"].concat(bk.available || []).map(function (id) { return { id: id, label: backendTitles[id] || id, sub: backendSubs[id] || "" } })
    readonly property var contexts: [{ id: "32768", label: "32K" }, { id: "65536", label: "64K" }, { id: "131072", label: "128K" }, { id: "262144", label: "256K" }]
    readonly property var fitTitles: ({ "gpu": "Fits GPU", "moe-offload": "Needs RAM offload", "cpu-split": "Needs RAM offload", "cpu": "Runs on CPU", "no": "Does not fit" })
    readonly property var mem: (st && st.memory) || null
    readonly property var loadedNames: svc.loaded || []
    readonly property bool tokenSet: supported && !!st.hf_token
    readonly property var bench: benchRun && page.cur && benchRun.model === page.cur.id ? benchRun : (st && st.bench) || null
    readonly property int idleMinutes: svc.idle_seconds > 0 ? Math.round(svc.idle_seconds / 60) : 0
    readonly property string idleCurrent: svc.idle_seconds === undefined ? "15" : idleMinutes > 0 ? String(idleMinutes) : "never"
    readonly property var idleOptions: {
        var o = [{ id: "never", label: "Never" }]
        var steps = [5, 15, 30, 60]
        if (idleMinutes > 0 && steps.indexOf(idleMinutes) < 0) steps = steps.concat([idleMinutes]).sort(function (a, b) { return a - b })
        return o.concat(steps.map(function (n) { return { id: String(n), label: n + " min" } }))
    }
    readonly property bool anyDownload: Object.keys(downloads).some(function (id) { return dlActive(downloads[id]) }) || Object.keys(pulling).length > 0
    readonly property var memSources: ({ "nvidia-smi": "nvidia-smi", "amdgpu-fdinfo": "the AMD GPU driver", "amdgpu-sysfs": "the AMD GPU driver", "process-rss": "the system" })
    readonly property var agentRows: ((st && st.agents) || []).filter(function (a) { return nameRe.test(String(a.name)) })

    function licenseName(l) {
        var k = String(l).toLowerCase()
        var known = { "apache-2.0": "Apache 2.0", "mit": "MIT", "bsd-3-clause": "BSD 3-Clause", "cc-by-4.0": "CC BY 4.0", "gemma": "Gemma terms", "llama3.3": "Llama 3.3 licence", "llama3.1": "Llama 3.1 licence", "other": "Custom licence" }
        return known[k] || String(l)
    }

    function q(s) { return "'" + String(s).replace(/'/g, "'\\''") + "'" }
    function inf(args) { return "kwick-agents inference " + args }

    function gb(mb) {
        var g = mb / 1024
        return (g >= 10 ? Math.round(g) : Math.round(g * 10) / 10) + " GB"
    }

    function bytes(b) {
        if (b >= 1073741824) return (Math.round(b / 107374182.4) / 10) + " GB"
        return Math.round(b / 1048576) + " MB"
    }

    function ctxLabel(n) {
        return n >= 1024 ? Math.round(n / 1024) + "K" : String(n)
    }

    function backendName(id) {
        return backendTitles[id] || id || ""
    }

    function lower(s) {
        s = String(s || "")
        return s.charAt(0).toLowerCase() + s.slice(1)
    }

    function engineTitle(id) {
        var e = engineList.filter(function (x) { return x.id === id })[0]
        return e ? e.title : id
    }

    function ago(ts) {
        var t = Date.parse(ts)
        if (isNaN(t)) return ""
        var m = Math.max(0, Math.round((Date.now() - t) / 60000))
        if (m < 2) return "just now"
        if (m < 120) return m + " minutes ago"
        if (m < 2880) return Math.round(m / 60) + " hours ago"
        return Math.round(m / 1440) + " days ago"
    }

    function versionText(e) {
        if (!e || !e.id) return ""
        if (e.installed) {
            var t = e.version + ", " + backendName(e.variant) + " build, " + (e.channel === "latest" ? "latest channel" : "tested by KwickOS")
            if (e.update_available) t += ". " + e.target + " is available"
            if (e.previous) t += ". " + e.previous + " is kept for rollback"
            return t + "."
        }
        var p = "Tested " + (e.pinned || "")
        if (e.latest && e.latest !== e.pinned) p += ", latest " + e.latest
        return p + ". " + (e.kind === "python" ? "Installs for you only, in its own Python environment." : "Downloads for you only and is checked against its published hash.")
    }

    function enginesText(m) {
        var names = (m.engines || []).map(function (id) { return page.engineTitle(id) })
        if (names.length === 0) return ""
        if (m.engine_ok === false) return "Needs " + names.join(" or ") + "; " + page.activeTitle + " cannot run it"
        return "Runs with " + names.join(", ")
    }

    function useEngine(e) {
        if (engRe.test(String(e.id))) act(inf("engine use " + q(e.id)))
    }

    function engineCmd(args) {
        Sys.terminal(inf(args), function () { page.load() })
    }

    function setChannel(e, id) {
        if (engRe.test(String(e.id)) && (id === "pinned" || id === "latest")) act(inf("engine channel " + q(e.id) + " " + id))
    }

    function checkVersions(e) {
        if (page.checking || !engRe.test(String(e.id))) return
        page.checking = true
        Sys.run(inf("engine versions " + q(e.id) + " --json") + " 2>/dev/null", function () { page.checking = false; page.load() })
    }

    function hardwareLine() {
        var p = []
        var named = devices.filter(function (d) { return d.name })
        if (named.length > 0) {
            p.push(named[0].name + (named.length > 1 ? " + " + (named.length - 1) + " more" : ""))
            if (hw.vram_mb > 0 && !hw.unified) p.push(gb(hw.vram_mb) + " VRAM")
        } else {
            p.push("No supported GPU")
        }
        if (hw.ram_mb > 0) p.push(gb(hw.ram_mb) + (hw.unified ? " unified memory" : " RAM"))
        if (named.length > 0 && named[0].driver_version) p.push("driver " + named[0].driver_version)
        return p.join("  •  ")
    }

    function verdictOf(m) {
        var f = m.fit
        if (!f || !f.verdict) return ""
        if ((f.verdict === "gpu" || f.verdict === "cpu") && f.budget_mb > 0 && f.need_mb > f.budget_mb) return "no"
        return f.verdict
    }

    function fitText(m) {
        var v = verdictOf(m)
        if (v === "") return m.fit_error ? "Not checked yet" : ""
        var t = fitTitles[v] || v
        var f = m.fit
        if (f.need_mb > 0) t += "  •  needs " + gb(f.need_mb) + (f.budget_mb > 0 ? ", " + gb(f.budget_mb) + " available" : "")
        return t
    }

    function metaText(m) {
        var p = []
        if (m.quant) p.push(m.quant)
        if (m.format === "safetensors" && m.quant !== "SAFETENSORS") p.push("safetensors")
        if (m.size > 0) p.push(bytes(m.size))
        if (m.license) p.push(page.licenseName(m.license) + (m.commercial_ok === false ? ", no commercial use" : ""))
        return p.join("  •  ")
    }

    function dlActive(d) {
        return !!d && (d.state === "downloading" || d.state === "verifying")
    }

    function speed(r) {
        if (r >= 10485760) return Math.round(r / 1048576) + " MB/s"
        if (r >= 1048576) return (Math.round(r / 104857.6) / 10) + " MB/s"
        return Math.round(r / 1024) + " KB/s"
    }

    function dlPercent(d) {
        return d && d.total > 0 ? Math.min(100, Math.floor(100 * d.done / d.total)) : 0
    }

    function dlText(d) {
        if (!d) return "Starting the download…"
        if (d.state === "verifying") return "Checking the download against its published hash…"
        var t = dlPercent(d) + "%  •  " + bytes(d.done) + " of " + bytes(d.total)
        if (d.rate > 0) t += "  •  " + speed(d.rate)
        return t
    }

    function downloadMap(list) {
        var m = {}
        for (var i = 0; i < list.length; i++)
            if (list[i].download && typeof list[i].download === "object") m[list[i].id] = list[i].download
        return m
    }

    function pollDownloads() {
        if (page.pollBusy) return
        page.pollBusy = true
        Sys.run(inf("downloads --json") + " 2>/dev/null", function (out) {
            page.pollBusy = false
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            var next = {}
            var src = d.downloads || {}
            for (var id in src)
                if (idRe.test(id) && src[id] && typeof src[id] === "object") next[id] = src[id]
            var finished = Object.keys(page.downloads).some(function (id) { return page.dlActive(page.downloads[id]) && !next[id] })
            page.downloads = next
            if (finished) page.load()
        })
    }

    function cancel(m) {
        if (!idRe.test(String(m.id))) return
        var d = Object.assign({}, page.downloads)
        delete d[m.id]
        page.downloads = d
        Sys.run(inf("model cancel " + q(m.id)) + " 2>&1", function () { page.setPulling(m.id, false); page.load() })
    }

    function unload() {
        act(inf("unload"))
    }

    function setLan(on) {
        if (on)
            confirm("Allow other devices to use your models?", "The server will listen on every network connection of this computer. Anyone on your network who has the API key can use your GPU, and the traffic is not encrypted. Turn this on only on a network you trust.", "Allow Access", true, inf("config set lan on"))
        else
            act(inf("config set lan off"))
    }

    function setIdle(id) {
        if (/^(never|[0-9]{1,4})$/.test(String(id))) act(inf("config set idle-minutes " + q(id)))
    }

    function setToken() {
        act("kwick-agents key set shared HF_TOKEN --dialog")
    }

    function removeToken() {
        confirm("Remove the Hugging Face token?", "The token is deleted from your keystore. Gated and private models can no longer be downloaded until you add one again.", "Remove", true, "kwick-agents key rm shared HF_TOKEN")
    }

    function runBench() {
        if (page.benching) return
        page.benching = true
        Sys.run(inf("bench --json") + " 2>/dev/null", function (out) {
            page.benching = false
            var d
            try { d = JSON.parse(out) } catch (e) { d = { ok: false, error: "The speed test did not finish." } }
            page.benchRun = d
            page.load()
        })
    }

    function benchTitle(b) {
        if (!b.ok) return "The speed test failed"
        return "Prompt " + b.prompt_tps + " tokens/s  •  Generation " + b.gen_tps + " tokens/s"
    }

    function benchSub(b) {
        if (!b.ok) return String(b.error || "")
        var p = []
        if (page.cur) p.push(page.cur.title || page.cur.id)
        p.push(backendName(b.backend) + (b.engine ? " (llama.cpp " + b.engine + ")" : ""))
        p.push(b.prompt_tokens + " prompt and " + b.gen_tokens + " generated tokens")
        return p.join("  •  ")
    }

    function load() {
        Sys.run("sh " + Sys.dir + "helpers/inference.sh", function (out) {
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            page.available = d.available !== false
            page.loaded = true
            if (!page.available) return
            page.st = d.status && typeof d.status === "object" ? d.status : null
            page.models = ((d.models && d.models.models) || []).filter(function (m) { return idRe.test(String(m.id)) })
            page.downloads = page.downloadMap(page.models)
        })
    }

    function act(cmd) {
        Sys.run(cmd + " 2>&1", function () { page.load() })
    }

    function confirm(title, body, label, danger, cmd) {
        ask.title = title
        ask.body = body
        ask.confirmText = label
        ask.danger = danger
        page.askCmd = cmd
        ask.open()
    }

    function copyUrl() {
        copier.text = String(svc.url || "")
        copier.selectAll()
        copier.copy()
        page.copied = true
        copiedTimer.restart()
    }

    function setPulling(id, on) {
        var p = Object.assign({}, page.pulling)
        if (on) p[id] = true
        else delete p[id]
        page.pulling = p
    }

    function pull(m) {
        if (!idRe.test(String(m.id))) return
        setPulling(m.id, true)
        Sys.run(inf("model pull " + q(m.id)) + " 2>&1", function () { page.setPulling(m.id, false); page.load() })
    }

    function use(m) {
        if (idRe.test(String(m.id))) act(inf("use " + q(m.id)))
    }

    function setContext(n) {
        if (page.cur && idRe.test(String(page.cur.id))) act(inf("use " + q(page.cur.id) + " --ctx " + n))
    }

    function removeModel(m) {
        if (!idRe.test(String(m.id))) return
        confirm("Remove " + m.title + "?", "The downloaded file is deleted from this computer. You can download it again later.", "Remove", true, inf("model rm " + q(m.id)))
    }

    function connect(a, on) {
        if (!nameRe.test(String(a.name))) return
        act(inf((on ? "connect " : "disconnect ") + q(a.name)))
    }

    function runLocal(a) {
        if (!nameRe.test(String(a.name))) return
        var cmd = "kwick-terminal -e kwick-agents run --local " + q(a.name)
        if (a.name === "claude-code")
            confirm("Run Claude Code on a local model?", "Anthropic does not support Claude Code with models other than Claude. Tool use can fail and answers can be slower or worse. Only this run uses the local model.", "Run Anyway", true, cmd)
        else
            Sys.run(cmd)
    }

    function addHf() {
        var v = hfInput.text.trim()
        if (hfRe.test(v)) {
            page.hfError = ""
            act(inf("model add " + q(v)))
        } else {
            page.hfError = "Use the form hf://owner/name or hf://owner/name:Q4_K_M"
            Qt.callLater(function () { hfSheet.open() })
        }
    }

    function pickBackend(id) {
        if (id !== "auto" && !nameRe.test(id)) return
        Sys.terminal(inf("install" + (id === "auto" ? "" : " --backend " + q(id))), function () { page.load() })
    }

    Component.onCompleted: load()

    Timer {
        interval: 5000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    Timer {
        interval: 1000
        running: page.visible && page.anyDownload && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.pollDownloads()
    }

    Timer { id: copiedTimer; interval: 1600; onTriggered: page.copied = false }

    TextInput { id: copier; visible: false }

    Card {
        visible: page.loaded && !page.available
        Cell {
            last: true
            title: "AI agent support is not installed"
            subtitle: "Local models run through kwick-agents: it installs the engine, downloads checked models and connects your coding agents to them."
            Btn { text: "Install"; primary: true; onClicked: { Sys.terminal(Sys.elevated("apt-get install -y kwick-agents"), function () { page.load() }) } }
        }
    }

    Card {
        visible: page.loaded && page.available && !page.supported
        Cell {
            last: true
            title: "Local models are not in this version of kwick-agents"
            subtitle: "Update kwick-agents in Updates to run models on this computer."
            Btn { text: "Updates…"; onClicked: Sys.run("kwick-settings software-update") }
        }
    }

    SectionTitle { text: "SET UP"; visible: page.loaded && page.supported && !page.installed }
    Card {
        visible: page.loaded && page.supported && !page.installed
        Cell {
            title: "Run AI models on this computer"
            subtitle: "Your prompts and code never leave it. The server is off until you turn it on, only this computer can reach it, and models are checked against published hashes before they are used."
        }
        Cell {
            title: "Detected hardware"
            subtitle: page.hardwareLine()
        }
        Cell {
            title: "Recommended engine"
            subtitle: (page.engine.name || "llama.cpp") + (page.engine.pinned_build ? " " + page.engine.pinned_build : "") + (page.bk.recommended ? " with the " + page.backendName(page.bk.recommended) + " backend" : "") + (page.bk.reason ? ". " + page.bk.reason.charAt(0).toUpperCase() + page.bk.reason.slice(1) : "")
            Text { visible: page.bk.download_size > 0; text: page.bytes(page.bk.download_size); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
        }
        Cell {
            last: true
            title: "Set up local models"
            subtitle: "Downloads and verifies the engine for you only. No models are downloaded yet and nothing needs administrator rights."
            Btn { text: "Set up local models"; primary: true; onClicked: Sys.terminal(page.inf("install"), function () { page.load() }) }
        }
    }

    Card {
        visible: page.installed
        Cell {
            last: true
            title: "Hardware"
            subtitle: page.hardwareLine()
        }
    }

    SectionTitle { text: "ENGINE"; visible: page.loaded && page.supported && page.engineList.length > 0 }
    Card {
        visible: page.loaded && page.supported && page.engineList.length > 0
        Cell {
            title: "Engine"
            subtitle: "One engine serves your models at a time. Agents keep the same address, key and model name when you switch."
            Seg { options: page.engineOptions; current: page.selEngine; onPicked: (id) => page.engSel = id }
        }
        Cell {
            title: (page.selInfo.title || "") + (page.selInfo.installed ? " " + page.selInfo.version : "")
            subtitle: page.selInfo.summary || ""
            Pill { visible: !!page.selInfo.active && !!page.selInfo.installed; text: "In use"; tone: "good" }
            Pill { visible: !page.selInfo.installed; text: "Not installed"; tone: "neutral" }
            Btn {
                visible: !!page.selInfo.installed && !page.selInfo.active
                enabled: page.selInfo.smoke_ok !== false
                text: "Use " + (page.selInfo.title || "")
                primary: true
                onClicked: page.useEngine(page.selInfo)
            }
        }
        Cell {
            title: "This computer"
            titleColor: page.selInfo.supported ? Theme.text : Theme.warn
            subtitle: page.selInfo.supported ? "Supported with the " + page.backendName(page.selInfo.support_variant) + " build: " + page.lower(page.selInfo.support_reason) + "." + (page.selInfo.local_only === false ? " It listens on every network connection; requests still need the API key." : "")
                    : String(page.selInfo.support_reason || "Not supported here.")
            Pill { text: page.selInfo.supported ? "Supported" : "Not supported"; tone: page.selInfo.supported ? "good" : "bad" }
        }
        Cell {
            visible: page.dlActive(page.selInfo.installing)
            title: "Downloading " + (page.selInfo.title || "")
            subtitle: page.dlText(page.selInfo.installing)
            Meter { Layout.preferredWidth: 120; value: page.selInfo.installing && page.selInfo.installing.total > 0 ? page.dlPercent(page.selInfo.installing) : -1 }
        }
        Cell {
            visible: !page.dlActive(page.selInfo.installing) && !!page.selInfo.installing && page.selInfo.installing.state === "failed"
            title: "The last install failed"
            titleColor: Theme.bad
            subtitle: page.selInfo.installing ? String(page.selInfo.installing.error || "") : ""
        }
        Cell {
            title: "Version"
            subtitle: page.versionText(page.selInfo)
            Btn {
                visible: !page.selInfo.installed
                enabled: !!page.selInfo.supported && !page.dlActive(page.selInfo.installing)
                text: "Install" + (page.selInfo.download_size > 0 ? "  " + (page.selInfo.kind === "python" ? "about " : "") + page.bytes(page.selInfo.download_size) : "")
                primary: true
                onClicked: page.engineCmd("engine install " + page.q(page.selInfo.id))
            }
            Btn {
                visible: !!page.selInfo.installed && !!page.selInfo.update_available
                text: "Update to " + (page.selInfo.target || "")
                primary: true
                onClicked: page.engineCmd("engine update " + page.q(page.selInfo.id))
            }
            Btn {
                visible: !!page.selInfo.installed && !!page.selInfo.previous
                text: "Roll Back to " + (page.selInfo.previous || "")
                onClicked: page.confirm("Go back to " + page.selInfo.title + " " + page.selInfo.previous + "?", "The version before the last update is used again. " + page.selInfo.version + " is kept, so you can return to it the same way.", "Roll Back", false, page.inf("engine rollback " + page.q(page.selInfo.id)))
            }
        }
        Cell {
            last: !page.selInfo.installed
            title: "Updates"
            subtitle: page.checking ? "Asking " + (page.selInfo.kind === "python" ? "PyPI" : "GitHub") + " for the newest release…"
                    : page.selInfo.channel === "latest" ? "Newest upstream release as soon as it is out. Its checksums come from the project, not from KwickOS testing." + (page.selInfo.latest_checked ? " Checked " + page.ago(page.selInfo.latest_checked) + "." : "")
                    : "The version KwickOS tested on this release. A failed update rolls back by itself."
            Seg { options: page.channels; current: page.selInfo.channel || "pinned"; onPicked: (id) => page.setChannel(page.selInfo, id) }
            Btn { enabled: !page.checking; text: page.checking ? "Checking…" : "Check Now"; onClicked: page.checkVersions(page.selInfo) }
        }
        Cell {
            visible: !!page.selInfo.active && !!page.selInfo.installed && page.backendOptions.length > 2
            title: "Backend"
            subtitle: page.bk.override ? "Fixed by you. Switching downloads that build." : "Chosen automatically from your hardware. Switching downloads that build."
            Pick {
                options: page.backendOptions
                current: page.bk.override || "auto"
                onPicked: (id) => page.pickBackend(id)
            }
        }
        Cell {
            last: true
            visible: !!page.selInfo.installed
            title: "Remove " + (page.selInfo.title || "")
            subtitle: page.selInfo.active ? "Stops the server and deletes this engine. Downloaded models and your keys stay." : "Deletes this engine and its previous version. Downloaded models stay."
            Btn { text: "Remove…"; danger: true; onClicked: page.confirm("Remove " + page.selInfo.title + "?", "The engine and the version kept for rollback are deleted" + (page.selInfo.active ? " and the server stops" : "") + ". Downloaded models and your keys are kept.", "Remove", true, page.inf("engine remove " + page.q(page.selInfo.id))) }
        }
    }

    SectionTitle { text: "SERVER"; visible: page.installed }
    Banner {
        visible: page.installed && !!page.serverIssue
        tone: page.serverIssue && page.serverIssue.code === "service-restarting" ? "warn" : "bad"
        title: !page.serverIssue ? "" : page.serverIssue.code === "service-oom" ? "The model did not fit in memory" : page.serverIssue.code === "port-conflict" ? "Another program uses the server's port" : page.serverIssue.code === "service-restarting" ? "The server crashed and is restarting" : "The local model server stopped"
        text: page.serverIssue ? page.serverIssue.message : ""
        Btn { text: "Show Log"; onClicked: { win.subArg = "agent:inference"; win.sub = "PageAgentActivity.qml" } }
        Btn {
            visible: !!page.serverIssue && page.serverIssue.code !== "service-restarting"
            enabled: !page.restarting
            text: page.restarting ? "Restarting…" : "Restart"
            primary: true
            onClicked: { page.restarting = true; Sys.run(page.inf("service restart") + " 2>&1", function () { page.restarting = false; page.load() }) }
        }
    }
    Card {
        visible: page.installed
        Cell {
            title: "Local model server"
            subtitle: page.running && page.svc.healthy ? (page.svc.lan ? "Running, reachable from your network" : "Running on this computer only") + (page.svc.enabled ? ", starts at login" : "") + (page.svc.idle_seconds > 0 ? ", model leaves memory after " + Math.round(page.svc.idle_seconds / 60) + " minutes idle" : "") + (page.health && page.health.restarts > 0 ? ". Restarted " + page.health.restarts + (page.health.restarts === 1 ? " time" : " times") + " after problems" : "")
                    : page.health && page.health.state === "restarting" ? "Restarting after a crash…"
                    : page.running ? "Starting and loading the model…"
                    : page.svc.enabled ? "Not running. It should start at login: check the log."
                    : "Off. Turn it on when an agent needs a local model."
            Pill {
                text: page.running && page.svc.healthy ? "Running" : page.health && page.health.state === "restarting" ? "Restarting" : page.running ? "Starting" : page.svc.enabled ? "Stopped" : "Off"
                tone: page.running && page.svc.healthy ? "good" : page.running || (page.health && page.health.state === "restarting") ? "warn" : page.svc.enabled ? "bad" : "neutral"
            }
            Btn { visible: !(page.running && page.svc.healthy) && (page.svc.enabled || !!page.serverIssue); text: "Show Log"; onClicked: { win.subArg = "agent:inference"; win.sub = "PageAgentActivity.qml" } }
            Toggle { checked: page.running || !!page.svc.enabled; onToggled: (v) => page.act(page.inf("service " + (v ? "enable" : "disable"))) }
        }
        Cell {
            title: "Endpoint"
            subtitle: (page.svc.url || "http://127.0.0.1:11435/v1") + "  •  model name " + (page.svc.alias || "local")
            Btn { text: page.copied ? "Copied" : "Copy URL"; onClicked: page.copyUrl() }
        }
        Cell {
            title: "Allow access from other devices"
            subtitle: page.svc.lan ? "Other computers on your network can use the server with the API key" + (page.svc.lan_url ? " at " + page.svc.lan_url : "") + "." : "Off. Only this computer can reach the server."
            Toggle { checked: !!page.svc.lan; onToggled: (v) => page.setLan(v) }
        }
        Cell {
            visible: !!page.svc.lan
            title: "Network access is on"
            titleColor: Theme.warn
            subtitle: "Anyone on your network who has the API key can use your GPU, and the traffic is not encrypted. Turn it off when you do not need it."
        }
        Cell {
            last: true
            title: "API key"
            subtitle: "Kept in your keystore and handed to every agent kwick-agents starts. It is never shown."
            Btn { text: "Rotate Key…"; onClicked: page.confirm("Rotate the API key?", "The server restarts and connected agents get the new key automatically. Anything else that used the old key stops working until you give it the new one.", "Rotate", false, page.inf("key rotate")) }
        }
    }

    Card {
        visible: page.installed && page.otherIssues.length > 0
        Repeater {
            model: page.otherIssues
            delegate: Cell {
                required property var modelData
                required property int index
                last: index === page.otherIssues.length - 1
                title: modelData.message
                titleColor: Theme.warn
                Btn { visible: modelData.code === "model-missing" && !!page.cur; text: "Download"; primary: true; onClicked: page.pull(page.cur) }
                Btn { visible: modelData.code === "service-down"; text: "Start"; primary: true; onClicked: page.act(page.inf("service start")) }
            }
        }
    }

    SectionTitle { text: "MODELS"; visible: page.installed }
    Card {
        visible: page.installed
        Cell {
            visible: page.models.length === 0
            title: "No models listed yet"
            subtitle: "Add one from Hugging Face below."
        }
        Repeater {
            model: page.models
            delegate: Item {
                id: mr
                required property var modelData
                required property int index
                readonly property var dl: page.downloads[modelData.id] || null
                readonly property bool active: page.dlActive(dl)
                readonly property bool busy: active || !!page.pulling[modelData.id]
                readonly property bool failed: !busy && !!dl && dl.state === "failed"
                readonly property real remaining: Math.max(0, modelData.size - (modelData.partial_bytes || 0))
                readonly property string verdict: page.verdictOf(modelData)
                Layout.fillWidth: true
                implicitHeight: Math.max(64, rowBody.implicitHeight + 24)

                RowLayout {
                    id: rowBody
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 12

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text { Layout.fillWidth: true; text: mr.modelData.title || mr.modelData.id; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.DemiBold; elide: Text.ElideRight }
                        Text { Layout.fillWidth: true; text: page.metaText(mr.modelData); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
                        Text {
                            visible: text !== "" && (mr.modelData.engine_ok === false || page.engineList.length > 1)
                            Layout.fillWidth: true
                            text: page.enginesText(mr.modelData)
                            color: mr.modelData.engine_ok === false ? Theme.warn : Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                        Text {
                            visible: text !== "" && !mr.busy && !mr.failed
                            Layout.fillWidth: true
                            text: page.fitText(mr.modelData)
                            color: mr.verdict === "gpu" ? Theme.good : mr.verdict === "no" ? Theme.bad : mr.verdict === "" ? Theme.sub : Theme.warn
                            font.family: Theme.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                        Text {
                            visible: mr.failed
                            Layout.fillWidth: true
                            text: "Download failed: " + (mr.dl ? mr.dl.error : "")
                            color: Theme.bad
                            font.family: Theme.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                        Meter {
                            visible: mr.busy
                            Layout.topMargin: 4
                            value: mr.active && mr.dl.state === "downloading" && mr.dl.total > 0 ? page.dlPercent(mr.dl) : -1
                        }
                        Text {
                            visible: mr.busy
                            Layout.fillWidth: true
                            text: page.dlText(mr.active ? mr.dl : null)
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                    }

                    Btn {
                        visible: !mr.modelData.installed && !mr.busy
                        text: (mr.failed ? "Retry" : mr.modelData.partial_bytes > 0 ? "Resume" : "Download") + (mr.remaining > 0 ? "  " + page.bytes(mr.remaining) : "")
                        primary: true
                        enabled: mr.verdict !== "no"
                        onClicked: page.pull(mr.modelData)
                    }
                    Btn { visible: mr.busy; text: "Cancel"; onClicked: page.cancel(mr.modelData) }
                    Pill { visible: mr.modelData.current && mr.modelData.installed; text: "In use"; tone: "good" }
                    Btn { visible: mr.modelData.installed && !mr.modelData.current; enabled: mr.modelData.engine_ok !== false; text: "Use"; primary: true; onClicked: page.use(mr.modelData) }
                    Btn { visible: mr.modelData.installed; text: "Remove"; danger: true; onClicked: page.removeModel(mr.modelData) }
                }

                Rectangle {
                    height: 1
                    color: Theme.line
                    anchors.left: parent.left
                    anchors.leftMargin: 16
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                }
            }
        }
        Cell {
            title: "Add from Hugging Face"
            subtitle: "Any public GGUF or safetensors model, as hf://owner/name, hf://owner/name:Q4_K_M or hf://owner/name:safetensors. Its files are pinned and checked against the published hash after they download."
            Btn { text: "Add…"; onClicked: { page.hfError = ""; hfInput.text = ""; hfSheet.open() } }
        }
        Cell {
            last: true
            title: "Hugging Face token"
            subtitle: page.tokenSet ? "Saved in your keystore and used for gated or private models. It is never shown."
                    : "Only needed for gated or private models. It goes straight to your keystore and is never shown."
            Pill { visible: page.tokenSet; text: "Saved"; tone: "good" }
            Btn { text: page.tokenSet ? "Replace…" : "Set…"; onClicked: page.setToken() }
            Btn { visible: page.tokenSet; text: "Remove"; danger: true; onClicked: page.removeToken() }
        }
    }

    SectionTitle { text: "MEMORY"; visible: page.installed && page.running && page.cur !== null && (!!page.mem || !!page.cur.fit) }
    Card {
        visible: page.installed && page.running && page.cur !== null && (!!page.mem || !!page.cur.fit)
        Item {
            id: mem
            Layout.fillWidth: true
            implicitHeight: memCol.implicitHeight + 28
            readonly property bool measured: !!page.mem && !!page.mem.measured
            readonly property bool idle: page.loadedNames.length === 0
            readonly property bool ram: measured && page.mem.kind === "ram"
            readonly property real used: measured ? page.mem.used_mb : page.cur && page.cur.fit ? (page.cur.fit.gpu_mb || 0) : 0
            readonly property real total: measured ? page.mem.total_mb : page.hw.memory_budget_mb || 0
            ColumnLayout {
                id: memCol
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10
                    Text { Layout.fillWidth: true; text: mem.ram ? "Memory used by the model" : page.hw.unified ? "Unified memory for the model" : "GPU memory for the model"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
                    Text { text: mem.measured && mem.idle ? "Not loaded" : (mem.measured ? "" : "about ") + page.gb(mem.used) + " of " + page.gb(mem.total); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                    Btn { visible: page.router && page.loadedNames.length > 0; text: "Unload"; onClicked: page.unload() }
                }
                Meter {
                    visible: !(mem.measured && mem.idle)
                    value: mem.total > 0 ? 100 * mem.used / mem.total : 0
                    tint: mem.total > 0 && mem.used / mem.total > 0.9 ? Theme.warn : Theme.accent
                }
                Text {
                    Layout.fillWidth: true
                    text: mem.measured ? (mem.idle ? "The model loads again on the next request" : (page.cur.title || page.cur.id) + "  •  measured by " + (page.memSources[page.mem.source] || page.mem.source) + (page.mem.process ? ", this model only" : ", everything on the GPU"))
                        : page.cur && page.cur.fit ? (page.cur.title || page.cur.id) + "  •  context " + page.ctxLabel(page.cur.fit.ctx || 0) + "  •  estimated from the model, not measured" : ""
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
            }
        }
    }

    SectionTitle { text: "CONNECTED AGENTS"; visible: page.installed }
    Card {
        visible: page.installed
        Repeater {
            model: page.agentRows
            delegate: Cell {
                id: ag
                required property var modelData
                required property int index
                readonly property bool runOnly: modelData.method === "run --local"
                last: index === page.agentRows.length - 1
                title: modelData.title || modelData.name
                subtitle: modelData.name === "claude-code" ? "Unsupported by Anthropic: Claude Code is made for Claude models and may fail with local ones. Only a run started here uses the local model."
                        : runOnly ? "Start it with: kwick-agents run --local " + modelData.name
                        : !modelData.installed ? "Not installed"
                        : !modelData.supported ? "Not available on this computer"
                        : modelData.connected ? "Uses your local models. Its own settings are changed in a way that can be undone."
                        : modelData.note ? modelData.note
                        : "Off. It keeps using its own provider."
                Btn {
                    visible: ag.runOnly
                    enabled: ag.modelData.installed !== false
                    text: "Run"
                    onClicked: page.runLocal(ag.modelData)
                }
                Toggle {
                    visible: !ag.runOnly
                    checked: !!ag.modelData.connected
                    enabled: !!ag.modelData.installed && ag.modelData.supported !== false
                    onToggled: (v) => page.connect(ag.modelData, v)
                }
            }
        }
    }

    SectionTitle { text: "ADVANCED"; visible: page.installed }
    Card {
        visible: page.installed
        Cell {
            visible: page.cur !== null && !!page.cur.installed
            title: "Context size"
            subtitle: "How much text the model can read at once. Larger needs more memory. Applies to " + (page.cur ? page.cur.title : "") + " and restarts the server if it runs."
            Seg { options: page.contexts; current: String(page.cur && page.cur.fit ? page.cur.fit.ctx : 32768); onPicked: (id) => page.setContext(id) }
        }
        Cell {
            visible: page.router
            title: "Unload when idle"
            subtitle: "How long the model stays in memory without requests. Unloading frees GPU memory for games and the desktop, and it loads again on the next request."
            Seg { options: page.idleOptions; current: page.idleCurrent; onPicked: (id) => page.setIdle(id) }
        }
        Cell {
            visible: page.router && page.cur !== null && !!page.cur.installed
            title: "Speed test"
            subtitle: page.benching ? "Measuring " + (page.cur ? page.cur.title : "") + "… The model is unloaded while it runs." : "Measures how fast " + (page.cur ? page.cur.title : "the model") + " reads prompts and writes answers on this computer."
            Meter { visible: page.benching; Layout.preferredWidth: 90; value: -1 }
            Btn { enabled: !page.benching; text: page.benching ? "Running…" : page.bench ? "Run Again" : "Run Bench"; onClicked: page.runBench() }
        }
        Cell {
            visible: page.router && page.cur !== null && !!page.cur.installed && !page.benching && !!page.bench
            title: page.bench ? page.benchTitle(page.bench) : ""
            titleColor: page.bench && !page.bench.ok ? Theme.bad : Theme.text
            subtitle: page.bench ? page.benchSub(page.bench) : ""
        }
        Cell {
            title: "Check setup"
            subtitle: "Tests the engine, GPU access, sandbox, key and server."
            Btn { text: "Run Check"; onClicked: Sys.terminal(page.inf("doctor")) }
        }
        Cell {
            title: "Logs"
            subtitle: "Recent output of the server."
            Btn { text: "Open Logs"; onClicked: Sys.terminal(page.inf("service logs -n 200")) }
        }
        Cell {
            last: true
            title: "Remove the engine"
            subtitle: "Deletes the engine. Downloaded models and your keys stay."
            Btn { text: "Remove Engine…"; danger: true; onClicked: page.confirm("Remove the local model engine?", "The engine is deleted and the server stops. Downloaded models and your keys are kept.", "Remove", true, page.inf("remove")) }
        }
    }

    Sheet {
        id: ask
        icon: "icons/obj-agents.svg"
        onConfirmed: page.act(page.askCmd)
    }

    Sheet {
        id: hfSheet
        title: "Add a model from Hugging Face"
        body: "Paste the model as hf://owner/name, optionally with a quantization after a colon."
        confirmText: "Add"
        icon: "icons/obj-agents.svg"
        onConfirmed: page.addHf()
        Rectangle {
            Layout.fillWidth: true
            Layout.topMargin: 4
            implicitHeight: Touch.hit(32)
            radius: 8
            color: Theme.field
            border.width: 1
            border.color: page.hfError !== "" ? Theme.bad : Theme.lineStrong
            TextInput {
                id: hfInput
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                verticalAlignment: TextInput.AlignVCenter
                color: Theme.text
                font.family: Theme.mono
                font.pixelSize: 13
                selectionColor: Theme.accent
                clip: true
                onTextChanged: page.hfError = ""
                onAccepted: { hfSheet.close(); page.addHf() }
                Text { visible: !hfInput.text.length; anchors.verticalCenter: parent.verticalCenter; width: parent.width; elide: Text.ElideRight; text: "hf://owner/model:Q4_K_M"; color: Theme.faint; font: hfInput.font }
            }
        }
        Text {
            visible: page.hfError !== ""
            Layout.fillWidth: true
            Layout.topMargin: 6
            text: page.hfError
            color: Theme.bad
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }
}
