pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Effects
import QtQuick.Window
import org.kde.plasma.plasma5support as P5
import "file:///usr/share/kwick/qml/touch"

Window {
    id: win

    readonly property var cfg: {
        const a = Qt.application.arguments
        for (let i = a.length - 1; i >= 0; i--) {
            if (String(a[i]).charAt(0) === "{") {
                try { return JSON.parse(a[i]) } catch (e) {}
            }
        }
        return {}
    }
    readonly property string layout: cfg.layout || "macos"
    readonly property bool mac: layout === "macos"
    readonly property bool windows: layout === "windows"
    readonly property bool light: cfg.appearance === "light"
    readonly property var scheme: (cfg.colors || {})[light ? "light" : "dark"] || ({})
    readonly property string backend: cfg.backend || "kwick-whats-using"
    readonly property string statePath: cfg.state || ""
    readonly property string sans: cfg.font || (windows ? "Selawik" : layout === "linux" ? "Ubuntu Sans" : "Inter")

    readonly property color fill: scheme.fill || (light ? "#d97f00" : "#d28308")
    readonly property color fillHover: scheme.hover || (light ? "#c87500" : "#c17907")
    readonly property color fillPressed: scheme.pressed || (light ? "#b66b00" : "#b06e07")
    readonly property color selectionText: scheme.selectedtext || "#ffffff"
    readonly property color bg: light ? (mac ? "#ececec" : windows ? "#f3f3f3" : "#fafafa") : (mac ? "#2a2a2a" : windows ? "#202020" : "#242424")
    readonly property color card: light ? "#ffffff" : (mac ? "#1e1e1e" : windows ? "#2b2b2b" : "#303030")
    readonly property color stripe: light ? "#f4f5f5" : (mac ? "#262626" : windows ? "#2b2b2b" : "#303030")
    readonly property color control: light ? "#ffffff" : "#3fffffff"
    readonly property color controlHover: light ? "#f5f5f5" : "#4cffffff"
    readonly property color controlPressed: light ? "#e6e6e6" : "#59ffffff"
    readonly property color text: light ? "#d8000000" : "#e6ffffff"
    readonly property color sub: light ? "#8c000000" : "#8cffffff"
    readonly property color faint: light ? "#40000000" : "#40ffffff"
    readonly property color line: light ? "#1f000000" : "#1fffffff"
    readonly property color lineStrong: light ? "#2e000000" : "#33ffffff"
    readonly property color hover: light ? "#0d000000" : "#14ffffff"
    readonly property color bad: light ? "#d70015" : "#ff453a"
    readonly property color badHover: light ? "#c00013" : "#f03e33"
    readonly property color badPressed: light ? "#a80011" : "#d9372d"
    readonly property color good: light ? "#248a3d" : "#30d158"
    readonly property color goodFill: light ? "#28cd41" : "#30d158"
    readonly property int pad: mac ? 20 : 24
    readonly property int fontSize: mac ? 13 : 14
    readonly property int smallSize: mac ? 11 : 12
    readonly property int iconSize: mac ? 28 : 32
    readonly property int rowPad: mac ? 9 : 12

    property var st: ({ targets: cfg.targets || [], groups: [], kernel: [], ending: {}, eject: {}, admin: "off", scanned: false })
    readonly property var targets: st.targets || cfg.targets || []
    readonly property var target: targets[0] || ({ name: "", path: "", kind: "file", error: "" })
    readonly property var groups: st.groups || []
    readonly property var kernel: st.kernel || []
    readonly property var ending: st.ending || ({})
    readonly property var eject: st.eject || ({})
    readonly property bool adminOn: st.admin === "on"
    readonly property bool scanned: st.scanned === true
    readonly property bool broken: targets.length > 0 && targets.every(t => t.error)
    readonly property bool empty: scanned && groups.length === 0 && kernel.length === 0
    readonly property var endable: {
        const out = []
        groups.forEach(g => {
            if (g.mine || adminOn)
                (g.tokens || []).forEach(t => out.push(t))
        })
        return out
    }
    property int counter: 0
    property var callbacks: ({})
    property bool loading: false
    property bool useExec: false
    property real fitted: 0
    readonly property real chromeHeight: pad * 2 + (heading.visible ? heading.height + 14 : 0) + header.height + (mac ? 14 : 18) * 2 + footer.height

    title: "What’s Using This?"
    color: bg
    width: mac ? 560 : 600
    height: mac ? 360 : 400
    minimumWidth: 320
    minimumHeight: 300
    visible: true

    function sh(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'"
    }

    function run(cmd, cb) {
        const src = cmd + " #" + (counter++)
        callbacks[src] = cb
        exec.connectSource(src)
    }

    function request(op, tokens) {
        if (statePath === "")
            return
        run(sh(backend) + " request " + sh(statePath) + " " + op + (tokens && tokens.length ? " " + tokens.map(sh).join(" ") : ""), null)
    }

    function apply(textData) {
        let v = null
        try { v = JSON.parse(textData) } catch (e) {}
        if (v === null || !Array.isArray(v.groups))
            return
        const first = !scanned && v.scanned === true
        st = v
        Qt.callLater(fit)
        if (first)
            fitted = 0
    }

    function poll() {
        if (statePath === "" || loading)
            return
        loading = true
        if (useExec) {
            run("cat " + sh(statePath), function (out) {
                loading = false
                win.apply(out)
            })
            return
        }
        const x = new XMLHttpRequest()
        x.onreadystatechange = function () {
            if (x.readyState !== XMLHttpRequest.DONE)
                return
            loading = false
            if (String(x.responseText || "") === "")
                useExec = true
            else
                win.apply(x.responseText)
        }
        try {
            x.open("GET", "file://" + statePath.split("/").map(encodeURIComponent).join("/"))
            x.send()
        } catch (e) {
            loading = false
            useExec = true
        }
    }

    function fit() {
        if (fitted > 0 && height > fitted + 1)
            return
        const want = Math.ceil(chromeHeight + (empty || !scanned || broken ? emptyState.implicitHeight + 24 : list.implicitHeight))
        const cap = Math.max(minimumHeight, Math.round(Screen.desktopAvailableHeight * 0.8))
        const h = Math.max(minimumHeight, Math.min(cap, want))
        if (h > height || fitted === 0)
            height = h
        fitted = height
    }

    function groupState(g) {
        const s = (g.tokens || []).map(t => ending[t] || "")
        if (s.some(x => x === "stuck" || x === "failed"))
            return "stuck"
        if (s.some(x => x === "ending" || x === "killing"))
            return "ending"
        return ""
    }

    function stuckTokens(g) {
        return (g.tokens || []).filter(t => !ending[t] || ending[t] === "stuck" || ending[t] === "failed")
    }

    function groupItems(g) {
        const seen = {}
        const out = []
        let more = 0
        ;(g.procs || []).forEach(p => {
            more += p.more || 0
            ;(p.items || []).forEach(it => {
                const k = it.label + "\n" + it.text
                if (seen[k])
                    return
                seen[k] = true
                out.push(it)
            })
        })
        return { items: out, more: more }
    }

    function groupSub(g) {
        const parts = []
        if (!g.mine)
            parts.push(g.system ? (g.user === "root" ? "System" : "System (" + g.user + ")") : "User " + g.user)
        const pids = g.pids || []
        parts.push(pids.length === 1 ? "PID " + pids[0] : pids.length + " processes")
        const names = []
        ;(g.procs || []).forEach(p => {
            if (p.name && p.name !== g.name && names.indexOf(p.name) < 0)
                names.push(p.name)
        })
        if (names.length)
            parts.push(names.slice(0, 3).join(", "))
        return parts.join(" · ")
    }

    function targetSub(t) {
        if (t.error)
            return t.path
        if (t.kind === "drive")
            return (t.ejectable ? "Removable drive" : "Drive") + " · " + t.device
        if (t.kind === "device")
            return "Disk " + t.device + (t.mount ? " · mounted at " + t.mount : "")
        return t.path
    }

    function statusText() {
        if (eject.state === "working")
            return "Ejecting…"
        if (eject.state === "failed")
            return eject.message || ""
        if (st.admin === "starting")
            return "Waiting for permission…"
        if (st.admin === "failed")
            return st.adminMessage || ""
        if (adminOn)
            return "Showing every user’s processes"
        if (!scanned)
            return ""
        if ((st.hidden || 0) > 0 && !st.canAdmin)
            return "Other users’ processes aren’t shown"
        return ""
    }

    onActiveChanged: if (active) keys.forceActiveFocus()
    Component.onCompleted: {
        requestActivate()
        keys.forceActiveFocus()
        poll()
    }

    P5.DataSource {
        id: exec
        engine: "executable"
        onNewData: (src, data) => {
            disconnectSource(src)
            const cb = win.callbacks[src]
            delete win.callbacks[src]
            if (cb)
                cb(String(data["stdout"]), data["exit code"])
        }
    }

    onActiveChanged: if (active && statePath !== "") poll()

    Timer {
        interval: win.scanned ? 1500 : 150
        repeat: true
        running: win.statePath !== "" && win.visible && Qt.application.state === Qt.ApplicationActive
        onTriggered: win.poll()
    }

    component Btn: Rectangle {
        id: b
        property string label: ""
        property bool primary: false
        property bool destructive: false
        property bool active: true
        property bool compact: false
        signal clicked()
        implicitWidth: Math.max(compact ? (win.mac ? 56 : 72) : (win.mac ? 80 : 96), t.implicitWidth + (win.mac ? 22 : 28))
        implicitHeight: win.mac ? (compact ? 22 : 24) : win.windows ? 32 : 34
        radius: win.mac ? 6 : win.windows ? 4 : 8
        opacity: active ? 1 : 0.42
        color: destructive ? (m.pressed ? win.badPressed : m.containsMouse ? win.badHover : win.bad)
             : primary ? (m.pressed ? win.fillPressed : m.containsMouse ? win.fillHover : win.fill)
             : (m.pressed ? win.controlPressed : m.containsMouse ? win.controlHover : win.control)
        border.width: primary || destructive ? 0 : 1
        border.color: win.light ? win.lineStrong : "transparent"

        Rectangle {
            visible: win.mac && (b.primary || b.destructive)
            anchors.fill: parent
            radius: parent.radius
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.16) }
                GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0) }
            }
        }
        Text {
            id: t
            anchors.centerIn: parent
            text: b.label
            color: b.destructive ? "#ffffff" : b.primary ? win.selectionText : win.text
            font.family: win.sans
            font.pixelSize: win.fontSize
            font.weight: !win.mac && (b.primary || b.destructive) ? Font.DemiBold : Font.Normal
        }
        MouseArea {
            id: m
            anchors.fill: parent
            anchors.topMargin: (b.height - Touch.hit(b.height)) / 2
            anchors.bottomMargin: (b.height - Touch.hit(b.height)) / 2
            hoverEnabled: true
            enabled: b.active
            onClicked: b.clicked()
        }
    }

    component Badge: Rectangle {
        id: badge
        property bool ok: true
        property int size: 14
        width: size
        height: size
        radius: size / 2
        color: ok ? win.goodFill : win.bad
        Text {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: badge.ok ? 0 : -0.5
            text: badge.ok ? "✓" : "✕"
            color: "#ffffff"
            font.family: win.sans
            font.pixelSize: Math.round(badge.size * 0.62)
            font.weight: Font.Bold
        }
    }

    component AppIcon: Item {
        id: ic
        property string path: ""
        property string name: ""
        property bool muted: false
        property int size: 16
        width: size
        height: size
        Image {
            id: img
            anchors.fill: parent
            source: ic.path !== "" ? "file://" + ic.path.split("/").map(encodeURIComponent).join("/") : ""
            sourceSize.width: ic.size * 3
            sourceSize.height: ic.size * 3
            fillMode: Image.PreserveAspectFit
            smooth: true
            mipmap: true
            visible: status === Image.Ready
        }
        Rectangle {
            anchors.fill: parent
            anchors.margins: ic.size * 0.06
            visible: img.status !== Image.Ready
            radius: width * 0.24
            gradient: Gradient {
                GradientStop { position: 0; color: ic.muted ? (win.light ? "#a1a1a6" : "#7c7c80") : Qt.lighter(win.fill, 1.15) }
                GradientStop { position: 1; color: ic.muted ? (win.light ? "#86868b" : "#636366") : Qt.darker(win.fill, 1.1) }
            }
            Text {
                anchors.centerIn: parent
                text: (ic.name || "?").charAt(0).toUpperCase()
                color: "#ffffff"
                font.family: win.sans
                font.pixelSize: ic.size * 0.5
                font.weight: Font.DemiBold
            }
        }
    }

    component TargetGlyph: Canvas {
        id: glyph
        property string kind: "file"
        property string ext: ""
        readonly property color edge: win.lineStrong
        readonly property color paper: win.light ? "#ffffff" : "#4a4a4a"
        readonly property color fold: win.light ? "#e4e4e4" : "#5e5e5e"
        width: win.mac ? 30 : 32
        height: win.mac ? 34 : 36
        onEdgeChanged: requestPaint()
        onPaperChanged: requestPaint()
        onKindChanged: requestPaint()
        onPaint: {
            const c = getContext("2d")
            c.reset()
            const w = width, h = height
            if (kind === "drive" || kind === "device") {
                const top = h * 0.3, bot = h * 0.78
                c.beginPath()
                c.moveTo(4, top)
                c.lineTo(w - 4, top)
                c.quadraticCurveTo(w - 1, top, w - 1, top + 3)
                c.lineTo(w - 1, bot - 3)
                c.quadraticCurveTo(w - 1, bot, w - 4, bot)
                c.lineTo(4, bot)
                c.quadraticCurveTo(1, bot, 1, bot - 3)
                c.lineTo(1, top + 3)
                c.quadraticCurveTo(1, top, 4, top)
                c.closePath()
                const g = c.createLinearGradient(0, top, 0, bot)
                g.addColorStop(0, win.light ? "#f2f2f4" : "#8e8e93")
                g.addColorStop(1, win.light ? "#c7c7cc" : "#5e5e62")
                c.fillStyle = g
                c.fill()
                c.lineWidth = 1
                c.strokeStyle = edge
                c.stroke()
                c.fillStyle = win.light ? "#8e8e93" : "#2c2c2e"
                c.fillRect(5, bot - 6, w * 0.4, 2)
                c.fillStyle = win.goodFill
                c.beginPath()
                c.arc(w - 7, bot - 5, 1.8, 0, Math.PI * 2)
                c.fill()
                return
            }
            if (kind === "folder") {
                const top = h * 0.24
                c.fillStyle = win.light ? "#4fa7ee" : "#3b8fd6"
                c.beginPath()
                c.moveTo(1.5, top + 3)
                c.lineTo(1.5, top - 2)
                c.quadraticCurveTo(1.5, top - 5, 4.5, top - 5)
                c.lineTo(w * 0.36, top - 5)
                c.lineTo(w * 0.44, top - 1)
                c.lineTo(w - 4.5, top - 1)
                c.quadraticCurveTo(w - 1.5, top - 1, w - 1.5, top + 2)
                c.lineTo(w - 1.5, top + 3)
                c.closePath()
                c.fill()
                c.fillStyle = win.light ? "#74bdf5" : "#5aa8ea"
                c.beginPath()
                c.moveTo(4.5, top + 1)
                c.lineTo(w - 4.5, top + 1)
                c.quadraticCurveTo(w - 1.5, top + 1, w - 1.5, top + 4)
                c.lineTo(w - 1.5, h - 7)
                c.quadraticCurveTo(w - 1.5, h - 4, w - 4.5, h - 4)
                c.lineTo(4.5, h - 4)
                c.quadraticCurveTo(1.5, h - 4, 1.5, h - 7)
                c.lineTo(1.5, top + 4)
                c.quadraticCurveTo(1.5, top + 1, 4.5, top + 1)
                c.closePath()
                c.fill()
                return
            }
            const f = 8
            const l = 3.5, r = w - 3.5, t = 0.5, b = h - 0.5
            c.beginPath()
            c.moveTo(l + 2, t)
            c.lineTo(r - f, t)
            c.lineTo(r, t + f)
            c.lineTo(r, b - 2)
            c.quadraticCurveTo(r, b, r - 2, b)
            c.lineTo(l + 2, b)
            c.quadraticCurveTo(l, b, l, b - 2)
            c.lineTo(l, t + 2)
            c.quadraticCurveTo(l, t, l + 2, t)
            c.closePath()
            c.fillStyle = paper
            c.fill()
            c.lineWidth = 1
            c.strokeStyle = edge
            c.stroke()
            c.beginPath()
            c.moveTo(r - f, t)
            c.lineTo(r - f, t + f - 1.5)
            c.quadraticCurveTo(r - f, t + f, r - f + 1.5, t + f)
            c.lineTo(r, t + f)
            c.closePath()
            c.fillStyle = fold
            c.fill()
            c.stroke()
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 4
            visible: glyph.kind === "file" && glyph.ext !== ""
            width: parent.width - 8
            horizontalAlignment: Text.AlignHCenter
            text: glyph.ext
            elide: Text.ElideRight
            color: win.sub
            font.family: win.sans
            font.pixelSize: 7
            font.weight: Font.Bold
        }
    }

    Item {
        id: keys
        anchors.fill: parent
        focus: true
        Keys.onPressed: event => {
            const cmd = event.modifiers & (Qt.ControlModifier | Qt.MetaModifier)
            if (event.key === Qt.Key_Escape || (event.key === Qt.Key_W && cmd))
                win.close()
            else if (event.key === Qt.Key_R && cmd)
                win.request("refresh", [])
            else
                return
            event.accepted = true
        }
        MouseArea {
            anchors.fill: parent
            onPressed: keys.forceActiveFocus()
        }
    }

    Item {
        id: body
        anchors.fill: parent
        anchors.margins: win.pad

        Text {
            id: heading
            visible: !win.mac
            width: parent.width
            height: visible ? implicitHeight : 0
            text: "What’s Using This?"
            color: win.text
            font.family: win.sans
            font.pixelSize: win.windows ? 20 : 18
            font.weight: win.windows ? Font.DemiBold : Font.Bold
        }

        Item {
            id: header
            anchors.top: heading.bottom
            anchors.topMargin: heading.visible ? 14 : 0
            width: parent.width
            height: Math.max(targetGlyph.height, headerInfo.implicitHeight)

            TargetGlyph {
                id: targetGlyph
                anchors.verticalCenter: parent.verticalCenter
                kind: win.target.kind || "file"
                ext: {
                    const n = String(win.target.name || "")
                    const i = n.lastIndexOf(".")
                    return i > 0 && i >= n.length - 6 ? n.slice(i + 1).toUpperCase() : ""
                }
            }
            Column {
                id: headerInfo
                anchors.left: targetGlyph.right
                anchors.leftMargin: win.mac ? 10 : 12
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: 3
                Text {
                    width: parent.width
                    text: win.target.name + (win.targets.length > 1 ? "  and " + (win.targets.length - 1) + " more" : "")
                    elide: Text.ElideMiddle
                    color: win.text
                    font.family: win.sans
                    font.pixelSize: win.fontSize
                    font.weight: Font.DemiBold
                }
                Text {
                    width: parent.width
                    text: win.targetSub(win.target)
                    elide: Text.ElideMiddle
                    color: win.sub
                    font.family: win.sans
                    font.pixelSize: win.smallSize
                }
            }
        }

        Flickable {
            id: flick
            visible: !win.empty && win.scanned && !win.broken
            anchors.top: header.bottom
            anchors.topMargin: win.mac ? 14 : 18
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: footer.top
            anchors.bottomMargin: win.mac ? 14 : 18
            contentWidth: width
            contentHeight: list.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Rectangle {
                id: list
                width: flick.width - (flick.contentHeight > flick.height ? 10 : 0)
                implicitHeight: rows.implicitHeight + 2
                height: implicitHeight
                radius: win.mac ? 6 : win.windows ? 4 : 10
                color: win.card
                border.width: 1
                border.color: win.line
                clip: true
                layer.enabled: true
                layer.smooth: true
                layer.effect: MultiEffect { maskEnabled: true; maskSource: roundMask17; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                Rectangle { id: roundMask17; width: parent.width; height: parent.height; radius: parent.radius; visible: false; layer.enabled: true }
                onImplicitHeightChanged: Qt.callLater(win.fit)

                Column {
                    id: rows
                    x: 1
                    y: 1
                    width: parent.width - 2

                    Repeater {
                        model: win.groups.length

                        Item {
                            id: row
                            required property int index
                            readonly property var g: win.groups[index] || ({ name: "", procs: [], tokens: [], pids: [] })
                            readonly property var held: win.groupItems(g)
                            readonly property string phase: win.groupState(g)
                            readonly property bool canEnd: !g.protected && (g.mine || win.adminOn) && (g.tokens || []).length > 0
                            width: rows.width
                            height: Math.max(win.iconSize, info.implicitHeight) + win.rowPad * 2

                            Rectangle {
                                id: rowFill
                                anchors.fill: parent
                                radius: row.index === win.groups.length + win.kernel.length - 1 ? list.radius - 1 : 0
                                color: win.mac && row.index % 2 === 1 ? win.stripe : "transparent"
                                Rectangle {
                                    visible: rowFill.radius > 0
                                    width: parent.width
                                    height: rowFill.radius
                                    color: rowFill.color
                                }
                            }
                            Rectangle {
                                visible: !win.mac && row.index > 0
                                x: 12
                                width: parent.width - 24
                                height: 1
                                color: win.line
                            }

                            AppIcon {
                                id: appIcon
                                x: win.mac ? 10 : 14
                                y: win.rowPad
                                size: win.iconSize
                                path: row.g.icon || ""
                                name: row.g.name
                                muted: !row.g.mine
                            }

                            Column {
                                id: info
                                anchors.left: appIcon.right
                                anchors.leftMargin: win.mac ? 10 : 12
                                anchors.right: action.left
                                anchors.rightMargin: 12
                                y: win.rowPad
                                spacing: 2
                                Text {
                                    width: parent.width
                                    text: row.g.name
                                    elide: Text.ElideRight
                                    color: win.text
                                    font.family: win.sans
                                    font.pixelSize: win.fontSize
                                    font.weight: Font.DemiBold
                                }
                                Text {
                                    width: parent.width
                                    text: win.groupSub(row.g)
                                    elide: Text.ElideRight
                                    color: win.sub
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize
                                }
                                Item { width: 1; height: 2 }
                                Repeater {
                                    model: Math.min(3, row.held.items.length)
                                    Row {
                                        id: heldRow
                                        required property int index
                                        readonly property var it: row.held.items[index]
                                        width: info.width
                                        spacing: 6
                                        Text {
                                            id: heldLabel
                                            width: Math.min(implicitWidth, heldRow.width - heldKind.implicitWidth - 6)
                                            text: heldRow.it.label
                                            elide: Text.ElideMiddle
                                            color: win.text
                                            font.family: win.sans
                                            font.pixelSize: win.smallSize + 1
                                        }
                                        Text {
                                            id: heldKind
                                            text: heldRow.it.text
                                            color: heldRow.it.deleted ? win.bad : win.sub
                                            font.family: win.sans
                                            height: heldLabel.height
                                            verticalAlignment: Text.AlignVCenter
                                            font.pixelSize: win.smallSize
                                        }
                                    }
                                }
                                Text {
                                    visible: row.held.items.length > 3 || row.held.more > 0
                                    text: "and " + (row.held.items.length - Math.min(3, row.held.items.length) + row.held.more) + " more"
                                    color: win.sub
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize
                                }
                            }

                            Item {
                                id: action
                                anchors.right: parent.right
                                anchors.rightMargin: win.mac ? 10 : 14
                                y: win.rowPad + Math.round((win.iconSize - height) / 2)
                                width: row.g.protected ? protectedText.implicitWidth : row.phase === "ending" ? endingText.implicitWidth : endButton.implicitWidth
                                height: endButton.implicitHeight

                                Text {
                                    id: protectedText
                                    anchors.verticalCenter: parent.verticalCenter
                                    anchors.right: parent.right
                                    visible: row.g.protected
                                    text: row.g.mine ? "Part of the desktop" : "Part of the system"
                                    color: win.sub
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize
                                }
                                Text {
                                    id: endingText
                                    anchors.verticalCenter: parent.verticalCenter
                                    anchors.right: parent.right
                                    visible: !row.g.protected && row.phase === "ending"
                                    text: "Ending…"
                                    color: win.sub
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize + 1
                                }
                                Btn {
                                    id: endButton
                                    anchors.right: parent.right
                                    visible: !row.g.protected && row.phase !== "ending"
                                    compact: true
                                    destructive: row.phase === "stuck"
                                    active: row.canEnd
                                    label: row.phase === "stuck" ? (win.windows ? "Force end" : "Force End") : "End"
                                    onClicked: {
                                        if (row.phase === "stuck")
                                            win.request("kill", win.stuckTokens(row.g))
                                        else
                                            win.request("end", row.g.tokens || [])
                                    }
                                }
                            }
                        }
                    }

                    Repeater {
                        model: win.kernel.length

                        Item {
                            id: krow
                            required property int index
                            readonly property var k: win.kernel[index] || ({ name: "", label: "", detail: "" })
                            readonly property int pos: win.groups.length + index
                            width: rows.width
                            height: Math.max(win.iconSize, kinfo.implicitHeight) + win.rowPad * 2

                            Rectangle {
                                id: krowFill
                                anchors.fill: parent
                                radius: krow.pos === win.groups.length + win.kernel.length - 1 ? list.radius - 1 : 0
                                color: win.mac && krow.pos % 2 === 1 ? win.stripe : "transparent"
                                Rectangle {
                                    visible: krowFill.radius > 0
                                    width: parent.width
                                    height: krowFill.radius
                                    color: krowFill.color
                                }
                            }
                            Rectangle {
                                visible: !win.mac && krow.pos > 0
                                x: 12
                                width: parent.width - 24
                                height: 1
                                color: win.line
                            }
                            TargetGlyph {
                                id: kglyph
                                x: win.mac ? 10 : 14
                                y: win.rowPad + Math.round((win.iconSize - height) / 2)
                                width: win.iconSize
                                height: win.iconSize
                                kind: "drive"
                            }
                            Column {
                                id: kinfo
                                anchors.left: kglyph.right
                                anchors.leftMargin: win.mac ? 10 : 12
                                anchors.right: parent.right
                                anchors.rightMargin: win.mac ? 10 : 14
                                y: win.rowPad
                                spacing: 2
                                Text {
                                    width: parent.width
                                    text: krow.k.name
                                    elide: Text.ElideRight
                                    color: win.text
                                    font.family: win.sans
                                    font.pixelSize: win.fontSize
                                    font.weight: Font.DemiBold
                                }
                                Text {
                                    width: parent.width
                                    text: krow.k.label + " · " + krow.k.detail
                                    elide: Text.ElideMiddle
                                    color: win.sub
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize
                                }
                            }
                        }
                    }
                }
            }
        }

        Rectangle {
            id: scrollBar
            visible: flick.visible && flick.contentHeight > flick.height
            anchors.right: flick.right
            y: flick.y + flick.visibleArea.yPosition * flick.height
            width: win.mac ? 6 : 4
            height: Math.max(24, flick.visibleArea.heightRatio * flick.height)
            radius: width / 2
            color: win.faint
            opacity: flick.moving || scrollHover.containsMouse ? 1 : 0.6
        }
        MouseArea {
            id: scrollHover
            anchors.fill: flick
            hoverEnabled: true
            acceptedButtons: Qt.NoButton
        }

        Item {
            anchors.top: header.bottom
            anchors.bottom: footer.top
            anchors.left: parent.left
            anchors.right: parent.right
            visible: !flick.visible

            Column {
                id: emptyState
                anchors.centerIn: parent
                width: parent.width
                spacing: win.mac ? 8 : 10

                readonly property bool ejected: win.eject.state === "done"

                Badge {
                    anchors.horizontalCenter: parent.horizontalCenter
                    visible: win.scanned || win.broken
                    size: win.mac ? 40 : 44
                    ok: !win.broken
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: win.broken ? win.target.error
                        : !win.scanned ? "Checking…"
                        : emptyState.ejected ? win.eject.message
                        : "Nothing is using this."
                    wrapMode: Text.Wrap
                    color: win.scanned || win.broken ? win.text : win.sub
                    font.family: win.sans
                    font.pixelSize: win.fontSize + 2
                    font.weight: win.scanned ? Font.DemiBold : Font.Normal
                }
                Text {
                    visible: win.scanned && !win.broken && !emptyState.ejected
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: win.target.ejectable === true ? "You can eject it now." : "You can move or delete it now."
                    wrapMode: Text.Wrap
                    color: win.sub
                    font.family: win.sans
                    font.pixelSize: win.fontSize
                }
                Text {
                    visible: win.scanned && !win.broken && !emptyState.ejected && !win.adminOn && (win.st.hidden || 0) > 0 && win.st.canAdmin === true
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: "Only your own apps were checked."
                    wrapMode: Text.Wrap
                    color: win.sub
                    font.family: win.sans
                    font.pixelSize: win.smallSize
                }
            }
        }

        Item {
            id: footer
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: doneButton.implicitHeight

            Btn {
                id: adminButton
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                visible: win.st.canAdmin === true && win.scanned && !win.broken && win.eject.state !== "done" && (win.st.admin === "off" || win.st.admin === "failed")
                label: win.windows ? "Check as administrator" : "Check as Administrator…"
                onClicked: win.request("admin", [])
            }
            Text {
                anchors.left: adminButton.visible ? adminButton.right : parent.left
                anchors.leftMargin: adminButton.visible ? 12 : 0
                anchors.right: buttons.left
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                text: win.statusText()
                elide: Text.ElideRight
                maximumLineCount: 2
                wrapMode: Text.Wrap
                color: win.eject.state === "failed" || win.st.admin === "failed" ? win.bad : win.sub
                font.family: win.sans
                font.pixelSize: win.smallSize
            }

            Row {
                id: buttons
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: win.mac ? 12 : 8
                Btn {
                    visible: win.endable.length > 0
                    label: win.windows ? "End all" : "End All"
                    onClicked: win.request("endall", [])
                }
                Btn {
                    visible: win.empty && win.target.ejectable === true && win.eject.state !== "done"
                    active: win.eject.state !== "working"
                    label: "Eject"
                    onClicked: win.request("eject", [])
                }
                Btn {
                    id: doneButton
                    label: win.mac ? "Done" : "Close"
                    primary: win.mac
                    onClicked: win.close()
                }
            }
        }
    }
}
