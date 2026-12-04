import QtQuick
import QtQuick.Window
import QtQuick.Controls.Basic
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Item {
    id: ed

    property string noteId: ""
    property bool rich: true
    property bool readOnly: false
    property string base: ""
    property string mtime: "0"
    property real modified: 0
    property string lastSaved: ""
    property bool dirty: false
    property bool loading: false
    property var pending: null
    property int pendingAt: -1
    property bool typed: false
    property var checks: []
    property var codes: []
    property var fmt: ({})
    property int imageWidth: 0
    property int tick: 0
    property string banner: ""
    property string bannerAction: ""
    readonly property alias area: area
    property alias scrollY: flick.contentY
    readonly property bool hasNote: noteId !== ""
    readonly property bool canFormat: hasNote && rich && !readOnly
    readonly property int margin: width < 460 ? 20 : (Look.mac ? 26 : 30)
    readonly property real kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    readonly property int bottomSafe: Math.max(Touch.homeInset, kbInset) + 16
    readonly property int maxText: 860
    onKbInsetChanged: if (area.activeFocus && kbInset > 0) Qt.callLater(ed.ensureVisible)

    signal edited()
    signal filesDropped(var urls, int position)
    signal pasteFiles(var paths, int position)
    signal pasteImage(int position)
    signal bannerClicked()
    signal contextMenu(real x, real y)
    signal leave()
    signal linkRequested()

    function look() {
        return { mono: Look.mono, code: "#00000000", inline: Look.inlineCode, link: Look.link, line: Look.line, size: Look.bodySize, font: Look.sans }
    }

    function markdown() {
        return area.text
    }

    function load(n) {
        loading = true
        pending = null
        noteId = n.id
        rich = n.rich !== false
        base = n.base || ""
        mtime = n.mtime || "0"
        modified = n.modified || 0
        area.textFormat = rich ? TextEdit.MarkdownText : TextEdit.PlainText
        area.text = rich ? n.body : n.source
        imageWidth = Math.max(120, Math.min(area.width, 680))
        if (rich)
            KwickText.decorate(area.textDocument, look(), base, imageWidth)
        lastSaved = markdown()
        dirty = false
        loading = false
        refreshMarks()
        flick.contentY = 0
    }

    function clear() {
        loading = true
        noteId = ""
        area.textFormat = TextEdit.PlainText
        area.text = ""
        lastSaved = ""
        dirty = false
        checks = []
        codes = []
        loading = false
    }

    function redecorate() {
        if (!hasNote || !rich)
            return
        const was = loading
        loading = true
        imageWidth = Math.max(120, Math.min(area.width, 680))
        KwickText.decorate(area.textDocument, look(), base, imageWidth)
        if (!dirty)
            lastSaved = markdown()
        loading = was
        refreshMarks()
    }

    function refreshMarks() {
        if (!hasNote || !rich) {
            checks = []
            codes = []
            return
        }
        checks = KwickText.checks(area.textDocument)
        codes = KwickText.codeBlocks(area.textDocument)
        tick++
    }

    function refreshFormat() {
        if (!hasNote || !rich) {
            fmt = ({})
            return
        }
        const f = KwickText.state(area.textDocument, area.cursorPosition, anchorPos())
        if (pending) {
            for (const k in pending)
                f[k] = pending[k]
        }
        fmt = f
    }

    function anchorPos() {
        return area.cursorPosition === area.selectionEnd ? area.selectionStart : area.selectionEnd
    }

    function focusEnd() {
        area.forceActiveFocus()
        area.cursorPosition = area.length
    }

    function focusStart() {
        area.forceActiveFocus()
        area.cursorPosition = 0
    }

    function toggle(what) {
        if (!canFormat)
            return
        if (area.selectionStart !== area.selectionEnd) {
            KwickText.toggle(area.textDocument, area.selectionStart, area.selectionEnd, what)
        } else {
            const p = Object.assign({}, pending || {})
            p[what] = !fmt[what]
            pending = p
            pendingAt = area.cursorPosition
            typed = false
        }
        refreshFormat()
    }

    function setStyle(s) {
        if (!canFormat)
            return
        KwickText.setStyle(area.textDocument, area.selectionStart, area.selectionEnd, s, Look.bodySize)
        refreshFormat()
        refreshMarks()
    }

    function indent(d) {
        if (!canFormat)
            return
        KwickText.indent(area.textDocument, area.selectionStart, area.selectionEnd, d)
        refreshFormat()
        refreshMarks()
    }

    function toggleCheckAtCursor() {
        if (!canFormat)
            return
        if (fmt.style !== "check")
            setStyle("check")
        else
            KwickText.toggleCheck(area.textDocument, area.cursorPosition)
        refreshMarks()
    }

    function link(url, text) {
        if (!canFormat)
            return
        const s = area.selectionStart
        const e = area.selectionEnd
        const p = KwickText.insertLink(area.textDocument, s, e, url, text)
        area.cursorPosition = p
        refreshFormat()
    }

    function linkHere() {
        if (!hasNote || !rich)
            return ({})
        return KwickText.linkRange(area.textDocument, area.cursorPosition)
    }

    function insertImage(name, position) {
        const p = KwickText.insertImage(area.textDocument, position < 0 ? area.cursorPosition : position, base, name, imageWidth)
        area.cursorPosition = p
        refreshMarks()
    }

    function insertFileLink(name, title, position) {
        area.cursorPosition = position < 0 ? area.cursorPosition : position
        area.select(area.cursorPosition, area.cursorPosition)
        link(name, title)
    }

    function reveal(q) {
        const terms = String(q || "").trim().toLowerCase().split(/\s+/).filter(function (t) { return t.length > 0 })
        if (!terms.length)
            return
        const plain = area.getText(0, area.length).toLowerCase()
        let best = -1
        let len = 0
        for (const t of terms) {
            const i = plain.indexOf(t)
            if (i >= 0 && (best < 0 || i < best)) {
                best = i
                len = t.length
            }
        }
        if (best >= 0) {
            area.select(best, best + len)
            Qt.callLater(ed.ensureVisible)
        }
    }

    function paste() {
        if (KwickText.clipboardHasImage()) {
            ed.pasteImage(area.cursorPosition)
            return true
        }
        const files = KwickText.clipboardFiles()
        if (files.length > 0) {
            ed.pasteFiles(files, area.cursorPosition)
            return true
        }
        const p = KwickText.paste(area.textDocument, area.selectionStart, area.selectionEnd)
        if (p >= 0) {
            area.cursorPosition = p
            return true
        }
        return false
    }

    function ensureVisible() {
        const r = area.cursorRectangle
        const top = area.y + r.y
        const pad = 24 + ed.bottomSafe
        if (top < flick.contentY + 8)
            flick.contentY = Math.max(0, top - 24)
        else if (top + r.height > flick.contentY + flick.height - pad)
            flick.contentY = Math.min(flick.contentHeight - flick.height + flick.bottomMargin, top + r.height - flick.height + pad + 24)
    }

    function applyPending() {
        if (!pending)
            return
        const end = area.cursorPosition
        if (typed && end > pendingAt && end - pendingAt <= 16)
            KwickText.apply(area.textDocument, pendingAt, end, pending)
        pending = null
        typed = false
        refreshFormat()
    }

    readonly property string dateText: {
        if (!hasNote || !modified)
            return ""
        const d = new Date(modified * 1000)
        return d.toLocaleDateString(Qt.locale(), "d MMMM yyyy") + " at " + d.toLocaleTimeString(Qt.locale(), Qt.locale().timeFormat(Locale.ShortFormat).replace(/[:.]ss/, ""))
    }

    Rectangle {
        id: bannerBox
        visible: ed.banner !== "" && ed.hasNote
        z: 3
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 10
        height: visible ? bannerRow.implicitHeight + 16 : 0
        radius: Look.radius
        color: Look.banner
        RowLayout {
            id: bannerRow
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 8
            spacing: 10
            Glyph { name: "info"; size: 16; color: Look.sub }
            Text {
                Layout.fillWidth: true
                text: ed.banner
                color: Look.text
                font.family: Look.sans
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
            Btn {
                visible: ed.bannerAction !== ""
                text: ed.bannerAction
                onClicked: ed.bannerClicked()
            }
        }
    }

    Flickable {
        id: flick
        anchors.fill: parent
        anchors.topMargin: bannerBox.visible ? bannerBox.height + 10 : 0
        anchors.bottomMargin: ed.kbInset
        bottomMargin: ed.kbInset > 0 ? 16 : ed.bottomSafe
        contentWidth: width
        contentHeight: column.height
        clip: true
        flickDeceleration: Touch.pick(1500, 2600)
        maximumFlickVelocity: Touch.pick(2500, 3800)
        boundsBehavior: Flickable.StopAtBounds
        interactive: Touch.active
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

        WheelHandler {
            target: null
            onWheel: function (e) {
                const dy = e.pixelDelta.y !== 0 ? e.pixelDelta.y : e.angleDelta.y / 120 * 60
                flick.contentY = Math.max(0, Math.min(flick.contentHeight - flick.height + flick.bottomMargin, flick.contentY - dy))
            }
        }

        Item {
            id: column
            width: flick.width
            height: Math.max(flick.height, area.y + area.contentHeight + 160 + ed.bottomSafe)

            Text {
                id: dateLabel
                visible: ed.hasNote
                anchors.horizontalCenter: parent.horizontalCenter
                y: ed.width < 460 ? 10 : 14
                width: parent.width - ed.margin * 2
                horizontalAlignment: Text.AlignHCenter
                elide: Text.ElideRight
                text: ed.dateText
                color: Look.faint
                font.family: Look.sans
                font.pixelSize: 12
            }

            Repeater {
                model: ed.codes
                delegate: Rectangle {
                    id: codeBg
                    required property var modelData
                    readonly property rect a: { ed.tick; area.contentHeight; area.width; return area.positionToRectangle(Math.min(modelData.start, area.length)) }
                    readonly property rect b: { ed.tick; area.contentHeight; area.width; return area.positionToRectangle(Math.min(modelData.end, area.length)) }
                    x: area.x - 12
                    y: area.y + a.y - 7
                    width: area.width + 24
                    height: b.y + b.height - a.y + 14
                    radius: Look.mac ? 8 : Look.win ? 6 : 10
                    color: Look.code
                    border.width: 1
                    border.color: Look.codeStroke
                }
            }

            TextEdit {
                id: area
                x: Math.max(ed.margin, (column.width - ed.maxText) / 2)
                y: dateLabel.y + dateLabel.height + 14
                width: Math.min(ed.maxText, column.width - ed.margin * 2)
                height: Math.max(contentHeight, flick.height - y - 24)
                enabled: ed.hasNote
                readOnly: ed.readOnly
                textFormat: TextEdit.MarkdownText
                wrapMode: TextEdit.Wrap
                selectByMouse: true
                persistentSelection: true
                color: Look.body
                selectionColor: Look.selection
                selectedTextColor: Look.body
                font.family: ed.rich ? Look.sans : Look.mono
                font.pixelSize: ed.rich ? Look.bodySize : 13
                baseUrl: ed.base !== "" ? "file://" + ed.base + "/" : ""
                tabStopDistance: 28
                cursorDelegate: Rectangle {
                    id: caret
                    width: 2
                    color: Look.mac ? Look.accent : Look.text
                    visible: area.activeFocus && area.selectionStart === area.selectionEnd
                    SequentialAnimation on opacity {
                        running: caret.visible && Qt.application.state === Qt.ApplicationActive
                        loops: Animation.Infinite
                        NumberAnimation { to: 1; duration: 0 }
                        PauseAnimation { duration: 560 }
                        NumberAnimation { to: 0; duration: 120 }
                        PauseAnimation { duration: 400 }
                        NumberAnimation { to: 1; duration: 120 }
                    }
                }

                onTextChanged: {
                    if (ed.loading)
                        return
                    ed.dirty = true
                    ed.edited()
                    Qt.callLater(ed.refreshMarks)
                    if (ed.pending)
                        Qt.callLater(ed.applyPending)
                }
                onCursorPositionChanged: {
                    if (ed.pending && !ed.typed && cursorPosition !== ed.pendingAt)
                        ed.pending = null
                    Qt.callLater(ed.refreshFormat)
                }
                onSelectionStartChanged: Qt.callLater(ed.refreshFormat)
                onSelectionEndChanged: Qt.callLater(ed.refreshFormat)
                onCursorRectangleChanged: if (activeFocus) ed.ensureVisible()
                onWidthChanged: resizeTimer.restart()
                onContentHeightChanged: ed.tick++

                Keys.onPressed: function (e) {
                    const ctrl = (e.modifiers & Qt.ControlModifier) !== 0
                    const shift = (e.modifiers & Qt.ShiftModifier) !== 0
                    const alt = (e.modifiers & (Qt.AltModifier | Qt.MetaModifier)) !== 0
                    if (e.key === Qt.Key_Escape) {
                        ed.leave()
                        e.accepted = true
                        return
                    }
                    if (e.matches(StandardKey.Paste)) {
                        if (!ed.readOnly && ed.paste()) {
                            e.accepted = true
                            return
                        }
                        if (!ed.rich)
                            return
                        e.accepted = true
                        return
                    }
                    if (!ed.rich || ed.readOnly)
                        return
                    if (ctrl && !alt) {
                        const k = e.key
                        let act = null
                        if (!shift && k === Qt.Key_B) act = function () { ed.toggle("bold") }
                        else if (!shift && k === Qt.Key_I) act = function () { ed.toggle("italic") }
                        else if (!shift && k === Qt.Key_U) act = function () { ed.toggle("underline") }
                        else if (!shift && k === Qt.Key_K) act = function () { ed.linkRequested() }
                        else if (k === Qt.Key_BracketRight || k === Qt.Key_BraceRight) act = function () { ed.indent(1) }
                        else if (k === Qt.Key_BracketLeft || k === Qt.Key_BraceLeft) act = function () { ed.indent(-1) }
                        else if (shift && k === Qt.Key_X) act = function () { ed.toggle("strike") }
                        else if (shift && k === Qt.Key_T) act = function () { ed.setStyle("title") }
                        else if (shift && k === Qt.Key_H) act = function () { ed.setStyle("heading") }
                        else if (shift && k === Qt.Key_J) act = function () { ed.setStyle("subheading") }
                        else if (shift && k === Qt.Key_B) act = function () { ed.setStyle("body") }
                        else if (shift && k === Qt.Key_M) act = function () { ed.setStyle("mono") }
                        else if (shift && k === Qt.Key_L) act = function () { ed.setStyle("check") }
                        else if (shift && k === Qt.Key_U) act = function () { ed.toggleCheckAtCursor() }
                        else if (shift && (k === Qt.Key_7 || k === Qt.Key_Ampersand)) act = function () { ed.setStyle("bullet") }
                        else if (shift && (k === Qt.Key_9 || k === Qt.Key_ParenLeft)) act = function () { ed.setStyle("number") }
                        if (act) {
                            act()
                            e.accepted = true
                            return
                        }
                    }
                    if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && !shift && !ctrl && !alt) {
                        area.cursorPosition = KwickText.newParagraph(area.textDocument, area.cursorPosition, ed.anchorPos())
                        ed.refreshMarks()
                        e.accepted = true
                        return
                    }
                    if (e.key === Qt.Key_Space && !ctrl && !alt && area.selectionStart === area.selectionEnd) {
                        const p = KwickText.autoFormat(area.textDocument, area.cursorPosition, Look.bodySize)
                        if (p >= 0) {
                            area.cursorPosition = p
                            ed.refreshFormat()
                            ed.refreshMarks()
                            e.accepted = true
                            return
                        }
                    }
                    if ((e.key === Qt.Key_Tab || e.key === Qt.Key_Backtab) && !ctrl && !alt && ed.fmt.list) {
                        ed.indent(e.key === Qt.Key_Backtab || shift ? -1 : 1)
                        e.accepted = true
                        return
                    }
                    if (e.key === Qt.Key_Backspace && !ctrl && !alt && ed.fmt.list && ed.fmt.atStart) {
                        ed.indent(-1)
                        e.accepted = true
                        return
                    }
                    if (e.key === Qt.Key_Backspace && !ctrl && ed.fmt.atStart && ed.fmt.style !== "body" && ed.fmt.empty) {
                        ed.setStyle("body")
                        e.accepted = true
                        return
                    }
                    if (ed.pending && e.text !== "" && !ctrl)
                        ed.typed = true
                }

                TapHandler {
                    acceptedButtons: Qt.LeftButton
                    onTapped: function (ev) {
                        const href = area.linkAt(ev.position.x, ev.position.y)
                        if (href !== "" && area.selectionStart === area.selectionEnd)
                            Qt.openUrlExternally(href.indexOf(":") > 0 ? href : "file://" + ed.base + "/" + href)
                    }
                }
                TapHandler {
                    acceptedButtons: Qt.RightButton
                    onTapped: function (ev) {
                        const p = area.positionAt(ev.position.x, ev.position.y)
                        if (p < area.selectionStart || p > area.selectionEnd || area.selectionStart === area.selectionEnd)
                            area.cursorPosition = p
                        area.forceActiveFocus()
                        const g = area.mapToItem(ed, ev.position.x, ev.position.y)
                        ed.contextMenu(g.x, g.y)
                    }
                }
                HoverHandler {
                    cursorShape: area.hoveredLink !== "" ? Qt.PointingHandCursor : Qt.IBeamCursor
                }
            }

            Repeater {
                model: ed.checks
                delegate: Item {
                    id: box
                    required property var modelData
                    readonly property rect r: { ed.tick; area.contentHeight; area.width; return area.positionToRectangle(Math.min(modelData.pos, area.length)) }
                    readonly property real line: Math.min(r.height, Look.bodySize * 1.45)
                    x: area.x + r.x - 26
                    y: area.y + r.y + (line - height) / 2
                    width: 22
                    height: 22
                    Rectangle {
                        anchors.centerIn: parent
                        width: 26
                        height: 22
                        color: Look.editorBg
                    }
                    Rectangle {
                        anchors.centerIn: parent
                        width: 18
                        height: 18
                        radius: 9
                        color: box.modelData.checked ? Look.checkFill : "transparent"
                        border.width: box.modelData.checked ? 0 : 1.3
                        border.color: ma.containsMouse ? Look.sub : Look.uncheck
                        scale: ma.pressed ? 0.9 : 1
                        Behavior on scale { NumberAnimation { duration: 90 } }
                        Glyph {
                            anchors.centerIn: parent
                            visible: box.modelData.checked
                            name: "check"
                            size: 12
                            stroke: 2.4
                            color: Look.checkMark
                        }
                    }
                    MouseArea {
                        id: ma
                        anchors.fill: parent
                        anchors.margins: -Math.max(0, (Touch.hit(22) - 22) / 2)
                        hoverEnabled: true
                        enabled: !ed.readOnly
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            KwickText.toggleCheck(area.textDocument, box.modelData.pos)
                            ed.refreshMarks()
                        }
                    }
                }
            }
        }
    }

    DropArea {
        anchors.fill: parent
        enabled: ed.hasNote && !ed.readOnly
        keys: ["text/uri-list"]
        onDropped: function (drop) {
            if (!drop.hasUrls)
                return
            const p = area.mapFromItem(ed, drop.x, drop.y)
            ed.filesDropped(drop.urls, area.positionAt(p.x, p.y))
            drop.accept(Qt.CopyAction)
        }
    }

    Text {
        visible: !ed.hasNote
        anchors.centerIn: parent
        text: ""
        color: Look.faint
    }

    Timer {
        id: resizeTimer
        interval: 450
        onTriggered: {
            const w = Math.max(120, Math.min(area.width, 680))
            if (ed.hasNote && ed.rich && Math.abs(w - ed.imageWidth) > 24 && area.textDocument && KwickText.plainText(area.textDocument).indexOf("￼") >= 0)
                ed.redecorate()
            ed.tick++
        }
    }

    Connections {
        target: Look
        function onLightChanged() { ed.redecorate() }
        function onLayoutChanged() { ed.redecorate() }
    }
}
