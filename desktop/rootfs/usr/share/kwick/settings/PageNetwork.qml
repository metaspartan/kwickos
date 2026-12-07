import QtQuick
import QtCore
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    property bool loaded: false
    property bool loading: false
    property bool again: false
    property bool scanning: false
    property string busyKey: ""
    property string note: ""
    property bool noteBad: false
    property var hotspotInfo: ({})
    property double watchStarted: 0
    property var wifiCheck: ({})
    property bool checking: false
    property int checkedFailures: -1
    property var cellular: ({ available: false, enabled: false, modems: [] })
    property bool cellularLoading: false
    property bool cellApnOpen: false
    property bool cellSmsOpen: false
    property bool cellInfoOpen: false
    readonly property var modem: (cellular.modems && cellular.modems.length > 0) ? cellular.modems[0] : null

    readonly property var failures: wifi.failures || []
    readonly property bool flapping: failures.length >= 2
    readonly property var wifiIssue: {
        var list = (page.wifiCheck.issues || []).filter(function (i) { return i.severity === "warning" })
        var fixable = list.filter(function (i) { return i.command !== "" })
        return fixable.length ? fixable[0] : list.length ? list[0] : null
    }
    readonly property bool mac: Sys.layout === "macos"
    readonly property bool windows: Sys.layout === "windows"
    readonly property var wifi: st.wifi || ({ available: false, enabled: false, networks: [], known: [] })
    readonly property var current: wifi.current || null
    readonly property var devices: (st.devices || []).filter(function (d) { return d.kind !== "wifi" })
    readonly property var hotspot: st.hotspot || ({})
    readonly property var proxy: st.proxy || ({ mode: "none" })
    readonly property var firewall: st.firewall || ({ kind: "none" })
    readonly property var vpns: st.vpn || []
    readonly property var primary: {
        if (current && current.state === "connected")
            return { kind: "wifi", name: current.ssid, device: page.wifiDevice(current.device) }
        var all = st.devices || []
        for (var i = 0; i < all.length; i++)
            if (all[i].kind !== "wifi" && (all[i].state === "connected" || (all[i].state === "unmanaged" && all[i].address !== "")))
                return { kind: all[i].kind, name: all[i].label, device: all[i] }
        if (page.modem && page.modem.state === "connected")
            return { kind: "mobile", name: page.modem.carrier || "Cellular", device: null }
        return null
    }

    readonly property string meteredLabel: mac ? "Low Data Mode" : "Metered connection"
    readonly property string meteredSub: mac ? "Helps apps reduce their data use on this network" : "Apps that respect it pause large downloads and syncing on this network"
    readonly property string autoJoinLabel: mac ? "Auto-Join" : windows ? "Connect automatically when in range" : "Connect automatically"
    readonly property string privateLabel: mac ? "Private Wi-Fi address" : windows ? "Random hardware addresses" : "Hardware address"
    readonly property string hotspotLabel: mac ? "Internet Sharing" : windows ? "Mobile hotspot" : "Hotspot"
    readonly property var macOptions: [
        { id: "default", label: "Default", sub: "Follow NetworkManager's setting" },
        { id: "permanent", label: mac ? "Off" : windows ? "Off" : "Permanent", sub: "Use this computer's real address" },
        { id: "stable", label: mac ? "Fixed" : windows ? "On" : "Stable random", sub: "A private address that stays the same on this network" },
        { id: "random", label: mac ? "Rotating" : windows ? "Change daily" : "Random", sub: "A new private address each time you join" }
    ]
    readonly property var kindColors: ({ wifi: "#0a84ff", ethernet: "#5e5ce6", usb: "#ff9f0a", tether: "#30d158", thunderbolt: "#ff9f0a", bluetooth: "#0a84ff", mobile: "#30d158" })
    readonly property var kindGlyphs: ({ wifi: "wifi", ethernet: "ethernet", usb: "usb", tether: "phone", thunderbolt: "thunderbolt", bluetooth: "bluetooth", mobile: "mobile" })
    readonly property color idleTile: Theme.light ? "#a1a1a6" : "#5a5a60"

    function quote(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'"
    }

    function lastLine(out) {
        var lines = String(out).split("\n").filter(function (l) { return l.trim() !== "" })
        return lines.length ? lines[lines.length - 1].replace(/^kwick-(?:network|cellular): /, "") : ""
    }

    function cellularStatusText(m) {
        if (!m) return ""
        if (m.sim && m.sim.locked) return "SIM Locked"
        if (!page.cellular.enabled) return "Mobile Data Off"
        if (m.state === "connected") return "Connected"
        if (m.state === "registered") return "Registered"
        if (m.state === "searching") return "Searching…"
        if (m.state === "disabled") return "Off"
        if (m.state === "failed") return "No Service"
        return "Not connected"
    }

    function loadCellular() {
        if (page.cellularLoading)
            return
        page.cellularLoading = true
        ex.run("kwick-cellular status 2>/dev/null", function (out, code) {
            page.cellularLoading = false
            if (code !== 0 || out.trim() === "")
                return
            try {
                page.cellular = JSON.parse(out)
            } catch (e) {
            }
        })
    }

    function actCellular(key, cmd, after) {
        page.busyKey = key
        page.note = ""
        ex.run(cmd + " 2>&1", function (out, code) {
            page.busyKey = ""
            if (code !== 0) {
                page.note = page.lastLine(out) || "Something went wrong"
                page.noteBad = true
            }
            if (after) after(out, code)
            page.loadCellular()
            page.load()
        })
    }

    function wifiDevice(name) {
        var all = st.devices || []
        for (var i = 0; i < all.length; i++)
            if (all[i].device === name) return all[i]
        return null
    }

    function bytes(n) {
        if (!n || n < 0) return "0 KB"
        var u = ["bytes", "KB", "MB", "GB", "TB"]
        var i = 0
        var v = n
        while (v >= 1000 && i < u.length - 1) { v /= 1000; i++ }
        return (i === 0 ? v : v < 10 ? v.toFixed(1) : Math.round(v)) + " " + u[i]
    }

    function statusText(d) {
        if (d.state === "connected") return "Connected"
        if (d.state === "connecting") return "Connecting…"
        if (d.state === "disconnecting") return "Disconnecting…"
        if (d.state === "unavailable") return d.kind === "ethernet" || d.kind === "usb" || d.kind === "thunderbolt" ? "Cable unplugged" : "Not available"
        if (d.state === "unmanaged") return d.address !== "" ? "Connected" : "Not managed"
        return "Not connected"
    }

    function statusColor(s, d) {
        if (s === "connected" || (s === "unmanaged" && d && d.address !== "")) return Theme.good
        if (s === "connecting" || s === "disconnecting") return Theme.warn
        return Theme.faint
    }

    function devSub(d) {
        var p = [page.statusText(d)]
        if (d.address) p.push(d.address)
        if (d.speed && d.state === "connected") p.push(page.speedText(d.speed))
        return p.join(" · ")
    }

    function knownSub(k) {
        var p = []
        if (k.active) p.push("Connected")
        else if (!k.in_range) p.push("Not in range")
        if (k.autoconnect) p.push(page.mac ? "Auto-Join" : "Connects automatically")
        p.push(k.security)
        if (k.metered === "yes") p.push(page.mac ? "Low Data Mode" : "Metered")
        return p.join(" · ")
    }

    function speedText(s) {
        var n = parseInt(s)
        if (isNaN(n) || n <= 0) return ""
        return n >= 1000 ? (n / 1000) + " Gbps" : n + " Mbps"
    }

    function connectivityState() {
        return st.connectivity || (st.general || {}).connectivity || ""
    }

    function connectivityColor() {
        var c = connectivityState()
        if (!page.primary) return Theme.faint
        if (c === "limited" || c === "portal") return Theme.warn
        return Theme.good
    }

    function connectivityText() {
        var c = connectivityState()
        if (c === "full") return "Connected to the internet"
        if (c === "limited") return "Connected, but no internet access"
        if (c === "portal") return "Sign in to the network to reach the internet"
        if (page.primary) return "Connected"
        return "Not connected to any network"
    }

    function load() {
        if (page.loading) {
            page.again = true
            return
        }
        page.loading = true
        ex.run("kwick-network state 2>/dev/null", function (out) {
            page.loading = false
            try {
                page.st = JSON.parse(out)
                page.loaded = true
                if (page.checkedFailures < 0)
                    page.checkWifi()
            } catch (e) {
                page.loaded = true
            }
            if (page.again) {
                page.again = false
                page.load()
            }
        })
    }

    function arm() {
        page.watchStarted = Date.now()
        ex.run("kwick-network watch --timeout 120 2>/dev/null", function (out, code) {
            page.load()
            if (code !== 0 && Date.now() - page.watchStarted < 2000)
                rearm.start()
            else
                page.arm()
        })
    }

    function scan() {
        if (!page.wifi.available || !page.wifi.enabled)
            return
        page.scanning = true
        scanDone.restart()
        ex.run("kwick-network scan 2>/dev/null")
    }

    function act(key, cmd, after) {
        page.busyKey = key
        page.note = ""
        ex.run(cmd + " 2>&1", function (out, code) {
            page.busyKey = ""
            if (code !== 0) {
                page.note = page.lastLine(out) || "Something went wrong"
                page.noteBad = true
            }
            if (after) after(out, code)
            page.load()
        })
    }

    function stash(secret) {
        var e = encodeURIComponent(secret)
        var h = ""
        for (var i = 0; i < e.length; i++) {
            if (e.charAt(i) === "%") {
                h += e.substr(i + 1, 2).toLowerCase()
                i += 2
            } else {
                h += ("0" + e.charCodeAt(i).toString(16)).slice(-2)
            }
        }
        vault.setValue("nonce", String(Date.now()))
        vault.setValue("secret", h)
        vault.sync()
        return decodeURIComponent(String(page.vaultUrl).replace(/^file:\/\//, ""))
    }

    function forgetSecret() {
        vault.setValue("secret", "")
        vault.sync()
    }

    function setWifi(on) {
        var w = Object.assign({}, page.st.wifi || {})
        w.enabled = on
        var s = Object.assign({}, page.st)
        s.wifi = w
        page.st = s
        page.act("wifi", "kwick-network wifi " + (on ? "on" : "off"), function () { if (on) scanLater.restart() })
    }

    function joinNetwork(n) {
        if (n.known)
            page.act("join:" + n.ssid, "kwick-network up " + page.quote(n.uuid))
        else if (!n.secure)
            page.act("join:" + n.ssid, "kwick-network connect " + page.quote(n.ssid))
        else
            joinPanel.openFor(n)
    }

    function movePriority(i, delta) {
        var list = page.wifi.known.slice()
        var j = i + delta
        if (j < 0 || j >= list.length)
            return
        var t = list[i]
        list[i] = list[j]
        list[j] = t
        var cmds = []
        for (var k = 0; k < list.length; k++)
            cmds.push("kwick-network set " + page.quote(list[k].uuid) + " priority " + (list.length - k))
        var w = Object.assign({}, page.st.wifi)
        w.known = list
        var s = Object.assign({}, page.st)
        s.wifi = w
        page.st = s
        page.act("priority", cmds.join(" && "))
    }

    function checkWifi() {
        if (page.checking)
            return
        page.checking = true
        page.checkedFailures = page.failures.length
        var last = page.failures.length ? page.failures[page.failures.length - 1].reason : 0
        ex.run("kwick-hwcheck wifi --json --reason " + (parseInt(last) || 0) + " 2>/dev/null", function (out) {
            page.checking = false
            try { page.wifiCheck = JSON.parse(out) } catch (e) { page.wifiCheck = ({}) }
        })
    }

    function fixWifi(issue) {
        var cmd = issue.command.indexOf("pkexec ") === 0 ? Sys.elevated(issue.command.slice(7)) : issue.command
        page.act("wififix", cmd, function (out, code) {
            if (code === 0) {
                page.note = issue.fix + ": done"
                page.noteBad = false
            }
            page.checkWifi()
        })
    }

    onFailuresChanged: if (page.loaded && page.failures.length !== page.checkedFailures) checkWifi()

    function loadHotspot() {
        ex.run("kwick-network hotspot status 2>/dev/null", function (out) {
            try { page.hotspotInfo = JSON.parse(out) } catch (e) { page.hotspotInfo = ({}) }
        })
    }

    readonly property url vaultUrl: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/kwick-network-secret"

    Settings {
        id: vault
        location: page.vaultUrl
    }

    Exec { id: ex }

    Component.onCompleted: {
        load()
        loadCellular()
        arm()
        scanLater.start()
    }

    onHotspotChanged: if (page.hotspot.active === true && page.hotspotInfo.active !== true) loadHotspot()

    Timer { id: rearm; interval: 15000; onTriggered: page.arm() }
    Timer { id: scanLater; interval: 400; onTriggered: page.scan() }
    Timer { id: scanDone; interval: 6000; onTriggered: page.scanning = false }
    Timer {
        interval: 30000
        repeat: true
        running: page.visible && page.wifi.enabled && Qt.application.state === Qt.ApplicationActive
        onTriggered: page.scan()
    }
    Timer {
        interval: 15000
        repeat: true
        running: page.visible && page.cellular.available && Qt.application.state === Qt.ApplicationActive
        onTriggered: page.loadCellular()
    }

    component CellBars: Row {
        id: cb
        property int level: 0
        property color ink: Theme.text
        property color dim: Theme.faint
        spacing: 2
        Repeater {
            model: 4
            delegate: Rectangle {
                required property int index
                width: 3
                height: 4 + index * 3
                radius: 1
                anchors.bottom: parent.bottom
                color: index < cb.level ? cb.ink : cb.dim
            }
        }
    }

    component IconRow: Item {
        id: ir
        property string title
        property string subtitle
        property string glyph: "wifi"
        property color tint: "#0a84ff"
        property color dot: "transparent"
        property bool last: false
        property bool clickable: false
        property bool bold: false
        property int indent: 58
        default property alias trailing: slot.data
        signal clicked()
        readonly property bool stacked: width > 0 && width < 500 && slot.implicitWidth > width * 0.36
        Layout.fillWidth: true
        implicitHeight: Math.max(Touch.hit(stacked ? 78 : 52) + Touch.gap, irGrid.implicitHeight + 20)
        Rectangle {
            anchors.fill: parent
            anchors.margins: 1
            radius: 11
            visible: ir.clickable && rowArea.containsMouse
            color: Theme.hover
        }
        MouseArea {
            id: rowArea
            anchors.fill: parent
            enabled: ir.clickable
            hoverEnabled: true
            cursorShape: ir.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: ir.clicked()
        }
        GridLayout {
            id: irGrid
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 14
            anchors.rightMargin: 16
            columns: ir.stacked ? 1 : 2
            columnSpacing: 12
            rowSpacing: 8
            RowLayout {
                Layout.fillWidth: true
                spacing: 14
                Tile {
                    id: tile
                    Layout.preferredWidth: 30
                    Layout.preferredHeight: 30
                    Layout.alignment: Qt.AlignVCenter
                    glyph: ir.glyph
                    color: ir.glyph === "" ? "transparent" : ir.tint
                }
                ColumnLayout {
                    id: texts
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    spacing: 2
                    Text { Layout.fillWidth: true; text: ir.title; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: ir.bold ? Font.DemiBold : Font.Normal; elide: Text.ElideRight }
                    RowLayout {
                        visible: ir.subtitle !== ""
                        Layout.fillWidth: true
                        spacing: 6
                        Rectangle { visible: ir.dot.a > 0; Layout.preferredWidth: 7; Layout.preferredHeight: 7; radius: 3.5; color: ir.dot }
                        Text { Layout.fillWidth: true; text: ir.subtitle; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap; maximumLineCount: 2; elide: Text.ElideRight }
                    }
                }
            }
            RowLayout {
                id: slot
                Layout.fillWidth: false
                Layout.maximumWidth: ir.stacked ? Math.max(120, ir.width - 74) : ir.width
                Layout.alignment: ir.stacked ? Qt.AlignLeft : (Qt.AlignRight | Qt.AlignVCenter)
                Layout.leftMargin: ir.stacked ? 44 : 0
                spacing: 10
            }
        }
        Rectangle {
            visible: !ir.last
            height: 1
            color: Theme.line
            anchors.left: parent.left
            anchors.leftMargin: ir.indent
            anchors.right: parent.right
            anchors.bottom: parent.bottom
        }
    }

    component NetRow: Item {
        id: nr
        property var net: ({})
        property bool last: false
        readonly property bool busy: page.busyKey === "join:" + net.ssid
        Layout.fillWidth: true
        implicitHeight: Touch.hit(40)
        Rectangle {
            anchors.fill: parent
            anchors.margins: 1
            radius: 8
            visible: area.containsMouse
            color: Theme.hover
        }
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: page.joinNetwork(nr.net)
        }
        Text {
            anchors.left: parent.left
            anchors.leftMargin: 16
            anchors.right: right.left
            anchors.rightMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            text: nr.net.ssid
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: 13
            elide: Text.ElideRight
        }
        RowLayout {
            id: right
            anchors.right: parent.right
            anchors.rightMargin: 16
            anchors.verticalCenter: parent.verticalCenter
            spacing: 10
            Spinner { visible: nr.busy; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
            Text {
                visible: !nr.busy && area.containsMouse
                text: nr.net.known ? "Join" : nr.net.secure ? "Join…" : "Join"
                color: Theme.accentText
                font.family: Theme.sans
                font.pixelSize: 12
                font.weight: Font.Medium
            }
            Text { visible: nr.net.known && !area.containsMouse && !nr.busy; text: "Saved"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
            LockGlyph { visible: nr.net.secure; Layout.preferredWidth: 10; Layout.preferredHeight: 13; ink: Theme.sub }
            Item { visible: !nr.net.secure; Layout.preferredWidth: 10; Layout.preferredHeight: 13 }
            SignalBars { Layout.preferredWidth: 18; Layout.preferredHeight: 14; level: nr.net.bars }
        }
        Rectangle {
            visible: !nr.last
            height: 1
            color: Theme.line
            anchors.left: parent.left
            anchors.leftMargin: 16
            anchors.right: parent.right
            anchors.bottom: parent.bottom
        }
    }

    component PanelToggle: RowLayout {
        id: pt
        property string title
        property string subtitle
        property bool checked: false
        signal toggled(bool value)
        Layout.fillWidth: true
        spacing: 12
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 2
            Text { Layout.fillWidth: true; text: pt.title; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; elide: Text.ElideRight }
            Text { Layout.fillWidth: true; visible: pt.subtitle !== ""; text: pt.subtitle; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
        }
        Toggle { checked: pt.checked; onToggled: v => pt.toggled(v) }
    }

    component PanelLabel: Text {
        Layout.fillWidth: true
        Layout.topMargin: 4
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 11
        font.weight: Font.DemiBold
    }

    component FormRow: GridLayout {
        id: fr
        property string label
        default property alias field: holder.data
        readonly property bool stacked: width > 0 && width < 380
        Layout.fillWidth: true
        columns: stacked ? 1 : 2
        columnSpacing: 12
        rowSpacing: 4
        Text {
            Layout.preferredWidth: fr.stacked ? -1 : 140
            Layout.fillWidth: fr.stacked
            text: fr.label
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: 13
            horizontalAlignment: fr.stacked ? Text.AlignLeft : Text.AlignRight
        }
        RowLayout { id: holder; Layout.fillWidth: true; spacing: 8 }
    }

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: hero.implicitHeight + 32
        radius: 12
        color: Theme.card
        border.width: 1
        border.color: Theme.line

        GridLayout {
            id: hero
            readonly property bool stacked: page.width < 480
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 18
            anchors.rightMargin: 20
            columns: stacked ? 1 : 2
            columnSpacing: 16
            rowSpacing: 10
            RowLayout {
                Layout.fillWidth: true
                spacing: 16
                Tile {
                    Layout.preferredWidth: 52
                    Layout.preferredHeight: 52
                    round: true
                    glyph: page.primary ? page.kindGlyphs[page.primary.kind] || "globe" : "globe"
                    color: page.primary ? page.kindColors[page.primary.kind] || "#0a84ff" : page.idleTile
                    glyphScale: 0.56
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    Text {
                        Layout.fillWidth: true
                        text: !page.loaded ? "Network" : page.st.nm === false ? (page.st.installed === false ? "NetworkManager is not installed" : "NetworkManager is not running") : page.primary ? page.primary.name : "Not Connected"
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Rectangle {
                            Layout.preferredWidth: 8
                            Layout.preferredHeight: 8
                            radius: 4
                            color: page.connectivityColor()
                        }
                        Text {
                            Layout.fillWidth: true
                            text: page.st.nm === false ? "Network settings need NetworkManager. Wired connections set up elsewhere keep working." : page.connectivityText()
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 12
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
            ColumnLayout {
                visible: page.primary !== null && page.primary.device !== null
                Layout.leftMargin: hero.stacked ? 68 : 0
                spacing: 2
                Text {
                    Layout.alignment: hero.stacked ? Qt.AlignLeft : Qt.AlignRight
                    text: page.primary && page.primary.device ? "↓ " + page.bytes(page.primary.device.rx) + "   ↑ " + page.bytes(page.primary.device.tx) : ""
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                }
                Text { Layout.alignment: hero.stacked ? Qt.AlignLeft : Qt.AlignRight; text: "used since startup"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11 }
            }
        }
    }

    Text {
        visible: page.note !== ""
        Layout.fillWidth: true
        Layout.leftMargin: 4
        text: page.note
        color: page.noteBad ? Theme.bad : Theme.good
        font.family: Theme.sans
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }

    Banner {
        visible: page.flapping || page.wifiIssue !== null
        tone: page.flapping || (page.wifiIssue && page.wifiIssue.severity === "warning") ? "warn" : "info"
        title: page.flapping ? "Wi-Fi keeps disconnecting: " + page.failures[page.failures.length - 1].text.replace(/\.$/, "") : page.wifiIssue ? page.wifiIssue.text : ""
        text: page.wifiIssue ? (page.flapping ? page.wifiIssue.text + ". " : "") + page.wifiIssue.fix : page.checking ? "Checking the Wi-Fi driver…" : ""
        Spinner { visible: page.checking || page.busyKey === "wififix"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
        Btn {
            visible: page.wifiIssue !== null && page.wifiIssue.command !== ""
            enabled: page.busyKey !== "wififix"
            text: "Fix"
            primary: true
            onClicked: page.fixWifi(page.wifiIssue)
        }
    }

    SectionTitle { visible: page.wifi.available; text: "WI-FI" }
    Card {
        visible: page.wifi.available
        IconRow {
            title: "Wi-Fi"
            glyph: "wifi"
            tint: page.wifi.enabled ? "#0a84ff" : page.idleTile
            subtitle: !page.wifi.hw ? "Turned off by a hardware switch or airplane mode" : ""
            last: !page.wifi.enabled || !page.current
            Spinner { visible: page.busyKey === "wifi"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
            Toggle {
                checked: page.wifi.enabled
                enabled: page.wifi.hw !== false && page.busyKey !== "wifi"
                onToggled: v => page.setWifi(v)
            }
        }
        IconRow {
            visible: page.wifi.enabled && page.current !== null
            title: page.current ? page.current.ssid : ""
            bold: true
            glyph: ""
            indent: 58
            last: true
            dot: page.current && page.current.state === "connected" ? Theme.good : Theme.warn
            subtitle: page.current ? (page.current.state === "connected" ? "Connected" : "Connecting…") + [page.current.security, page.current.band, page.current.channel ? "Channel " + page.current.channel : ""].filter(function (x) { return x }).map(function (x) { return " · " + x }).join("") : ""
            LockGlyph { visible: page.current && page.current.security !== "None"; Layout.preferredWidth: 10; Layout.preferredHeight: 13 }
            SignalBars { Layout.preferredWidth: 18; Layout.preferredHeight: 14; level: page.current ? page.current.bars : 0 }
            Btn { text: "Details…"; onClicked: details.openWifi(page.current.uuid) }
        }
    }

    RowLayout {
        visible: page.wifi.available && page.wifi.enabled
        Layout.fillWidth: true
        Layout.topMargin: 6
        Layout.leftMargin: 4
        spacing: 8
        Text { text: page.current ? "OTHER NETWORKS" : "NETWORKS"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; font.weight: Font.DemiBold }
        Spinner { visible: page.scanning; Layout.preferredWidth: 12; Layout.preferredHeight: 12 }
        Item { Layout.fillWidth: true }
        Text {
            text: "Scan"
            color: scanArea.containsMouse ? Theme.accentText : Theme.sub
            font.family: Theme.sans
            font.pixelSize: 12
            MouseArea { id: scanArea; anchors.fill: parent; anchors.margins: -6; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: page.scan() }
        }
    }
    Card {
        visible: page.wifi.available && page.wifi.enabled
        Text {
            visible: page.wifi.networks.length === 0
            Layout.fillWidth: true
            Layout.margins: 16
            text: page.scanning ? "Looking for networks…" : "No networks found"
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 13
        }
        Repeater {
            model: page.wifi.networks
            delegate: NetRow {
                required property var modelData
                net: modelData
            }
        }
        Item {
            Layout.fillWidth: true
            implicitHeight: Touch.hit(40)
            Rectangle { anchors.fill: parent; anchors.margins: 1; radius: 8; visible: otherArea.containsMouse; color: Theme.hover }
            Text {
                x: 16
                anchors.verticalCenter: parent.verticalCenter
                text: "Other…"
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: 13
            }
            MouseArea { id: otherArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: joinPanel.openFor(null) }
        }
    }

    SectionTitle { visible: page.wifi.available && page.wifi.known.length > 0; text: page.mac ? "KNOWN NETWORKS" : page.windows ? "MANAGE KNOWN NETWORKS" : "SAVED NETWORKS" }
    Card {
        visible: page.wifi.available && page.wifi.known.length > 0
        Repeater {
            model: page.wifi.known
            delegate: Item {
                id: kr
                required property var modelData
                required property int index
                readonly property bool stacked: width > 0 && width < 480
                Layout.fillWidth: true
                implicitHeight: Math.max(Touch.hit(stacked ? 78 : 52) + Touch.gap, kgrid.implicitHeight + 20)
                GridLayout {
                    id: kgrid
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    anchors.verticalCenter: parent.verticalCenter
                    columns: kr.stacked ? 1 : 2
                    columnSpacing: 12
                    rowSpacing: 8
                    ColumnLayout {
                        id: kcol
                        Layout.fillWidth: true
                        spacing: 2
                        RowLayout {
                            spacing: 6
                            Layout.fillWidth: true
                            Text { text: kr.modelData.ssid; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: kr.modelData.active ? Font.DemiBold : Font.Normal; elide: Text.ElideRight; Layout.maximumWidth: Math.max(80, kcol.width - 30) }
                            LockGlyph { visible: kr.modelData.security_kind !== "open" && kr.modelData.security_kind !== "owe"; Layout.preferredWidth: 10; Layout.preferredHeight: 13 }
                        }
                        Text { Layout.fillWidth: true; text: page.knownSub(kr.modelData); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
                    }
                    RowLayout {
                        id: kact
                        Layout.alignment: kr.stacked ? Qt.AlignLeft : (Qt.AlignRight | Qt.AlignVCenter)
                        spacing: 6
                        Btn { chevron: "up"; implicitWidth: Touch.hit(28); enabled: kr.index > 0 && page.busyKey !== "priority"; onClicked: page.movePriority(kr.index, -1) }
                        Btn { chevron: "down"; implicitWidth: Touch.hit(28); enabled: kr.index < page.wifi.known.length - 1 && page.busyKey !== "priority"; onClicked: page.movePriority(kr.index, 1) }
                        Item { implicitWidth: 4 }
                        Btn { text: "Details…"; onClicked: details.openWifi(kr.modelData.uuid) }
                    }
                }
                Rectangle {
                    visible: kr.index < page.wifi.known.length - 1
                    height: 1
                    color: Theme.line
                    anchors.left: parent.left
                    anchors.leftMargin: 16
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                }
            }
        }
    }

    SectionTitle { visible: page.cellular.available && page.modem !== null; text: "CELLULAR" }
    Banner {
        visible: page.cellular.available && page.modem !== null && page.modem.sim && page.modem.sim.locked === true
        tone: "warn"
        title: "SIM Card Locked"
        text: "Enter your SIM PIN to unlock cellular service and mobile data."
        Field {
            id: cellPinField
            Layout.fillWidth: false
            Layout.preferredWidth: 120
            password: true
            maximumLength: 8
            placeholder: "SIM PIN"
            onAccepted: {
                if (/^\d{4,8}$/.test(cellPinField.text.trim()) && page.busyKey !== "cellpin")
                    page.actCellular("cellpin", "kwick-cellular pin unlock " + page.quote(cellPinField.text.trim()), function (out, code) { if (code === 0) cellPinField.text = "" })
            }
        }
        Btn {
            text: "Unlock"
            primary: true
            enabled: /^\d{4,8}$/.test(cellPinField.text.trim()) && page.busyKey !== "cellpin"
            onClicked: page.actCellular("cellpin", "kwick-cellular pin unlock " + page.quote(cellPinField.text.trim()), function (out, code) { if (code === 0) cellPinField.text = "" })
        }
    }
    Card {
        visible: page.cellular.available && page.modem !== null
        IconRow {
            title: (page.modem && page.modem.carrier) ? page.modem.carrier : "Cellular"
            bold: true
            glyph: "mobile"
            tint: page.cellular.enabled && page.modem && (page.modem.state === "connected" || page.modem.state === "registered") ? "#30d158" : page.idleTile
            dot: page.modem && page.modem.state === "connected" ? Theme.good : page.modem && page.modem.sim && page.modem.sim.locked ? Theme.warn : Theme.faint
            subtitle: page.modem ? [page.cellularStatusText(page.modem), page.modem.phone_number ? "My Number: " + page.modem.phone_number : ""].filter(function (x) { return x }).join(" · ") : ""
            CellBars {
                visible: page.modem !== null
                Layout.alignment: Qt.AlignVCenter
                level: page.modem ? (page.modem.bars || 0) : 0
                height: 14
            }
            Rectangle {
                visible: page.modem !== null && (page.modem.tech || "") !== ""
                Layout.alignment: Qt.AlignVCenter
                Layout.preferredWidth: Math.max(28, cellTechTxt.implicitWidth + 14)
                Layout.preferredHeight: 20
                radius: 10
                color: page.modem && String(page.modem.tech || "").indexOf("5G") === 0 ? "#0A84FF" : Theme.line

                Text {
                    id: cellTechTxt
                    anchors.fill: parent
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    text: page.modem ? (page.modem.tech || "") : ""
                    color: page.modem && String(page.modem.tech || "").indexOf("5G") === 0 ? "#ffffff" : Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 11
                    font.weight: Font.Bold
                    lineHeight: 1.0
                    textFormat: Text.PlainText
                }
            }
            Spinner { visible: page.busyKey === "celldata"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
            Toggle {
                checked: page.cellular.enabled === true
                enabled: page.busyKey !== "celldata"
                onToggled: v => page.actCellular("celldata", "kwick-cellular data " + (v ? "on" : "off"))
            }
        }
        IconRow {
            visible: page.modem !== null
            title: "Data Roaming"
            subtitle: "Allow mobile data when outside your carrier's home network"
            glyph: ""
            indent: 58
            Spinner { visible: page.busyKey === "cellroam"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
            Toggle {
                checked: page.modem ? page.modem.roaming_allowed === true : false
                enabled: page.busyKey !== "cellroam"
                onToggled: v => page.actCellular("cellroam", "kwick-cellular roaming " + (v ? "on" : "off"))
            }
        }
        IconRow {
            visible: page.modem !== null
            title: "Network Mode"
            subtitle: "Choose the preferred cellular network generation"
            glyph: ""
            indent: 58
            Spinner { visible: page.busyKey === "cellmode"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
            Seg {
                current: page.modem ? (page.modem.preferred_mode || "auto") : "auto"
                options: [
                    { id: "auto", label: "Automatic" },
                    { id: "5g", label: "5G" },
                    { id: "4g", label: "4G LTE" },
                    { id: "3g", label: "3G" }
                ]
                onPicked: id => page.actCellular("cellmode", "kwick-cellular mode " + id)
            }
        }
        IconRow {
            visible: page.modem !== null
            title: "Access Point Name (APN)"
            subtitle: page.modem && page.modem.apn ? page.modem.apn : "Automatic"
            glyph: ""
            indent: 58
            last: !page.cellApnOpen && !page.cellSmsOpen && !page.cellInfoOpen && !(page.modem && (page.modem.sms_supported || page.modem.imei || page.modem.model))
            Btn {
                text: page.cellApnOpen ? "Close" : "Configure"
                onClicked: {
                    page.cellApnOpen = !page.cellApnOpen
                    if (page.cellApnOpen && page.modem) {
                        cellApnField.text = page.modem.apn || ""
                        cellApnUser.text = ""
                        cellApnPass.text = ""
                    }
                }
            }
        }
        ColumnLayout {
            visible: page.cellApnOpen && page.modem !== null
            Layout.fillWidth: true
            Layout.leftMargin: page.width < 460 ? 16 : 58
            Layout.rightMargin: 16
            Layout.topMargin: 10
            Layout.bottomMargin: 12
            spacing: 8
            Field { id: cellApnField; placeholder: "Carrier APN (e.g. fast.kwick.net)" }
            GridLayout {
                Layout.fillWidth: true
                columns: page.width < 460 ? 1 : 2
                columnSpacing: 8
                rowSpacing: 8
                Field { id: cellApnUser; placeholder: "Username (optional)" }
                Field { id: cellApnPass; placeholder: "Password (optional)"; password: true }
            }
            GridLayout {
                Layout.fillWidth: true
                columns: page.width < 460 ? 1 : 2
                columnSpacing: 8
                rowSpacing: 8
                Text { Layout.fillWidth: true; text: "Saves the carrier APN profile and reconnects mobile data."; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
                Btn {
                    Layout.alignment: page.width < 460 ? Qt.AlignRight : (Qt.AlignRight | Qt.AlignVCenter)
                    text: "Save & Apply"
                    primary: true
                    enabled: cellApnField.text.trim() !== "" && page.busyKey !== "cellapn"
                    onClicked: {
                        var cmd = "kwick-cellular apn " + page.quote(cellApnField.text.trim())
                        if (cellApnUser.text.trim() !== "" || cellApnPass.text !== "")
                            cmd += " " + page.quote(cellApnUser.text.trim()) + " " + page.quote(cellApnPass.text)
                        page.actCellular("cellapn", cmd, function (out, code) {
                            if (code === 0) {
                                page.cellApnOpen = false
                                page.note = "APN updated"
                                page.noteBad = false
                            }
                        })
                    }
                }
            }
        }
        Rectangle { visible: page.cellApnOpen; Layout.fillWidth: true; Layout.leftMargin: page.width < 460 ? 16 : 58; implicitHeight: 1; color: Theme.line }
        IconRow {
            visible: page.modem !== null && (page.modem.sms_supported === true || (page.modem.imei || "") !== "" || (page.modem.model || "") !== "")
            title: "SIM & Modem Details"
            subtitle: page.modem ? [page.modem.manufacturer, page.modem.model].filter(function (x) { return x }).join(" ") || "Cellular modem information" : ""
            glyph: ""
            indent: 58
            last: !page.cellSmsOpen && !page.cellInfoOpen
            Btn {
                visible: page.modem !== null && page.modem.sms_supported === true
                text: page.cellSmsOpen ? "Hide SMS" : "Send SMS"
                onClicked: page.cellSmsOpen = !page.cellSmsOpen
            }
            Btn {
                text: page.cellInfoOpen ? "Hide Info" : "Modem Info"
                onClicked: page.cellInfoOpen = !page.cellInfoOpen
            }
        }
        ColumnLayout {
            visible: page.cellSmsOpen && page.modem !== null && page.modem.sms_supported === true
            Layout.fillWidth: true
            Layout.leftMargin: page.width < 460 ? 16 : 58
            Layout.rightMargin: 16
            Layout.topMargin: 10
            Layout.bottomMargin: 12
            spacing: 8
            Field { id: cellSmsTo; placeholder: "Phone number (e.g. +15551234567)" }
            Field { id: cellSmsBody; placeholder: "Text message" }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Btn {
                    text: "Send"
                    primary: true
                    enabled: cellSmsTo.text.trim() !== "" && cellSmsBody.text.trim() !== "" && page.busyKey !== "cellsms"
                    onClicked: page.actCellular("cellsms", "kwick-cellular sms send " + page.quote(cellSmsTo.text.trim()) + " " + page.quote(cellSmsBody.text.trim()), function (out, code) {
                        if (code === 0) {
                            cellSmsBody.text = ""
                            page.cellSmsOpen = false
                            page.note = "SMS sent"
                            page.noteBad = false
                        }
                    })
                }
            }
        }
        Rectangle { visible: page.cellSmsOpen && page.cellInfoOpen; Layout.fillWidth: true; Layout.leftMargin: page.width < 460 ? 16 : 58; implicitHeight: 1; color: Theme.line }
        ColumnLayout {
            visible: page.cellInfoOpen && page.modem !== null
            Layout.fillWidth: true
            Layout.leftMargin: page.width < 460 ? 16 : 58
            Layout.rightMargin: 16
            Layout.topMargin: 8
            Layout.bottomMargin: 14
            spacing: 6
            InfoRow { label: "My Number"; value: page.modem ? (page.modem.phone_number || "") : ""; labelWidth: 110 }
            InfoRow { label: "Carrier"; value: page.modem ? (page.modem.carrier || "") : ""; labelWidth: 110 }
            InfoRow { label: "Modem"; value: page.modem ? [page.modem.manufacturer, page.modem.model].filter(function (x) { return x }).join(" ") : ""; labelWidth: 110 }
            InfoRow { label: "IMEI"; value: page.modem ? (page.modem.imei || "") : ""; mono: true; labelWidth: 110 }
            InfoRow { label: "ICCID"; value: page.modem && page.modem.sim ? (page.modem.sim.iccid || "") : ""; mono: true; labelWidth: 110 }
            InfoRow { label: "IMSI"; value: page.modem && page.modem.sim ? (page.modem.sim.imsi || "") : ""; mono: true; labelWidth: 110 }
            InfoRow { label: "Interface"; value: page.modem ? (page.modem.primary_port || "") : ""; mono: true; labelWidth: 110 }
            InfoRow { label: "Signal"; value: page.modem && page.modem.signal > 0 ? page.modem.signal + "%" : ""; labelWidth: 110 }
        }
    }

    SectionTitle { visible: page.hotspot.supported === true; text: page.hotspotLabel.toUpperCase() }
    Card {
        visible: page.hotspot.supported === true
        IconRow {
            title: page.windows ? "Share my internet connection with other devices" : page.mac ? "Share your connection with other devices" : "Share this computer's connection over Wi-Fi"
            subtitle: page.hotspot.active ? "On · " + (page.hotspotInfo.ssid || page.hotspot.ssid) : page.hotspot.ssid ? "Phones and computers can join “" + page.hotspot.ssid + "”. Wi-Fi disconnects while sharing on a single radio." : "Phones and computers can join this computer's own Wi-Fi network. Wi-Fi disconnects while sharing on a single radio."
            glyph: "hotspot"
            tint: page.hotspot.active ? "#30d158" : page.idleTile
            last: !page.hotspot.active
            Spinner { visible: page.busyKey === "hotspot"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
            Btn { text: "Configure…"; onClicked: hotspotPanel.openPanel() }
            Toggle {
                checked: page.hotspot.active === true
                enabled: page.busyKey !== "hotspot"
                onToggled: v => page.act("hotspot", "kwick-network hotspot " + (v ? "on" : "off"), page.loadHotspot)
            }
        }
        GridLayout {
            visible: page.hotspot.active === true && (page.hotspotInfo.rows || []).length > 0
            Layout.fillWidth: true
            Layout.margins: 16
            columns: page.width < 500 ? 1 : 2
            columnSpacing: 20
            rowSpacing: 14
            QrCode { Layout.preferredWidth: 132; Layout.preferredHeight: 132; Layout.alignment: page.width < 500 ? Qt.AlignHCenter : Qt.AlignTop; rows: page.hotspotInfo.rows || [] }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 6
                Text { Layout.fillWidth: true; text: "Scan to join"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.DemiBold }
                InfoRow { label: "Network name"; value: page.hotspotInfo.ssid || ""; labelWidth: 100 }
                InfoRow { label: "Password"; value: page.hotspotInfo.password || ""; mono: true; labelWidth: 100 }
                InfoRow { label: "Band"; value: (page.hotspotInfo.band || "auto") === "auto" ? "Automatic" : page.hotspotInfo.band + " GHz"; labelWidth: 100 }
            }
        }
    }

    SectionTitle { text: page.wifi.available ? "OTHER CONNECTIONS" : "CONNECTIONS" }
    Card {
        Text {
            visible: page.loaded && page.devices.length === 0
            Layout.fillWidth: true
            Layout.margins: 16
            text: page.st.nm === false ? "NetworkManager is not running, so connections cannot be listed." : "No wired, USB or Thunderbolt connections"
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 13
            wrapMode: Text.WordWrap
        }
        Repeater {
            model: page.devices
            delegate: IconRow {
                required property var modelData
                title: modelData.label + (page.devices.filter(function (d) { return d.kind === modelData.kind }).length > 1 ? " (" + modelData.device + ")" : "")
                subtitle: page.devSub(modelData)
                dot: page.statusColor(modelData.state, modelData)
                glyph: page.kindGlyphs[modelData.kind] || "ethernet"
                tint: modelData.state === "connected" || (modelData.state === "unmanaged" && modelData.address !== "") ? page.kindColors[modelData.kind] || "#5e5ce6" : page.idleTile
                Btn {
                    visible: modelData.state === "connected" && modelData.kind !== "ethernet"
                    text: "Disconnect"
                    onClicked: page.act("dev:" + modelData.device, "kwick-network disconnect " + page.quote(modelData.device))
                }
                Btn { text: "Details…"; onClicked: details.openDevice(modelData.device) }
            }
        }
        IconRow {
            title: "VPN"
            glyph: "icons/vpn.svg"
            tint: page.vpns.some(function (v) { return v.active }) ? "#2c5aa0" : page.idleTile
            last: true
            dot: page.vpns.some(function (v) { return v.active }) ? Theme.good : "transparent"
            subtitle: page.vpns.length === 0 ? "No VPN configurations" : page.vpns.filter(function (v) { return v.active }).map(function (v) { return v.name }).join(", ") || (page.vpns.length === 1 ? "1 configuration · Not connected" : page.vpns.length + " configurations · Not connected")
            clickable: true
            onClicked: win.openPage("VPN")
            Text { text: "›"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 20 }
        }
    }

    SectionTitle { text: "DNS, PROXY & FIREWALL" }
    Card {
        IconRow {
            title: "DNS servers"
            glyph: "globe"
            tint: "#30b0c7"
            subtitle: ((page.st.dns || {}).servers || []).length ? (page.st.dns.servers || []).join(", ") + ((page.st.dns || {}).resolved ? " · through systemd-resolved" : "") : "None"
            Text { text: "Change per network in Details"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
        }
        IconRow {
            id: proxyRow
            title: "Proxy"
            glyph: "proxy"
            tint: page.proxy.mode !== "none" ? "#ff9f0a" : page.idleTile
            subtitle: page.proxy.mode === "manual" ? page.proxy.host + ":" + page.proxy.port : page.proxy.mode === "pac" ? page.proxy.pac : page.proxy.mode === "auto" ? "Found automatically on the network (WPAD)" : page.proxy.mode === "env" ? "From environment variables" : "Apps connect directly"
            last: false
            Pick {
                menuWidth: 300
                current: proxyEdit.mode
                options: [
                    { id: "none", label: "Off", sub: "Connect directly" },
                    { id: "auto", label: "Automatic", sub: "Find a proxy on the network (WPAD)" },
                    { id: "pac", label: "Setup script", sub: "Use a PAC file from a URL" },
                    { id: "manual", label: "Manual", sub: "Use a proxy server address" }
                ]
                onPicked: id => {
                    proxyEdit.mode = id
                    proxyEdit.dirty = (id === "pac" || id === "manual")
                    if (id === "none" || id === "auto")
                        page.act("proxy", "kwick-network proxy " + id)
                }
            }
        }
        ColumnLayout {
            id: proxyEdit
            property string mode: page.proxy.mode === "env" ? "none" : page.proxy.mode
            property bool dirty: false
            visible: mode === "pac" || mode === "manual"
            Layout.fillWidth: true
            Layout.leftMargin: page.width < 460 ? 16 : 58
            Layout.rightMargin: 16
            Layout.topMargin: 10
            Layout.bottomMargin: 12
            spacing: 8
            Connections {
                target: page
                function onProxyChanged() {
                    if (proxyEdit.dirty)
                        return
                    if (!pacField.input.activeFocus) pacField.text = page.proxy.pac || ""
                    if (!hostField.input.activeFocus) hostField.text = page.proxy.host ? page.proxy.host + (page.proxy.port ? ":" + page.proxy.port : "") : ""
                    if (!bypassField.input.activeFocus) bypassField.text = page.proxy.bypass || "localhost, 127.0.0.1"
                    proxyEdit.mode = page.proxy.mode === "env" ? "none" : page.proxy.mode
                }
            }
            Field { id: pacField; visible: proxyEdit.mode === "pac"; placeholder: "https://example.com/proxy.pac"; text: page.proxy.pac || ""; onEdited: proxyEdit.dirty = true }
            Field { id: hostField; visible: proxyEdit.mode === "manual"; placeholder: "proxy.example.com:8080"; text: page.proxy.host ? page.proxy.host + ":" + page.proxy.port : ""; onEdited: proxyEdit.dirty = true }
            Field { id: bypassField; visible: proxyEdit.mode === "manual"; placeholder: "Bypass: localhost, *.local"; text: page.proxy.bypass || "localhost, 127.0.0.1"; onEdited: proxyEdit.dirty = true }
            GridLayout {
                Layout.fillWidth: true
                columns: page.width < 460 ? 1 : 2
                columnSpacing: 8
                rowSpacing: 8
                Text { Layout.fillWidth: true; text: "Used by KDE and GNOME apps and browsers that follow system settings."; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
                Btn {
                    Layout.alignment: page.width < 460 ? Qt.AlignRight : (Qt.AlignRight | Qt.AlignVCenter)
                    text: "Apply"
                    primary: true
                    enabled: proxyEdit.mode === "pac" ? /^(https?|file):\/\/\S+$/.test(pacField.text.trim()) : /^[A-Za-z0-9.\-\[\]:]+:\d{1,5}$/.test(hostField.text.trim())
                    onClicked: page.act("proxy", proxyEdit.mode === "pac" ? "kwick-network proxy pac " + page.quote(pacField.text.trim()) : "kwick-network proxy manual " + page.quote(hostField.text.trim()) + " " + page.quote(bypassField.text.trim()), function (out, code) { if (code === 0) proxyEdit.dirty = false })
                }
            }
        }
        Rectangle { Layout.fillWidth: true; Layout.leftMargin: page.width < 460 ? 16 : 58; implicitHeight: 1; color: Theme.line; visible: proxyEdit.visible }
        IconRow {
            title: "Firewall"
            glyph: "firewall"
            tint: page.firewall.active ? "#ff453a" : page.idleTile
            last: true
            dot: page.firewall.kind === "none" ? "transparent" : page.firewall.active ? Theme.good : Theme.warn
            subtitle: page.firewall.kind === "none" ? "No firewall installed. KwickOS opens no ports on its own; only apps you run can listen." : page.firewall.name + (page.firewall.active ? " is on" : " is installed but off")
            Btn {
                visible: page.firewall.kind === "none" || page.firewall.app !== ""
                text: page.firewall.kind === "none" ? "Get a Firewall…" : "Open " + page.firewall.name + "…"
                onClicked: Sys.run(page.firewall.kind === "none" ? "kwick-store search firewall" : page.firewall.app)
            }
        }
    }

    Item { Layout.preferredHeight: 4 }

    Sheet {
        id: forgetSheet
        property var net: ({})
        title: "Forget “" + (net.ssid || "") + "”?"
        body: "This computer will stop joining the network, and its saved password is removed."
        confirmText: "Forget"
        danger: true
        icon: ""
        onConfirmed: {
            details.close()
            page.act("forget", "kwick-network forget " + page.quote(net.uuid))
        }
    }

    Panel {
        id: details
        property string uuid: ""
        property string device: ""
        property var ed: ({})
        property string error: ""
        property string password: ""
        property bool showPassword: false
        readonly property var dev: {
            var all = page.st.devices || []
            for (var i = 0; i < all.length; i++)
                if ((details.device !== "" && all[i].device === details.device) || (details.uuid !== "" && all[i].uuid === details.uuid))
                    return all[i]
            return null
        }
        readonly property var prof: {
            var k = page.wifi.known || []
            for (var i = 0; i < k.length; i++)
                if (k[i].uuid === details.uuid) return k[i]
            if (dev && dev.profile) return dev.profile
            return null
        }
        readonly property bool isWifi: prof !== null && prof.type === "wifi"
        readonly property bool active: dev !== null && (dev.state === "connected" || dev.state === "connecting" || (dev.state === "unmanaged" && dev.address !== ""))
        readonly property var cur: isWifi && page.current && page.current.uuid === uuid ? page.current : null
        readonly property var ip4: ed.ipv4 !== undefined ? ed.ipv4 : prof ? prof.ipv4 : ({ method: "auto", addresses: [], gateway: "", dns: [] })
        readonly property var cfg4: {
            if (prof && prof.ipv4.method === "manual" && prof.ipv4.addresses.length) {
                var a = prof.ipv4.addresses[0].split("/")
                return { address: a[0], mask: page.prefixMask(a[1] || "24"), gateway: prof.ipv4.gateway }
            }
            return { address: dev ? dev.address : "", mask: dev ? dev.mask : "", gateway: dev ? dev.gateway : "" }
        }
        readonly property var ip6: ed.ipv6 !== undefined ? ed.ipv6 : prof ? prof.ipv6 : ({ method: "auto", addresses: [], gateway: "", dns: [] })
        title: isWifi ? prof.ssid : dev ? dev.label : prof ? prof.name : ""
        subtitle: isWifi ? (cur ? "Connected · " + cur.security : prof.security + (prof.in_range ? "" : " · Not in range")) : dev ? page.devSub(dev) + (dev.state === "unmanaged" ? " · managed outside NetworkManager" : "") : ""
        glyph: isWifi ? "wifi" : dev ? page.kindGlyphs[dev.kind] || "ethernet" : "ethernet"
        glyphColor: active ? (isWifi ? "#0a84ff" : page.kindColors[dev.kind] || "#5e5ce6") : page.idleTile
        tabs: {
            var t = [{ id: "general", label: isWifi ? "Wi-Fi" : "General" }]
            if (prof) t.push({ id: "tcpip", label: "TCP/IP" }, { id: "dns", label: "DNS" })
            if (dev) t.push({ id: "hardware", label: "Hardware" })
            return t
        }
        busy: page.busyKey === "apply"

        function reset() {
            ed = {}
            error = ""
            password = ""
            showPassword = false
            tab = "general"
        }

        function openWifi(u) {
            uuid = u
            device = ""
            reset()
            open()
        }

        function openDevice(d) {
            device = d
            var x = null
            ;(page.st.devices || []).forEach(function (e) { if (e.device === d) x = e })
            uuid = x && x.uuid ? x.uuid : ""
            reset()
            open()
        }

        function edit(key, value) {
            var e = Object.assign({}, ed)
            e[key] = value
            ed = e
        }

        function baseIpv4() {
            return ed.ipv4 || Object.assign({ method: "manual" }, cfg4)
        }

        function baseIpv6() {
            if (ed.ipv6)
                return ed.ipv6
            var a = prof ? prof.ipv6 : ({ addresses: [], gateway: "" })
            return { method: "manual", address: (a.addresses && a.addresses[0]) || "", gateway: a.gateway || "" }
        }

        function val(key, dflt) {
            return ed[key] !== undefined ? ed[key] : dflt
        }

        function maskToPrefix(m) {
            m = String(m || "").trim()
            if (/^\d{1,2}$/.test(m)) return parseInt(m)
            var p = m.split(".")
            if (p.length !== 4) return -1
            var bits = 0
            var seenZero = false
            for (var i = 0; i < 4; i++) {
                var n = parseInt(p[i])
                if (isNaN(n) || n < 0 || n > 255) return -1
                for (var b = 7; b >= 0; b--) {
                    if (n & (1 << b)) {
                        if (seenZero) return -1
                        bits++
                    } else {
                        seenZero = true
                    }
                }
            }
            return bits
        }

        function changes() {
            var c = []
            if (!prof) return c
            if (ed.autoconnect !== undefined && ed.autoconnect !== prof.autoconnect) c.push(["autoconnect", ed.autoconnect ? "on" : "off"])
            if (ed.metered !== undefined && ed.metered !== (prof.metered === "yes")) c.push(["metered", ed.metered ? "yes" : "auto"])
            if (ed.mac !== undefined && ed.mac !== prof.mac) c.push(["mac", ed.mac])
            if (ed.ipv4 !== undefined) {
                var a = ed.ipv4
                if (a.method === "manual") c.push(["ipv4", "manual", a.address + "/" + maskToPrefix(a.mask), a.gateway || ""])
                else c.push(["ipv4", a.method === "disabled" ? "off" : "auto"])
            }
            if (ed.ipv6 !== undefined) {
                var b = ed.ipv6
                if (b.method === "manual") c.push(["ipv6", "manual", b.address, b.gateway || ""])
                else c.push(["ipv6", b.method === "disabled" || b.method === "ignore" ? "off" : b.method === "link-local" ? "link-local" : "auto"])
            }
            if (ed.dns !== undefined) {
                var list = ed.dns.split(/[\s,]+/).filter(function (x) { return x !== "" })
                c.push(list.length ? ["dns"].concat(list) : ["dns", "auto"])
            }
            if (ed.dot !== undefined && ed.dot !== prof.dot) c.push(["dot", ed.dot])
            return c
        }

        function valid() {
            if (ed.ipv4 !== undefined && ed.ipv4.method === "manual") {
                if (!/^(\d{1,3}\.){3}\d{1,3}$/.test(ed.ipv4.address || "") || maskToPrefix(ed.ipv4.mask) < 0) return false
                if ((ed.ipv4.gateway || "") !== "" && !/^(\d{1,3}\.){3}\d{1,3}$/.test(ed.ipv4.gateway)) return false
            }
            if (ed.ipv6 !== undefined && ed.ipv6.method === "manual" && !/^[0-9A-Fa-f:]+\/\d{1,3}$/.test(ed.ipv6.address || "")) return false
            if (ed.dns !== undefined && ed.dns.trim() !== "" && !ed.dns.split(/[\s,]+/).filter(function (x) { return x !== "" }).every(function (x) { return /^(\d{1,3}\.){3}\d{1,3}$/.test(x) || /^[0-9A-Fa-f:]+$/.test(x) })) return false
            return true
        }

        function apply() {
            var c = changes()
            if (c.length === 0 || !prof) {
                close()
                return
            }
            error = ""
            page.busyKey = "apply"
            ex.run("kwick-network apply " + page.quote(prof.uuid) + " " + page.quote(JSON.stringify(c)) + " 2>&1", function (out, code) {
                page.busyKey = ""
                if (code !== 0) {
                    details.error = page.lastLine(out) || "Could not save the changes"
                } else {
                    details.close()
                }
                page.load()
            })
        }

        leading: [
            Btn {
                visible: details.isWifi
                text: "Forget This Network…"
                danger: true
                onClicked: { forgetSheet.net = details.prof; forgetSheet.open() }
            },
            Btn {
                visible: !details.isWifi && details.prof !== null && details.active && details.dev && details.dev.state === "connected"
                text: "Renew DHCP Lease"
                onClicked: page.act("renew", "kwick-network up " + page.quote(details.prof.uuid))
            }
        ]
        buttons: [
            Btn { text: "Cancel"; onClicked: details.close() },
            Btn { text: "OK"; primary: true; enabled: details.valid() && page.busyKey !== "apply"; onClicked: details.apply() }
        ]

        Text {
            visible: details.error !== ""
            Layout.fillWidth: true
            text: details.error
            color: Theme.bad
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }

        ColumnLayout {
            visible: details.tab === "general"
            Layout.fillWidth: true
            spacing: 12

            RowLayout {
                visible: details.cur !== null
                Layout.fillWidth: true
                spacing: 10
                SignalBars { Layout.preferredWidth: 22; Layout.preferredHeight: 17; level: details.cur ? details.cur.bars : 0 }
                Text { Layout.fillWidth: true; text: details.cur ? "Signal " + details.cur.signal + "%" + (details.cur.rate ? " · " + details.cur.rate : "") : ""; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
            }

            ColumnLayout {
                visible: details.active
                Layout.fillWidth: true
                spacing: 6
                InfoRow { label: "IP address"; value: details.dev ? details.dev.address : "" }
                InfoRow { label: "Subnet mask"; value: details.dev ? details.dev.mask : "" }
                InfoRow { label: "Router"; value: details.dev ? details.dev.gateway : "" }
                InfoRow { label: "DNS servers"; value: details.dev ? (details.dev.dns || []).concat(details.dev.dns6 || []).join("\n") : "" }
                InfoRow { label: "IPv6 address"; value: details.dev ? (details.dev.ip6 || []).filter(function (a) { return !/^fe80/i.test(a) }).join("\n") : "" }
                InfoRow { label: "Band"; value: details.cur && details.cur.band ? details.cur.band + (details.cur.channel ? " · Channel " + details.cur.channel : "") : "" }
                InfoRow { label: "Access point"; value: details.cur ? details.cur.bssid : ""; mono: true }
            }

            Rectangle { visible: details.active && details.prof !== null; Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }

            PanelToggle {
                visible: details.prof !== null
                title: page.autoJoinLabel
                subtitle: details.isWifi ? "Join this network when it is in range" : "Connect when the cable is plugged in"
                checked: details.prof ? details.val("autoconnect", details.prof.autoconnect) : false
                onToggled: v => details.edit("autoconnect", v)
            }
            PanelToggle {
                visible: details.prof !== null
                title: page.meteredLabel
                subtitle: page.meteredSub
                checked: details.prof ? details.val("metered", details.prof.metered === "yes") : false
                onToggled: v => details.edit("metered", v)
            }
            RowLayout {
                visible: details.isWifi
                Layout.fillWidth: true
                spacing: 12
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Text { text: page.privateLabel; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
                    Text { Layout.fillWidth: true; text: "Makes it harder to track this computer across networks"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
                }
                Pick {
                    menuWidth: 320
                    current: details.prof ? details.val("mac", details.prof.mac === "fixed" ? "permanent" : details.prof.mac) : "default"
                    options: page.macOptions
                    onPicked: id => details.edit("mac", id)
                }
            }
            RowLayout {
                visible: details.isWifi && details.prof && details.prof.security_kind !== "open" && details.prof.security_kind !== "owe" && details.prof.security_kind !== "eap"
                Layout.fillWidth: true
                spacing: 12
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Text { text: "Password"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
                    Text {
                        Layout.fillWidth: true
                        text: details.showPassword ? (details.password || "Not stored on this computer") : "••••••••••"
                        color: Theme.sub
                        font.family: details.showPassword ? Theme.mono : Theme.sans
                        font.pixelSize: 12
                        elide: Text.ElideRight
                    }
                }
                Btn {
                    text: details.showPassword ? "Hide" : "Show"
                    onClicked: {
                        if (details.showPassword) {
                            details.showPassword = false
                            details.password = ""
                            return
                        }
                        ex.run("kwick-network password " + page.quote(details.uuid) + " 2>&1", function (out, code) {
                            if (code === 0) {
                                details.password = out.replace(/\r?\n$/, "")
                                details.showPassword = true
                            } else {
                                details.error = page.lastLine(out)
                            }
                        })
                    }
                }
                Btn { text: "Share…"; onClicked: sharePanel.openFor(details.uuid) }
            }
            RowLayout {
                visible: details.isWifi && details.prof && details.prof.security_kind === "eap"
                Layout.fillWidth: true
                Text { Layout.fillWidth: true; text: "Signs in as " + (details.prof ? details.prof.identity || "—" : "") + " with " + (details.prof ? (details.prof.eap || []).join(", ").toUpperCase() : ""); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
            }
        }

        ColumnLayout {
            visible: details.tab === "tcpip"
            Layout.fillWidth: true
            spacing: 10
            FormRow {
                label: "Configure IPv4"
                Pick {
                    current: details.ip4.method === "disabled" ? "disabled" : details.ip4.method === "manual" ? "manual" : "auto"
                    options: [{ id: "auto", label: "Using DHCP" }, { id: "manual", label: "Manually" }, { id: "disabled", label: "Off" }]
                    onPicked: id => {
                        var c = details.cfg4
                        details.edit("ipv4", { method: id, address: c.address, mask: c.mask || "255.255.255.0", gateway: c.gateway })
                    }
                }
                Item { Layout.fillWidth: true }
            }
            FormRow {
                label: "IPv4 address"
                Field {
                    readOnly: details.ip4.method !== "manual"
                    text: details.ed.ipv4 !== undefined ? details.ed.ipv4.address || "" : details.cfg4.address
                    placeholder: "192.168.1.20"
                    mono: true
                    onEdited: details.edit("ipv4", Object.assign({}, details.baseIpv4(), { address: text.trim() }))
                }
            }
            FormRow {
                label: "Subnet mask"
                Field {
                    readOnly: details.ip4.method !== "manual"
                    text: details.ed.ipv4 !== undefined ? (/^\d+$/.test(details.ed.ipv4.mask) ? page.prefixMask(details.ed.ipv4.mask) : details.ed.ipv4.mask) : details.cfg4.mask
                    placeholder: "255.255.255.0"
                    mono: true
                    onEdited: details.edit("ipv4", Object.assign({}, details.baseIpv4(), { mask: text.trim() }))
                }
            }
            FormRow {
                label: "Router"
                Field {
                    readOnly: details.ip4.method !== "manual"
                    text: details.ed.ipv4 !== undefined ? details.ed.ipv4.gateway || "" : details.cfg4.gateway
                    placeholder: "192.168.1.1"
                    mono: true
                    onEdited: details.edit("ipv4", Object.assign({}, details.baseIpv4(), { gateway: text.trim() }))
                }
            }
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }
            FormRow {
                label: "Configure IPv6"
                Pick {
                    current: details.ip6.method === "disabled" || details.ip6.method === "ignore" ? "disabled" : details.ip6.method === "manual" ? "manual" : details.ip6.method === "link-local" ? "link-local" : "auto"
                    options: [{ id: "auto", label: "Automatically" }, { id: "manual", label: "Manually" }, { id: "link-local", label: "Link-local only" }, { id: "disabled", label: "Off" }]
                    onPicked: id => {
                        var a = details.prof.ipv6
                        details.edit("ipv6", { method: id, address: a.addresses[0] || "", gateway: a.gateway || "" })
                    }
                }
                Item { Layout.fillWidth: true }
            }
            FormRow {
                label: "IPv6 address"
                visible: details.ip6.method === "manual" || (details.dev && (details.dev.ip6 || []).length > 0)
                Field {
                    readOnly: details.ip6.method !== "manual"
                    text: details.ed.ipv6 !== undefined ? details.ed.ipv6.address || "" : details.prof && details.prof.ipv6.method === "manual" ? details.prof.ipv6.addresses[0] || "" : details.dev ? (details.dev.ip6 || []).filter(function (a) { return !/^fe80/i.test(a) })[0] || (details.dev.ip6 || [])[0] || "" : ""
                    placeholder: "2001:db8::20/64"
                    mono: true
                    onEdited: details.edit("ipv6", Object.assign({}, details.baseIpv6(), { address: text.trim() }))
                }
            }
            FormRow {
                label: "IPv6 router"
                visible: details.ip6.method === "manual" || (details.dev && details.dev.gateway6 !== "")
                Field {
                    readOnly: details.ip6.method !== "manual"
                    text: details.ed.ipv6 !== undefined ? details.ed.ipv6.gateway || "" : details.prof && details.prof.ipv6.method === "manual" ? details.prof.ipv6.gateway : details.dev ? details.dev.gateway6 : ""
                    placeholder: "fe80::1"
                    mono: true
                    onEdited: details.edit("ipv6", Object.assign({}, details.baseIpv6(), { gateway: text.trim() }))
                }
            }
        }

        ColumnLayout {
            visible: details.tab === "dns"
            Layout.fillWidth: true
            spacing: 10
            PanelToggle {
                title: "Automatic DNS"
                subtitle: "Use the DNS servers the network hands out"
                checked: details.ed.dns !== undefined ? details.ed.dns.trim() === "" : details.prof ? !(details.prof.ipv4.ignore_auto_dns || details.prof.ipv4.dns.length > 0 || details.prof.ipv6.ignore_auto_dns || details.prof.ipv6.dns.length > 0) : true
                onToggled: v => details.edit("dns", v ? "" : (details.prof && (details.prof.ipv4.dns.length > 0 || details.prof.ipv6.dns.length > 0) ? details.prof.ipv4.dns.concat(details.prof.ipv6.dns).join(", ") : "1.1.1.1, 1.0.0.1"))
            }
            Field {
                id: dnsField
                visible: details.ed.dns !== undefined ? details.ed.dns.trim() !== "" : details.prof ? details.prof.ipv4.dns.length > 0 || details.prof.ipv6.dns.length > 0 : false
                mono: true
                placeholder: "1.1.1.1, 9.9.9.9"
                text: details.ed.dns !== undefined ? details.ed.dns : details.prof ? details.prof.ipv4.dns.concat(details.prof.ipv6.dns).join(", ") : ""
                onEdited: details.edit("dns", text)
            }
            Flow {
                visible: dnsField.visible
                Layout.fillWidth: true
                spacing: 6
                Text { height: Touch.hit(30); verticalAlignment: Text.AlignVCenter; text: "Quick picks:"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                Repeater {
                    model: [{ n: "Cloudflare", v: "1.1.1.1, 1.0.0.1" }, { n: "Quad9", v: "9.9.9.9, 149.112.112.112" }, { n: "Google", v: "8.8.8.8, 8.8.4.4" }, { n: "Mullvad", v: "194.242.2.2" }]
                    delegate: Btn { required property var modelData; text: modelData.n; onClicked: details.edit("dns", modelData.v) }
                }
            }
            InfoRow { label: "In use now"; value: details.dev ? (details.dev.dns || []).concat(details.dev.dns6 || []).join("\n") : ""; labelWidth: 100 }
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Text { text: "Encrypted DNS (DNS over TLS)"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
                    Text {
                        Layout.fillWidth: true
                        text: (page.st.dns || {}).resolved ? "Ask the DNS servers above to encrypt lookups" : "Needs systemd-resolved, which this system does not run. Lookups go to the servers above unencrypted."
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 12
                        wrapMode: Text.WordWrap
                    }
                }
                Pick {
                    visible: (page.st.dns || {}).resolved === true
                    current: details.prof ? details.val("dot", { "-1": "default", "no": "off", "yes": "on", "opportunistic": "opportunistic" }[details.prof.dot] || "default") : "default"
                    options: [{ id: "default", label: "System default" }, { id: "opportunistic", label: "When available" }, { id: "on", label: "Always" }, { id: "off", label: "Off" }]
                    onPicked: id => details.edit("dot", id)
                }
            }
        }

        ColumnLayout {
            visible: details.tab === "hardware"
            Layout.fillWidth: true
            spacing: 6
            InfoRow { label: "Interface"; value: details.dev ? details.dev.device : "" }
            InfoRow { label: "MAC address"; value: details.dev ? details.dev.hwaddr : ""; mono: true }
            InfoRow { label: "Link speed"; value: details.dev ? page.speedText(details.dev.speed) : "" }
            InfoRow { label: "MTU"; value: details.dev && details.dev.mtu ? String(details.dev.mtu) : "" }
            InfoRow { label: "Hardware"; value: details.dev ? [details.dev.vendor, details.dev.product].filter(function (x) { return x }).join(" ") : "" }
            InfoRow { label: "Driver"; value: details.dev ? details.dev.driver : "" }
            InfoRow { label: "Received"; value: details.dev ? page.bytes(details.dev.rx) + " since startup" : "" }
            InfoRow { label: "Sent"; value: details.dev ? page.bytes(details.dev.tx) + " since startup" : "" }
        }
    }

    function prefixMask(p) {
        var n = parseInt(p)
        if (isNaN(n) || n < 0 || n > 32) return ""
        var out = []
        for (var i = 0; i < 4; i++) {
            var b = Math.max(0, Math.min(8, n - i * 8))
            out.push(256 - Math.pow(2, 8 - b))
        }
        return out.join(".")
    }

    Panel {
        id: sharePanel
        property var data: ({})
        property string error: ""
        panelWidth: 420
        title: "Share “" + (data.ssid || "") + "”"
        subtitle: "Scan with a phone or tablet camera to join"
        glyph: "wifi"

        function openFor(u) {
            data = {}
            error = ""
            open()
            ex.run("kwick-network share " + page.quote(u) + " 2>&1", function (out, code) {
                if (code === 0) {
                    try { sharePanel.data = JSON.parse(out) } catch (e) { sharePanel.error = "Could not make a code" }
                } else {
                    sharePanel.error = page.lastLine(out)
                }
            })
        }

        buttons: [Btn { text: "Done"; primary: true; onClicked: sharePanel.close() }]

        QrCode {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 200
            Layout.preferredHeight: 200
            visible: (sharePanel.data.rows || []).length > 0
            rows: sharePanel.data.rows || []
        }
        Spinner { visible: !sharePanel.data.rows && sharePanel.error === ""; Layout.alignment: Qt.AlignHCenter; Layout.preferredWidth: 20; Layout.preferredHeight: 20 }
        Text { visible: sharePanel.error !== ""; Layout.fillWidth: true; text: sharePanel.error; color: Theme.bad; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap; horizontalAlignment: Text.AlignHCenter }
        InfoRow { label: "Network"; value: sharePanel.data.ssid || ""; labelWidth: 110 }
        InfoRow { label: "Password"; value: sharePanel.data.password || ""; mono: true; labelWidth: 110 }
        InfoRow { label: "Security"; value: sharePanel.data.security || ""; labelWidth: 110 }
    }

    Panel {
        id: joinPanel
        property var net: null
        property string error: ""
        property string security: "psk"
        property string eap: "peap"
        property string phase2: "mschapv2"
        property string caCert: ""
        readonly property bool hidden: net === null
        readonly property bool enterprise: security === "eap"
        readonly property string ssid: hidden ? ssidField.text : net.ssid
        readonly property bool joining: page.busyKey === "joinpanel"
        panelWidth: 480
        title: hidden ? "Find and join a Wi-Fi network" : "Join “" + net.ssid + "”"
        subtitle: hidden ? "Enter the name and security of a hidden network" : enterprise ? "This network needs a user name and password" : "The Wi-Fi network needs a " + (net.security || "WPA2") + " password"
        glyph: "wifi"
        busy: joining

        function openFor(n) {
            net = n
            error = ""
            security = n ? (n.security_kind === "owe" ? "owe" : n.security_kind) : "psk"
            eap = "peap"
            phase2 = "mschapv2"
            caCert = ""
            pwField.text = ""
            userField.text = ""
            anonField.text = ""
            ssidField.text = ""
            pwField.reveal = false
            open()
            Qt.callLater(function () { if (joinPanel.hidden) ssidField.focusField(); else if (joinPanel.enterprise) userField.focusField(); else pwField.focusField() })
        }

        readonly property bool ready: {
            if (ssid.trim() === "" || joining) return false
            if (security === "psk") return (pwField.text.length >= 8 && pwField.text.length <= 63) || /^[0-9A-Fa-f]{64}$/.test(pwField.text)
            if (security === "sae") return pwField.text.length >= 1
            if (security === "wep") return [5, 10, 13, 26].indexOf(pwField.text.length) >= 0
            if (security === "eap") return userField.text.trim() !== "" && (eap === "tls" || pwField.text.length > 0)
            return true
        }

        function join() {
            if (!ready) return
            error = ""
            var cmd = "kwick-network join --ssid " + page.quote(ssid) + " --security " + security
            if (hidden) cmd += " --hidden"
            if (security === "eap") {
                cmd += " --eap " + eap + " --phase2 " + phase2 + " --identity " + page.quote(userField.text.trim())
                if (anonField.text.trim() !== "") cmd += " --anonymous " + page.quote(anonField.text.trim())
                if (caCert !== "") cmd += " --ca-cert " + page.quote(caCert)
            }
            if (security !== "open" && security !== "owe" && pwField.text.length > 0)
                cmd += " --secret-file " + page.quote(page.stash(pwField.text))
            page.busyKey = "joinpanel"
            ex.run(cmd + " 2>&1", function (out, code) {
                page.busyKey = ""
                page.forgetSecret()
                if (code === 0) {
                    joinPanel.close()
                } else {
                    joinPanel.error = page.lastLine(out) || "Could not join the network"
                    pwField.focusField()
                    page.checkWifi()
                }
                page.load()
            })
        }

        buttons: [
            Btn { text: "Cancel"; onClicked: joinPanel.close() },
            Btn { text: joinPanel.joining ? "Joining…" : "Join"; primary: true; enabled: joinPanel.ready; onClicked: joinPanel.join() }
        ]

        FormRow {
            visible: joinPanel.hidden
            label: "Network name"
            Field { id: ssidField; placeholder: "Network name"; maximumLength: 32; onAccepted: joinPanel.join() }
        }
        FormRow {
            visible: joinPanel.hidden
            label: "Security"
            Pick {
                menuWidth: 280
                current: joinPanel.security
                options: [
                    { id: "open", label: "None" },
                    { id: "owe", label: "Enhanced Open" },
                    { id: "psk", label: "WPA2/WPA3 Personal" },
                    { id: "sae", label: "WPA3 Personal" },
                    { id: "eap", label: "WPA2/WPA3 Enterprise" },
                    { id: "wep", label: "WEP" }
                ]
                onPicked: id => joinPanel.security = id
            }
            Item { Layout.fillWidth: true }
        }
        FormRow {
            visible: joinPanel.enterprise
            label: "Method"
            Pick {
                current: joinPanel.eap
                options: [{ id: "peap", label: "PEAP" }, { id: "ttls", label: "TTLS" }, { id: "pwd", label: "PWD" }]
                onPicked: id => joinPanel.eap = id
            }
            Item { Layout.fillWidth: true }
        }
        FormRow {
            visible: joinPanel.enterprise && joinPanel.eap !== "pwd"
            label: "Inner sign-in"
            Pick {
                current: joinPanel.phase2
                options: [{ id: "mschapv2", label: "MSCHAPv2" }, { id: "pap", label: "PAP" }, { id: "gtc", label: "GTC" }, { id: "md5", label: "MD5" }]
                onPicked: id => joinPanel.phase2 = id
            }
            Item { Layout.fillWidth: true }
        }
        FormRow {
            visible: joinPanel.enterprise
            label: "User name"
            Field { id: userField; placeholder: "name@example.org"; onAccepted: pwField.focusField() }
        }
        FormRow {
            visible: joinPanel.security !== "open" && joinPanel.security !== "owe"
            label: "Password"
            Field { id: pwField; password: true; maximumLength: 128; error: joinPanel.error !== ""; onAccepted: joinPanel.join() }
        }
        FormRow {
            visible: joinPanel.enterprise
            label: "Anonymous identity"
            Field { id: anonField; placeholder: "Optional" }
        }
        FormRow {
            visible: joinPanel.enterprise
            label: "CA certificate"
            Text { Layout.fillWidth: true; text: joinPanel.caCert !== "" ? joinPanel.caCert.replace(/.*\//, "") : "Do not validate"; color: joinPanel.caCert !== "" ? Theme.text : Theme.sub; font.family: Theme.sans; font.pixelSize: 13; elide: Text.ElideMiddle }
            Btn {
                text: joinPanel.caCert !== "" ? "Clear" : "Choose…"
                onClicked: {
                    if (joinPanel.caCert !== "") {
                        joinPanel.caCert = ""
                        return
                    }
                    Sys.run("zenity --file-selection --title='Choose a CA Certificate' --file-filter='Certificates | *.pem *.crt *.cer *.der' 2>/dev/null", function (out, code) {
                        if (code === 0 && out.trim() !== "") joinPanel.caCert = out.trim()
                    })
                }
            }
        }
        Text {
            visible: joinPanel.error !== ""
            Layout.fillWidth: true
            Layout.leftMargin: joinPanel.width < 440 ? 0 : 152
            text: joinPanel.error
            color: Theme.bad
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        Text {
            visible: joinPanel.security === "wep"
            Layout.fillWidth: true
            Layout.leftMargin: joinPanel.width < 440 ? 0 : 152
            text: "WEP is not secure. Others nearby can read what you send."
            color: Theme.warn
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }

    Panel {
        id: hotspotPanel
        property string band: "auto"
        property string error: ""
        panelWidth: 460
        title: page.hotspotLabel
        subtitle: "Name and password other devices use to join"
        glyph: "hotspot"
        glyphColor: "#30d158"
        busy: page.busyKey === "hotspotcfg"

        function openPanel() {
            error = ""
            hsName.text = page.hotspotInfo.ssid || page.hotspot.ssid || ""
            hsPass.text = page.hotspotInfo.password || ""
            hsPass.reveal = false
            band = page.hotspotInfo.band || page.hotspot.band || "auto"
            open()
            ex.run("kwick-network hotspot status 2>/dev/null", function (out) {
                try { page.hotspotInfo = JSON.parse(out) } catch (e) { return }
                if (!hsName.input.activeFocus) hsName.text = page.hotspotInfo.ssid || ""
                if (!hsPass.input.activeFocus && hsPass.text === "") hsPass.text = page.hotspotInfo.password || ""
                hotspotPanel.band = page.hotspotInfo.band || "auto"
            })
        }

        buttons: [
            Btn { text: "Cancel"; onClicked: hotspotPanel.close() },
            Btn {
                text: "Save"
                primary: true
                enabled: hsName.text.trim() !== "" && hsPass.text.length >= 8 && hsPass.text.length <= 63 && page.busyKey !== "hotspotcfg"
                onClicked: {
                    hotspotPanel.error = ""
                    page.busyKey = "hotspotcfg"
                    ex.run("kwick-network hotspot configure --ssid " + page.quote(hsName.text.trim()) + " --band " + hotspotPanel.band + " --secret-file " + page.quote(page.stash(hsPass.text)) + " 2>&1", function (out, code) {
                        page.busyKey = ""
                        page.forgetSecret()
                        if (code === 0) hotspotPanel.close()
                        else hotspotPanel.error = page.lastLine(out)
                        page.load()
                        page.loadHotspot()
                    })
                }
            }
        ]

        FormRow { label: "Network name"; Field { id: hsName; maximumLength: 32 } }
        FormRow { label: "Password"; Field { id: hsPass; password: true; mono: hsPass.reveal; maximumLength: 63 } }
        FormRow {
            label: "Band"
            Seg {
                current: hotspotPanel.band
                options: [{ id: "auto", label: "Automatic" }, { id: "2.4", label: "2.4 GHz" }, { id: "5", label: "5 GHz" }]
                onPicked: id => hotspotPanel.band = id
            }
            Item { Layout.fillWidth: true }
        }
        Text {
            Layout.fillWidth: true
            Layout.leftMargin: hotspotPanel.width < 440 ? 0 : 152
            text: hotspotPanel.error !== "" ? hotspotPanel.error : "2.4 GHz reaches farther and works with older devices; 5 GHz is faster nearby."
            color: hotspotPanel.error !== "" ? Theme.bad : Theme.sub
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
    }
}
