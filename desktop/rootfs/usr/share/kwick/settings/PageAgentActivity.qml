import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property bool available: true
    property bool loaded: false
    property bool loading: false
    property string loadError: ""
    property var sessions: []
    property string stateFilter: "all"
    property string agentFilter: "all"
    property string query: ""
    property string selected: ""
    property var detail: []
    property bool detailBusy: false
    property bool live: false
    property var tail: []
    property string tailSince: ""
    property bool tailBusy: false
    property var logCheck: null
    property string exported: ""
    property string exportError: ""
    property bool exporting: false
    property var serverEvents: []

    readonly property var sessionRe: /^[0-9]{8}T[0-9]{6}Z-[a-z0-9][a-z0-9._-]{0,40}-[0-9a-f]{6}$/
    readonly property var nameRe: /^[a-z0-9][a-z0-9._-]{0,63}$/
    readonly property var stateOptions: [{ id: "all", label: "All" }, { id: "running", label: "Running" }, { id: "problems", label: "Problems" }]
    readonly property var kindTitles: ({ "run": "Session", "shell": "Shell", "mcp": "KwickOS tools", "install": "Install", "update": "Update", "remove": "Removal" })
    readonly property var agentOptions: {
        var seen = { "inference": true }
        var out = [{ id: "all", label: "All agents" }, { id: "inference", label: "Local model server" }]
        sessions.forEach(function (s) {
            if (!seen[s.agent] && nameRe.test(String(s.agent))) {
                seen[s.agent] = true
                out.push({ id: s.agent, label: s.agent })
            }
        })
        if (agentFilter !== "all" && !seen[agentFilter] && nameRe.test(agentFilter)) out.push({ id: agentFilter, label: agentFilter })
        return out
    }
    readonly property var shown: sessions.filter(function (s) {
        if (page.agentFilter !== "all" && s.agent !== page.agentFilter) return false
        if (page.stateFilter === "running" && s.state !== "running") return false
        if (page.stateFilter === "problems" && s.state !== "failed" && s.state !== "interrupted" && !(s.errors > 0)) return false
        return true
    }).slice(0, 150)
    readonly property var current: sessions.filter(function (s) { return s.id === page.selected })[0] || null
    readonly property int problemCount: sessions.filter(function (s) { return s.state === "failed" || s.state === "interrupted" }).length

    function q(s) { return "'" + String(s).replace(/'/g, "'\\''") + "'" }

    function cap(s) {
        s = String(s || "")
        return /^[a-z][a-z0-9-]*[.\/]/.test(s) ? s : s.charAt(0).toUpperCase() + s.slice(1)
    }

    function stamp(iso) {
        var t = new Date(iso)
        if (isNaN(t.getTime())) return ""
        return Qt.formatDateTime(t, "HH:mm:ss")
    }

    function dayOf(iso) {
        var t = new Date(iso)
        if (isNaN(t.getTime())) return ""
        var today = new Date()
        var y = new Date(Date.now() - 86400000)
        if (t.toDateString() === today.toDateString()) return "Today"
        if (t.toDateString() === y.toDateString()) return "Yesterday"
        return Qt.formatDate(t, "dddd d MMMM yyyy")
    }

    function dur(ms) {
        var s = Math.round((ms || 0) / 1000)
        if (s < 1) return "under a second"
        if (s < 60) return s + " s"
        if (s < 3600) return Math.floor(s / 60) + " min " + (s % 60) + " s"
        return Math.floor(s / 3600) + " h " + Math.floor((s % 3600) / 60) + " min"
    }

    function tone(st) {
        return st === "ok" ? "good" : st === "running" ? "info" : st === "failed" ? "bad" : st === "interrupted" ? "warn" : "neutral"
    }

    function stateTitle(st) {
        return ({ "ok": "Finished", "running": "Running", "failed": "Failed", "interrupted": "Interrupted" })[st] || "Unknown"
    }

    function sessionLine(s) {
        var p = [page.kindTitles[s.kind] || s.kind, page.stamp(s.started), page.dur(s.duration_ms)]
        if (s.tool_calls > 0) p.push(s.tool_calls + (s.tool_calls === 1 ? " tool call" : " tool calls"))
        if (s.errors > 0) p.push(s.errors + (s.errors === 1 ? " error" : " errors"))
        if (s.files > 0) p.push(s.files + (s.files === 1 ? " file" : " files"))
        if (s.model) p.push(s.model)
        return p.join("  •  ")
    }

    function num(v) {
        var n = Number(v)
        if (isNaN(n)) return String(v)
        return n >= 100 ? String(Math.round(n)) : String(Math.round(n * 10) / 10)
    }

    function eventText(e) {
        var d = e.data || {}
        switch (e.event) {
        case "start":
            if (e.kind === "inference" || e.agent === "inference") return page.cap(e.message || "Server started")
            var parts = []
            if (d.command) parts.push(d.command)
            if (d.version) parts.push(d.version)
            if (d.sandbox === true) parts.push("sandboxed")
            if (d.sandbox === false) parts.push("not sandboxed")
            if (d.network === false) parts.push("offline")
            if (d.project) parts.push("in " + d.project)
            return (e.kind && e.kind !== "run" ? (page.kindTitles[e.kind] || e.kind) + " started" : "Started") + (parts.length ? ": " + parts.join(", ") : "")
        case "stop":
            var m = e.message || ""
            return "Ended" + (m ? ": " + m : "") + (d.exit_code !== undefined && d.exit_code !== 0 && m.indexOf("status") < 0 ? " (exit status " + d.exit_code + ")" : "")
        case "tool":
            return e.tool + (e.args ? "  " + e.args : "") + (e.decision ? "  [" + e.decision + "]" : "")
        case "model":
            return "Model " + (d.model || "default") + (d.endpoint ? " at " + d.endpoint : "")
        case "mcp":
            return (e.message || "KwickOS tools connected") + (d.client ? ": " + d.client + " " + (d.client_version || "") : "")
        case "request":
            return "Request: " + page.num(d.prompt_tokens || 0) + " prompt and " + page.num(d.gen_tokens || 0) + " generated tokens" + (d.gen_tps ? ", " + page.num(d.gen_tps) + " tokens/s" : "")
        case "throughput":
            return "Throughput " + page.num(d.gen_tps || 0) + " tokens/s, " + page.num(d.running || 0) + " running, " + page.num(d.queued || 0) + " queued"
        case "oom":
            return "Out of memory: " + (e.error || "")
        case "crash":
            return (e.error || "Crashed") + (e.message ? ". " + page.cap(e.message) : "")
        }
        return page.cap(e.message || e.event) + (e.error ? ": " + e.error : "")
    }

    function evTone(e) {
        if (e.level === "error" || e.ok === false) return Theme.bad
        if (e.event === "start" || e.event === "ready" || e.event === "resume") return Theme.good
        if (e.event === "suspend" || e.event === "reload") return Theme.warn
        return Theme.faint
    }

    function filterArgs() {
        var a = ""
        if (page.agentFilter !== "all" && nameRe.test(page.agentFilter)) a += " --agent " + q(page.agentFilter)
        if (page.query.trim() !== "") a += " --search " + q(page.query.trim())
        return a
    }

    function load() {
        if (page.loading) return
        page.loading = true
        var cmd = "command -v kwick-agents >/dev/null 2>&1 || { echo '{\"available\":false}'; exit 0; }; "
                + "printf '{\"available\":true,\"sessions\":'; kwick-agents sessions --json -n 400" + (page.query.trim() !== "" ? " --search " + q(page.query.trim()) : "") + " 2>/dev/null || printf 'null'; "
                + "printf ',\"doctor\":'; kwick-agents doctor --json 2>/dev/null || printf 'null'; printf '}\\n'"
        Sys.run("sh -c " + q(cmd), function (out) {
            page.loading = false
            var d
            try { d = JSON.parse(out) } catch (e) { page.loadError = "kwick-agents did not answer. Try again, or run kwick-agents doctor in a terminal."; return }
            page.available = d.available !== false
            page.loaded = true
            if (!page.available) return
            if (!d.sessions) { page.loadError = "The activity log could not be read."; return }
            page.loadError = ""
            page.sessions = (d.sessions.sessions || []).filter(function (s) { return page.sessionRe.test(String(s.id)) })
            var lc = null
            ;((d.doctor && d.doctor.checks) || []).forEach(function (c) { if (c.name === "activity log") lc = c })
            page.logCheck = lc
            if (page.selected !== "") page.loadDetail()
            if (page.agentFilter === "inference") page.loadServer()
        })
    }

    function loadServer() {
        Sys.run("kwick-agents logs --json -n 300 --agent inference" + (page.query.trim() !== "" ? " --search " + q(page.query.trim()) : "") + " 2>/dev/null", function (out) {
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            page.serverEvents = (d.events || []).slice().reverse()
        })
    }

    function loadDetail() {
        if (!sessionRe.test(page.selected) || page.detailBusy) return
        page.detailBusy = true
        Sys.run("kwick-agents logs --json -n 600 --session " + q(page.selected) + " 2>/dev/null", function (out) {
            page.detailBusy = false
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            page.detail = (d.events || []).slice().reverse()
        })
    }

    function pick(s) {
        if (page.selected === s.id) {
            page.selected = ""
            page.detail = []
            return
        }
        page.selected = s.id
        page.detail = []
        page.loadDetail()
    }

    function pollTail() {
        if (page.tailBusy) return
        page.tailBusy = true
        var since = page.tailSince !== "" ? " --since " + q(page.tailSince) : ""
        Sys.run("kwick-agents logs --json -n 150" + since + page.filterArgs() + " 2>/dev/null", function (out) {
            page.tailBusy = false
            var d
            try { d = JSON.parse(out) } catch (e) { return }
            var evs = d.events || []
            if (evs.length === 0) return
            page.tailSince = evs[evs.length - 1].time
            page.tail = evs.slice().reverse().concat(page.tail).slice(0, 300)
            if (evs.some(function (e) { return e.event === "start" || e.event === "stop" })) page.load()
        })
    }

    function setLive(on) {
        page.live = on
        page.tail = []
        page.tailSince = ""
        if (on) pollTail()
    }

    function exportLog() {
        if (page.exporting) return
        page.exporting = true
        page.exported = ""
        page.exportError = ""
        var sess = page.selected !== "" && sessionRe.test(page.selected) ? " --session " + q(page.selected) : ""
        var cmd = "f=\"$HOME/agent-activity-$(date +%Y%m%d-%H%M%S).jsonl\"; kwick-agents logs --export \"$f\"" + sess + page.filterArgs() + " >/dev/null 2>/tmp/kwick-export-$$.err && echo \"$f\" || { cat /tmp/kwick-export-$$.err >&2; echo FAILED; }; rm -f /tmp/kwick-export-$$.err"
        Sys.run("sh -c " + q(cmd) + " 2>&1", function (out) {
            page.exporting = false
            var lines = String(out).trim().split("\n")
            var last = lines[lines.length - 1]
            if (last === "FAILED" || last.indexOf("/") !== 0) page.exportError = lines.slice(0, -1).join(" ") || "The export failed."
            else page.exported = last
        })
    }

    function fix(cmd) {
        if (!/^kwick-agents [a-z0-9 .-]+$/.test(String(cmd))) return
        Sys.run(cmd + " 2>&1", function () { page.load() })
    }

    Component.onCompleted: {
        var arg = String(win.subArg || "")
        win.subArg = ""
        if (arg.indexOf("session:") === 0 && sessionRe.test(arg.slice(8))) {
            page.selected = arg.slice(8)
        } else if (arg.indexOf("agent:") === 0 && nameRe.test(arg.slice(6))) {
            page.agentFilter = arg.slice(6)
        } else if (arg === "problems") {
            page.stateFilter = "problems"
        }
        load()
    }

    Timer {
        interval: 5000
        running: page.visible && !page.live && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    Timer {
        interval: 1500
        running: page.visible && page.live && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.pollTail()
    }

    Timer {
        id: searchDelay
        interval: 400
        onTriggered: { page.load(); if (page.live) page.setLive(true) }
    }

    Card {
        visible: page.loaded && !page.available
        Cell {
            last: true
            title: "AI agent support is not installed"
            subtitle: "Agent activity is recorded by kwick-agents. Install it in Settings > Agents."
        }
    }

    Banner {
        visible: page.loadError !== ""
        title: "Activity could not be loaded"
        text: page.loadError
        Btn { text: "Try Again"; onClicked: page.load() }
    }

    Banner {
        visible: !!page.logCheck && (!page.logCheck.ok || page.logCheck.level === "warn")
        tone: page.logCheck && !page.logCheck.ok ? "bad" : "warn"
        title: page.logCheck && !page.logCheck.ok ? "Agent activity is not being recorded" : "The activity log needs attention"
        text: page.logCheck ? page.cap(page.logCheck.detail) + (page.logCheck.hint ? ". " + page.cap(page.logCheck.hint) : "") : ""
        Btn { visible: !!page.logCheck && !!page.logCheck.fix; text: (page.logCheck && page.logCheck.fix_label) || "Fix"; primary: true; onClicked: page.fix(page.logCheck.fix) }
    }

    Banner {
        visible: page.exported !== "" || page.exportError !== ""
        tone: page.exportError !== "" ? "bad" : "good"
        title: page.exportError !== "" ? "The export failed" : "Activity exported"
        text: page.exportError !== "" ? page.exportError : page.exported + ". API keys, tokens, passwords and authorization headers are replaced by [redacted]."
        Btn { visible: page.exported !== ""; text: "Show in Folder"; onClicked: Sys.run("xdg-open \"$HOME\"") }
        Btn { text: "Close"; onClicked: { page.exported = ""; page.exportError = "" } }
    }

    Card {
        visible: page.loaded && page.available
        Cell {
            title: "Show"
            subtitle: page.problemCount > 0 ? page.problemCount + (page.problemCount === 1 ? " session" : " sessions") + " failed or stopped unexpectedly" : "Every agent session, install and local model server event of the last 30 days"
            Seg { options: page.stateOptions; current: page.stateFilter; onPicked: (id) => page.stateFilter = id }
        }
        Cell {
            title: "Agent"
            Pick { options: page.agentOptions; current: page.agentFilter; onPicked: (id) => { page.agentFilter = id; page.serverEvents = []; if (id === "inference") page.loadServer(); if (page.live) page.setLive(true) } }
        }
        Item {
            Layout.fillWidth: true
            implicitHeight: Touch.hit(52)
            Field {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                placeholder: "Search tools, files, errors and models"
                onEdited: { page.query = text; searchDelay.restart() }
            }
            Rectangle { height: 1; color: Theme.line; anchors.left: parent.left; anchors.leftMargin: 16; anchors.right: parent.right; anchors.bottom: parent.bottom }
        }
        Cell {
            last: true
            title: "Live"
            subtitle: page.live ? "New events appear as agents and the local model server work." : "Follow new events as they happen."
            Btn { enabled: !page.exporting; text: page.exporting ? "Exporting…" : "Export…"; onClicked: page.exportLog() }
            Toggle { checked: page.live; onToggled: (v) => page.setLive(v) }
        }
    }

    SectionTitle { text: "LIVE"; visible: page.live }
    Card {
        visible: page.live
        Cell {
            visible: page.tail.length === 0
            last: true
            title: "Waiting for activity"
            subtitle: "Start an agent or send a request to the local model server."
            Spinner { running: page.live; Layout.preferredWidth: 16; Layout.preferredHeight: 16 }
        }
        Repeater {
            model: page.tail.slice(0, 60)
            delegate: EventRow {
                required property var modelData
                required property int index
                when: page.stamp(modelData.time)
                agent: modelData.agent || ""
                body: page.evBody(modelData)
                took: page.evDur(modelData)
                dot: page.evTone(modelData)
                failed: modelData.level === "error" || modelData.ok === false
                mono: modelData.event === "tool"
                showAgent: true
                last: index === Math.min(page.tail.length, 60) - 1
            }
        }
    }

    SectionTitle { text: "LOCAL MODEL SERVER"; visible: page.loaded && page.available && page.agentFilter === "inference" }
    Card {
        visible: page.loaded && page.available && page.agentFilter === "inference"
        Cell {
            visible: page.serverEvents.length === 0
            last: true
            title: "No server events yet"
            subtitle: "Starts, requests with their speed, queue lengths, out-of-memory errors, crashes and restarts of the local model server appear here."
        }
        Repeater {
            model: page.agentFilter === "inference" ? page.serverEvents.slice(0, 200) : []
            delegate: EventRow {
                required property var modelData
                required property int index
                when: page.stamp(modelData.time)
                body: page.evBody(modelData)
                took: page.evDur(modelData)
                dot: page.evTone(modelData)
                failed: modelData.level === "error" || modelData.ok === false
                last: index === Math.min(page.serverEvents.length, 200) - 1
            }
        }
    }

    SectionTitle { text: "SESSIONS"; visible: page.loaded && page.available && page.agentFilter !== "inference" }
    Card {
        visible: page.loaded && page.available && page.agentFilter !== "inference"
        Cell {
            visible: page.sessions.length === 0 && page.query === ""
            last: true
            title: "No agent activity yet"
            subtitle: "When you start an agent, install one or use the local model server, each session is recorded here with the tools it used, the files it changed and any errors. Secrets are never written to the log."
        }
        Cell {
            visible: page.shown.length === 0 && (page.sessions.length > 0 || page.query !== "")
            last: true
            title: "Nothing matches"
            subtitle: "Try another agent, search or filter."
            Btn { text: "Show Everything"; onClicked: { page.stateFilter = "all"; page.agentFilter = "all" } }
        }
        Repeater {
            model: page.shown
            delegate: ColumnLayout {
                id: sr
                required property var modelData
                required property int index
                readonly property bool open: page.selected === modelData.id
                readonly property string day: page.dayOf(modelData.started)
                readonly property bool newDay: index === 0 || page.dayOf(page.shown[index - 1].started) !== day
                Layout.fillWidth: true
                spacing: 0

                Text {
                    visible: sr.newDay
                    Layout.leftMargin: 16
                    Layout.topMargin: sr.index === 0 ? 10 : 14
                    Layout.bottomMargin: 2
                    text: sr.day
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }

                Item {
                    Layout.fillWidth: true
                    implicitHeight: Math.max(Touch.hit(56), rowCol.implicitHeight + 18)
                    Rectangle { anchors.fill: parent; anchors.margins: 4; radius: 8; color: rowArea.containsMouse || sr.open ? Theme.hover : "transparent" }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 16
                        anchors.rightMargin: 16
                        spacing: 12
                        Rectangle {
                            implicitWidth: 10
                            implicitHeight: 10
                            radius: 5
                            color: sr.modelData.state === "ok" ? Theme.good : sr.modelData.state === "running" ? Theme.info : sr.modelData.state === "failed" ? Theme.bad : Theme.warn
                        }
                        ColumnLayout {
                            id: rowCol
                            Layout.fillWidth: true
                            spacing: 2
                            Text { Layout.fillWidth: true; text: sr.modelData.agent; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.DemiBold; elide: Text.ElideRight }
                            Text { Layout.fillWidth: true; text: page.sessionLine(sr.modelData); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
                            Text {
                                visible: !!sr.modelData.last_error && sr.modelData.state !== "ok"
                                Layout.fillWidth: true
                                text: page.cap(sr.modelData.last_error)
                                color: sr.modelData.state === "failed" ? Theme.bad : Theme.warn
                                font.family: Theme.sans
                                font.pixelSize: 12
                                elide: Text.ElideRight
                            }
                        }
                        Pill { text: page.stateTitle(sr.modelData.state); tone: page.tone(sr.modelData.state) === "info" ? "neutral" : page.tone(sr.modelData.state) }
                        Btn { chevron: sr.open ? "up" : "down"; implicitWidth: Touch.hit(30); onClicked: page.pick(sr.modelData) }
                    }
                    MouseArea {
                        id: rowArea
                        anchors.fill: parent
                        anchors.rightMargin: Touch.hit(48)
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: page.pick(sr.modelData)
                    }
                }

                ColumnLayout {
                    visible: sr.open
                    Layout.fillWidth: true
                    Layout.leftMargin: 38
                    Layout.rightMargin: 16
                    Layout.bottomMargin: 12
                    spacing: 8

                    Rectangle {
                        Layout.fillWidth: true
                        radius: 10
                        color: Theme.cardHi
                        implicitHeight: facts.implicitHeight + 20
                        ColumnLayout {
                            id: facts
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.top: parent.top
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            anchors.topMargin: 10
                            spacing: 4
                            InfoRow { labelWidth: 90; label: "Started"; value: Qt.formatDateTime(new Date(sr.modelData.started), "d MMM yyyy HH:mm:ss") }
                            InfoRow { labelWidth: 90; label: "Duration"; value: page.dur(sr.modelData.duration_ms) + (sr.modelData.exit_code !== undefined ? ", exit status " + sr.modelData.exit_code : "") }
                            InfoRow { labelWidth: 90; label: "Sandbox"; value: sr.modelData.sandbox === undefined ? "" : sr.modelData.sandbox ? "On" : "Off" }
                            InfoRow { labelWidth: 90; label: "Project"; value: sr.modelData.project || "" }
                            InfoRow { labelWidth: 90; label: "Model"; value: !!sr.modelData.model || !!sr.modelData.endpoint ? (sr.modelData.model || "default") + (sr.modelData.endpoint ? " at " + sr.modelData.endpoint : "") : "" }
                            InfoRow { labelWidth: 90; label: "Tokens"; value: sr.modelData.usage ? page.num(sr.modelData.usage.prompt_tokens || 0) + " prompt, " + page.num(sr.modelData.usage.completion_tokens || 0) + " generated" + (sr.modelData.usage.cost_usd !== undefined ? ", no cost (local model)" : "") : "" }
                            InfoRow { labelWidth: 90; label: "Log file"; value: sr.modelData.path; mono: true }
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Text { Layout.fillWidth: true; text: page.detailBusy && page.detail.length === 0 ? "Loading events…" : page.detail.length + (page.detail.length === 1 ? " event" : " events"); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                        Btn { text: "Export Session…"; onClicked: page.exportLog() }
                        Btn { text: "Open Log File"; onClicked: Sys.run("xdg-open " + page.q(sr.modelData.path)) }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        visible: page.detail.length > 0
                        radius: 10
                        color: Theme.cardHi
                        implicitHeight: evCol.implicitHeight
                        ColumnLayout {
                            id: evCol
                            anchors.left: parent.left
                            anchors.right: parent.right
                            spacing: 0
                            Repeater {
                                model: sr.open ? page.detail.slice(0, 200) : []
                                delegate: EventRow {
                                    required property var modelData
                                    required property int index
                                    when: page.stamp(modelData.time)
                                    body: page.evBody(modelData)
                                    took: page.evDur(modelData)
                                    dot: page.evTone(modelData)
                                    failed: modelData.level === "error" || modelData.ok === false
                                    mono: modelData.event === "tool"
                                    last: index === Math.min(page.detail.length, 200) - 1
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    visible: sr.index < page.shown.length - 1 && !(sr.index + 1 < page.shown.length && page.dayOf(page.shown[sr.index + 1].started) !== sr.day)
                    Layout.fillWidth: true
                    Layout.leftMargin: 38
                    implicitHeight: 1
                    color: Theme.line
                }
            }
        }
    }

    Text {
        visible: page.loaded && page.available && page.sessions.length > 0
        Layout.fillWidth: true
        Layout.leftMargin: 4
        text: "Kept for 30 days in ~/.local/state/kwick/agents/logs. Also available with: kwick-agents logs, kwick-agents sessions."
        color: Theme.faint
        font.family: Theme.sans
        font.pixelSize: 11
        wrapMode: Text.WordWrap
    }

    function evBody(e) {
        return eventText(e) + (e.error && e.event !== "crash" && e.event !== "oom" && e.event !== "error" ? "  (" + e.error + ")" : "")
    }

    function evDur(e) {
        var ms = e.duration_ms || 0
        if (ms <= 0 || e.event === "stop") return ""
        return ms >= 1000 ? (Math.round(ms / 100) / 10) + " s" : Math.round(ms) + " ms"
    }

    component EventRow: Item {
        id: er
        property string when
        property string agent
        property string body
        property string took
        property color dot: Theme.faint
        property bool failed: false
        property bool mono: false
        property bool showAgent: false
        property bool last: false
        Layout.fillWidth: true
        implicitHeight: Math.max(Touch.hit(36), evText.implicitHeight + 14)
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 10
            Rectangle { implicitWidth: 7; implicitHeight: 7; radius: 3.5; color: er.dot }
            Text { Layout.preferredWidth: 62; text: er.when; color: Theme.faint; font.family: Theme.mono; font.pixelSize: 11 }
            Text { visible: er.showAgent; Layout.preferredWidth: 90; text: er.agent; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
            Text {
                id: evText
                Layout.fillWidth: true
                text: er.body
                color: er.failed ? Theme.bad : Theme.text
                font.family: er.mono ? Theme.mono : Theme.sans
                font.pixelSize: 12
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
            }
            Text { visible: er.took !== ""; text: er.took; color: Theme.faint; font.family: Theme.sans; font.pixelSize: 11 }
        }
        Rectangle { visible: !er.last; height: 1; color: Theme.line; anchors.left: parent.left; anchors.leftMargin: 12; anchors.right: parent.right; anchors.bottom: parent.bottom }
    }
}
