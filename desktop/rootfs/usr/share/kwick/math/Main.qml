pragma ComponentBehavior: Bound
import QtQuick
import QtCore
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ApplicationWindow {
    id: win
    visible: false
    width: 1180
    height: 800
    minimumWidth: 320
    minimumHeight: 420
    title: "Math"
    color: Look.window
    font.family: Look.sans

    property bool exact: true
    property int digits: 10
    property string angle: "rad"
    property string note: ""
    property string noteTitle: ""
    property var notes: []
    property var results: ({})
    property int applied: 0
    property int uidSeq: 0
    property var lean: ({})
    property var install: null
    property string installError: ""
    property var leanResults: ({})
    property var leanRetry: ({})
    property bool sidebarOpen: true
    readonly property bool sidebarShown: sidebarOpen && width >= 760
    readonly property bool narrow: width < 760
    property bool drawerOpen: false
    onNarrowChanged: drawerOpen = false
    property int focusIndex: 0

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
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/math.conf"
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
    onWidthChanged: if (sized) memTimer.restart()
    onHeightChanged: if (sized) memTimer.restart()
    onVisibilityChanged: if (sized) memTimer.restart()
    property bool loading: false

    readonly property var examples: [
        { t: "2x + 3 = 11", d: "Solve an equation" },
        { t: "x + y = 10; x - y = 2", d: "Solve a system" },
        { t: "integrate(sin(x)^2, x)", d: "Integrate" },
        { t: "int_0^1 x^2 dx", d: "Definite integral" },
        { t: "d/dx x^3 sin(x)", d: "Differentiate" },
        { t: "lim x->0 sin(x)/x", d: "Limit" },
        { t: "f(x) = x^2 - 2", d: "Define a function" },
        { t: "f'(3)", d: "Use its derivative" },
        { t: "3 ft in cm", d: "Convert units" },
        { t: "60 mph in m/s", d: "Convert speed" },
        { t: "20% of 150", d: "Percentages" },
        { t: "[[1,2],[3,4]]^-1", d: "Matrix inverse" },
        { t: "\\frac{1}{2} + \\sqrt{8}", d: "Type LaTeX" },
        { t: "plot sin(x), x^2/4", d: "Plot functions" },
        { t: "plot x^2 + y^2 = 4", d: "Implicit plot" },
        { t: "plot (cos(3t), sin(2t))", d: "Parametric plot" },
        { t: "255 in hex", d: "Number bases" },
        { t: "sum(k^2, (k, 1, n))", d: "Sums" }
    ]

    readonly property string welcome: "# Welcome to Math\nType on any line and the answer appears on the right as you type.\n2x + 3 = 11\nintegrate(sin(x)^2, x)\nd/dx x^3\n3 ft in cm\n60 mph in m/s\nprice = 1200\nprice + 15%\nf(x) = x^2 - 2\nf'(x)\n\\frac{1}{2} + \\frac{1}{3}\n[[1,2],[3,4]]^-1\nplot f, sin(x)\n```lean\ntheorem two_plus_two : 2 + 2 = 4 := by\n  rfl\n```\n"

    Settings {
        id: prefs
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/math.conf"
        property alias exact: win.exact
        property alias digits: win.digits
        property alias angle: win.angle
        property alias sidebar: win.sidebarOpen
        property string lastNote: ""
    }

    Backend {
        id: be
        onStarted: win.boot()
        onUpdated: (lines) => {
            var m = Object.assign({}, win.results)
            for (var k = 0; k < lines.length; k++) {
                var l = lines[k]
                var old = m[l.uid]
                if (!l.input && old && old.input)
                    l = Object.assign({}, l, { input: old.input })
                m[l.uid] = l
            }
            win.results = m
        }
        onCasAvailableChanged: if (casAvailable) win.evalNow()
    }

    property bool casInstalling: false

    function installCas() {
        win.casInstalling = true
        be.send("cas_install", {})
        casPoll.restart()
    }

    Timer {
        id: casPoll
        interval: 4000
        repeat: true
        property int left: 90
        onRunningChanged: if (running) left = 90
        onTriggered: {
            if (--left <= 0 || be.casAvailable) {
                stop()
                win.casInstalling = false
                return
            }
            be.send("cas_status", {})
        }
    }

    ListModel {
        id: cells
    }

    TextEdit {
        id: clip
        visible: false
    }

    function copy(s) {
        clip.text = String(s)
        clip.selectAll()
        clip.copy()
        toast.show("Copied")
    }

    function newUid() {
        return "c" + (++win.uidSeq) + "_" + Date.now().toString(36)
    }

    function parseNote(text) {
        var lines = String(text).replace(/\r/g, "").split("\n")
        if (lines.length > 1 && lines[lines.length - 1] === "")
            lines.pop()
        var out = []
        for (var i = 0; i < lines.length; i++) {
            if (lines[i].trim() === "```lean") {
                var body = []
                i++
                while (i < lines.length && lines[i].trim() !== "```") {
                    body.push(lines[i])
                    i++
                }
                out.push({ uid: newUid(), kind: "lean", text: body.join("\n") })
                continue
            }
            out.push({ uid: newUid(), kind: "math", text: lines[i] })
        }
        if (!out.length)
            out.push({ uid: newUid(), kind: "math", text: "" })
        return out
    }

    function serialize() {
        var out = []
        for (var i = 0; i < cells.count; i++) {
            var c = cells.get(i)
            if (c.kind === "lean")
                out.push("```lean\n" + c.text + "\n```")
            else
                out.push(c.text)
        }
        return out.join("\n") + "\n"
    }

    function titleOf() {
        for (var i = 0; i < cells.count; i++) {
            var c = cells.get(i)
            if (c.kind === "math" && c.text.trim() !== "")
                return c.text.replace(/^#+\s*/, "").trim()
        }
        return "New Sheet"
    }

    function setCells(arr) {
        win.loading = true
        cells.clear()
        for (var i = 0; i < arr.length; i++)
            cells.append(arr[i])
        win.results = ({})
        win.leanResults = ({})
        win.noteTitle = titleOf()
        win.loading = false
        evalNow()
        flick.contentY = 0
    }

    function boot() {
        leanStatus()
        be.send("appearance", {}, function (j) {
            if (j && j.accent)
                Look.systemAccent = j.accent
        })
        be.send("notes", {}, function (j) {
            win.notes = j.notes || []
            if (win.note !== "")
                return
            var want = prefs.lastNote
            var found = win.notes.filter(function (n) { return n.name === want }).length > 0
            if (found)
                openNote(want)
            else if (win.notes.length)
                openNote(win.notes[0].name)
            else
                newNote(win.welcome)
        })
    }

    function refreshNotes() {
        be.send("notes", {}, function (j) {
            if (j.notes)
                win.notes = j.notes
        })
    }

    function openNote(name) {
        if (win.note !== "" && saveTimer.running)
            saveNow()
        be.send("note_load", { name: name }, function (j) {
            if (j.text === undefined)
                return
            win.note = name
            prefs.lastNote = name
            setCells(parseNote(j.text))
        })
    }

    function newNote(text) {
        if (win.note !== "" && saveTimer.running)
            saveNow()
        be.send("note_new", {}, function (j) {
            if (!j.name)
                return
            win.note = j.name
            prefs.lastNote = j.name
            setCells(parseNote(text || ""))
            saveNow()
            Qt.callLater(focusCell, text ? cells.count - 1 : 0, -1)
        })
    }

    function saveNow() {
        saveTimer.stop()
        if (win.note === "")
            return
        win.noteTitle = titleOf()
        be.send("note_save", { name: win.note, text: serialize() }, function () { refreshNotes() })
    }

    function deleteNote(name) {
        be.send("note_delete", { name: name }, function (j) {
            if (!j.ok)
                return
            if (name === win.note) {
                win.note = ""
                be.send("notes", {}, function (k) {
                    win.notes = k.notes || []
                    if (win.notes.length)
                        openNote(win.notes[0].name)
                    else
                        newNote("")
                })
            } else {
                refreshNotes()
            }
        })
    }

    function changed() {
        if (win.loading)
            return
        Qt.callLater(evalNow)
        saveTimer.restart()
    }

    function evalNow() {
        var lines = []
        for (var i = 0; i < cells.count; i++) {
            var c = cells.get(i)
            if (c.kind === "math")
                lines.push({ uid: c.uid, text: c.text })
        }
        be.send("eval", { lines: lines, settings: { exact: win.exact, digits: win.digits, angle: win.angle } }, function (j) {
            if (!j.lines || j.id < win.applied)
                return
            win.applied = j.id
            var m = {}
            for (var k = 0; k < j.lines.length; k++)
                m[j.lines[k].uid] = j.lines[k]
            win.results = m
        })
    }

    function isLeanFence(t) {
        var s = t.trim().toLowerCase()
        return s === "```lean" || s === "lean:" || s === "/lean"
    }

    function setText(i, t) {
        if (i < 0 || i >= cells.count)
            return
        var c = cells.get(i)
        if (c.kind === "math" && /[\r\n]/.test(t)) {
            var parts = parseNote(t)
            cells.setProperty(i, "text", parts[0].kind === "math" ? parts[0].text : "")
            var at = i
            for (var k = parts[0].kind === "math" ? 1 : 0; k < parts.length; k++)
                cells.insert(++at, parts[k])
            Qt.callLater(focusCell, at, -1)
        } else {
            cells.setProperty(i, "text", t)
        }
        changed()
    }

    function split(i, pos) {
        var c = cells.get(i)
        if (isLeanFence(c.text)) {
            cells.setProperty(i, "kind", "lean")
            cells.setProperty(i, "text", "")
            if (i === cells.count - 1)
                cells.append({ uid: newUid(), kind: "math", text: "" })
            changed()
            Qt.callLater(focusCell, i, 0)
            return
        }
        var t = c.text
        cells.setProperty(i, "text", t.slice(0, pos))
        cells.insert(i + 1, { uid: newUid(), kind: "math", text: t.slice(pos) })
        changed()
        Qt.callLater(focusCell, i + 1, 0)
    }

    function mergeUp(i) {
        if (i <= 0)
            return false
        var prev = cells.get(i - 1)
        var cur = cells.get(i)
        if (prev.kind !== "math") {
            if (cur.text === "") {
                cells.remove(i)
                changed()
                Qt.callLater(focusCell, i - 1, -1)
                return true
            }
            return false
        }
        var pos = prev.text.length
        cells.setProperty(i - 1, "text", prev.text + cur.text)
        cells.remove(i)
        changed()
        Qt.callLater(focusCell, i - 1, pos)
        return true
    }

    function mergeDown(i) {
        if (i + 1 >= cells.count)
            return false
        var next = cells.get(i + 1)
        if (next.kind !== "math")
            return false
        var cur = cells.get(i)
        var pos = cur.text.length
        cells.setProperty(i, "text", cur.text + next.text)
        cells.remove(i + 1)
        changed()
        Qt.callLater(focusCell, i, pos)
        return true
    }

    function removeCell(i) {
        if (i < 0 || i >= cells.count)
            return
        cells.remove(i)
        if (!cells.count)
            cells.append({ uid: newUid(), kind: "math", text: "" })
        changed()
    }

    function focusCell(i, pos) {
        if (i < 0)
            return
        if (i >= cells.count) {
            var last = cells.count ? cells.get(cells.count - 1) : null
            if (!last || last.kind !== "math" || last.text !== "")
                cells.append({ uid: newUid(), kind: "math", text: "" })
            i = cells.count - 1
            pos = 0
        }
        var l = rep.itemAt(i) as Loader
        if (l && l.item) {
            l.item.focusAt(pos)
            win.focusIndex = i
            ensureVisible(l)
        }
    }

    function ensureVisible(item) {
        var y = item.y + col.y
        if (y < flick.contentY + 20)
            flick.contentY = Math.max(0, y - 40)
        else if (y + item.height > flick.contentY + flick.height - 40)
            flick.contentY = Math.min(Math.max(0, flick.contentHeight - flick.height), y + item.height - flick.height + 80)
    }

    function insertText(t) {
        var at = Math.min(win.focusIndex, cells.count - 1)
        var c = at >= 0 ? cells.get(at) : null
        if (c && c.kind === "math" && c.text.trim() === "") {
            setText(at, t)
            Qt.callLater(focusCell, at, -1)
            return
        }
        cells.insert(at + 1, { uid: newUid(), kind: "math", text: t })
        changed()
        Qt.callLater(focusCell, at + 1, -1)
    }

    function insertLean() {
        var at = Math.min(win.focusIndex, cells.count - 1)
        var c = at >= 0 ? cells.get(at) : null
        var body = "theorem add_comm' (a b : Nat) : a + b = b + a := by\n  omega"
        if (c && c.kind === "math" && c.text.trim() === "") {
            cells.setProperty(at, "kind", "lean")
            cells.setProperty(at, "text", body)
        } else {
            cells.insert(++at, { uid: newUid(), kind: "lean", text: body })
        }
        if (at === cells.count - 1)
            cells.append({ uid: newUid(), kind: "math", text: "" })
        changed()
        Qt.callLater(focusCell, at, -1)
    }

    function leanStatus() {
        be.send("lean_status", {}, function (j) {
            if (j.status)
                win.lean = j.status
        })
    }

    function installLean() {
        win.installError = ""
        win.install = { stage: "Starting", progress: 0 }
        be.send("lean_install", {}, function (j) {
            win.install = null
            if (j.status)
                win.lean = j.status
            if (!j.ok)
                win.installError = j.error || "Lean couldn't be installed."
        }, function (p) {
            win.install = { stage: p.stage || (win.install ? win.install.stage : ""), progress: p.progress || 0 }
        })
    }

    function cancelInstall() {
        be.send("lean_cancel", {})
    }

    function removeLean() {
        be.send("lean_remove", {}, function (j) {
            if (j.status)
                win.lean = j.status
            win.leanResults = ({})
        })
    }

    function setLean(uid, v) {
        var m = Object.assign({}, win.leanResults)
        m[uid] = v
        win.leanResults = m
    }

    function leanCheck(uid, text, line, col) {
        setLean(uid, Object.assign({}, win.leanResults[uid] || {}, { busy: true }))
        be.send("lean_check", { text: text, line: line, col: col, cell: uid }, function (j) {
            if (j.stale) {
                var r = Object.assign({}, win.leanRetry)
                r[uid] = { text: text, line: line, col: col }
                win.leanRetry = r
                retryTimer.restart()
                return
            }
            if (j.missing)
                leanStatus()
            setLean(uid, j)
        })
    }

    function sizeText(bytes) {
        if (!bytes)
            return ""
        var u = ["B", "KB", "MB", "GB"]
        var i = 0
        while (bytes >= 1000 && i < u.length - 1) {
            bytes /= 1000
            i++
        }
        return bytes.toFixed(i > 1 ? 1 : 0) + " " + u[i]
    }

    function dateText(sec) {
        var d = new Date(sec * 1000)
        var now = new Date()
        if (d.toDateString() === now.toDateString())
            return Qt.formatTime(d, "hh:mm")
        return Qt.formatDate(d, "d MMM yyyy")
    }

    Timer {
        id: saveTimer
        interval: 700
        onTriggered: win.saveNow()
    }

    Timer {
        id: retryTimer
        interval: 1200
        onTriggered: {
            var r = win.leanRetry
            win.leanRetry = ({})
            for (var uid in r)
                win.leanCheck(uid, r[uid].text, r[uid].line, r[uid].col)
        }
    }

    onExactChanged: evalNow()
    onDigitsChanged: evalNow()
    onAngleChanged: evalNow()
    onClosing: if (saveTimer.running) saveNow()

    Component.onCompleted: {
        var maxed = fitWindow()
        if (maxed || Touch.tablet)
            showMaximized()
        else
            win.visible = true
        sized = true
        if (!be.start())
            setCells(parseNote(win.welcome))
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onActivated(page) {
            Platform.activate(win)
            win.raise()
            win.requestActivate()
        }
    }

    Shortcut {
        sequences: [StandardKey.New]
        onActivated: win.newNote("")
    }
    Shortcut {
        sequence: "Ctrl+Shift+L"
        onActivated: win.insertLean()
    }
    Shortcut {
        sequence: "Ctrl+E"
        onActivated: win.exact = !win.exact
    }
    Shortcut {
        sequence: "Escape"
        enabled: win.narrow && win.drawerOpen
        onActivated: win.drawerOpen = false
    }

    function toggleSidebar() {
        if (win.narrow)
            win.drawerOpen = !win.drawerOpen
        else
            win.sidebarOpen = !win.sidebarOpen
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Item {
            visible: win.sidebarShown
            Layout.fillHeight: true
            Layout.preferredWidth: 250
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Rectangle {
                id: bar
                Layout.fillWidth: true
                Layout.preferredHeight: Touch.grow(52, 10)
                color: Look.content
                readonly property bool fewDigits: width < 580

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 12
                    spacing: 8

                    Btn {
                        flat: true
                        glyph: "sidebar"
                        onClicked: win.toggleSidebar()
                    }
                    Text {
                        text: win.noteTitle
                        color: Look.text
                        font.family: Look.display
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    Seg {
                        visible: bar.width >= 440
                        options: [{ id: "exact", label: "Exact" }, { id: "decimal", label: "Decimal" }]
                        current: win.exact ? "exact" : "decimal"
                        onPicked: (id) => win.exact = id === "exact"
                    }
                    Rectangle {
                        visible: !bar.fewDigits
                        implicitWidth: digitsRow.implicitWidth + 8
                        implicitHeight: Touch.hit(Look.mac ? 26 : 32)
                        radius: Look.mac ? 7 : 8
                        color: Look.win ? "transparent" : Look.mac ? (Look.light ? "#e3e3e6" : "#323234") : Look.hover
                        border.width: Look.win ? 1 : 0
                        border.color: Look.cardStroke
                        Row {
                            id: digitsRow
                            anchors.centerIn: parent
                            spacing: 2
                            Repeater {
                                model: [-1, 0, 1]
                                delegate: Item {
                                    required property int modelData
                                    width: modelData === 0 ? digitsLabel.implicitWidth + 10 : Touch.hit(22)
                                    height: Touch.hit(22)
                                    Text {
                                        id: digitsLabel
                                        visible: parent.modelData === 0
                                        anchors.centerIn: parent
                                        text: win.digits + " digits"
                                        color: Look.text
                                        font.family: Look.sans
                                        font.pixelSize: 12
                                    }
                                    Glyph {
                                        visible: parent.modelData !== 0
                                        anchors.centerIn: parent
                                        name: parent.modelData < 0 ? "minus" : "plus"
                                        size: 14
                                        color: Look.sub
                                    }
                                    MouseArea {
                                        anchors.fill: parent
                                        enabled: parent.modelData !== 0
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: win.digits = Math.max(2, Math.min(50, win.digits + (parent.modelData < 0 ? (win.digits > 20 ? -5 : -1) : (win.digits >= 20 ? 5 : 1))))
                                    }
                                }
                            }
                        }
                    }
                    Seg {
                        visible: win.width >= 900
                        options: [{ id: "rad", label: "Rad" }, { id: "deg", label: "Deg" }]
                        current: win.angle
                        onPicked: (id) => win.angle = id
                    }
                    Btn {
                        id: insertBtn
                        glyph: "plus"
                        text: win.width >= 980 ? "Insert" : ""
                        onClicked: insertMenu.open()
                        Popup {
                            id: insertMenu
                            y: insertBtn.height + 6
                            x: insertBtn.width - width
                            padding: 6
                            background: Rectangle {
                                radius: Look.radius
                                color: Look.popup
                                border.width: 1
                                border.color: Look.cardStroke
                            }
                            contentItem: Column {
                                spacing: 0
                                Repeater {
                                    model: [
                                        { g: "chart", t: "Plot", v: "plot sin(x)" },
                                        { g: "matrix", t: "Matrix", v: "[[1, 2], [3, 4]]" },
                                        { g: "func", t: "Function", v: "f(x) = " },
                                        { g: "check", t: "System of equations", v: "x + y = 3; x - y = 1" },
                                        { g: "lean", t: "Lean proof", v: "" }
                                    ]
                                    delegate: MenuItemRow {
                                        required property var modelData
                                        glyph: modelData.g
                                        label: modelData.t
                                        onTriggered: {
                                            insertMenu.close()
                                            if (modelData.g === "lean")
                                                win.insertLean()
                                            else
                                                win.insertText(modelData.v)
                                        }
                                    }
                                }
                            }
                        }
                    }
                    Btn {
                        id: leanBtn
                        glyph: "lean"
                        text: win.install ? Math.round((win.install.progress || 0) * 100) + "%" : bar.width < 660 ? "" : win.lean.installed ? "Lean" : "Lean"
                        onClicked: leanPop.open()
                        LeanPopup {
                            id: leanPop
                            app: win
                            y: leanBtn.height + 6
                            x: leanBtn.width - width
                        }
                    }
                    Btn {
                        id: moreBtn
                        flat: true
                        glyph: "more"
                        visible: win.width < 900 || bar.fewDigits
                        onClicked: moreMenu.open()
                        Popup {
                            id: moreMenu
                            y: moreBtn.height + 6
                            x: moreBtn.width - width
                            padding: 6
                            margins: 8
                            background: Rectangle {
                                radius: Look.radius
                                color: Look.popup
                                border.width: 1
                                border.color: Look.cardStroke
                            }
                            contentItem: Column {
                                spacing: 0
                                MenuItemRow {
                                    visible: win.width < 900
                                    glyph: win.angle === "rad" ? "check" : "none"
                                    label: "Radians"
                                    onTriggered: {
                                        moreMenu.close()
                                        win.angle = "rad"
                                    }
                                }
                                MenuItemRow {
                                    visible: win.width < 900
                                    glyph: win.angle === "deg" ? "check" : "none"
                                    label: "Degrees"
                                    onTriggered: {
                                        moreMenu.close()
                                        win.angle = "deg"
                                    }
                                }
                                MenuItemRow {
                                    visible: bar.fewDigits
                                    glyph: "plus"
                                    label: "More Digits"
                                    hint: win.digits + " digits"
                                    onTriggered: win.digits = Math.min(50, win.digits + (win.digits >= 20 ? 5 : 1))
                                }
                                MenuItemRow {
                                    visible: bar.fewDigits
                                    glyph: "minus"
                                    label: "Fewer Digits"
                                    onTriggered: win.digits = Math.max(2, win.digits + (win.digits > 20 ? -5 : -1))
                                }
                            }
                        }
                    }
                    Btn {
                        id: helpBtn
                        flat: true
                        glyph: "help"
                        onClicked: helpPop.open()
                        Popup {
                            id: helpPop
                            y: helpBtn.height + 6
                            x: helpBtn.width - width
                            width: 420
                            padding: 14
                            margins: 8
                            background: Rectangle {
                                radius: Look.radius
                                color: Look.popup
                                border.width: 1
                                border.color: Look.cardStroke
                            }
                            contentItem: Flickable {
                                implicitWidth: helpCol.implicitWidth
                                implicitHeight: helpCol.implicitHeight
                                contentWidth: width
                                contentHeight: helpCol.implicitHeight
                                interactive: contentHeight > height + 1
                                boundsBehavior: Flickable.StopAtBounds
                                clip: interactive
                                ScrollBar.vertical: ScrollBar {
                                    policy: ScrollBar.AsNeeded
                                }
                                Column {
                                    id: helpCol
                                    spacing: 2
                                    Text {
                                        text: "Try these"
                                        color: Look.text
                                        font.family: Look.sans
                                        font.pixelSize: 14
                                        font.weight: Font.DemiBold
                                        bottomPadding: 6
                                    }
                                    Repeater {
                                        model: win.examples
                                        delegate: Rectangle {
                                            id: exampleRow
                                            required property var modelData
                                            width: 392
                                            height: Touch.grow(26, 10)
                                            radius: Look.controlRadius
                                            color: exm.containsMouse ? Look.hover : "transparent"
                                            Text {
                                                x: 6
                                                anchors.verticalCenter: parent.verticalCenter
                                                width: 210
                                                text: exampleRow.modelData.t
                                                color: Look.text
                                                font.family: Look.codeFont
                                                font.pixelSize: 12
                                                elide: Text.ElideRight
                                            }
                                            Text {
                                                x: 222
                                                anchors.verticalCenter: parent.verticalCenter
                                                text: exampleRow.modelData.d
                                                color: Look.sub
                                                font.family: Look.sans
                                                font.pixelSize: 12
                                            }
                                            MouseArea {
                                                id: exm
                                                anchors.fill: parent
                                                hoverEnabled: true
                                                cursorShape: Qt.PointingHandCursor
                                                onClicked: {
                                                    helpPop.close()
                                                    win.insertText(exampleRow.modelData.t)
                                                }
                                            }
                                        }
                                    }
                                    Text {
                                        width: 392
                                        topPadding: 8
                                        wrapMode: Text.Wrap
                                        text: "Variables carry down the page, ans is the last answer, # starts a heading and // a comment. Hover an answer to copy it as text, LaTeX or Unicode. Ctrl+E switches exact and decimal. Type ```lean and press Return for a Lean proof."
                                        color: Look.sub
                                        font.family: Look.sans
                                        font.pixelSize: 12
                                    }
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: Look.line
                    opacity: flick.contentY > 2 ? 1 : 0
                    Behavior on opacity { NumberAnimation { duration: 120 } }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                color: Look.content

                Flickable {
                    id: flick
                    anchors.fill: parent
                    contentWidth: width
                    contentHeight: col.y + col.height + Math.max(160, height * 0.4)
                    boundsBehavior: Flickable.StopAtBounds
                    clip: true
                    ScrollBar.vertical: ScrollBar {
                        policy: ScrollBar.AsNeeded
                    }

                    MouseArea {
                        width: flick.width
                        height: flick.contentHeight
                        cursorShape: Qt.IBeamCursor
                        onClicked: (m) => {
                            if (m.y > col.y + col.height)
                                win.focusCell(cells.count, 0)
                        }
                    }

                    Column {
                        id: col
                        y: 24
                        x: Math.max(28, (flick.width - width) / 2)
                        width: Math.min(flick.width - 56, 1040)
                        spacing: 0

                        Repeater {
                            id: rep
                            model: cells
                            delegate: Loader {
                                id: ld
                                required property int index
                                required property string uid
                                required property string kind
                                required property string text
                                width: col.width
                                sourceComponent: kind === "lean" ? leanComp : mathComp
                                onLoaded: {
                                    item.app = win
                                }
                                Binding {
                                    target: ld.item
                                    property: "result"
                                    value: win.results[ld.uid] || null
                                    when: ld.kind === "math" && ld.item !== null
                                }
                                Binding {
                                    target: ld.item
                                    property: "check"
                                    value: win.leanResults[ld.uid] || null
                                    when: ld.kind === "lean" && ld.item !== null
                                }
                                Component {
                                    id: mathComp
                                    MathRow {
                                        index: ld.index
                                        uid: ld.uid
                                        text: ld.text
                                        width: col.width
                                        onEditingChanged: if (editing) win.focusIndex = ld.index
                                        onRequestMenu: (r, anchor) => copyMenu.openFor(r, anchor, ld.index)
                                    }
                                }
                                Component {
                                    id: leanComp
                                    LeanCell {
                                        index: ld.index
                                        uid: ld.uid
                                        text: ld.text
                                        width: col.width
                                    }
                                }
                            }
                        }
                    }
                }

                Text {
                    anchors.centerIn: parent
                    visible: be.error !== "" && cells.count === 0
                    text: be.error
                    color: Look.sub
                    font.family: Look.sans
                    font.pixelSize: 14
                }
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        visible: opacity > 0
        opacity: win.narrow && win.drawerOpen ? 1 : 0
        color: Qt.rgba(0, 0, 0, Look.light ? 0.2 : 0.4)
        Behavior on opacity { NumberAnimation { duration: 160 } }
        MouseArea {
            anchors.fill: parent
            onClicked: win.drawerOpen = false
        }
    }

    Rectangle {
        id: sidebar
        x: win.narrow && !win.drawerOpen ? -width : 0
        visible: win.sidebarShown || (win.narrow && x > -width)
        width: 250
        height: parent.height
        color: Look.sidebar
        Behavior on x {
            enabled: win.narrow
            NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
        }

        MouseArea {
            anchors.fill: parent
            enabled: win.narrow
            acceptedButtons: Qt.AllButtons
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.topMargin: 12
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 16
                Layout.rightMargin: 10
                Text {
                    text: "Sheets"
                    color: Look.text
                    font.family: Look.display
                    font.pixelSize: Look.mac ? 15 : 16
                    font.weight: Font.DemiBold
                    Layout.fillWidth: true
                }
                Btn {
                    flat: true
                    glyph: "compose"
                    onClicked: {
                        win.drawerOpen = false
                        win.newNote("")
                    }
                }
            }

            ListView {
                id: noteList
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 2
                model: win.notes
                boundsBehavior: Flickable.StopAtBounds
                delegate: Rectangle {
                    id: nrow
                    required property var modelData
                    readonly property bool on: modelData.name === win.note
                    x: 8
                    width: noteList.width - 16
                    height: Touch.grow(54, 8)
                    radius: Look.controlRadius
                    color: on ? (Look.win ? Look.selected : Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, Look.light ? 0.16 : 0.28)) : nma.containsMouse ? Look.hover : "transparent"
                    Rectangle {
                        visible: Look.win && nrow.on
                        x: 0
                        anchors.verticalCenter: parent.verticalCenter
                        width: 3
                        height: 16
                        radius: 1.5
                        color: Look.accent
                    }
                    Column {
                        x: 12
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 24
                        spacing: 2
                        Text {
                            width: parent.width
                            text: nrow.on ? win.noteTitle : nrow.modelData.title
                            color: Look.text
                            font.family: Look.sans
                            font.pixelSize: 13
                            font.weight: Font.DemiBold
                            elide: Text.ElideRight
                        }
                        Text {
                            width: parent.width
                            text: win.dateText(nrow.modelData.modified) + "  " + (nrow.modelData.preview || "")
                            color: Look.sub
                            font.family: Look.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                        }
                    }
                    MouseArea {
                        id: nma
                        anchors.fill: parent
                        hoverEnabled: true
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        onClicked: (m) => {
                            if (m.button === Qt.RightButton) {
                                confirm.ask("Delete “" + nrow.modelData.title + "”?", "The sheet moves to Math’s trash folder in ~/.local/share/kwick-math/notes/.trash.", "Delete", function () { win.deleteNote(nrow.modelData.name) })
                            } else {
                                win.drawerOpen = false
                                if (!nrow.on)
                                    win.openNote(nrow.modelData.name)
                            }
                        }
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                Layout.margins: 14
                text: be.error !== "" ? be.error : be.ready ? be.versions + (be.casAvailable ? " · symbolic math ready" : " · symbolic math not installed") : "Starting the math engine…"
                color: be.error !== "" ? Look.bad : Look.faint
                font.family: Look.sans
                font.pixelSize: 11
                wrapMode: Text.Wrap
            }
        }

        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: Look.line
        }
    }

    Popup {
        id: copyMenu
        property var result: null
        property int row: -1
        padding: 6
        background: Rectangle {
            radius: Look.radius
            color: Look.popup
            border.width: 1
            border.color: Look.cardStroke
        }
        function openFor(r, anchor, i) {
            copyMenu.result = r
            copyMenu.row = i
            var p = anchor.mapToItem(Overlay.overlay, 0, anchor.height + 4)
            copyMenu.x = Math.min(p.x, win.width - 240)
            copyMenu.y = Math.min(p.y, win.height - 220)
            copyMenu.open()
        }
        contentItem: Column {
            MenuItemRow {
                label: "Copy"
                hint: copyMenu.result ? copyMenu.result.text || "" : ""
                onTriggered: { win.copy(copyMenu.result.text); copyMenu.close() }
            }
            MenuItemRow {
                label: "Copy as LaTeX"
                onTriggered: { win.copy(copyMenu.result.latex); copyMenu.close() }
            }
            MenuItemRow {
                label: "Copy as Unicode"
                hint: copyMenu.result ? copyMenu.result.unicode || "" : ""
                onTriggered: { win.copy(copyMenu.result.unicode || copyMenu.result.text); copyMenu.close() }
            }
            MenuItemRow {
                visible: !!copyMenu.result && !!copyMenu.result.decimal && copyMenu.result.decimal !== copyMenu.result.text
                label: "Copy Decimal"
                hint: copyMenu.result && copyMenu.result.decimal ? copyMenu.result.decimal : ""
                onTriggered: { win.copy(copyMenu.result.decimal); copyMenu.close() }
            }
            MenuItemRow {
                visible: !!copyMenu.result && !!copyMenu.result.exact
                label: "Copy Exact"
                hint: copyMenu.result && copyMenu.result.exact ? copyMenu.result.exact : ""
                onTriggered: { win.copy(copyMenu.result.exact); copyMenu.close() }
            }
            MenuItemRow {
                label: "Use on Next Line"
                glyph: "plus"
                onTriggered: {
                    var r = copyMenu.result
                    copyMenu.close()
                    if (r && r.kind !== "solve") {
                        win.focusIndex = copyMenu.row
                        win.insertText(r.text)
                    }
                }
                visible: !!copyMenu.result && copyMenu.result.kind !== "solve"
            }
        }
    }

    Popup {
        id: confirm
        property string head
        property string body
        property string action
        property var yesAction: null
        modal: true
        anchors.centerIn: Overlay.overlay
        width: 360
        padding: 20
        function ask(h, b, a, cb) {
            confirm.head = h
            confirm.body = b
            confirm.action = a
            confirm.yesAction = cb
            confirm.open()
        }
        background: Rectangle {
            radius: Look.radius + 2
            color: Look.popup
            border.width: 1
            border.color: Look.cardStroke
        }
        contentItem: ColumnLayout {
            spacing: 12
            Text {
                Layout.fillWidth: true
                text: confirm.head
                color: Look.text
                font.family: Look.sans
                font.pixelSize: 15
                font.weight: Font.DemiBold
                wrapMode: Text.Wrap
            }
            Text {
                Layout.fillWidth: true
                text: confirm.body
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 13
                wrapMode: Text.Wrap
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 8
                Btn {
                    text: "Cancel"
                    onClicked: confirm.close()
                }
                Btn {
                    primary: true
                    danger: true
                    text: confirm.action
                    onClicked: {
                        confirm.close()
                        if (typeof confirm.yesAction === "function")
                            confirm.yesAction.call(confirm)
                    }
                }
            }
        }
    }

    Rectangle {
        id: toast
        property string msg
        function show(m) {
            toast.msg = m
            toast.opacity = 1
            toastTimer.restart()
        }
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 24
        width: toastText.implicitWidth + 28
        height: 32
        radius: 16
        color: Look.popup
        border.width: 1
        border.color: Look.cardStroke
        opacity: 0
        Behavior on opacity { NumberAnimation { duration: 160 } }
        Text {
            id: toastText
            anchors.centerIn: parent
            text: toast.msg
            color: Look.text
            font.family: Look.sans
            font.pixelSize: 13
        }
        Timer {
            id: toastTimer
            interval: 1300
            onTriggered: toast.opacity = 0
        }
    }
}
