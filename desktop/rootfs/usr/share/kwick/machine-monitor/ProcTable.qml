import QtQuick
import "file:///usr/share/kwick/qml/touch"

FocusScope {
    id: table

    property var columns: []
    property string mode: "all"
    property string query: ""
    property string sortKey: "cpu"
    property bool sortDesc: true
    property bool heatmap: false
    property bool stripes: Look.mac
    property bool headerTotals: Look.win
    property string selected: ""
    property var selectedRow: null
    property var expanded: ({})
    property int count: rowsModel.count
    readonly property int rowHeight: Touch.hit(Look.mac ? 22 : Look.win ? 34 : 32)
    readonly property real fixedWidth: {
        let w = 0
        for (const c of columns)
            if (c.w > 0) w += c.w
        return w
    }
    readonly property real inset: Look.mac ? 0 : 6

    signal endRequested(var target, bool force)
    signal menuRequested(var row, real x, real y)

    function num(v) {
        return Number(v) || 0
    }

    function norm(r, depth, section) {
        return {
            kind: "row", key: r.t, token: r.t, tokens: r.t, name: String(r.n || "").replace(/\s+/g, " "), icon: r.i || "", pid: num(r.p), user: r.u || "",
            cpu: num(r.c), ctime: num(r.ct), mem: num(r.m), energy: num(r.e), eavg: num(r.ea), threads: num(r.th), gpu: num(r.g),
            gmem: num(r.gm), rrate: num(r.rr), wrate: num(r.wr), rtot: num(r.rb), wtot: num(r.wb), pstate: r.s || "", nice: num(r.ni),
            depth: depth, kids: 0, open: false, section: section || "", sys: !!r.sys, mine: !!r.mine, cmd: r.cmd || "",
            app: r.a || "", kernel: !!r.kernel, me: !!r.self
        }
    }

    function matches(r, q) {
        if (!q)
            return true
        return String(r.n || "").toLowerCase().indexOf(q) >= 0 || String(r.p) === q || String(r.p).indexOf(q) === 0
            || String(r.an || "").toLowerCase().indexOf(q) >= 0 || String(r.u || "").toLowerCase() === q
            || String(r.cmd || "").toLowerCase().indexOf(q) >= 0
    }

    function keep(r) {
        if (mode === "mine")
            return r.mine
        if (mode === "system")
            return r.sys || r.kernel
        if (mode === "other")
            return !r.mine && !r.kernel
        if (mode === "apps")
            return !!r.a
        if (mode === "gpu")
            return r.g > 0 || r.gm > 0
        if (mode === "active")
            return r.c > 0.05
        return true
    }

    function cmp(a, b) {
        const k = sortKey
        let d
        if (k === "name" || k === "user") {
            d = String(a[k]).localeCompare(String(b[k]), undefined, { sensitivity: "base" })
            return sortDesc ? -d : d
        }
        d = (a[k] || 0) - (b[k] || 0)
        if (d === 0)
            d = String(b.name).localeCompare(String(a.name))
        return sortDesc ? -d : d
    }

    function build() {
        const q = query.trim().toLowerCase()
        const src = Mon.procs
        const out = []
        if (mode !== "grouped") {
            const list = []
            for (const r of src)
                if (keep(r) && matches(r, q))
                    list.push(norm(r, 0, ""))
            list.sort(cmp)
            return list
        }
        const groups = {}
        const bg = []
        const sys = []
        for (const r of src) {
            if (r.a && !r.sys) {
                let g = groups[r.a]
                if (!g) {
                    g = groups[r.a] = { rows: [], name: r.an || r.n, icon: r.i || "", hit: false, lead: null }
                }
                g.rows.push(r)
                if (r.lead && (!g.lead || r.p < g.lead.p))
                    g.lead = r
                if (matches(r, q))
                    g.hit = true
                if (q && String(r.an || "").toLowerCase().indexOf(q) >= 0)
                    g.all = true
            } else if (matches(r, q)) {
                (r.sys || r.kernel ? sys : bg).push(norm(r, 0, r.sys || r.kernel ? "sys" : "bg"))
            }
        }
        const apps = []
        for (const id in groups) {
            const g = groups[id]
            if (!g.hit && !g.all)
                continue
            const members = g.all || !q ? g.rows : g.rows.filter(r => matches(r, q))
            const lead = g.lead || members[0]
            const row = norm(lead, 0, "apps")
            row.kind = "group"
            row.key = "g:" + id
            row.name = g.name
            row.icon = g.icon
            row.kids = members.length
            row.tokens = members.map(r => r.t).join(",")
            row.open = !!expanded[id] && members.length > 1
            row.app = id
            for (const k of ["cpu", "mem", "energy", "eavg", "threads", "gpu", "gmem", "rrate", "wrate", "rtot", "wtot", "ctime"])
                row[k] = 0
            row.mine = true
            for (const r of members) {
                const n = norm(r, 1, "apps")
                for (const k of ["cpu", "mem", "energy", "eavg", "threads", "gpu", "gmem", "rrate", "wrate", "rtot", "wtot", "ctime"])
                    row[k] += n[k]
                row.mine = row.mine && n.mine
            }
            row.gpu = Math.min(100, row.gpu)
            row.cpu = Math.round(row.cpu * 10) / 10
            row.children = members.map(r => norm(r, 1, "apps"))
            apps.push(row)
        }
        apps.sort(cmp)
        bg.sort(cmp)
        sys.sort(cmp)
        const sections = [["apps", "Apps", apps], ["bg", "Background processes", bg], ["sys", "System processes", sys]]
        for (const s of sections) {
            if (!s[2].length)
                continue
            const head = norm({ t: "s:" + s[0], n: s[1] + " (" + s[2].length + ")" }, 0, s[0])
            head.kind = "section"
            head.key = "s:" + s[0]
            out.push(head)
            for (const row of s[2]) {
                const kids = row.children
                delete row.children
                out.push(row)
                if (row.open && kids) {
                    kids.sort(cmp)
                    for (const k of kids)
                        out.push(k)
                }
            }
        }
        return out
    }

    function rebuild() {
        const list = build()
        let sel = null
        for (let i = 0; i < list.length; i++) {
            if (i < rowsModel.count)
                rowsModel.set(i, list[i])
            else
                rowsModel.append(list[i])
            if (list[i].key === selected)
                sel = list[i]
        }
        if (rowsModel.count > list.length)
            rowsModel.remove(list.length, rowsModel.count - list.length)
        selectedRow = sel
        if (!sel && selected !== "" && selected.indexOf("g:") !== 0)
            selected = ""
    }

    function target(row) {
        if (!row || row.kind === "section")
            return null
        return { name: row.name, tokens: String(row.tokens).split(",").filter(t => t !== ""), sys: row.sys, mine: row.mine, pid: row.pid,
                 group: row.kind === "group", kids: row.kids, me: row.me, kernel: row.kernel }
    }

    function toggle(app) {
        const e = Object.assign({}, expanded)
        e[app] = !e[app]
        expanded = e
    }

    function moveSelection(d) {
        let idx = -1
        for (let i = 0; i < rowsModel.count; i++)
            if (rowsModel.get(i).key === selected) idx = i
        let n = idx
        do {
            n += d
        } while (n >= 0 && n < rowsModel.count && rowsModel.get(n).kind === "section")
        if (n >= 0 && n < rowsModel.count) {
            selected = rowsModel.get(n).key
            selectedRow = rowsModel.get(n)
            list.positionViewAtIndex(n, ListView.Contain)
        }
    }

    function sortBy(k) {
        if (sortKey === k)
            sortDesc = !sortDesc
        else {
            sortKey = k
            sortDesc = k !== "name" && k !== "user"
        }
    }

    onModeChanged: rebuild()
    onQueryChanged: rebuild()
    onSortKeyChanged: rebuild()
    onSortDescChanged: rebuild()
    onExpandedChanged: rebuild()
    Component.onCompleted: rebuild()

    Connections {
        target: Mon
        function onTicked() { table.rebuild() }
    }

    ListModel { id: rowsModel }

    Keys.onUpPressed: moveSelection(-1)
    Keys.onDownPressed: moveSelection(1)
    Keys.onDeletePressed: if (selectedRow) endRequested(target(selectedRow), false)
    Keys.onRightPressed: if (selectedRow && selectedRow.kind === "group" && !selectedRow.open) toggle(selectedRow.app)
    Keys.onLeftPressed: if (selectedRow && selectedRow.kind === "group" && selectedRow.open) toggle(selectedRow.app)

    Rectangle {
        id: header
        width: parent.width
        height: table.headerTotals ? Touch.hit(52) : Touch.hit(Look.mac ? 24 : 32)
        color: Look.mac ? Look.window : "transparent"
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
        Row {
            x: table.inset
            height: parent.height
            Repeater {
                model: table.columns
                delegate: Item {
                    id: hc
                    required property var modelData
                    required property int index
                    readonly property bool on: table.sortKey === modelData.key
                    width: modelData.w > 0 ? modelData.w : Math.max(160, table.width - table.fixedWidth - table.inset * 2)
                    height: header.height
                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: Look.mac ? 0 : 2
                        radius: Look.mac ? 0 : 4
                        color: hca.containsMouse ? Look.hover : "transparent"
                    }
                    Rectangle {
                        visible: Look.mac && hc.index > 0
                        width: 1
                        height: parent.height - 8
                        anchors.verticalCenter: parent.verticalCenter
                        color: Look.line
                    }
                    Column {
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: 8
                        anchors.rightMargin: 8
                        spacing: 0
                        Text {
                            visible: table.headerTotals && !!hc.modelData.total
                            width: parent.width
                            horizontalAlignment: hc.modelData.align === "right" ? Text.AlignRight : Text.AlignLeft
                            text: hc.modelData.total ? (Mon.revision, hc.modelData.total()) : ""
                            color: Look.text
                            font.family: Look.sans
                            font.pixelSize: 16
                        }
                        Row {
                            anchors.right: hc.modelData.align === "right" ? parent.right : undefined
                            spacing: 4
                            layoutDirection: hc.modelData.align === "right" ? Qt.RightToLeft : Qt.LeftToRight
                            Text {
                                text: hc.modelData.title
                                color: Look.win ? Look.sub : Look.text
                                font.family: Look.sans
                                font.pixelSize: Look.mac ? 11 : 12
                                font.weight: Look.mac || Look.gnu ? Font.DemiBold : Font.Normal
                            }
                            Glyph {
                                visible: hc.on
                                anchors.verticalCenter: parent.verticalCenter
                                name: table.sortDesc ? "down" : "up"
                                size: 10
                                stroke: 2
                                color: Look.sub
                            }
                        }
                    }
                    MouseArea {
                        id: hca
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: table.sortBy(hc.modelData.key)
                    }
                }
            }
        }
    }

    ListView {
        id: list
        anchors.top: header.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.topMargin: Look.mac ? 0 : 4
        clip: true
        model: rowsModel
        boundsBehavior: Flickable.StopAtBounds
        reuseItems: true
        cacheBuffer: 200
        focus: true

        Text {
            anchors.centerIn: parent
            visible: rowsModel.count === 0
            text: Mon.failed ? "The monitor service couldn’t start." : !Mon.ready || Mon.procs.length === 0 ? "Loading processes…" : table.query.trim() !== "" ? "No processes match “" + table.query.trim() + "”." : table.mode === "gpu" ? "No processes are using the GPU." : "No processes to show."
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: Look.body
        }

        delegate: Item {
            id: rowItem
            required property int index
            required property string kind
            required property string key
            required property string name
            required property string icon
            required property int depth
            required property int kids
            required property bool open
            required property string app
            required property bool sys
            required property string token
            required property string tokens
            required property int pid
            required property string user
            required property real cpu
            required property real ctime
            required property real mem
            required property real energy
            required property real eavg
            required property int threads
            required property real gpu
            required property real gmem
            required property real rrate
            required property real wrate
            required property real rtot
            required property real wtot
            required property string pstate
            required property int nice
            required property bool mine
            required property bool kernel
            readonly property var row: ({ kind: kind, name: name, pid: pid, user: user, cpu: cpu, ctime: ctime, mem: mem, energy: energy, eavg: eavg,
                                          threads: threads, gpu: gpu, gmem: gmem, rrate: rrate, wrate: wrate, rtot: rtot, wtot: wtot, state: pstate,
                                          nice: nice, mine: mine, sys: sys, kernel: kernel, kids: kids })
            readonly property bool isSection: kind === "section"
            readonly property bool sel: key === table.selected && !isSection
            width: list.width
            height: isSection ? Touch.hit(Look.win ? 40 : 30) : table.rowHeight

            Rectangle {
                visible: table.stripes && !rowItem.isSection
                anchors.fill: parent
                color: rowItem.sel ? Look.selection : rowItem.index % 2 ? Look.stripe : "transparent"
            }
            Rectangle {
                visible: !table.stripes && !rowItem.isSection && (rowItem.sel || ra.containsMouse)
                anchors.fill: parent
                anchors.leftMargin: table.inset
                anchors.rightMargin: table.inset
                anchors.topMargin: 1
                anchors.bottomMargin: 1
                radius: Look.win ? 4 : 6
                color: rowItem.sel ? Look.selection : Look.hover
                Rectangle {
                    visible: Look.win && rowItem.sel
                    x: 0
                    width: 3
                    height: 16
                    radius: 1.5
                    anchors.verticalCenter: parent.verticalCenter
                    color: Look.accent
                }
            }
            Text {
                visible: rowItem.isSection
                x: table.inset + 10
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 6
                text: rowItem.name
                color: Look.win ? Look.text : Look.sub
                font.family: Look.sans
                font.pixelSize: Look.win ? 14 : 12
                font.weight: Font.DemiBold
            }
            Row {
                visible: !rowItem.isSection
                x: table.inset
                height: parent.height
                Repeater {
                    model: table.columns
                    delegate: Item {
                        id: cell
                        required property var modelData
                        required property int index
                        readonly property bool first: index === 0
                        width: modelData.w > 0 ? modelData.w : Math.max(160, table.width - table.fixedWidth - table.inset * 2)
                        height: rowItem.height
                        Rectangle {
                            visible: table.heatmap && !!cell.modelData.heat && !rowItem.sel
                            anchors.fill: parent
                            anchors.topMargin: 1
                            anchors.bottomMargin: 1
                            color: cell.modelData.heat && rowItem.row ? Look.heat(cell.modelData.heat(rowItem.row)) : "transparent"
                        }
                        Row {
                            visible: cell.first
                            x: 8 + rowItem.depth * 22
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6
                            Item {
                                visible: table.mode === "grouped" && rowItem.depth === 0
                                width: 14
                                height: 14
                                anchors.verticalCenter: parent.verticalCenter
                                Glyph {
                                    visible: rowItem.kids > 1
                                    anchors.centerIn: parent
                                    name: rowItem.open ? "down" : "right"
                                    size: 11
                                    stroke: 2
                                    color: Look.sub
                                }
                                MouseArea {
                                    anchors.fill: parent
                                    anchors.margins: Touch.pick(-4, -14)
                                    enabled: rowItem.kids > 1
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: table.toggle(rowItem.app)
                                }
                            }
                            Item {
                                width: Look.mac ? 16 : 20
                                height: width
                                anchors.verticalCenter: parent.verticalCenter
                                Image {
                                    id: img
                                    anchors.fill: parent
                                    visible: rowItem.icon !== "" && status === Image.Ready
                                    source: rowItem.icon !== "" ? "file://" + rowItem.icon : ""
                                    sourceSize.width: 48
                                    sourceSize.height: 48
                                    asynchronous: true
                                    smooth: true
                                    mipmap: true
                                }
                                Glyph {
                                    visible: !img.visible
                                    anchors.centerIn: parent
                                    name: rowItem.sys ? "system" : "app"
                                    size: parent.width - 2
                                    stroke: 1.5
                                    color: Look.faint
                                }
                            }
                            Text {
                                width: cell.width - 40 - rowItem.depth * 22 - (table.mode === "grouped" && rowItem.depth === 0 ? 20 : 0)
                                anchors.verticalCenter: parent.verticalCenter
                                text: rowItem.name + (rowItem.kids > 1 ? " (" + rowItem.kids + ")" : "")
                                color: rowItem.sel && Look.mac ? Look.selectionText : Look.text
                                elide: Text.ElideRight
                                font.family: Look.sans
                                font.pixelSize: Look.body
                            }
                        }
                        Text {
                            visible: !cell.first
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 10
                            verticalAlignment: Text.AlignVCenter
                            horizontalAlignment: cell.modelData.align === "right" ? Text.AlignRight : Text.AlignLeft
                            text: rowItem.row && cell.modelData.fmt ? cell.modelData.fmt(rowItem.row) : ""
                            color: rowItem.sel && Look.mac ? Look.selectionText : Look.text
                            elide: Text.ElideRight
                            font.family: Look.sans
                            font.pixelSize: Look.body
                            font.features: { "tnum": 1 }
                        }
                    }
                }
            }
            MouseArea {
                id: ra
                anchors.fill: parent
                enabled: !rowItem.isSection
                hoverEnabled: true
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onPressed: function (mouse) {
                    table.forceActiveFocus()
                    table.selected = rowItem.key
                    table.selectedRow = rowsModel.get(rowItem.index)
                    if (mouse.button === Qt.RightButton)
                        table.menuRequested(table.target(table.selectedRow), mouse.x, rowItem.mapToItem(table, 0, mouse.y).y)
                }
                onDoubleClicked: if (rowItem.kids > 1) table.toggle(rowItem.app)
            }
        }
    }
}
