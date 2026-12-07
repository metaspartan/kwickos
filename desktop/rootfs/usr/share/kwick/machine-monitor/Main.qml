import QtQuick
import QtCore
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ApplicationWindow {
    id: win
    visible: false
    width: Look.win ? 1080 : 1000
    height: Look.win ? 720 : 680
    minimumWidth: 320
    minimumHeight: 420
    title: "Machine Monitor"
    color: Look.window
    font.family: Look.sans

    readonly property bool compact: width < 680
    readonly property bool efficient: typeof Platform !== "undefined" && Platform.efficient === true
    readonly property real kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)

    property string macTab: Mon.prefs.macTab
    property string winPage: Mon.prefs.winPage
    property string perfItem: Mon.prefs.perfItem
    property string gnuPage: Mon.prefs.gnuPage
    property string filter: Mon.prefs.filter !== "" ? Mon.prefs.filter : Look.win ? "grouped" : "all"
    property bool railOpen: false
    readonly property bool railOver: width < 900
    onRailOverChanged: if (railOver) railOpen = false
    property string query: ""

    readonly property int availW: Screen.desktopAvailableWidth
    readonly property int availH: Screen.desktopAvailableHeight
    readonly property bool mobileFrame: Touch.tablet
    readonly property string screenKey: availW + "x" + availH
    property bool sized: false
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (!visible)
            return
        if (mobileFrame)
            showMaximized()
        else
            showNormal()
    }
    Settings {
        id: winMem
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/machine-monitor.conf"
        category: "window"
    }
    function fitWindow() {
        var aw = availW, ah = availH
        if (aw <= 0 || ah <= 0) return false
        var w = Number(winMem.value(screenKey + "/width", 0))
        var h = Number(winMem.value(screenKey + "/height", 0))
        var m = String(winMem.value(screenKey + "/maximized", "false")) === "true"
        if (w >= minimumWidth && h >= minimumHeight && w <= aw && h <= ah) {
            width = w
            height = h
            return m
        }
        var dw = width, dh = height
        width = Math.max(minimumWidth, Math.min(dw, aw - 40))
        height = Math.max(minimumHeight, Math.min(dh, ah - 40))
        return m || dw > aw * 0.9 || dh > ah * 0.9
    }
    function rememberSize() {
        if (visibility === Window.Maximized || visibility === Window.FullScreen) {
            winMem.setValue(screenKey + "/maximized", true)
            return
        }
        if (visibility !== Window.Windowed) return
        winMem.setValue(screenKey + "/maximized", false)
        winMem.setValue(screenKey + "/width", width)
        winMem.setValue(screenKey + "/height", height)
    }
    Timer { id: memTimer; interval: 400; onTriggered: win.rememberSize() }
    onWidthChanged: {
        if (sized)
            memTimer.restart()
        Mon.scrolled()
    }
    onHeightChanged: {
        if (sized)
            memTimer.restart()
        Mon.scrolled()
    }
    function syncHidden() {
        Mon.hidden = win.visibility === Window.Minimized || win.visibility === Window.Hidden || !win.active
    }
    onVisibilityChanged: {
        if (sized)
            memTimer.restart()
        syncHidden()
    }
    onActiveChanged: {
        syncHidden()
        if (win.active)
            win.syncView()
    }

    readonly property var macTabs: [
        { id: "cpu", label: "CPU" }, { id: "memory", label: "Memory" }, { id: "energy", label: "Energy" },
        { id: "disk", label: "Disk" }, { id: "network", label: "Network" }, { id: "gpu", label: "GPU" }
    ]
    readonly property var filters: [
        { id: "all", label: "All Processes" }, { id: "grouped", label: "Apps and Background Processes" }, { id: "mine", label: "My Processes" },
        { id: "system", label: "System Processes" }, { id: "other", label: "Other User Processes" }, { id: "active", label: "Active Processes" },
        { id: "apps", label: "App Processes" }, { id: "gpu", label: "GPU Processes" }
    ]
    readonly property string filterLabel: {
        for (const f of filters)
            if (f.id === filter) return f.label
        return ""
    }

    function setFilter(f) {
        Mon.prefs.filter = f
        filter = f
    }

    function optionsMenu(withFilters) {
        let items = []
        if (withFilters) {
            items.push({ header: true, label: "View" })
            for (const f of filters)
                items.push({ id: "f:" + f.id, label: f.label, checked: filter === f.id })
            items.push({ separator: true })
        }
        items.push({ header: true, label: "Style" })
        for (const st of [{ id: "", label: "Automatic" }, { id: "macos", label: "Cupertino" }, { id: "windows", label: "Redmond" }, { id: "linux", label: "Helsinki" }])
            items.push({ id: "s:" + st.id, label: st.label, checked: (Mon.prefs.style || "") === st.id })
        items.push({ separator: true })
        items.push({ header: true, label: "Update Frequency" })
        for (const v of [0.5, 1, 2, 5])
            items.push({ id: "i:" + v, label: v === 0.5 ? "Very often (0.5 s)" : v === 1 ? "Often (1 s)" : v === 2 ? "Normally (2 s)" : "Less often (5 s)", checked: Math.abs(Mon.interval - v) < 0.01 })
        return items
    }

    function pickOption(id) {
        if (id.indexOf("f:") === 0)
            setFilter(id.slice(2))
        else if (id.indexOf("i:") === 0)
            Mon.prefs.interval = Number(id.slice(2))
        else if (id.indexOf("s:") === 0) {
            Mon.prefs.style = id.slice(2)
            Look.style = Mon.prefs.style
        }
    }

    function syncView() {
        let v
        if (Look.mac) {
            v = { procs: macTab !== "network", gpu: macTab === "gpu", gpuprocs: macTab === "gpu", io: macTab === "disk", battery: macTab === "energy" }
        } else if (Look.win) {
            v = { procs: winPage !== "performance", gpu: winPage === "performance" || winPage === "processes", gpuprocs: winPage === "processes", io: winPage === "processes", battery: winPage === "performance" && perfItem === "battery" }
        } else {
            v = { procs: gnuPage === "processes", gpu: gnuPage === "resources", gpuprocs: false, io: gnuPage === "processes", battery: gnuPage === "resources" }
        }
        Mon.setView(v)
    }

    onMacTabChanged: {
        Mon.prefs.macTab = macTab
        macTable.sortKey = macTab === "memory" ? "mem" : macTab === "energy" ? "energy" : macTab === "disk" ? "wtot" : macTab === "gpu" ? "gpu" : "cpu"
        macTable.sortDesc = true
        syncView()
    }
    onWinPageChanged: { Mon.prefs.winPage = winPage; syncView() }
    onPerfItemChanged: { Mon.prefs.perfItem = perfItem; syncView() }
    onGnuPageChanged: { Mon.prefs.gnuPage = gnuPage; syncView() }
    Connections {
        target: Look
        function onLayoutChanged() { win.syncView() }
    }
    Component.onCompleted: {
        Look.style = Mon.prefs.style || ""
        syncView()
        var maxed = fitWindow()
        if (maxed || Touch.tablet)
            showMaximized()
        else
            visible = true
        sized = true
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onActivated(page) {
            win.show()
            win.raise()
            Platform.activate(win)
        }
    }

    function endSelected(force) {
        const t = activeTable() ? activeTable().target(activeTable().selectedRow) : null
        if (t)
            endDlg.ask(t, force)
    }

    function activeTable() {
        if (Look.mac)
            return macTable.visible ? macTable : null
        if (Look.win)
            return winPage === "processes" ? winTable : winPage === "details" ? detailsTable : null
        return gnuPage === "processes" ? gnuTable : null
    }

    Shortcut { sequences: [StandardKey.Find]; onActivated: { if (Look.mac) macSearch.input.forceActiveFocus(); else if (Look.win) winSearch.input.forceActiveFocus(); else { gnuSearchBar.shown = true; gnuSearch.input.forceActiveFocus() } } }
    Shortcut { sequences: [StandardKey.Quit]; onActivated: Qt.quit() }
    Shortcut { sequences: ["Ctrl+1"]; enabled: Look.mac; onActivated: win.macTab = "cpu" }
    Shortcut { sequences: ["Ctrl+2"]; enabled: Look.mac; onActivated: win.macTab = "memory" }
    Shortcut { sequences: ["Ctrl+3"]; enabled: Look.mac; onActivated: win.macTab = "energy" }
    Shortcut { sequences: ["Ctrl+4"]; enabled: Look.mac; onActivated: win.macTab = "disk" }
    Shortcut { sequences: ["Ctrl+5"]; enabled: Look.mac; onActivated: win.macTab = "network" }
    Shortcut { sequences: ["Ctrl+6"]; enabled: Look.mac; onActivated: win.macTab = "gpu" }
    Shortcut { sequences: ["Ctrl+Alt+Q"]; onActivated: win.endSelected(true) }

    function energyWord(e) {
        return e < 1 ? "Very low" : e < 10 ? "Low" : e < 40 ? "Moderate" : e < 90 ? "High" : "Very high"
    }

    function cpuText(r) {
        return Look.win ? (r.cpu / Math.max(1, Mon.info.cpu.logical)).toFixed(1) + "%" : r.cpu.toFixed(1)
    }

    readonly property var macColumns: ({
        cpu: [{ key: "name", title: "Process Name", w: -1 }, { key: "cpu", title: "% CPU", w: 74, align: "right", fmt: r => r.cpu.toFixed(1) },
              { key: "ctime", title: "CPU Time", w: 84, align: "right", fmt: r => Mon.cpuTime(r.ctime) },
              { key: "threads", title: "Threads", w: 70, align: "right", fmt: r => String(r.threads) },
              { key: "pid", title: "PID", w: 70, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
              { key: "user", title: "User", w: 110, fmt: r => r.user }],
        memory: [{ key: "name", title: "Process Name", w: -1 }, { key: "mem", title: "Memory", w: 96, align: "right", fmt: r => Mon.bytes(r.mem, 1) },
                 { key: "threads", title: "Threads", w: 70, align: "right", fmt: r => String(r.threads) },
                 { key: "cpu", title: "% CPU", w: 70, align: "right", fmt: r => r.cpu.toFixed(1) },
                 { key: "pid", title: "PID", w: 70, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
                 { key: "user", title: "User", w: 110, fmt: r => r.user }],
        energy: [{ key: "name", title: "App Name", w: -1 }, { key: "energy", title: "Energy Impact", w: 108, align: "right", fmt: r => r.energy.toFixed(1) },
                 { key: "eavg", title: "Avg Energy Impact", w: 130, align: "right", fmt: r => r.eavg.toFixed(2) },
                 { key: "cpu", title: "% CPU", w: 70, align: "right", fmt: r => r.cpu.toFixed(1) },
                 { key: "gpu", title: "% GPU", w: 70, align: "right", fmt: r => r.gpu.toFixed(1) },
                 { key: "pid", title: "PID", w: 70, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
                 { key: "user", title: "User", w: 110, fmt: r => r.user }],
        disk: [{ key: "name", title: "Process Name", w: -1 }, { key: "wtot", title: "Bytes Written", w: 110, align: "right", fmt: r => Mon.bytes(r.wtot, 1) },
               { key: "rtot", title: "Bytes Read", w: 104, align: "right", fmt: r => Mon.bytes(r.rtot, 1) },
               { key: "wrate", title: "Written/s", w: 96, align: "right", fmt: r => Mon.bytes(r.wrate, 1) },
               { key: "rrate", title: "Read/s", w: 96, align: "right", fmt: r => Mon.bytes(r.rrate, 1) },
               { key: "pid", title: "PID", w: 70, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
               { key: "user", title: "User", w: 110, fmt: r => r.user }],
        gpu: [{ key: "name", title: "Process Name", w: -1 }, { key: "gpu", title: "% GPU", w: 80, align: "right", fmt: r => r.gpu.toFixed(1) },
              { key: "gmem", title: "GPU Memory", w: 110, align: "right", fmt: r => r.gmem ? Mon.bytes(r.gmem, 1) : "—" },
              { key: "cpu", title: "% CPU", w: 70, align: "right", fmt: r => r.cpu.toFixed(1) },
              { key: "pid", title: "PID", w: 70, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
              { key: "user", title: "User", w: 110, fmt: r => r.user }]
    })

    readonly property var winColumns: [
        { key: "name", title: "Name", w: -1 },
        { key: "cpu", title: "CPU", w: 84, align: "right", fmt: r => win.cpuText(r), heat: r => r.cpu / 100 / Math.max(1, Mon.info.cpu.logical) * 4, total: () => Math.round(Mon.cpu.total) + "%" },
        { key: "mem", title: "Memory", w: 104, align: "right", fmt: r => Mon.mb(r.mem), heat: r => r.mem / Math.max(1, Mon.mem.total) * 8, total: () => Math.round(Mon.mem.total ? Mon.mem.used * 100 / Mon.mem.total : 0) + "%" },
        { key: "wrate", title: "Disk", w: 96, align: "right", fmt: r => (((r.rrate + r.wrate) / 1048576).toFixed(1)) + " MB/s", heat: r => (r.rrate + r.wrate) / 20971520, total: () => { let b = 0; for (const d of Mon.disks) b = Math.max(b, d.busy); return Math.round(b) + "%" } },
        { key: "gpu", title: "GPU", w: 76, align: "right", fmt: r => r.gpu.toFixed(1) + "%", heat: r => r.gpu / 100 * 2, total: () => { let b = 0; for (const g of Mon.gpus) b = Math.max(b, g.busy || 0); return Math.round(b) + "%" } },
        { key: "energy", title: "Power usage", w: 116, fmt: r => win.energyWord(r.energy), heat: r => r.energy / 100 }
    ]

    readonly property var detailColumns: [
        { key: "name", title: "Name", w: -1 },
        { key: "pid", title: "PID", w: 76, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
        { key: "state", title: "Status", w: 100, fmt: r => r.state === "R" ? "Running" : r.state === "D" ? "Waiting" : r.state === "Z" ? "Zombie" : r.state === "T" ? "Suspended" : "Running" },
        { key: "user", title: "User name", w: 120, fmt: r => r.user },
        { key: "cpu", title: "CPU", w: 70, align: "right", fmt: r => Math.round(r.cpu / Math.max(1, Mon.info.cpu.logical)).toString().padStart(2, "0") },
        { key: "mem", title: "Memory (private)", w: 140, align: "right", fmt: r => Math.round(r.mem / 1024).toLocaleString(Qt.locale(), "f", 0) + " K" },
        { key: "threads", title: "Threads", w: 76, align: "right", fmt: r => String(r.threads) }
    ]

    readonly property var gnuColumns: [
        { key: "name", title: "Process Name", w: -1 },
        { key: "user", title: "User", w: 110, fmt: r => r.user },
        { key: "cpu", title: "% CPU", w: 70, align: "right", fmt: r => (r.cpu / Math.max(1, Mon.info.cpu.logical)).toFixed(0) },
        { key: "pid", title: "ID", w: 70, align: "right", fmt: r => r.pid > 0 ? String(r.pid) : "—" },
        { key: "mem", title: "Memory", w: 96, align: "right", fmt: r => r.mem ? Mon.bytes(r.mem, 1) : "N/A" },
        { key: "rtot", title: "Disk read total", w: 116, align: "right", fmt: r => r.rtot ? Mon.bytes(r.rtot, 1) : "N/A" },
        { key: "wtot", title: "Disk write total", w: 116, align: "right", fmt: r => r.wtot ? Mon.bytes(r.wtot, 1) : "N/A" },
        { key: "nice", title: "Priority", w: 84, fmt: r => r.nice < -10 ? "Very High" : r.nice < 0 ? "High" : r.nice === 0 ? "Normal" : r.nice < 10 ? "Low" : "Very Low" }
    ]

    readonly property var ifaceColumns: [
        { key: "name", title: "Interface", w: -1, fmt: n => n.name },
        { title: "Type", w: 90, fmt: n => Mon.netName(n) },
        { title: "Status", w: 110, fmt: n => n.up ? "Connected" : "Not connected" },
        { title: "Received/s", w: 104, align: "right", fmt: n => Mon.rate(n.rx) },
        { title: "Sent/s", w: 96, align: "right", fmt: n => Mon.rate(n.tx) },
        { title: "Received", w: 96, align: "right", fmt: n => Mon.bytes(n.rxt, 1) },
        { title: "Sent", w: 96, align: "right", fmt: n => Mon.bytes(n.txt, 1) },
        { title: "IPv4", w: 120, fmt: n => n.ip || "—" }
    ]

    readonly property var volumeColumns: [
        { title: "Device", w: -1, fmt: v => v.source },
        { title: "Directory", w: 170, fmt: v => v.point },
        { title: "Type", w: 70, fmt: v => v.fs },
        { title: "Total", w: 90, align: "right", fmt: v => Mon.bytes(v.total, 1) },
        { title: "Available", w: 90, align: "right", fmt: v => Mon.bytes(v.free, 1) },
        { title: "Used", w: 90, align: "right", fmt: v => Mon.bytes(v.used, 1) },
        { title: "", w: 130, bar: v => v.total ? v.used / v.total : 0 }
    ]

    readonly property bool perfShown: Look.win && winPage === "performance"
    readonly property var perfItems: {
        Mon.revision
        if (!perfShown)
            return []
        const out = [{ id: "cpu", title: "CPU", sub: Mon.pct(Mon.cpu.total, 0) + (Mon.cpu.freq ? "  " + Mon.mhz(Mon.cpu.freq) : ""), key: "cpu", color: Look.cpuColor, max: 100 },
                     { id: "memory", title: "Memory", sub: Mon.bytes(Mon.mem.used, 1) + "/" + Mon.bytes(Mon.mem.total, 1) + " (" + Math.round(Mon.mem.total ? Mon.mem.used * 100 / Mon.mem.total : 0) + "%)", key: "mem", color: Look.memColor, max: 100 }]
        Mon.disks.forEach((d, i) => out.push({ id: "disk:" + d.name, title: Mon.diskTitle(i, d), sub: (d.kind ? d.kind + "\n" : "") + Math.round(d.busy) + "%", key: "disk.busy." + d.name, color: Look.diskColor, max: 100, index: i, name: d.name }))
        const nets = Mon.net.filter(n => n.kind !== "virtual" || n.up && n.rxt > 0)
        nets.forEach(n => out.push({ id: "net:" + n.name, title: Mon.netName(n), sub: n.name + "\nS: " + Mon.rate(n.tx) + " R: " + Mon.rate(n.rx), key: "net.rx." + n.name, color: Look.netColor, max: 0, name: n.name }))
        const gl = Mon.info.gpus || []
        gl.forEach((g, i) => {
            let cur = null
            for (const x of Mon.gpus) if (x.card === g.card) cur = x
            out.push({ id: "gpu:" + g.card, title: Mon.gpuTitle(i), sub: g.name + "\n" + (cur && cur.busy !== null && cur.busy !== undefined ? Math.round(cur.busy) + "%" : "—"), key: "gpu." + g.card, color: Look.gpuColor, max: 100, index: i, name: g.card })
        })
        if (Mon.info.battery)
            out.push({ id: "battery", title: "Battery", sub: Mon.battery ? Mon.battery.level + "%" : "", key: "battery", color: Look.batteryColor, max: 100 })
        return out
    }

    readonly property var currentPerf: {
        for (const p of perfItems)
            if (p.id === perfItem) return p
        return perfItems[0]
    }

    component PerfDetail: Loader {
        property var item: null
        property bool compact: false
        sourceComponent: !item ? null : item.id === "cpu" ? cpuC : item.id === "memory" ? memC : item.id === "battery" ? batC : item.id.indexOf("disk:") === 0 ? diskC : item.id.indexOf("net:") === 0 ? netC : gpuC
        Component { id: cpuC; PerfCpu {} }
        Component { id: memC; PerfMem {} }
        Component { id: batC; PerfBattery {} }
        Component { id: diskC; PerfDisk { name: win.currentPerf.name || ""; index: win.currentPerf.index || 0 } }
        Component { id: netC; PerfNet { name: win.currentPerf.name || "" } }
        Component { id: gpuC; PerfGpu { card: win.currentPerf.name || ""; index: win.currentPerf.index || 0 } }
    }

    component RailItem: Rectangle {
        id: ri
        property var item
        readonly property bool on: win.winPage === item.id
        Layout.fillWidth: true
        Layout.leftMargin: 6
        Layout.rightMargin: 6
        implicitHeight: Touch.hit(36)
        radius: 4
        color: on ? Look.selected : ria.containsMouse ? Look.hover : "transparent"
        Rectangle {
            visible: ri.on
            x: 0
            width: 3
            height: 16
            radius: 1.5
            anchors.verticalCenter: parent.verticalCenter
            color: Look.accent
        }
        Glyph {
            x: 12
            anchors.verticalCenter: parent.verticalCenter
            name: ri.item.glyph
            size: 18
            stroke: ri.on ? 1.9 : 1.5
            color: Look.text
        }
        Text {
            visible: win.railOpen
            x: 44
            anchors.verticalCenter: parent.verticalCenter
            text: ri.item.label
            color: Look.text
            font.family: Look.sans
            font.pixelSize: 14
        }
        MouseArea {
            id: ria
            anchors.fill: parent
            hoverEnabled: true
            onClicked: {
                if (ri.item.id === "settings") {
                    optMenu.items = win.optionsMenu(false)
                    optMenu.openAt(ri, ri.width + 4, 0)
                } else {
                    win.winPage = ri.item.id
                    if (win.railOver)
                        win.railOpen = false
                }
            }
        }
    }

    component Section: Rectangle {
        id: sec
        property string title
        default property alias body: inner.data
        property real bodyHeight: inner.children.length ? Math.max(120, inner.children[0].implicitHeight) : 120
        Layout.fillWidth: true
        implicitHeight: visible ? bodyHeight + 60 : 0
        radius: 12
        color: Look.card
        border.width: 1
        border.color: Look.cardStroke
        Text {
            x: 18
            y: 14
            text: sec.title
            color: Look.text
            font.family: Look.sans
            font.pixelSize: 15
            font.weight: Font.Bold
        }
        Item {
            id: inner
            x: 18
            y: 44
            width: sec.width - 36
            height: sec.bodyHeight
        }
    }

    EndDialog { id: endDlg }

    MenuPopup {
        id: optMenu
        parent: Overlay.overlay
        onPicked: function (id) { win.pickOption(id) }
    }

    MenuPopup {
        id: rowMenu
        parent: Overlay.overlay
        property var target: null
        items: [{ id: "end", label: "End" }, { id: "force", label: "Force End", danger: true }]
        onPicked: function (id) { endDlg.ask(rowMenu.target, id === "force") }
    }

    function showRowMenu(table, t, x, y) {
        if (!t)
            return
        rowMenu.target = t
        rowMenu.openAt(table, x, y)
    }

    function fitCols(cols) {
        if (!compact || !cols || cols.length <= 2)
            return cols
        return cols.slice(0, 2)
    }

    Item {
        id: macRoot
        anchors.fill: parent
        anchors.bottomMargin: win.kbInset
        visible: Look.mac

        Rectangle {
            id: macBar
            width: parent.width
            height: win.compact ? Touch.hit(48) + Touch.hit(44) + 6 : Touch.hit(52)
            color: Look.toolbar
            readonly property real fixedW: 26 + macStop.implicitWidth + macMore.implicitWidth + macSeg.implicitWidth
            readonly property bool titleShown: !win.compact && width - fixedW - 230 >= 140
            readonly property real searchW: win.compact ? Math.max(120, width - 36 - macStop.implicitWidth - macMore.implicitWidth) : Math.max(60, Math.min(190, width - fixedW - (titleShown ? 230 : 50)))
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
            ColumnLayout {
                anchors.fill: parent
                spacing: 0
                RowLayout {
                    Layout.fillWidth: true
                    Layout.preferredHeight: win.compact ? Touch.hit(48) : macBar.height
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    spacing: 8
                    ColumnLayout {
                        visible: macBar.titleShown
                        spacing: 0
                        Layout.preferredWidth: 170
                        Text { text: "Machine Monitor"; color: Look.text; font.family: Look.sans; font.pixelSize: 13; font.weight: Font.Bold }
                        Text {
                            text: win.macTab === "network" ? "Network Interfaces" : win.filterLabel
                            color: Look.sub
                            elide: Text.ElideRight
                            Layout.maximumWidth: 170
                            font.family: Look.sans
                            font.pixelSize: 11
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: { optMenu.items = win.optionsMenu(true); optMenu.openAt(parent, 0, parent.height + 4) } }
                        }
                    }
                    Btn {
                        id: macStop
                        glyph: "stop"
                        flat: true
                        enabled: win.macTab !== "network" && !!macTable.selectedRow && macTable.selectedRow.kind !== "section"
                        onClicked: win.endSelected(false)
                    }
                    Btn {
                        id: macMore
                        glyph: "more"
                        flat: true
                        onClicked: { optMenu.items = win.optionsMenu(win.macTab !== "network"); optMenu.openAt(macMore, 0, macMore.height + 4) }
                    }
                    Item { visible: !win.compact; Layout.fillWidth: true }
                    Seg {
                        id: macSeg
                        visible: !win.compact
                        options: win.macTabs
                        current: win.macTab
                        onPicked: function (id) { win.macTab = id }
                    }
                    Item { visible: !win.compact; Layout.fillWidth: true }
                    SearchField {
                        id: macSearch
                        Layout.fillWidth: win.compact
                        Layout.minimumWidth: 0
                        Layout.preferredWidth: macBar.searchW
                        placeholder: win.compact ? "Search processes" : "Search"
                        onTextChanged: win.query = text
                    }
                }
                Flickable {
                    visible: win.compact
                    Layout.fillWidth: true
                    Layout.preferredHeight: Touch.hit(44)
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    Layout.bottomMargin: 4
                    contentWidth: macSegCompact.implicitWidth
                    contentHeight: height
                    interactive: contentWidth > width + 1
                    clip: true
                    flickDeceleration: Touch.pick(1500, 2600)
                    boundsBehavior: Flickable.StopAtBounds
                    Seg {
                        id: macSegCompact
                        compact: true
                        anchors.verticalCenter: parent.verticalCenter
                        options: win.macTabs
                        current: win.macTab
                        onPicked: function (id) { win.macTab = id }
                    }
                }
            }
        }

        ProcTable {
            id: macTable
            anchors.top: macBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: macSplit.top
            visible: Look.mac && win.macTab !== "network"
            columns: win.fitCols(win.macColumns[win.macTab] || win.macColumns.cpu)
            mode: win.macTab === "gpu" && win.filter === "all" ? "gpu" : win.filter
            query: win.query
            sortKey: win.macTab === "memory" ? "mem" : win.macTab === "energy" ? "energy" : win.macTab === "disk" ? "wtot" : win.macTab === "gpu" ? "gpu" : "cpu"
            onEndRequested: function (t, f) { endDlg.ask(t, f) }
            onMenuRequested: function (t, x, y) { win.showRowMenu(macTable, t, x, y) }
        }

        SimpleTable {
            anchors.top: macBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: macSplit.top
            visible: win.macTab === "network"
            columns: win.fitCols(win.ifaceColumns)
            rows: Mon.net.filter(n => !win.query || n.name.indexOf(win.query) >= 0)
            empty: "No network interfaces."
        }

        Rectangle {
            id: macSplit
            anchors.bottom: macPanel.top
            width: parent.width
            height: 1
            color: Look.line
            MouseArea {
                anchors.fill: parent
                anchors.topMargin: -4
                anchors.bottomMargin: -4
                cursorShape: Qt.SizeVerCursor
                property real startY: 0
                property real startH: 0
                onPressed: function (m) { startY = mapToItem(macRoot, 0, m.y).y; startH = Mon.prefs.panel }
                onPositionChanged: function (m) {
                    const y = mapToItem(macRoot, 0, m.y).y
                    Mon.prefs.panel = Math.max(150, Math.min(macRoot.height - 220, startH + startY - y))
                }
            }
        }

        Rectangle {
            id: macPanel
            anchors.bottom: parent.bottom
            width: parent.width
            height: Math.max(150, Math.min(macRoot.height - 220, Mon.prefs.panel)) + Touch.homeInset
            color: Look.toolbar
            MacSummary {
                anchors.fill: parent
                anchors.bottomMargin: Touch.homeInset
                tab: win.macTab
            }
        }
    }

    Item {
        id: winRoot
        anchors.fill: parent
        anchors.bottomMargin: win.kbInset
        visible: Look.win

        Item {
            id: winTop
            width: parent.width
            height: Touch.hit(48)
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 16
                spacing: 12
                Rectangle {
                    implicitWidth: Touch.hit(36)
                    implicitHeight: Touch.hit(32)
                    radius: 4
                    color: hamb.containsMouse ? Look.hover : "transparent"
                    Glyph { anchors.centerIn: parent; name: "menu"; size: 16; stroke: 1.6 }
                    MouseArea { id: hamb; anchors.fill: parent; hoverEnabled: true; onClicked: win.railOpen = !win.railOpen }
                }
                Text { visible: !win.compact; text: "Machine Monitor"; color: Look.text; font.family: Look.sans; font.pixelSize: 12 }
                Item { visible: !win.compact; Layout.fillWidth: true }
                SearchField {
                    id: winSearch
                    Layout.fillWidth: win.compact
                    Layout.minimumWidth: 0
                    Layout.preferredWidth: win.compact ? -1 : Math.min(480, win.width * 0.4)
                    placeholder: win.compact ? "Search processes" : "Type a name, publisher, or PID to search"
                    onTextChanged: win.query = text
                }
                Item { visible: !win.compact; Layout.fillWidth: true }
                Item { visible: !win.compact; implicitWidth: 120 }
            }
        }

        Item {
            id: railSpace
            anchors.top: winTop.bottom
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            width: win.railOpen && !win.railOver ? 220 : 56
            Behavior on width { NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }
        }

        Rectangle {
            anchors.top: winTop.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            z: 1
            visible: opacity > 0
            opacity: win.railOver && win.railOpen ? 1 : 0
            color: Look.light ? Qt.rgba(0, 0, 0, 0.18) : Qt.rgba(0, 0, 0, 0.4)
            Behavior on opacity { NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }
            MouseArea {
                anchors.fill: parent
                onClicked: win.railOpen = false
            }
        }

        Rectangle {
            z: 2
            visible: win.railOver && rail.width > 56
            anchors.top: winTop.bottom
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            width: rail.width
            color: Look.window
            Rectangle {
                anchors.right: parent.right
                width: 1
                height: parent.height
                color: Look.line
            }
        }

        Shortcut {
            sequence: "Escape"
            enabled: Look.win && win.railOver && win.railOpen
            onActivated: win.railOpen = false
        }

        ColumnLayout {
            id: rail
            z: 3
            anchors.top: winTop.bottom
            anchors.left: parent.left
            anchors.bottom: parent.bottom
            width: win.railOpen ? 220 : 56
            spacing: 2
            Behavior on width { NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }
            Repeater {
                model: [{ id: "processes", label: "Processes", glyph: "app" }, { id: "performance", label: "Performance", glyph: "performance" },
                        { id: "details", label: "Details", glyph: "details" }]
                delegate: RailItem {
                    required property var modelData
                    item: modelData
                }
            }
            Item { Layout.fillHeight: true }
            RailItem {
                id: railSettings
                item: ({ id: "settings", label: "Update speed", glyph: "gear" })
                Layout.bottomMargin: 8
            }
        }

        Rectangle {
            id: winContent
            anchors.top: winTop.bottom
            anchors.left: railSpace.right
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.leftMargin: 4
            anchors.rightMargin: -radius
            anchors.bottomMargin: -radius
            color: Look.content
            radius: 8
            border.width: 1
            border.color: Look.contentStroke

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 12
                anchors.leftMargin: 16
                anchors.rightMargin: 12 + winContent.radius
                anchors.bottomMargin: 4 + winContent.radius
                visible: win.winPage === "processes" || win.winPage === "details"
                spacing: 8
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: 8
                    spacing: 8
                    Text {
                        Layout.fillWidth: true
                        text: win.winPage === "details" ? "Details" : "Processes"
                        color: Look.text
                        font.family: Look.display
                        font.pixelSize: 20
                        font.weight: Font.DemiBold
                    }
                    Btn {
                        text: "End task"
                        glyph: "stop"
                        flat: true
                        enabled: { const t = win.activeTable(); return !!t && !!t.selectedRow && t.selectedRow.kind !== "section" }
                        onClicked: win.endSelected(false)
                    }
                    Btn {
                        id: winMore
                        glyph: "more"
                        flat: true
                        visible: win.winPage === "processes"
                        onClicked: { optMenu.items = win.optionsMenu(true); optMenu.openAt(winMore, -150, winMore.height + 4) }
                    }
                }
                ProcTable {
                    id: winTable
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    visible: win.winPage === "processes"
                    columns: win.winColumns
                    heatmap: true
                    mode: win.filter
                    query: win.query
                    sortKey: "name"
                    sortDesc: false
                    onEndRequested: function (t, f) { endDlg.ask(t, f) }
                    onMenuRequested: function (t, x, y) { win.showRowMenu(winTable, t, x, y) }
                }
                ProcTable {
                    id: detailsTable
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    visible: win.winPage === "details"
                    columns: win.detailColumns
                    headerTotals: false
                    mode: "all"
                    query: win.query
                    sortKey: "name"
                    sortDesc: false
                    onEndRequested: function (t, f) { endDlg.ask(t, f) }
                    onMenuRequested: function (t, x, y) { win.showRowMenu(detailsTable, t, x, y) }
                }
            }

            RowLayout {
                anchors.fill: parent
                anchors.margins: 12
                anchors.rightMargin: 20 + winContent.radius
                anchors.bottomMargin: 12 + winContent.radius
                visible: win.winPage === "performance"
                spacing: 16
                ListView {
                    id: perfList
                    onContentYChanged: Mon.scrolled()
                    readonly property bool slim: winContent.width < 760
                    Layout.preferredWidth: slim ? 170 : 250
                    Layout.fillHeight: true
                    clip: true
                    spacing: 2
                    flickDeceleration: Touch.pick(1500, 2600)
                    boundsBehavior: Flickable.StopAtBounds
                    model: win.perfShown ? win.perfItems.length : 0
                    delegate: Rectangle {
                        id: pi
                        required property int index
                        readonly property var it: win.perfItems[index] || ({ id: "", title: "", sub: "", key: "", color: "transparent" })
                        readonly property bool on: win.perfItem === it.id
                        width: perfList.width
                        height: Touch.hit(66)
                        radius: 6
                        color: on ? Look.selected : pia.containsMouse ? Look.hover : "transparent"
                        Rectangle {
                            visible: pi.on
                            x: 0
                            width: 3
                            height: 18
                            radius: 1.5
                            anchors.verticalCenter: parent.verticalCenter
                            color: Look.accent
                        }
                        Chart {
                            id: spark
                            x: 10
                            anchors.verticalCenter: parent.verticalCenter
                            width: perfList.slim ? 44 : 70
                            height: 46
                            max: pi.it.max
                            floor: 12500
                            grid: false
                            radius: 0
                            samples: 60
                            borderColor: pi.it.color
                            series: [{ key: pi.it.key, color: pi.it.color, alpha: 0.18 }]
                        }
                        Column {
                            anchors.left: spark.right
                            anchors.leftMargin: 12
                            anchors.right: parent.right
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 1
                            Text { width: parent.width; text: pi.it.title; color: Look.text; elide: Text.ElideRight; font.family: Look.sans; font.pixelSize: 14 }
                            Text { width: parent.width; text: pi.it.sub; color: Look.sub; elide: Text.ElideRight; maximumLineCount: 2; font.family: Look.sans; font.pixelSize: 12; font.features: { "tnum": 1 } }
                        }
                        MouseArea { id: pia; anchors.fill: parent; hoverEnabled: true; onClicked: win.perfItem = pi.it.id }
                    }
                }
                Rectangle {
                    Layout.fillHeight: true
                    implicitWidth: 1
                    color: Look.line
                }
                Flickable {
                    id: perfFlick
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentWidth: width
                    contentHeight: Math.max(height, perfDetail.implicitHeight)
                    interactive: contentHeight > height + 1
                    clip: interactive
                    flickDeceleration: Touch.pick(1500, 2600)
                    boundsBehavior: Flickable.StopAtBounds
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                    PerfDetail {
                        id: perfDetail
                        width: perfFlick.width
                        height: perfFlick.contentHeight
                        item: win.perfShown ? win.currentPerf : null
                    }
                }
            }
        }
    }

    Item {
        id: gnuRoot
        anchors.fill: parent
        anchors.bottomMargin: win.kbInset
        visible: Look.gnu

        Rectangle {
            id: gnuBar
            width: parent.width
            height: Touch.hit(47)
            color: Look.toolbar
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(0, 0, 0, 0.36) }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 6
                Rectangle {
                    implicitWidth: Touch.hit(34)
                    implicitHeight: Touch.hit(34)
                    radius: 6
                    visible: win.gnuPage === "processes"
                    color: gnuSearchBar.shown ? Look.selected : gsa.containsMouse ? Look.hover : "transparent"
                    Glyph { anchors.centerIn: parent; name: "search"; size: 16; stroke: 1.9 }
                    MouseArea { id: gsa; anchors.fill: parent; hoverEnabled: true; onClicked: { gnuSearchBar.shown = !gnuSearchBar.shown; if (gnuSearchBar.shown) gnuSearch.input.forceActiveFocus(); else gnuSearch.text = "" } }
                }
                Item { Layout.fillWidth: true }
                Seg {
                    compact: win.compact
                    Layout.maximumWidth: Math.max(160, gnuBar.width - 96)
                    options: [{ id: "processes", label: "Processes" }, { id: "resources", label: "Resources" }, { id: "filesystems", label: "File Systems" }]
                    current: win.gnuPage
                    onPicked: function (id) { win.gnuPage = id }
                }
                Item { Layout.fillWidth: true }
                Rectangle {
                    id: gnuMenuBtn
                    implicitWidth: Touch.hit(34)
                    implicitHeight: Touch.hit(34)
                    radius: 6
                    color: gma.containsMouse ? Look.hover : "transparent"
                    Glyph { anchors.centerIn: parent; name: "menu"; size: 16; stroke: 1.9 }
                    MouseArea { id: gma; anchors.fill: parent; hoverEnabled: true; onClicked: { optMenu.items = win.optionsMenu(win.gnuPage === "processes"); optMenu.openAt(gnuMenuBtn, gnuMenuBtn.width - optMenu.implicitWidth, gnuMenuBtn.height + 4) } }
                }
            }
        }

        Rectangle {
            id: gnuSearchBar
            property bool shown: false
            anchors.top: gnuBar.bottom
            width: parent.width
            height: shown && win.gnuPage === "processes" ? Touch.hit(50) : 0
            visible: height > 0
            color: Look.toolbar
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
            SearchField {
                id: gnuSearch
                anchors.centerIn: parent
                width: Math.min(420, parent.width - 40)
                onTextChanged: win.query = text
                onCleared: gnuSearchBar.shown = false
            }
        }

        ColumnLayout {
            anchors.top: gnuSearchBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            visible: win.gnuPage === "processes"
            spacing: 0
            ProcTable {
                id: gnuTable
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.topMargin: 4
                columns: win.gnuColumns
                mode: win.filter
                query: win.query
                onEndRequested: function (t, f) { endDlg.ask(t, f) }
                onMenuRequested: function (t, x, y) { win.showRowMenu(gnuTable, t, x, y) }
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Touch.hit(52)
                color: Look.toolbar
                Rectangle { width: parent.width; height: 1; color: Look.line }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    Text {
                        Layout.fillWidth: true
                        text: Mon.procs.length + " processes · CPU " + Mon.pct(Mon.cpu.total, 0) + " · Memory " + Mon.bytes(Mon.mem.used, 1) + " of " + Mon.bytes(Mon.mem.total, 1)
                        color: Look.sub
                        elide: Text.ElideRight
                        font.family: Look.sans
                        font.pixelSize: 12
                    }
                    Btn {
                        text: "End Process"
                        danger: true
                        enabled: !!gnuTable.selectedRow && gnuTable.selectedRow.kind !== "section"
                        onClicked: win.endSelected(false)
                    }
                }
            }
        }

        Flickable {
            id: res
            onContentYChanged: Mon.scrolled()
            anchors.top: gnuBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            visible: win.gnuPage === "resources"
            contentHeight: resCol.implicitHeight + 40
            clip: true
            flickDeceleration: Touch.pick(1500, 2600)
            boundsBehavior: Flickable.StopAtBounds
            ColumnLayout {
                id: resCol
                x: 20
                y: 20
                width: res.width - 40
                spacing: 18

                Section {
                    title: "CPU"
                    PerfCpu { anchors.fill: parent; compact: true }
                }
                Section {
                    title: "Memory and Swap"
                    PerfMem { anchors.fill: parent; compact: true }
                }
                Section {
                    title: "Network"
                    bodyHeight: 220
                    ColumnLayout {
                        anchors.fill: parent
                        spacing: 8
                        ChartBox {
                            id: gnuNet
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            title: "Network History"
                            topLabel: (Mon.revision, Mon.rate(gnuNet.chart.ceiling))
                            max: 0
                            chart.floor: 12500
                            series: [{ key: "net.rx", color: Look.netColor, fill: false, width: 2 }, { key: "net.tx", color: Look.netSendColor, fill: false, width: 2 }]
                        }
                        RowLayout {
                            spacing: 30
                            Stat { inline: false; big: false; label: "Receiving"; value: Mon.rate(Mon.series("net.rx").slice(-1)[0] || 0); swatch: Look.netColor }
                            Stat { inline: false; big: false; label: "Sending"; value: Mon.rate(Mon.series("net.tx").slice(-1)[0] || 0); swatch: Look.netSendColor }
                        }
                    }
                }
                Repeater {
                    model: Look.gnu && win.gnuPage === "resources" ? Mon.disks.length : 0
                    delegate: Section {
                        id: ds
                        required property int index
                        readonly property var modelData: Mon.disks[index] || ({ name: "", model: "" })
                        title: Mon.diskTitle(index, modelData) + (modelData.model ? " — " + modelData.model : "")
                        PerfDisk { anchors.fill: parent; compact: true; name: ds.modelData.name; index: ds.index }
                    }
                }
                Repeater {
                    model: Look.gnu && win.gnuPage === "resources" ? (Mon.info.gpus || []) : []
                    delegate: Section {
                        id: gs
                        required property var modelData
                        required property int index
                        title: Mon.gpuTitle(index) + " — " + modelData.name
                        PerfGpu { anchors.fill: parent; compact: true; card: gs.modelData.card; index: gs.index }
                    }
                }
                Section {
                    visible: !!Mon.info.battery
                    title: "Battery"
                    Loader {
                        anchors.fill: parent
                        active: !!Mon.info.battery && Look.gnu && win.gnuPage === "resources"
                        sourceComponent: PerfBattery { compact: true }
                    }
                }
            }
        }

        SimpleTable {
            anchors.top: gnuBar.bottom
            anchors.topMargin: 4
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            visible: win.gnuPage === "filesystems"
            columns: win.volumeColumns
            rows: Mon.volumes
            empty: "Reading file systems…"
        }
    }

    Rectangle {
        anchors.centerIn: parent
        visible: Mon.failed
        width: failText.implicitWidth + 40
        height: failText.implicitHeight + 28
        radius: 10
        color: Look.badBg
        Text {
            id: failText
            anchors.centerIn: parent
            text: "The monitor service couldn’t start. Check that kwick-machine-stats is installed."
            color: Look.bad
            font.family: Look.sans
            font.pixelSize: Look.body
        }
    }
}
