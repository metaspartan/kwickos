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
    width: 1120
    height: 760
    minimumWidth: 340
    minimumHeight: 420
    title: (curDirty ? "● " : "") + curFileName + " — Text Editor"
    color: Look.window
    font.family: Look.sansFont

    readonly property bool compact: width <= 680
    readonly property bool narrow: width < 440
    readonly property bool touchUi: compact || Touch.active
    readonly property int kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    readonly property int availW: Screen.desktopAvailableWidth
    readonly property int availH: Screen.desktopAvailableHeight
    readonly property bool mobileFrame: Touch.tablet
    readonly property string screenKey: availW + "x" + availH
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (!visible)
            return
        if (mobileFrame)
            showMaximized()
        else
            showNormal()
    }

    property bool sized: false
    property int nextTabId: 1
    property int activeIndex: -1
    property int fontSize: 14
    property bool wordWrap: true
    property bool showLineNumbers: true
    property int tabSize: 4
    property string lastDir: ""

    property bool findOpen: false
    property bool replaceOpen: false
    property bool caseSensitive: false
    property int findTotal: 0
    property int findIndex: 0

    property int curLine: 1
    property int curCol: 1
    property int curLines: 1
    property int curWords: 0
    property bool curDirty: false
    property bool curReadOnly: false
    property bool curCanUndo: false
    property bool curCanRedo: false
    property string curLanguage: "plain"
    property string curFileName: "Untitled"
    property string curFilePath: ""

    property var allLanguages: []
    property int pendingCloseIndex: -1
    property bool closingWindow: false

    ListModel {
        id: tabsModel
    }

    Settings {
        id: prefs
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/editor.conf"
        category: "editor"
    }

    Settings {
        id: winMem
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/editor.conf"
        category: "window"
    }

    function loadPrefs() {
        const fs = Number(prefs.value("fontSize", 14))
        if (fs >= 10 && fs <= 24)
            fontSize = fs
        wordWrap = String(prefs.value("wordWrap", "true")) !== "false"
        showLineNumbers = String(prefs.value("lineNumbers", "true")) !== "false"
        const ts = Number(prefs.value("tabSize", 4))
        tabSize = ts === 2 ? 2 : 4
    }

    function savePrefs() {
        prefs.setValue("fontSize", fontSize)
        prefs.setValue("wordWrap", wordWrap)
        prefs.setValue("lineNumbers", showLineNumbers)
        prefs.setValue("tabSize", tabSize)
    }

    function fitWindow() {
        const aw = availW
        const ah = availH
        if (aw <= 0 || ah <= 0)
            return false
        if (aw <= 680) {
            width = aw
            height = ah
            return true
        }
        const w = Number(winMem.value(screenKey + "/width", 0))
        const h = Number(winMem.value(screenKey + "/height", 0))
        const m = String(winMem.value(screenKey + "/maximized", "false")) === "true"
        if (w >= minimumWidth && h >= minimumHeight && w <= aw && h <= ah) {
            width = w
            height = h
            return m
        }
        const dw = width
        const dh = height
        width = Math.max(minimumWidth, Math.min(dw, aw - 40))
        height = Math.max(minimumHeight, Math.min(dh, ah - 40))
        return m || dw > aw * 0.9 || dh > ah * 0.9
    }

    function rememberSize() {
        if (visibility === Window.Maximized || visibility === Window.FullScreen) {
            winMem.setValue(screenKey + "/maximized", true)
            return
        }
        if (visibility !== Window.Windowed)
            return
        winMem.setValue(screenKey + "/maximized", false)
        winMem.setValue(screenKey + "/width", width)
        winMem.setValue(screenKey + "/height", height)
    }

    Timer {
        id: memTimer
        interval: 400
        onTriggered: win.rememberSize()
    }

    onWidthChanged: if (sized) memTimer.restart()
    onHeightChanged: if (sized) memTimer.restart()
    onVisibilityChanged: if (sized) memTimer.restart()

    function activePane() {
        if (activeIndex < 0 || activeIndex >= paneRepeater.count)
            return null
        const slot = paneRepeater.itemAt(activeIndex)
        return slot ? slot.pane : null
    }

    function languageLabel(id) {
        for (let i = 0; i < allLanguages.length; i++) {
            if (allLanguages[i].id === id)
                return allLanguages[i].label
        }
        return "Plain Text"
    }

    function languageDotColor(id) {
        const map = {
            rust: "#dea584",
            cpp: "#61afef",
            python: "#3572a5",
            js: "#f1e05a",
            ts: "#3178c6",
            qml: "#41cd52",
            go: "#00add8",
            shell: "#89e051",
            json: "#e5c07b",
            html: "#e34c26",
            css: "#a855f7",
            markdown: "#38bdf8",
            yaml: "#cb171e",
            toml: "#9c4221",
            sql: "#e38c00",
            diff: "#3fb950"
        }
        return map[id] || Look.faint
    }

    function syncActiveMeta() {
        if (activeIndex < 0 || activeIndex >= tabsModel.count) {
            curLine = 1
            curCol = 1
            curLines = 1
            curWords = 0
            curDirty = false
            curReadOnly = false
            curCanUndo = false
            curCanRedo = false
            curLanguage = "plain"
            curFileName = "Untitled"
            curFilePath = ""
            return
        }
        const m = tabsModel.get(activeIndex)
        curFileName = m.fileName
        curFilePath = m.filePath
        curLanguage = m.language
        curDirty = m.dirty
        curReadOnly = m.readOnlyFile
        const p = activePane()
        if (p) {
            curLine = p.cursorLine
            curCol = p.cursorColumn
            curLines = p.lineCount
            curWords = p.wordCount
            curCanUndo = p.canUndo
            curCanRedo = p.canRedo
        }
    }

    onActiveIndexChanged: {
        syncActiveMeta()
        const p = activePane()
        if (p) {
            Qt.callLater(function () {
                p.refreshStats()
                if (!findOpen)
                    p.focusEditor()
            })
        }
        if (findOpen && findInput.text !== "")
            Qt.callLater(function () { runFind(false, true) })
        Qt.callLater(ensureActiveTabVisible)
    }

    function ensureActiveTabVisible() {
        if (activeIndex < 0 || activeIndex >= tabBarRepeater.count)
            return
        const item = tabBarRepeater.itemAt(activeIndex)
        if (!item)
            return
        const maxScroll = Math.max(0, tabFlick.contentWidth - tabFlick.width)
        const left = item.x
        const right = item.x + item.width
        if (left < tabFlick.contentX)
            tabFlick.contentX = Math.max(0, Math.min(maxScroll, left - 4))
        else if (right > tabFlick.contentX + tabFlick.width)
            tabFlick.contentX = Math.max(0, Math.min(maxScroll, right - tabFlick.width + 4))
    }

    function say(msg, isBad) {
        toast.bad = !!isBad
        toast.text = msg
        toast.shown = true
        toastTimer.restart()
    }

    function dirOf(path) {
        if (!path)
            return ""
        const idx = path.lastIndexOf("/")
        return idx > 0 ? path.slice(0, idx) : ""
    }

    function addBlankTab() {
        const id = nextTabId++
        tabsModel.append({
            tabId: id,
            filePath: "",
            fileName: "Untitled",
            language: "plain",
            dirty: false,
            readOnlyFile: false,
            initialText: ""
        })
        activeIndex = tabsModel.count - 1
    }

    function paneAt(idx) {
        if (idx < 0 || idx >= paneRepeater.count)
            return null
        const slot = paneRepeater.itemAt(idx)
        return slot ? slot.pane : null
    }

    function isOnlyCleanUntitled() {
        if (tabsModel.count !== 1)
            return false
        const m = tabsModel.get(0)
        if (m.filePath !== "" || m.dirty)
            return false
        const p = paneAt(0)
        return !p || p.textArea.text.length === 0
    }

    function openFilePath(path) {
        if (!path)
            return false
        const res = KwickText.readTextFile(path)
        const absPath = String(res.path || path)
        for (let i = 0; i < tabsModel.count; i++) {
            if (tabsModel.get(i).filePath === absPath) {
                activeIndex = i
                return true
            }
        }
        let text = ""
        let name = String(res.name || absPath.split("/").pop() || "Untitled")
        let readOnly = false
        if (!res.ok) {
            if (res.missing) {
                text = ""
                readOnly = false
            } else {
                say(res.error || "Could not open file.", true)
                return false
            }
        } else {
            text = String(res.text || "")
            readOnly = !!res.readonly
        }
        const firstLine = text.split("\n")[0] || ""
        const lang = KwickText.detectLanguage(name, firstLine)
        const d = dirOf(absPath)
        if (d)
            lastDir = d

        if (isOnlyCleanUntitled()) {
            tabsModel.setProperty(0, "filePath", absPath)
            tabsModel.setProperty(0, "fileName", name)
            tabsModel.setProperty(0, "language", lang)
            tabsModel.setProperty(0, "dirty", false)
            tabsModel.setProperty(0, "readOnlyFile", readOnly)
            const p = paneAt(0)
            if (p)
                p.loadContent(text)
            activeIndex = 0
            syncActiveMeta()
            return true
        }

        const id = nextTabId++
        tabsModel.append({
            tabId: id,
            filePath: absPath,
            fileName: name,
            language: lang,
            dirty: false,
            readOnlyFile: readOnly,
            initialText: text
        })
        activeIndex = tabsModel.count - 1
        return true
    }

    function openFilePrompt() {
        const startDir = dirOf(curFilePath) || lastDir
        const chosen = KwickText.openFileDialog(startDir)
        if (chosen)
            openFilePath(chosen)
    }

    function saveTab(idx, forceDialog) {
        if (idx < 0 || idx >= tabsModel.count)
            return false
        const m = tabsModel.get(idx)
        const p = paneAt(idx)
        if (!p)
            return false
        let target = m.filePath
        if (forceDialog || !target) {
            const startDir = dirOf(target) || lastDir
            const suggested = m.fileName === "Untitled" ? "untitled.txt" : m.fileName
            target = KwickText.saveFileDialog(startDir, suggested)
            if (!target)
                return false
        }
        const text = KwickText.plainText(p.textArea.textDocument)
        const res = KwickText.writeTextFile(target, text)
        if (!res.ok) {
            say("Save failed: " + (res.error || "Unknown error"), true)
            return false
        }
        const newName = target.split("/").pop() || "Untitled"
        const firstLine = text.split("\n")[0] || ""
        const detected = KwickText.detectLanguage(newName, firstLine)
        tabsModel.setProperty(idx, "filePath", target)
        tabsModel.setProperty(idx, "fileName", newName)
        tabsModel.setProperty(idx, "readOnlyFile", false)
        if (m.language === "plain" && detected !== "plain")
            tabsModel.setProperty(idx, "language", detected)
        tabsModel.setProperty(idx, "dirty", false)
        p.markSaved()
        const d = dirOf(target)
        if (d)
            lastDir = d
        syncActiveMeta()
        say("Saved " + newName, false)
        return true
    }

    function setLanguage(langId) {
        if (activeIndex < 0 || activeIndex >= tabsModel.count)
            return
        tabsModel.setProperty(activeIndex, "language", langId)
        syncActiveMeta()
    }

    function requestCloseTab(idx) {
        if (idx < 0 || idx >= tabsModel.count)
            return
        const m = tabsModel.get(idx)
        if (m.dirty) {
            activeIndex = idx
            pendingCloseIndex = idx
            closingWindow = false
            unsavedSheet.open()
            return
        }
        finishCloseTab(idx)
    }

    function finishCloseTab(idx) {
        if (idx < 0 || idx >= tabsModel.count)
            return
        const wasActive = idx === activeIndex
        tabsModel.remove(idx)
        if (tabsModel.count === 0) {
            addBlankTab()
            return
        }
        if (wasActive) {
            activeIndex = Math.min(idx, tabsModel.count - 1)
            syncActiveMeta()
        } else if (idx < activeIndex) {
            activeIndex = activeIndex - 1
        }
    }

    function firstDirtyTabIndex() {
        for (let i = 0; i < tabsModel.count; i++) {
            if (tabsModel.get(i).dirty)
                return i
        }
        return -1
    }

    function continueWindowClose() {
        const dirtyIdx = firstDirtyTabIndex()
        if (dirtyIdx >= 0) {
            activeIndex = dirtyIdx
            pendingCloseIndex = dirtyIdx
            closingWindow = true
            unsavedSheet.open()
            return
        }
        closingWindow = false
        Qt.callLater(Qt.quit)
    }

    function openFindBar(withReplace) {
        findOpen = true
        replaceOpen = !!withReplace
        const p = activePane()
        if (p) {
            const sel = p.textArea.selectedText
            if (sel && sel.indexOf("\n") < 0 && sel.length <= 120)
                findInput.text = sel
        }
        findInput.forceActiveFocus()
        findInput.selectAll()
        if (findInput.text !== "")
            runFind(false, true)
    }

    function closeFindBar() {
        findOpen = false
        replaceOpen = false
        findTotal = 0
        findIndex = 0
        const p = activePane()
        if (p)
            p.focusEditor()
    }

    function runFind(backwards, fromStart) {
        const p = activePane()
        if (!p || findInput.text === "") {
            findTotal = 0
            findIndex = 0
            return
        }
        const res = p.findInDoc(findInput.text, caseSensitive, !!backwards, !!fromStart)
        findTotal = Number(res.total || 0)
        findIndex = Number(res.index || 0)
    }

    function runReplaceOne() {
        const p = activePane()
        if (!p || findInput.text === "")
            return
        const res = p.replaceCurrent(findInput.text, replaceInput.text, caseSensitive)
        const next = res.next || {}
        findTotal = Number(next.total || 0)
        findIndex = Number(next.index || 0)
    }

    function runReplaceAll() {
        const p = activePane()
        if (!p || findInput.text === "")
            return
        const count = p.replaceAllInDoc(findInput.text, replaceInput.text, caseSensitive)
        findTotal = 0
        findIndex = 0
        say(count === 1 ? "Replaced 1 match." : "Replaced " + count + " matches.", false)
    }

    function zoomBy(delta) {
        const next = Math.max(10, Math.min(24, fontSize + delta))
        if (next !== fontSize) {
            fontSize = next
            savePrefs()
        }
    }

    function cycleTab(delta) {
        if (tabsModel.count <= 1)
            return
        activeIndex = (activeIndex + delta + tabsModel.count) % tabsModel.count
    }

    function handlePage(page) {
        if (!page)
            return
        if (page === "new") {
            addBlankTab()
            return
        }
        if (page.indexOf("open:") === 0) {
            const payload = page.slice(5)
            const parts = payload.split("\t")
            for (let i = 0; i < parts.length; i++) {
                if (parts[i])
                    openFilePath(parts[i])
            }
        }
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onActivated(page) {
            if (page !== "")
                win.handlePage(page)
            Platform.activate(win)
        }
    }

    onClosing: function (close) {
        rememberSize()
        savePrefs()
        const dirtyIdx = firstDirtyTabIndex()
        if (dirtyIdx >= 0) {
            close.accepted = false
            activeIndex = dirtyIdx
            pendingCloseIndex = dirtyIdx
            closingWindow = true
            unsavedSheet.open()
        }
    }

    Component.onCompleted: {
        loadPrefs()
        allLanguages = KwickText.languages()
        const maxed = fitWindow()
        if (maxed || Touch.tablet)
            showMaximized()
        else
            visible = true
        sized = true
        const args = Qt.application.arguments
        let openedAny = false
        for (let i = 0; i < args.length - 1; i++) {
            if (args[i] === "--page" && args[i + 1] !== "") {
                handlePage(args[i + 1])
                openedAny = true
            }
        }
        if (!openedAny && tabsModel.count === 0)
            addBlankTab()
    }

    Shortcut { sequences: [StandardKey.New, "Ctrl+T"]; onActivated: win.addBlankTab() }
    Shortcut { sequence: "Ctrl+W"; onActivated: win.requestCloseTab(win.activeIndex) }
    Shortcut { sequences: [StandardKey.Open]; onActivated: win.openFilePrompt() }
    Shortcut { sequences: [StandardKey.Save]; onActivated: win.saveTab(win.activeIndex, false) }
    Shortcut { sequences: ["Ctrl+Shift+S"]; onActivated: win.saveTab(win.activeIndex, true) }
    Shortcut { sequences: [StandardKey.Find]; onActivated: win.openFindBar(false) }
    Shortcut { sequence: "Ctrl+H"; onActivated: win.openFindBar(true) }
    Shortcut { sequences: ["Ctrl++", "Ctrl+="]; onActivated: win.zoomBy(1) }
    Shortcut { sequence: "Ctrl+-"; onActivated: win.zoomBy(-1) }
    Shortcut { sequence: "Ctrl+0"; onActivated: { win.fontSize = 14; win.savePrefs() } }
    Shortcut { sequences: ["Ctrl+Tab", "Ctrl+PgDown"]; onActivated: win.cycleTab(1) }
    Shortcut { sequences: ["Ctrl+Shift+Tab", "Ctrl+PgUp"]; onActivated: win.cycleTab(-1) }
    Shortcut {
        sequence: "Escape"
        enabled: win.findOpen || langPopup.opened || morePopup.opened || unsavedSheet.opened
        onActivated: {
            if (unsavedSheet.opened)
                unsavedSheet.close()
            else if (langPopup.opened)
                langPopup.close()
            else if (morePopup.opened)
                morePopup.close()
            else if (win.findOpen)
                win.closeFindBar()
        }
    }

    component ToolBtn: Rectangle {
        id: tb
        property string glyph: ""
        property string label: ""
        property string tip: ""
        property bool active: false
        property bool primary: false
        property bool enabledBtn: true
        signal clicked()

        implicitHeight: win.touchUi ? 36 : 30
        implicitWidth: tbRow.implicitWidth + (label !== "" ? 18 : 14)
        radius: Look.controlRadius
        color: !enabledBtn ? "transparent"
             : primary ? (tbMouse.pressed ? Qt.darker(Look.accent, 1.15) : tbMouse.containsMouse ? Qt.lighter(Look.accent, 1.08) : Look.accent)
             : active ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, Look.light ? 0.14 : 0.22)
             : tbMouse.pressed ? Look.pressed
             : tbMouse.containsMouse ? Look.hover
             : "transparent"
        border.width: active && !primary ? 1 : 0
        border.color: Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.45)
        opacity: enabledBtn ? 1.0 : 0.38

        Row {
            id: tbRow
            anchors.centerIn: parent
            spacing: 6
            Glyph {
                visible: tb.glyph !== ""
                name: tb.glyph
                size: win.touchUi ? 17 : 15
                color: tb.primary ? Look.accentFg : tb.active ? Look.accentText : Look.text
                anchors.verticalCenter: parent.verticalCenter
            }
            Text {
                visible: tb.label !== ""
                text: tb.label
                color: tb.primary ? Look.accentFg : tb.active ? Look.accentText : Look.text
                font.family: Look.sansFont
                font.pixelSize: Look.uiSize
                font.weight: tb.primary || tb.active ? Font.DemiBold : Font.Medium
                anchors.verticalCenter: parent.verticalCenter
            }
        }

        MouseArea {
            id: tbMouse
            anchors.fill: parent
            enabled: tb.enabledBtn
            hoverEnabled: true
            cursorShape: tb.enabledBtn ? Qt.PointingHandCursor : Qt.ArrowCursor
            onClicked: tb.clicked()
        }

        ToolTip.visible: tb.tip !== "" && tbMouse.containsMouse && !win.touchUi
        ToolTip.delay: 450
        ToolTip.text: tb.tip
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            id: tabStrip
            Layout.fillWidth: true
            Layout.preferredHeight: win.touchUi ? 44 : 38
            color: Look.tabBar

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 4

                Flickable {
                    id: tabFlick
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    Layout.fillHeight: true
                    clip: true
                    contentWidth: tabRow.implicitWidth
                    contentHeight: height
                    flickableDirection: Flickable.HorizontalFlick
                    boundsBehavior: Flickable.StopAtBounds
                    onContentWidthChanged: Qt.callLater(win.ensureActiveTabVisible)
                    onWidthChanged: Qt.callLater(win.ensureActiveTabVisible)

                    Row {
                        id: tabRow
                        height: tabFlick.height
                        spacing: 4

                        Repeater {
                            id: tabBarRepeater
                            model: tabsModel
                            delegate: Rectangle {
                                id: tabChip
                                required property int index
                                required property string fileName
                                required property string language
                                required property bool dirty

                                readonly property bool selected: tabChip.index === win.activeIndex
                                anchors.verticalCenter: parent.verticalCenter
                                height: win.touchUi ? 34 : 30
                                width: Math.max(win.compact ? 104 : 120, Math.min(win.compact ? 172 : 210, tabInner.implicitWidth + 16))
                                radius: 8
                                color: selected ? Look.tabActive : tabMouse.containsMouse ? Look.tabHover : Look.tabInactive
                                border.width: selected ? 1 : 0
                                border.color: Look.line

                                Rectangle {
                                    visible: tabChip.selected
                                    anchors.top: parent.top
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.leftMargin: 10
                                    anchors.rightMargin: 10
                                    height: 2
                                    radius: 1
                                    color: Look.accent
                                }

                                MouseArea {
                                    id: tabMouse
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    acceptedButtons: Qt.LeftButton | Qt.MiddleButton
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: function (mouse) {
                                        if (mouse.button === Qt.MiddleButton)
                                            win.requestCloseTab(tabChip.index)
                                        else
                                            win.activeIndex = tabChip.index
                                    }
                                }

                                RowLayout {
                                    id: tabInner
                                    anchors.fill: parent
                                    anchors.leftMargin: 10
                                    anchors.rightMargin: 6
                                    spacing: 6

                                    Rectangle {
                                        Layout.alignment: Qt.AlignVCenter
                                        Layout.preferredWidth: 7
                                        Layout.preferredHeight: 7
                                        radius: 3.5
                                        color: tabChip.dirty ? Look.accent : win.languageDotColor(tabChip.language)
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        Layout.alignment: Qt.AlignVCenter
                                        text: tabChip.fileName
                                        color: tabChip.selected ? Look.text : Look.sub
                                        font.family: Look.sansFont
                                        font.pixelSize: Look.uiSize
                                        font.weight: tabChip.selected ? Font.DemiBold : Font.Normal
                                        elide: Text.ElideMiddle
                                    }

                                    Rectangle {
                                        Layout.alignment: Qt.AlignVCenter
                                        Layout.preferredWidth: win.touchUi ? 26 : 20
                                        Layout.preferredHeight: win.touchUi ? 26 : 20
                                        radius: width / 2
                                        color: closeTabMouse.pressed ? Look.pressed : closeTabMouse.containsMouse ? Look.hover : "transparent"

                                        Glyph {
                                            anchors.centerIn: parent
                                            name: "close"
                                            size: 11
                                            stroke: 2
                                            color: closeTabMouse.containsMouse ? Look.text : Look.faint
                                        }

                                        MouseArea {
                                            id: closeTabMouse
                                            anchors.fill: parent
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: win.requestCloseTab(tabChip.index)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    z: 2
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: win.touchUi ? 36 : 28
                    Layout.preferredHeight: win.touchUi ? 34 : 28
                    radius: 8
                    color: newTabMouse.pressed ? Look.pressed : newTabMouse.containsMouse ? Look.hover : Look.tabBar

                    Glyph {
                        anchors.centerIn: parent
                        name: "plus"
                        size: 15
                        stroke: 2
                        color: Look.text
                    }

                    MouseArea {
                        id: newTabMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: win.addBlankTab()
                    }

                    ToolTip.visible: newTabMouse.containsMouse && !win.touchUi
                    ToolTip.delay: 450
                    ToolTip.text: "New Tab (Ctrl+T)"
                }
            }

            Rectangle {
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                height: 1
                color: Look.line
            }
        }

        Rectangle {
            id: toolbar
            Layout.fillWidth: true
            Layout.preferredHeight: win.touchUi ? 48 : 42
            color: Look.chrome

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: win.compact ? 8 : 10
                anchors.rightMargin: win.compact ? 8 : 10
                spacing: win.compact ? 4 : 6

                ToolBtn {
                    glyph: "open"
                    label: win.compact ? "" : "Open"
                    tip: "Open File (Ctrl+O)"
                    onClicked: win.openFilePrompt()
                }

                ToolBtn {
                    glyph: "save"
                    label: win.narrow ? "" : "Save"
                    tip: "Save (Ctrl+S)"
                    primary: win.curDirty
                    onClicked: win.saveTab(win.activeIndex, false)
                }

                Rectangle {
                    visible: !win.compact
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 18
                    color: Look.line
                }

                ToolBtn {
                    visible: !win.compact
                    glyph: "undo"
                    tip: "Undo (Ctrl+Z)"
                    enabledBtn: win.curCanUndo
                    onClicked: {
                        const p = win.activePane()
                        if (p)
                            p.textArea.undo()
                    }
                }

                ToolBtn {
                    visible: !win.compact
                    glyph: "redo"
                    tip: "Redo (Ctrl+Shift+Z)"
                    enabledBtn: win.curCanRedo
                    onClicked: {
                        const p = win.activePane()
                        if (p)
                            p.textArea.redo()
                    }
                }

                Item {
                    Layout.fillWidth: true
                }

                ToolBtn {
                    glyph: "search"
                    label: win.compact ? "" : "Find"
                    tip: "Find & Replace (Ctrl+F)"
                    active: win.findOpen
                    onClicked: {
                        if (win.findOpen)
                            win.closeFindBar()
                        else
                            win.openFindBar(false)
                    }
                }

                ToolBtn {
                    glyph: "wrap"
                    label: win.compact ? "" : "Wrap"
                    tip: "Toggle Word Wrap"
                    active: win.wordWrap
                    onClicked: {
                        win.wordWrap = !win.wordWrap
                        win.savePrefs()
                    }
                }

                Row {
                    visible: !win.compact
                    spacing: 2
                    ToolBtn {
                        label: "A-"
                        tip: "Decrease Font Size (Ctrl+-)"
                        enabledBtn: win.fontSize > 10
                        onClicked: win.zoomBy(-1)
                    }
                    ToolBtn {
                        label: "A+"
                        tip: "Increase Font Size (Ctrl++)"
                        enabledBtn: win.fontSize < 24
                        onClicked: win.zoomBy(1)
                    }
                }

                ToolBtn {
                    id: moreBtn
                    glyph: "more"
                    tip: "Editor Settings"
                    active: morePopup.opened
                    onClicked: {
                        if (morePopup.opened)
                            morePopup.close()
                        else
                            morePopup.open()
                    }
                }
            }

            Rectangle {
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                height: 1
                color: Look.line
            }
        }

        Rectangle {
            id: findBar
            visible: win.findOpen
            Layout.fillWidth: true
            Layout.preferredHeight: findCol.implicitHeight + 14
            color: Look.chrome

            ColumnLayout {
                id: findCol
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: 6

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.maximumWidth: win.compact ? 9999 : 340
                        Layout.preferredHeight: win.touchUi ? 36 : 30
                        radius: Look.controlRadius
                        color: Look.field
                        border.width: 1
                        border.color: findInput.activeFocus ? Look.accent : Look.fieldStroke

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            spacing: 6

                            Glyph {
                                name: "search"
                                size: 14
                                color: Look.faint
                            }

                            TextInput {
                                id: findInput
                                Layout.fillWidth: true
                                color: Look.text
                                selectionColor: Look.selection
                                selectedTextColor: Look.text
                                font.family: Look.sansFont
                                font.pixelSize: Look.uiSize
                                clip: true
                                onTextChanged: win.runFind(false, true)
                                Keys.onReturnPressed: function (event) {
                                    win.runFind(!!(event.modifiers & Qt.ShiftModifier), false)
                                }
                                Keys.onEnterPressed: function (event) {
                                    win.runFind(!!(event.modifiers & Qt.ShiftModifier), false)
                                }
                                Keys.onEscapePressed: win.closeFindBar()

                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: findInput.text === ""
                                    text: "Find in file…"
                                    color: Look.faint
                                    font: findInput.font
                                }
                            }

                            Text {
                                visible: findInput.text !== ""
                                text: win.findTotal > 0 ? (win.findIndex + " / " + win.findTotal) : "0"
                                color: win.findTotal > 0 ? Look.sub : Look.bad
                                font.family: Look.monoFont
                                font.pixelSize: 11
                            }
                        }
                    }

                    ToolBtn {
                        label: "Aa"
                        tip: "Match Case"
                        active: win.caseSensitive
                        onClicked: {
                            win.caseSensitive = !win.caseSensitive
                            win.runFind(false, true)
                        }
                    }

                    ToolBtn {
                        glyph: "up"
                        tip: "Previous Match"
                        enabledBtn: findInput.text !== ""
                        onClicked: win.runFind(true, false)
                    }

                    ToolBtn {
                        glyph: "down"
                        tip: "Next Match"
                        enabledBtn: findInput.text !== ""
                        onClicked: win.runFind(false, false)
                    }

                    ToolBtn {
                        glyph: "replace"
                        tip: "Toggle Replace"
                        active: win.replaceOpen
                        onClicked: {
                            win.replaceOpen = !win.replaceOpen
                            if (win.replaceOpen)
                                replaceInput.forceActiveFocus()
                        }
                    }

                    Item {
                        visible: !win.compact
                        Layout.fillWidth: true
                    }

                    ToolBtn {
                        glyph: "close"
                        tip: "Close (Esc)"
                        onClicked: win.closeFindBar()
                    }
                }

                RowLayout {
                    visible: win.replaceOpen
                    Layout.fillWidth: true
                    spacing: 6

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.maximumWidth: win.compact ? 9999 : 340
                        Layout.preferredHeight: win.touchUi ? 36 : 30
                        radius: Look.controlRadius
                        color: Look.field
                        border.width: 1
                        border.color: replaceInput.activeFocus ? Look.accent : Look.fieldStroke

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 8
                            spacing: 6

                            Glyph {
                                name: "replace"
                                size: 14
                                color: Look.faint
                            }

                            TextInput {
                                id: replaceInput
                                Layout.fillWidth: true
                                color: Look.text
                                selectionColor: Look.selection
                                selectedTextColor: Look.text
                                font.family: Look.sansFont
                                font.pixelSize: Look.uiSize
                                clip: true
                                Keys.onReturnPressed: win.runReplaceOne()
                                Keys.onEnterPressed: win.runReplaceOne()
                                Keys.onEscapePressed: win.closeFindBar()

                                Text {
                                    anchors.verticalCenter: parent.verticalCenter
                                    visible: replaceInput.text === ""
                                    text: "Replace with…"
                                    color: Look.faint
                                    font: replaceInput.font
                                }
                            }
                        }
                    }

                    ToolBtn {
                        label: "Replace"
                        enabledBtn: findInput.text !== "" && !win.curReadOnly
                        onClicked: win.runReplaceOne()
                    }

                    ToolBtn {
                        label: "All"
                        enabledBtn: findInput.text !== "" && !win.curReadOnly
                        onClicked: win.runReplaceAll()
                    }

                    Item {
                        visible: !win.compact
                        Layout.fillWidth: true
                    }
                }
            }

            Rectangle {
                anchors.bottom: parent.bottom
                anchors.left: parent.left
                anchors.right: parent.right
                height: 1
                color: Look.line
            }
        }

        Item {
            id: editorStack
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            Repeater {
                id: paneRepeater
                model: tabsModel
                delegate: Item {
                    id: tabSlot
                    required property int index
                    required property int tabId
                    required property string filePath
                    required property string fileName
                    required property string language
                    required property bool dirty
                    required property bool readOnlyFile
                    required property string initialText
                    readonly property alias pane: tabPane

                    anchors.fill: parent
                    visible: tabSlot.index === win.activeIndex
                    enabled: visible

                    EditorPane {
                        id: tabPane
                        anchors.fill: parent
                        tabId: tabSlot.tabId
                        filePath: tabSlot.filePath
                        fileName: tabSlot.fileName
                        language: tabSlot.language
                        dirty: tabSlot.dirty
                        readOnlyFile: tabSlot.readOnlyFile
                        initialText: tabSlot.initialText
                        activeTab: tabSlot.visible
                        wordWrap: win.wordWrap
                        showLineNumbers: win.showLineNumbers
                        fontSize: win.fontSize
                        tabSize: win.tabSize

                        onStatsUpdated: {
                            if (tabSlot.index === win.activeIndex)
                                win.syncActiveMeta()
                        }

                        onModifiedChanged: function (isDirty) {
                            if (tabSlot.index >= 0 && tabSlot.index < tabsModel.count)
                                tabsModel.setProperty(tabSlot.index, "dirty", isDirty)
                            if (tabSlot.index === win.activeIndex)
                                win.syncActiveMeta()
                        }
                    }
                }
            }
        }

        Rectangle {
            id: touchAccessoryBar
            visible: win.touchUi
            Layout.fillWidth: true
            Layout.preferredHeight: 50
            color: Look.chrome

            Rectangle {
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                height: 1
                color: Look.line
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 4

                Repeater {
                    model: [
                        { id: "undo", label: "Undo", glyph: "undo" },
                        { id: "redo", label: "Redo", glyph: "redo" },
                        { id: "tab", label: "Tab", glyph: "" },
                        { id: "braces", label: "{ }", glyph: "" },
                        { id: "find", label: "Find", glyph: "search" },
                        { id: "save", label: "Save", glyph: "save" }
                    ]
                    delegate: Rectangle {
                        id: accBtn
                        required property var modelData
                        readonly property bool isSave: modelData.id === "save"
                        readonly property bool isActive: (modelData.id === "find" && win.findOpen) || (isSave && win.curDirty)
                        readonly property bool isEnabled: modelData.id === "undo" ? win.curCanUndo
                                                        : modelData.id === "redo" ? win.curCanRedo
                                                        : true

                        Layout.fillWidth: true
                        Layout.preferredHeight: 40
                        radius: 8
                        color: !isEnabled ? "transparent"
                             : (isSave && win.curDirty) ? (accMouse.pressed ? Qt.darker(Look.accent, 1.15) : Look.accent)
                             : isActive ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.2)
                             : accMouse.pressed ? Look.pressed
                             : Look.card
                        border.width: (isSave && win.curDirty) ? 0 : 1
                        border.color: Look.line
                        opacity: isEnabled ? 1.0 : 0.4

                        Row {
                            anchors.centerIn: parent
                            spacing: 4
                            Glyph {
                                visible: accBtn.modelData.glyph !== "" && (!win.narrow || accBtn.modelData.id === "undo" || accBtn.modelData.id === "redo")
                                name: accBtn.modelData.glyph
                                size: 15
                                color: (accBtn.isSave && win.curDirty) ? Look.accentFg : Look.text
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            Text {
                                visible: !win.narrow || accBtn.modelData.glyph === "" || accBtn.modelData.id === "find" || accBtn.modelData.id === "save"
                                text: accBtn.modelData.label
                                color: (accBtn.isSave && win.curDirty) ? Look.accentFg : Look.text
                                font.family: accBtn.modelData.id === "braces" ? Look.monoFont : Look.sansFont
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }

                        MouseArea {
                            id: accMouse
                            anchors.fill: parent
                            enabled: accBtn.isEnabled
                            onClicked: {
                                const p = win.activePane()
                                if (accBtn.modelData.id === "undo" && p) {
                                    p.textArea.undo()
                                } else if (accBtn.modelData.id === "redo" && p) {
                                    p.textArea.redo()
                                } else if (accBtn.modelData.id === "tab" && p) {
                                    p.indent(false)
                                } else if (accBtn.modelData.id === "braces" && p) {
                                    p.insertSnippet("{}")
                                } else if (accBtn.modelData.id === "find") {
                                    if (win.findOpen)
                                        win.closeFindBar()
                                    else
                                        win.openFindBar(false)
                                } else if (accBtn.modelData.id === "save") {
                                    win.saveTab(win.activeIndex, false)
                                }
                            }
                        }
                    }
                }
            }
        }

        Rectangle {
            id: statusBar
            Layout.fillWidth: true
            Layout.preferredHeight: 28
            color: Look.tabBar

            Rectangle {
                anchors.top: parent.top
                anchors.left: parent.left
                anchors.right: parent.right
                height: 1
                color: Look.line
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 10
                anchors.rightMargin: 10
                spacing: win.narrow ? 8 : 14

                Text {
                    text: "Ln " + win.curLine + ", Col " + win.curCol
                    color: Look.sub
                    font.family: Look.monoFont
                    font.pixelSize: 11
                }

                Text {
                    visible: !win.narrow
                    text: win.curLines + (win.curLines === 1 ? " line" : " lines") + " · " + win.curWords + (win.curWords === 1 ? " word" : " words")
                    color: Look.faint
                    font.family: Look.sansFont
                    font.pixelSize: 11
                }

                Text {
                    visible: win.curReadOnly
                    text: "Read-only"
                    color: Look.warn
                    font.family: Look.sansFont
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }

                Item {
                    Layout.fillWidth: true
                }

                Rectangle {
                    id: langPill
                    Layout.preferredHeight: 20
                    Layout.preferredWidth: langPillRow.implicitWidth + 14
                    radius: 6
                    color: langMouse.pressed ? Look.pressed : langMouse.containsMouse ? Look.hover : Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, Look.light ? 0.10 : 0.16)

                    Row {
                        id: langPillRow
                        anchors.centerIn: parent
                        spacing: 5
                        Rectangle {
                            width: 6
                            height: 6
                            radius: 3
                            color: win.languageDotColor(win.curLanguage)
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text {
                            text: win.languageLabel(win.curLanguage)
                            color: Look.accentText
                            font.family: Look.sansFont
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                            anchors.verticalCenter: parent.verticalCenter
                        }
                    }

                    MouseArea {
                        id: langMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (langPopup.opened)
                                langPopup.close()
                            else
                                langPopup.open()
                        }
                    }
                }

                Text {
                    visible: !win.narrow
                    text: "UTF-8"
                    color: Look.faint
                    font.family: Look.monoFont
                    font.pixelSize: 11
                }

                Text {
                    text: win.wordWrap ? "Wrap: On" : "Wrap: Off"
                    color: Look.sub
                    font.family: Look.sansFont
                    font.pixelSize: 11
                    MouseArea {
                        anchors.fill: parent
                        anchors.margins: -4
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            win.wordWrap = !win.wordWrap
                            win.savePrefs()
                        }
                    }
                }
            }
        }

        Item {
            visible: win.kbInset + Touch.homeInset > 0
            Layout.fillWidth: true
            Layout.preferredHeight: win.kbInset + Touch.homeInset
        }
    }

    Popup {
        id: morePopup
        parent: win.contentItem
        x: Math.max(8, win.width - width - 10)
        y: tabStrip.height + toolbar.height + 4
        width: 236
        padding: 8
        modal: false
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        background: Rectangle {
            radius: Look.radius
            color: Look.popup
            border.width: 1
            border.color: Look.popupStroke
        }

        contentItem: ColumnLayout {
            spacing: 4

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                radius: Look.controlRadius
                color: newPopMouse.containsMouse ? Look.hover : "transparent"
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    Text { text: "New Tab"; color: Look.text; font.family: Look.sansFont; font.pixelSize: Look.uiSize; Layout.fillWidth: true }
                    Text { text: "Ctrl+T"; color: Look.faint; font.family: Look.monoFont; font.pixelSize: 11 }
                }
                MouseArea {
                    id: newPopMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: { morePopup.close(); win.addBlankTab() }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                radius: Look.controlRadius
                color: saveAsMouse.containsMouse ? Look.hover : "transparent"
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    Text { text: "Save As…"; color: Look.text; font.family: Look.sansFont; font.pixelSize: Look.uiSize; Layout.fillWidth: true }
                    Text { text: "Ctrl+Shift+S"; color: Look.faint; font.family: Look.monoFont; font.pixelSize: 11 }
                }
                MouseArea {
                    id: saveAsMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: { morePopup.close(); win.saveTab(win.activeIndex, true) }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                color: Look.line
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                radius: Look.controlRadius
                color: lnMouse.containsMouse ? Look.hover : "transparent"
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    Text { text: "Line Numbers"; color: Look.text; font.family: Look.sansFont; font.pixelSize: Look.uiSize; Layout.fillWidth: true }
                    Glyph { visible: win.showLineNumbers; name: "check"; size: 15; stroke: 2.2; color: Look.accentText }
                }
                MouseArea {
                    id: lnMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        win.showLineNumbers = !win.showLineNumbers
                        win.savePrefs()
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 34
                radius: Look.controlRadius
                color: wrapPopMouse.containsMouse ? Look.hover : "transparent"
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    Text { text: "Word Wrap"; color: Look.text; font.family: Look.sansFont; font.pixelSize: Look.uiSize; Layout.fillWidth: true }
                    Glyph { visible: win.wordWrap; name: "check"; size: 15; stroke: 2.2; color: Look.accentText }
                }
                MouseArea {
                    id: wrapPopMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        win.wordWrap = !win.wordWrap
                        win.savePrefs()
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                Layout.leftMargin: 10
                Layout.rightMargin: 6
                Text { text: "Tab Size"; color: Look.text; font.family: Look.sansFont; font.pixelSize: Look.uiSize; Layout.fillWidth: true }
                Row {
                    spacing: 4
                    Repeater {
                        model: [2, 4]
                        delegate: Rectangle {
                            id: tsBtn
                            required property int modelData
                            width: 34
                            height: 26
                            radius: 6
                            color: win.tabSize === tsBtn.modelData ? Look.accent : Look.field
                            Text {
                                anchors.centerIn: parent
                                text: String(tsBtn.modelData)
                                color: win.tabSize === tsBtn.modelData ? Look.accentFg : Look.text
                                font.family: Look.monoFont
                                font.pixelSize: 12
                                font.weight: Font.DemiBold
                            }
                            MouseArea {
                                anchors.fill: parent
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    win.tabSize = tsBtn.modelData
                                    win.savePrefs()
                                }
                            }
                        }
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.preferredHeight: 36
                Layout.leftMargin: 10
                Layout.rightMargin: 6
                Text { text: "Font Size"; color: Look.text; font.family: Look.sansFont; font.pixelSize: Look.uiSize; Layout.fillWidth: true }
                Row {
                    spacing: 4
                    Rectangle {
                        width: 28
                        height: 26
                        radius: 6
                        color: Look.field
                        Text { anchors.centerIn: parent; text: "−"; color: Look.text; font.pixelSize: 14; font.weight: Font.Bold }
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: win.zoomBy(-1) }
                    }
                    Text {
                        width: 34
                        horizontalAlignment: Text.AlignHCenter
                        anchors.verticalCenter: parent.verticalCenter
                        text: win.fontSize + "px"
                        color: Look.sub
                        font.family: Look.monoFont
                        font.pixelSize: 11
                    }
                    Rectangle {
                        width: 28
                        height: 26
                        radius: 6
                        color: Look.field
                        Text { anchors.centerIn: parent; text: "+"; color: Look.text; font.pixelSize: 14; font.weight: Font.Bold }
                        MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: win.zoomBy(1) }
                    }
                }
            }
        }
    }

    Popup {
        id: langPopup
        parent: win.contentItem
        x: Math.max(8, Math.min(win.width - width - 10, win.width - width - 80))
        y: Math.max(8, win.height - statusBar.height - (win.touchUi ? touchAccessoryBar.height : 0) - win.kbInset - Touch.homeInset - height - 6)
        width: 210
        height: Math.min(340, win.height - 120)
        padding: 6
        modal: false
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        background: Rectangle {
            radius: Look.radius
            color: Look.popup
            border.width: 1
            border.color: Look.popupStroke
        }

        contentItem: ListView {
            clip: true
            model: win.allLanguages
            spacing: 2
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            delegate: Rectangle {
                id: langRow
                required property var modelData
                width: ListView.view.width
                height: win.touchUi ? 36 : 30
                radius: 6
                color: langRowMouse.containsMouse ? Look.hover : (win.curLanguage === langRow.modelData.id ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.14) : "transparent")

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    spacing: 8

                    Rectangle {
                        Layout.preferredWidth: 7
                        Layout.preferredHeight: 7
                        radius: 3.5
                        color: win.languageDotColor(langRow.modelData.id)
                    }

                    Text {
                        Layout.fillWidth: true
                        text: langRow.modelData.label
                        color: win.curLanguage === langRow.modelData.id ? Look.accentText : Look.text
                        font.family: Look.sansFont
                        font.pixelSize: Look.uiSize
                        font.weight: win.curLanguage === langRow.modelData.id ? Font.DemiBold : Font.Normal
                    }

                    Glyph {
                        visible: win.curLanguage === langRow.modelData.id
                        name: "check"
                        size: 14
                        stroke: 2.2
                        color: Look.accentText
                    }
                }

                MouseArea {
                    id: langRowMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        win.setLanguage(langRow.modelData.id)
                        langPopup.close()
                    }
                }
            }
        }
    }

    Popup {
        id: unsavedSheet
        parent: win.contentItem
        anchors.centerIn: parent
        width: Math.min(360, win.width - 32)
        padding: 20
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside

        Overlay.modal: Rectangle {
            color: Qt.rgba(0, 0, 0, Look.light ? 0.25 : 0.52)
        }

        background: Rectangle {
            radius: 14
            color: Look.popup
            border.width: 1
            border.color: Look.popupStroke
        }

        contentItem: ColumnLayout {
            spacing: 12

            RowLayout {
                spacing: 10
                Glyph {
                    name: "warning"
                    size: 20
                    color: Look.warn
                }
                Text {
                    Layout.fillWidth: true
                    text: "Save changes to “" + (win.pendingCloseIndex >= 0 && win.pendingCloseIndex < tabsModel.count ? tabsModel.get(win.pendingCloseIndex).fileName : "Untitled") + "”?"
                    color: Look.text
                    font.family: Look.sansFont
                    font.pixelSize: 15
                    font.weight: Font.Bold
                    wrapMode: Text.Wrap
                }
            }

            Text {
                Layout.fillWidth: true
                text: "Your unsaved edits will be lost if you close without saving."
                color: Look.sub
                font.family: Look.sansFont
                font.pixelSize: Look.uiSize
                wrapMode: Text.Wrap
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                spacing: 8

                Rectangle {
                    Layout.preferredHeight: 36
                    Layout.fillWidth: true
                    radius: 8
                    color: discardMouse.pressed ? Look.pressed : discardMouse.containsMouse ? Look.hover : Look.field
                    Text {
                        anchors.centerIn: parent
                        text: "Discard"
                        color: Look.bad
                        font.family: Look.sansFont
                        font.pixelSize: Look.uiSize
                        font.weight: Font.DemiBold
                    }
                    MouseArea {
                        id: discardMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            const idx = win.pendingCloseIndex
                            const wasQuit = win.closingWindow
                            unsavedSheet.close()
                            if (wasQuit) {
                                if (idx >= 0 && idx < tabsModel.count)
                                    tabsModel.setProperty(idx, "dirty", false)
                                win.continueWindowClose()
                            } else {
                                win.finishCloseTab(idx)
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.preferredHeight: 36
                    Layout.fillWidth: true
                    radius: 8
                    color: cancelMouse.pressed ? Look.pressed : cancelMouse.containsMouse ? Look.hover : Look.field
                    Text {
                        anchors.centerIn: parent
                        text: "Cancel"
                        color: Look.text
                        font.family: Look.sansFont
                        font.pixelSize: Look.uiSize
                        font.weight: Font.Medium
                    }
                    MouseArea {
                        id: cancelMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            win.closingWindow = false
                            unsavedSheet.close()
                        }
                    }
                }

                Rectangle {
                    Layout.preferredHeight: 36
                    Layout.fillWidth: true
                    radius: 8
                    color: saveConfirmMouse.pressed ? Qt.darker(Look.accent, 1.15) : Look.accent
                    Text {
                        anchors.centerIn: parent
                        text: "Save"
                        color: Look.accentFg
                        font.family: Look.sansFont
                        font.pixelSize: Look.uiSize
                        font.weight: Font.DemiBold
                    }
                    MouseArea {
                        id: saveConfirmMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            const idx = win.pendingCloseIndex
                            const wasQuit = win.closingWindow
                            unsavedSheet.close()
                            if (win.saveTab(idx, false)) {
                                if (wasQuit)
                                    win.continueWindowClose()
                                else
                                    win.finishCloseTab(idx)
                            } else {
                                win.closingWindow = false
                            }
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        id: toast
        property bool shown: false
        property bool bad: false
        property string text: ""
        z: 60
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: shown ? (statusBar.height + (win.touchUi ? touchAccessoryBar.height : 0) + win.kbInset + Touch.homeInset + 14) : -height - 16
        width: Math.min(win.width - 32, toastRow.implicitWidth + 28)
        height: 36
        radius: 18
        color: Look.light ? "#1f2328" : "#f0f4fa"
        opacity: shown ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 160 } }

        RowLayout {
            id: toastRow
            anchors.centerIn: parent
            spacing: 8
            Glyph {
                visible: toast.bad
                name: "warning"
                size: 15
                color: Look.bad
            }
            Text {
                text: toast.text
                color: Look.light ? "#ffffff" : "#14161a"
                font.family: Look.sansFont
                font.pixelSize: Look.uiSize
                elide: Text.ElideRight
                Layout.maximumWidth: win.width - 90
            }
        }

        Timer {
            id: toastTimer
            interval: 3200
            onTriggered: toast.shown = false
        }
    }
}
