pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls.Basic

Item {
    id: pane

    property int tabId: 0
    property string filePath: ""
    property string fileName: "Untitled"
    property string language: "plain"
    property bool dirty: false
    property bool readOnlyFile: false
    property string initialText: ""
    property bool wordWrap: true
    property bool showLineNumbers: true
    property int fontSize: 14
    property int tabSize: 4
    property bool activeTab: false

    property int cursorLine: 1
    property int cursorColumn: 1
    property int lineCount: 1
    property int wordCount: 0
    property int charCount: 0
    property real activeBlockY: 0
    property real activeBlockH: 20
    property var gutterLines: []
    property bool loading: true
    property bool loadedOnce: false

    readonly property bool canUndo: area.canUndo
    readonly property bool canRedo: area.canRedo
    readonly property alias textArea: area
    readonly property alias flickable: flick

    signal statsUpdated()
    signal modifiedChanged(bool isDirty)

    FontMetrics {
        id: fm
        font.family: Look.monoFont
        font.pixelSize: pane.fontSize
    }

    readonly property int gutterDigits: Math.max(2, String(Math.max(1, pane.lineCount)).length)
    readonly property int gutterWidth: pane.showLineNumbers ? Math.max(44, Math.ceil(gutterDigits * fm.advanceWidth("9")) + 22) : 0

    function syncHighlighter() {
        KwickText.attachHighlighter(area.textDocument, pane.language, !Look.light)
    }

    function refreshLayout() {
        const lh = Math.max(16, fm.height)
        const geo = KwickText.blockGeometry(area.textDocument, area.cursorPosition, lh)
        activeBlockY = Number(geo.y || 0)
        activeBlockH = Math.max(lh, Number(geo.h || lh))
        if (pane.showLineNumbers)
            gutterLines = KwickText.visibleLines(area.textDocument, flick.contentY, Math.max(200, flick.height), lh)
    }

    function refreshStats() {
        const st = KwickText.cursorLineCol(area.textDocument, area.cursorPosition)
        cursorLine = Number(st.line || 1)
        cursorColumn = Number(st.column || 1)
        lineCount = Number(st.lines || 1)
        wordCount = Number(st.words || 0)
        charCount = Number(st.chars || 0)
        refreshLayout()
        statsUpdated()
    }

    function loadContent(text) {
        loading = true
        area.text = text
        KwickText.clearUndo(area.textDocument)
        syncHighlighter()
        area.cursorPosition = 0
        flick.contentX = 0
        flick.contentY = 0
        dirty = false
        loading = false
        loadedOnce = true
        Qt.callLater(refreshStats)
    }

    function markSaved() {
        if (dirty) {
            dirty = false
            modifiedChanged(false)
        }
    }

    function focusEditor() {
        area.forceActiveFocus()
    }

    function ensureCursorVisible() {
        const cr = area.cursorRectangle
        const padV = Math.max(28, fm.height * 2)
        const padH = 36
        const top = cr.y
        const bottom = cr.y + cr.height
        if (top < flick.contentY + 8)
            flick.contentY = Math.max(0, top - 8)
        else if (bottom > flick.contentY + flick.height - padV)
            flick.contentY = Math.max(0, Math.min(Math.max(0, flick.contentHeight - flick.height), bottom - flick.height + padV))
        if (!pane.wordWrap) {
            const left = cr.x
            const right = cr.x + cr.width
            if (left < flick.contentX + 12)
                flick.contentX = Math.max(0, left - 12)
            else if (right > flick.contentX + flick.width - padH)
                flick.contentX = Math.max(0, Math.min(Math.max(0, flick.contentWidth - flick.width), right - flick.width + padH))
        }
    }

    function centerCursor() {
        const cr = area.cursorRectangle
        const targetY = cr.y - flick.height * 0.38
        flick.contentY = Math.max(0, Math.min(Math.max(0, flick.contentHeight - flick.height), targetY))
        if (!pane.wordWrap) {
            const targetX = cr.x - flick.width * 0.3
            flick.contentX = Math.max(0, Math.min(Math.max(0, flick.contentWidth - flick.width), targetX))
        }
    }

    function insertSnippet(str) {
        if (pane.readOnlyFile)
            return
        const s = area.selectionStart
        const e = area.selectionEnd
        const pos = KwickText.insertText(area.textDocument, s, e, str)
        if (str === "{}")
            area.cursorPosition = Math.max(0, pos - 1)
        else
            area.cursorPosition = pos
        area.forceActiveFocus()
    }

    function indent(outdent) {
        if (pane.readOnlyFile)
            return
        const res = KwickText.indentSelection(area.textDocument, area.selectionStart, area.selectionEnd, outdent, pane.tabSize)
        if (res.start === res.end)
            area.cursorPosition = res.start
        else
            area.select(res.start, res.end)
        area.forceActiveFocus()
    }

    function findInDoc(query, caseSensitive, backwards, fromStart) {
        if (!query)
            return { found: false, total: 0, index: 0 }
        let fromPos = area.cursorPosition
        if (fromStart)
            fromPos = 0
        else if (backwards)
            fromPos = Math.min(area.selectionStart, area.selectionEnd)
        else
            fromPos = Math.max(area.selectionStart, area.selectionEnd)
        const res = KwickText.findNext(area.textDocument, query, fromPos, caseSensitive, backwards)
        if (res.found) {
            area.select(res.start, res.end)
            Qt.callLater(centerCursor)
        }
        return res
    }

    function replaceCurrent(query, replacement, caseSensitive) {
        if (!query || pane.readOnlyFile)
            return { replaced: false, next: { found: false, total: 0, index: 0 } }
        const sel = area.selectedText
        const matches = caseSensitive ? sel === query : sel.toLowerCase() === query.toLowerCase()
        if (matches && area.selectionStart !== area.selectionEnd) {
            const pos = KwickText.insertText(area.textDocument, area.selectionStart, area.selectionEnd, replacement)
            area.cursorPosition = pos
            return { replaced: true, next: findInDoc(query, caseSensitive, false, false) }
        }
        return { replaced: false, next: findInDoc(query, caseSensitive, false, false) }
    }

    function replaceAllInDoc(query, replacement, caseSensitive) {
        if (!query || pane.readOnlyFile)
            return 0
        const count = KwickText.replaceAll(area.textDocument, query, replacement, caseSensitive)
        Qt.callLater(refreshStats)
        return count
    }

    onLanguageChanged: if (loadedOnce) syncHighlighter()
    onWordWrapChanged: if (loadedOnce) Qt.callLater(refreshLayout)
    onFontSizeChanged: if (loadedOnce) Qt.callLater(refreshLayout)
    onShowLineNumbersChanged: if (loadedOnce) Qt.callLater(refreshLayout)
    onWidthChanged: if (loadedOnce) Qt.callLater(refreshLayout)
    onHeightChanged: if (loadedOnce) Qt.callLater(refreshLayout)

    Connections {
        target: Look
        function onLightChanged() {
            if (pane.loadedOnce)
                pane.syncHighlighter()
        }
    }

    Component.onCompleted: {
        loadContent(pane.initialText)
    }

    Rectangle {
        anchors.fill: parent
        color: Look.editorBg
    }

    Rectangle {
        id: gutter
        visible: pane.showLineNumbers
        anchors.left: parent.left
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        width: pane.gutterWidth
        color: Look.gutterBg
        clip: true

        Rectangle {
            visible: pane.activeTab
            x: 0
            y: pane.activeBlockY + area.topPadding - flick.contentY
            width: gutter.width
            height: pane.activeBlockH
            color: Look.currentLine
        }

        Repeater {
            model: pane.gutterLines
            delegate: Text {
                required property var modelData
                x: 0
                y: modelData.y + area.topPadding - flick.contentY
                width: gutter.width - 10
                height: Math.max(16, fm.height)
                text: String(modelData.line)
                horizontalAlignment: Text.AlignRight
                verticalAlignment: Text.AlignVCenter
                font.family: Look.monoFont
                font.pixelSize: Math.max(10, pane.fontSize - 1)
                font.weight: modelData.line === pane.cursorLine ? Font.DemiBold : Font.Normal
                color: modelData.line === pane.cursorLine ? Look.gutterActive : Look.gutterText
            }
        }

        Rectangle {
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: parent.bottom
            width: 1
            color: Look.line
        }
    }

    Flickable {
        id: flick
        anchors.left: pane.showLineNumbers ? gutter.right : parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: parent.bottom
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        contentWidth: pane.wordWrap ? width : Math.max(width, area.implicitWidth + 32)
        contentHeight: Math.max(height, area.implicitHeight + 64)

        onContentYChanged: if (pane.loadedOnce && pane.showLineNumbers) pane.refreshLayout()
        onHeightChanged: if (pane.loadedOnce && pane.showLineNumbers) pane.refreshLayout()

        ScrollBar.vertical: ScrollBar {
            id: vScroll
            policy: ScrollBar.AsNeeded
            width: 10
            contentItem: Rectangle {
                implicitWidth: 6
                radius: 3
                color: vScroll.pressed ? Look.sub : vScroll.hovered ? Look.faint : Qt.rgba(Look.sub.r, Look.sub.g, Look.sub.b, 0.35)
            }
            background: Rectangle { color: "transparent" }
        }

        ScrollBar.horizontal: ScrollBar {
            id: hScroll
            policy: pane.wordWrap ? ScrollBar.AlwaysOff : ScrollBar.AsNeeded
            height: 10
            contentItem: Rectangle {
                implicitHeight: 6
                radius: 3
                color: hScroll.pressed ? Look.sub : hScroll.hovered ? Look.faint : Qt.rgba(Look.sub.r, Look.sub.g, Look.sub.b, 0.35)
            }
            background: Rectangle { color: "transparent" }
        }

        Rectangle {
            visible: pane.activeTab
            x: 0
            y: pane.activeBlockY + area.topPadding
            width: Math.max(flick.width, flick.contentWidth)
            height: pane.activeBlockH
            color: Look.currentLine
        }

        TextArea {
            id: area
            x: 0
            y: 0
            width: pane.wordWrap ? flick.width : Math.max(flick.width, implicitWidth + 32)
            height: Math.max(flick.height, implicitHeight + 48)
            readOnly: pane.readOnlyFile
            selectByMouse: true
            persistentSelection: true
            wrapMode: pane.wordWrap ? TextEdit.Wrap : TextEdit.NoWrap
            font.family: Look.monoFont
            font.pixelSize: pane.fontSize
            color: Look.text
            selectionColor: Look.selection
            selectedTextColor: Look.text
            tabStopDistance: Math.max(16, fm.advanceWidth(" ") * pane.tabSize)
            topPadding: 12
            bottomPadding: 36
            leftPadding: 14
            rightPadding: 16
            background: null

            onTextChanged: {
                if (pane.loading)
                    return
                if (!pane.dirty) {
                    pane.dirty = true
                    pane.modifiedChanged(true)
                }
                Qt.callLater(pane.refreshStats)
            }

            onCursorPositionChanged: {
                if (!pane.loading) {
                    Qt.callLater(pane.refreshStats)
                    Qt.callLater(pane.ensureCursorVisible)
                }
            }

            Keys.onTabPressed: function (event) {
                if (pane.readOnlyFile)
                    return
                event.accepted = true
                pane.indent(false)
            }

            Keys.onBacktabPressed: function (event) {
                if (pane.readOnlyFile)
                    return
                event.accepted = true
                pane.indent(true)
            }

            Keys.onReturnPressed: function (event) {
                if (pane.readOnlyFile || (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)))
                    return
                event.accepted = true
                if (area.selectionStart !== area.selectionEnd)
                    KwickText.insertText(area.textDocument, area.selectionStart, area.selectionEnd, "")
                const nextPos = KwickText.autoIndentNewline(area.textDocument, area.cursorPosition, pane.tabSize)
                area.cursorPosition = nextPos
            }

            Keys.onEnterPressed: function (event) {
                if (pane.readOnlyFile || (event.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)))
                    return
                event.accepted = true
                if (area.selectionStart !== area.selectionEnd)
                    KwickText.insertText(area.textDocument, area.selectionStart, area.selectionEnd, "")
                const nextPos = KwickText.autoIndentNewline(area.textDocument, area.cursorPosition, pane.tabSize)
                area.cursorPosition = nextPos
            }
        }
    }
}
