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
    readonly property string backend: cfg.backend || "kwick-force-quit"
    readonly property string sans: cfg.font || (windows ? "Selawik" : layout === "linux" ? "Ubuntu Sans" : "Inter")

    readonly property color fill: scheme.fill || (light ? "#d97f00" : "#d28308")
    readonly property color fillHover: scheme.hover || (light ? "#c87500" : "#c17907")
    readonly property color fillPressed: scheme.pressed || (light ? "#b66b00" : "#b06e07")
    readonly property color selection: scheme.selected || (light ? "#e07a00" : "#d06f00")
    readonly property color selectionText: scheme.selectedtext || "#ffffff"
    readonly property color bg: light ? (mac ? "#ececec" : windows ? "#f3f3f3" : "#fafafa") : (mac ? "#2a2a2a" : windows ? "#202020" : "#242424")
    readonly property color card: light ? "#ffffff" : (mac ? "#1e1e1e" : windows ? "#2b2b2b" : "#303030")
    readonly property color control: light ? "#ffffff" : "#3fffffff"
    readonly property color controlHover: light ? "#f5f5f5" : "#4cffffff"
    readonly property color controlPressed: light ? "#e6e6e6" : "#59ffffff"
    readonly property color text: light ? "#d8000000" : "#e6ffffff"
    readonly property color sub: light ? "#8c000000" : "#8cffffff"
    readonly property color line: light ? "#1f000000" : "#1fffffff"
    readonly property color lineStrong: light ? "#2e000000" : "#33ffffff"
    readonly property color hover: light ? "#0d000000" : "#14ffffff"
    readonly property color bad: light ? "#d70015" : "#ff453a"
    readonly property bool compact: width < 380
    readonly property int rowHeight: mac ? 24 : windows ? 36 : 36
    readonly property int iconSize: Touch.active ? 22 : (mac ? 16 : 20)
    readonly property int radius: mac ? 6 : windows ? 4 : 10

    property var apps: []
    property var picked: ({})
    property string anchorId: ""
    property bool loading: false
    property bool loaded: false
    property string busy: ""
    property string error: ""
    property var ask: null
    property int counter: 0
    property var callbacks: ({})
    property string typed: ""

    readonly property var chosen: apps.filter(a => picked[a.id] === true)
    readonly property bool relaunchOnly: chosen.length === 1 && chosen[0].relaunch
    readonly property string action: relaunchOnly ? "Relaunch" : "Force Exit"

    title: "Force Exit Applications"
    color: bg
    width: 430
    height: mac ? 440 : 480
    minimumWidth: 300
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

    function refresh() {
        if (loading || busy !== "")
            return
        loading = true
        run(sh(backend) + " list --json", function (out, code) {
            loading = false
            loaded = true
            let list = null
            try { list = JSON.parse(out).apps } catch (e) {}
            if (!Array.isArray(list))
                return
            if (JSON.stringify(list) !== JSON.stringify(apps))
                apps = list
            const keep = {}
            list.forEach(a => { if (picked[a.id]) keep[a.id] = true })
            picked = keep
            if (ask !== null && !ask.ids.some(id => list.some(a => a.id === id)))
                ask = null
        })
    }

    function indexOf(id) {
        for (let i = 0; i < apps.length; i++)
            if (apps[i].id === id)
                return i
        return -1
    }

    function pick(id, mods) {
        const next = {}
        if (mods & (Qt.ControlModifier | Qt.MetaModifier)) {
            Object.keys(picked).forEach(k => next[k] = true)
            if (next[id])
                delete next[id]
            else
                next[id] = true
            anchorId = id
        } else if ((mods & Qt.ShiftModifier) && anchorId !== "" && indexOf(anchorId) >= 0) {
            const a = indexOf(anchorId), b = indexOf(id)
            for (let i = Math.min(a, b); i <= Math.max(a, b); i++)
                next[apps[i].id] = true
        } else {
            next[id] = true
            anchorId = id
        }
        picked = next
        error = ""
    }

    function step(d) {
        if (!apps.length)
            return
        let i = chosen.length ? indexOf(d > 0 ? chosen[chosen.length - 1].id : chosen[0].id) : (d > 0 ? -1 : apps.length)
        i = Math.max(0, Math.min(apps.length - 1, i + d))
        pick(apps[i].id, 0)
        list.positionViewAtIndex(i, ListView.Contain)
    }

    function typeAhead(t) {
        typed = (typeTimer.running ? typed : "") + t.toLowerCase()
        typeTimer.restart()
        for (let i = 0; i < apps.length; i++) {
            if (apps[i].name.toLowerCase().indexOf(typed) === 0) {
                pick(apps[i].id, 0)
                list.positionViewAtIndex(i, ListView.Contain)
                return
            }
        }
    }

    function confirm() {
        if (!chosen.length || busy !== "")
            return
        const one = chosen.length === 1 ? chosen[0] : null
        const ids = chosen.map(a => a.id)
        if (one && one.kind === "desktop") {
            const what = mac ? "The menu bar, Dock and desktop widgets restart." : windows ? "The taskbar, Start button and desktop widgets restart." : "The panels and desktop widgets restart."
            ask = { ids: ids, icon: one.icon, name: one.name, button: "Relaunch", destructive: false,
                    title: "Do you want to relaunch the desktop?", body: what + " Your apps keep running." }
        } else if (one && one.relaunch) {
            ask = { ids: ids, icon: one.icon, name: one.name, button: "Relaunch", destructive: false,
                    title: "Do you want to relaunch “" + one.name + "”?", body: "Its windows close and open again. You will lose any unsaved changes." }
        } else if (one) {
            ask = { ids: ids, icon: one.icon, name: one.name, button: "Force Exit", destructive: true,
                    title: "Do you want to force “" + one.name + "” to exit?", body: "You will lose any unsaved changes." }
        } else {
            ask = { ids: ids, icon: "", name: "", button: "Force Exit", destructive: true,
                    title: "Do you want to force the " + chosen.length + " selected apps to exit?", body: "You will lose any unsaved changes." }
        }
    }

    function perform() {
        if (ask === null)
            return
        const targets = apps.filter(a => ask.ids.indexOf(a.id) >= 0)
        ask = null
        if (!targets.length)
            return
        const cmds = []
        const quit = []
        targets.forEach(a => {
            if (a.kind === "desktop")
                cmds.push(sh(backend) + " relaunch desktop " + a.procs.map(sh).join(" "))
            else if (a.relaunch && targets.length === 1)
                cmds.push(sh(backend) + " relaunch files " + a.procs.map(sh).join(" "))
            else
                a.procs.forEach(p => quit.push(sh(p)))
        })
        if (quit.length)
            cmds.unshift(sh(backend) + " quit " + quit.join(" "))
        busy = relaunchOnly || targets.every(a => a.kind === "desktop") ? "Relaunching…" : "Exiting…"
        run("{ " + cmds.join(" ; ") + " ; } 2>&1 >/dev/null | tail -n 1", function (out, code) {
            busy = ""
            const msg = String(out).trim().replace(/^kwick-force-quit: /, "")
            error = msg !== "" ? msg.charAt(0).toUpperCase() + msg.slice(1) + "." : ""
            if (error !== "")
                errorTimer.restart()
            picked = ({})
            refresh()
        })
    }

    onActiveChanged: if (active) {
        keys.forceActiveFocus()
        refresh()
    }
    Component.onCompleted: {
        requestActivate()
        keys.forceActiveFocus()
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

    Timer {
        interval: 2000
        repeat: true
        running: win.visible && Qt.application.state === Qt.ApplicationActive
        triggeredOnStart: true
        onTriggered: win.refresh()
    }
    Timer { id: typeTimer; interval: 900 }
    Timer { id: errorTimer; interval: 6000; onTriggered: win.error = "" }

    Item {
        id: keys
        anchors.fill: parent
        focus: true
        Keys.onPressed: event => {
            if (win.ask !== null) {
                if (event.key === Qt.Key_Escape || (event.key === Qt.Key_Period && (event.modifiers & (Qt.ControlModifier | Qt.MetaModifier))))
                    win.ask = null
                else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                    win.perform()
                event.accepted = true
                return
            }
            if (event.key === Qt.Key_Escape || (event.key === Qt.Key_W && (event.modifiers & (Qt.ControlModifier | Qt.MetaModifier)))) {
                win.close()
            } else if (event.key === Qt.Key_Down) {
                win.step(1)
            } else if (event.key === Qt.Key_Up) {
                win.step(-1)
            } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                win.confirm()
            } else if (event.key === Qt.Key_A && (event.modifiers & (Qt.ControlModifier | Qt.MetaModifier))) {
                const all = {}
                win.apps.forEach(a => { if (a.kind !== "desktop") all[a.id] = true })
                win.picked = all
            } else if (event.text !== "" && /^[\w ]$/.test(event.text) && !(event.modifiers & (Qt.ControlModifier | Qt.MetaModifier | Qt.AltModifier))) {
                win.typeAhead(event.text)
            } else {
                return
            }
            event.accepted = true
        }
    }

    component Btn: Rectangle {
        id: b
        property string label: ""
        property bool primary: false
        property bool destructive: false
        property bool active: true
        signal clicked()
        implicitWidth: Math.max(win.mac ? 92 : 104, t.implicitWidth + (win.mac ? 26 : 32))
        implicitHeight: Touch.hit(win.mac ? 24 : win.windows ? 32 : 34)
        radius: win.mac ? 6 : win.windows ? 4 : 8
        opacity: active ? 1 : 0.42
        color: primary ? (m.pressed ? win.fillPressed : m.containsMouse ? win.fillHover : win.fill)
                       : (m.pressed ? win.controlPressed : m.containsMouse ? win.controlHover : win.control)
        border.width: primary ? 0 : 1
        border.color: win.light ? win.lineStrong : "transparent"

        Rectangle {
            visible: win.mac && b.primary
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
            color: b.primary ? win.selectionText : b.destructive ? win.bad : win.text
            font.family: win.sans
            font.pixelSize: win.mac ? 13 : 14
            font.weight: win.mac ? Font.Normal : b.primary || (win.layout === "linux" && b.destructive) ? Font.DemiBold : Font.Normal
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

    component AppIcon: Item {
        id: ic
        property string path: ""
        property string name: ""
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
            visible: img.status !== Image.Ready
            radius: ic.size * 0.24
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.lighter(win.fill, 1.15) }
                GradientStop { position: 1; color: Qt.darker(win.fill, 1.1) }
            }
            Text {
                anchors.centerIn: parent
                text: (ic.name || "?").charAt(0).toUpperCase()
                color: "#ffffff"
                font.family: win.sans
                font.pixelSize: ic.size * 0.58
                font.weight: Font.DemiBold
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        color: win.bg
    }

    Column {
        id: content
        anchors.fill: parent
        anchors.margins: win.compact ? 14 : (win.mac ? 20 : 24)
        anchors.bottomMargin: (win.compact ? 14 : (win.mac ? 20 : 24)) + Touch.homeInset
        spacing: win.compact ? 10 : (win.mac ? 12 : 16)

        Text {
            visible: !win.mac
            width: parent.width
            text: "Force Exit Applications"
            color: win.text
            font.family: win.sans
            font.pixelSize: win.windows ? 20 : 18
            font.weight: win.windows ? Font.DemiBold : Font.Bold
        }

        Text {
            id: intro
            width: parent.width
            text: "If an app doesn’t respond for a while, select its name and click Force Exit."
            wrapMode: Text.Wrap
            color: win.text
            font.family: win.sans
            font.pixelSize: win.mac ? 13 : 14
            lineHeight: 1.1
        }

        Rectangle {
            id: box
            width: parent.width
            height: content.height - y - footer.height - content.spacing
            radius: win.mac ? 5 : win.radius
            color: win.card
            border.width: 1
            border.color: win.line
            clip: true
            layer.enabled: true
            layer.smooth: true
            layer.effect: MultiEffect { maskEnabled: true; maskSource: roundMask2; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
            Rectangle { id: roundMask2; width: parent.width; height: parent.height; radius: parent.radius; visible: false; layer.enabled: true }

            ListView {
                id: list
                anchors.fill: parent
                anchors.margins: win.mac ? 4 : 6
                model: win.apps
                spacing: win.mac ? 0 : 2
                boundsBehavior: Flickable.StopAtBounds
                clip: true

                delegate: Item {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool sel: win.picked[modelData.id] === true
                    width: ListView.view.width
                    height: Touch.hit(win.rowHeight)

                    Rectangle {
                        anchors.fill: parent
                        radius: win.mac ? 5 : win.windows ? 4 : 8
                        color: row.sel ? (win.windows ? win.hover : win.selection) : (rowMouse.containsMouse && !win.mac ? win.hover : "transparent")
                    }
                    Rectangle {
                        visible: win.windows && row.sel
                        width: 3
                        height: 16
                        radius: 1.5
                        x: 1
                        anchors.verticalCenter: parent.verticalCenter
                        color: win.fill
                    }
                    AppIcon {
                        id: rowIcon
                        x: win.mac ? 8 : 12
                        anchors.verticalCenter: parent.verticalCenter
                        size: win.iconSize
                        path: row.modelData.icon || ""
                        name: row.modelData.name
                    }
                    Text {
                        anchors.left: rowIcon.right
                        anchors.leftMargin: win.mac ? 7 : 12
                        anchors.right: parent.right
                        anchors.rightMargin: 8
                        anchors.verticalCenter: parent.verticalCenter
                        text: row.modelData.name + (row.modelData.hung ? " (Not Responding)" : "")
                        elide: Text.ElideRight
                        color: row.sel && !win.windows ? win.selectionText : row.modelData.hung ? win.bad : win.text
                        font.family: win.sans
                        font.pixelSize: win.mac ? 13 : 14
                    }
                    MouseArea {
                        id: rowMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        onPressed: mouse => {
                            keys.forceActiveFocus()
                            win.pick(row.modelData.id, mouse.modifiers)
                        }
                        onDoubleClicked: win.confirm()
                    }
                }
            }

            MouseArea {
                anchors.fill: parent
                z: -1
                onPressed: {
                    keys.forceActiveFocus()
                    win.picked = ({})
                }
            }

            Text {
                anchors.centerIn: parent
                visible: win.apps.length === 0
                text: win.loaded ? "No apps are open" : "Loading…"
                color: win.sub
                font.family: win.sans
                font.pixelSize: 13
            }
        }

        Item {
            id: footer
            width: parent.width
            height: Math.max(button.implicitHeight, hint.implicitHeight)

            Text {
                id: hint
                anchors.left: parent.left
                anchors.right: button.left
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                text: win.error !== "" ? win.error : win.cfg.hotkey ? "You can open this window by pressing " + String(win.cfg.hotkey).replace(/-/g, "‑") + "." : ""
                wrapMode: Text.Wrap
                maximumLineCount: 3
                elide: Text.ElideRight
                color: win.error !== "" ? win.bad : win.sub
                font.family: win.sans
                font.pixelSize: win.mac ? 11 : 12
            }

            Btn {
                id: button
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                label: win.busy !== "" ? win.busy : win.action
                primary: true
                active: win.chosen.length > 0 && win.busy === ""
                onClicked: win.confirm()
            }
        }
    }

    Rectangle {
        id: scrim
        anchors.fill: parent
        color: win.light ? "#33000000" : "#73000000"
        opacity: win.ask !== null ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
        MouseArea { anchors.fill: parent; hoverEnabled: true; onWheel: wheel => wheel.accepted = true }
    }

    Rectangle {
        id: sheet
        readonly property var info: win.ask || ({ icon: "", name: "", title: "", body: "", button: "", destructive: false })
        width: win.mac ? Math.min(win.width - 32, 272) : Math.min(win.width - 48, 380)
        height: win.windows ? winBody.implicitHeight : sheetBody.implicitHeight + 40
        x: (win.width - width) / 2
        y: Math.max(12, Math.min(win.height - height - 12, win.mac ? Math.round(win.height * 0.16) : (win.height - height) / 2))
        radius: win.mac ? 12 : win.windows ? 8 : 14
        color: win.light ? (win.mac ? "#f2f2f2" : "#ffffff") : (win.mac ? "#353535" : win.windows ? "#2b2b2b" : "#383838")
        border.width: 1
        border.color: win.light ? "#26000000" : "#66000000"
        opacity: win.ask !== null ? 1 : 0
        scale: win.ask !== null ? 1 : 0.94
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 180; easing.type: Easing.OutBack } }

        Repeater {
            model: 10
            Rectangle {
                required property int index
                readonly property int grow: index * 2 + 1
                z: -1
                x: -grow
                y: -grow + 6
                width: sheet.width + grow * 2
                height: sheet.height + grow * 2
                radius: sheet.radius + grow
                color: "transparent"
                border.width: 2
                border.color: Qt.rgba(0, 0, 0, (win.light ? 0.06 : 0.14) * (1 - index / 10))
            }
        }

        Rectangle {
            visible: !win.light
            anchors.fill: parent
            anchors.margins: 1
            radius: parent.radius - 1
            color: "transparent"
            border.width: 1
            border.color: "#14ffffff"
        }

        Column {
            id: sheetBody
            visible: !win.windows
            x: 20
            y: 20
            width: parent.width - 40
            spacing: 10

            AppIcon {
                anchors.horizontalCenter: parent.horizontalCenter
                size: 56
                path: sheet.info.icon || ""
                name: sheet.info.name || "!"
                visible: win.mac || sheet.info.icon !== ""
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: sheet.info.title
                wrapMode: Text.Wrap
                color: win.text
                font.family: win.sans
                font.pixelSize: win.mac ? 13 : 16
                font.weight: Font.Bold
            }
            Text {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                text: sheet.info.body
                wrapMode: Text.Wrap
                color: win.mac ? win.text : win.sub
                font.family: win.sans
                font.pixelSize: win.mac ? 11 : 14
            }
            Item { width: 1; height: 4 }
            Row {
                width: parent.width
                spacing: win.mac ? 8 : 10
                Btn {
                    width: (parent.width - parent.spacing) / 2
                    label: "Cancel"
                    onClicked: win.ask = null
                }
                Btn {
                    width: (parent.width - parent.spacing) / 2
                    label: sheet.info.button
                    primary: win.mac || !sheet.info.destructive
                    destructive: sheet.info.destructive
                    onClicked: win.perform()
                }
            }
        }

        Column {
            id: winBody
            visible: win.windows
            width: parent.width
            spacing: 0

            Column {
                x: 24
                width: parent.width - 48
                topPadding: 24
                bottomPadding: 24
                spacing: 12
                Text {
                    width: parent.width
                    text: sheet.info.title
                    wrapMode: Text.Wrap
                    color: win.text
                    font.family: win.sans
                    font.pixelSize: 20
                    font.weight: Font.DemiBold
                }
                Text {
                    width: parent.width
                    text: sheet.info.body
                    wrapMode: Text.Wrap
                    color: win.text
                    font.family: win.sans
                    font.pixelSize: 14
                }
            }
            Rectangle {
                id: winFooter
                readonly property int pad: win.compact ? 16 : 24
                width: parent.width
                height: winBtnRow.implicitHeight + pad * 2
                radius: sheet.radius
                color: win.light ? "#f3f3f3" : "#202020"
                Rectangle { width: parent.width; height: parent.radius; color: parent.color }
                Rectangle { width: parent.width; height: 1; color: win.line }
                Row {
                    id: winBtnRow
                    anchors.fill: parent
                    anchors.margins: winFooter.pad
                    spacing: 8
                    Btn {
                        width: (parent.width - parent.spacing) / 2
                        label: sheet.info.button
                        primary: true
                        onClicked: win.perform()
                    }
                    Btn {
                        width: (parent.width - parent.spacing) / 2
                        label: "Cancel"
                        onClicked: win.ask = null
                    }
                }
            }
        }
    }
}
