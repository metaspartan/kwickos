import QtQuick
import QtQuick.Window
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

Item {
    id: root

    readonly property bool dark: apps.dark
    readonly property bool reduce: apps.reduceMotion
    readonly property bool lean: apps.efficient === true
    readonly property bool home: apps.homeMode === true
    readonly property color ink: dark || home ? "#ffffff" : "#1d1d1f"
    readonly property color accent: apps.accent.valid ? apps.accent : (dark ? "#0a84ff" : "#007aff")
    readonly property real sw: Math.max(1, apps.stage.width)
    readonly property real sh: Math.max(1, apps.stage.height)
    readonly property bool phone: sw < 600
    readonly property var items: apps.items
    readonly property var favs: apps.favorites || []
    readonly property var folders: apps.folders || []
    readonly property bool homeLayout: apps.homeLayoutActive === true
    readonly property bool searching: apps.query.trim() !== ""
    readonly property bool searchActive: !home || searchOpen || searching || apps.group !== "all"
    readonly property bool restingHome: home && !searchActive && !editing
    readonly property bool windowed: !home && apps.style === "window"
    readonly property real fw: windowed ? Math.round(Math.min(sw - 48, Math.max(640, sw * 0.76))) : sw
    readonly property real fh: windowed ? Math.round(Math.min(sh - 32, Math.max(460, sh * 0.86))) : sh
    readonly property real fx: Math.round((sw - fw) / 2)
    readonly property real fy: Math.round((sh - fh) / 2)
    readonly property int panelRadius: 28

    readonly property int fieldHeight: Touch.hit(home ? 40 : 36)
    readonly property int fieldWidth: Math.round(home ? Math.min(540, Math.max(240, fw - (phone ? 28 : 96))) : Math.min(460, Math.max(260, fw * 0.24)))
    readonly property int fieldTop: Math.round(home ? Math.max(12, fh * 0.022) : Math.max(22, fh * 0.042))
    readonly property int homeTopSafe: Math.round(Math.max(phone ? 16 : 20, fh * (phone ? 0.022 : 0.028)))
    readonly property int chipHeight: Touch.hit(28)
    readonly property int chipTop: fieldTop + fieldHeight + (home ? 10 : 14)
    readonly property int gridTop: home && !searchActive ? (editing ? fieldTop + fieldHeight + 12 : homeTopSafe) : chipTop + chipHeight + Math.round(Math.max(home ? 10 : 16, fh * (home ? 0.02 : 0.03)))
    readonly property int dotsArea: restingHome ? (pages > 1 ? 82 : 54) : Math.round(Math.max(home ? 48 : windowed ? 44 : 56, fh * 0.072))
    readonly property real keyboardInset: Touch.keyboardInset(Screen.devicePixelRatio, fh)
    readonly property real bottomInset: Math.max(home ? Touch.homeInset : 0, (searching || searchOpen || input.activeFocus) ? keyboardInset : 0)
    readonly property real availW: Math.round(home ? (phone && items.length >= 60 ? Math.max(220, sw - 44) : sw * (phone ? 0.94 : sw > 1200 ? 0.84 : 0.90)) : windowed ? fw * 0.9 : sw * (sw > 1200 ? 0.8 : 0.92))
    readonly property real availH: Math.max(180, fh - gridTop - dotsArea - bottomInset)
    readonly property int cols: home ? (phone ? Math.max(4, Math.min(5, Math.floor(availW / 84))) : Math.max(4, Math.min(7, Math.floor(availW / 124)))) : Math.max(4, Math.min(7, Math.floor(availW / 130)))
    readonly property int rows: home ? Math.max(3, Math.min(phone ? 6 : 5, Math.floor(availH / (phone ? 102 : 116)))) : Math.max(3, Math.min(5, Math.floor(availH / 115)))
    readonly property bool heroShown: home && !searchActive && rows >= 4 && availH >= 380
    readonly property int per: cols * rows
    readonly property int per0: heroShown ? Math.max(cols, cols * (rows - 1)) : per
    readonly property real cellW: Math.floor(availW / cols)
    readonly property real cellH: Math.floor(availH / rows)
    readonly property int labelSize: Math.round(Math.max(home ? 12 : 11, Math.min(14, cellW * (phone ? 0.135 : 0.088))))
    readonly property int iconSize: Math.round(Math.max(48, Math.min(home ? (phone ? 58 : 74) : 128, cellW * (home ? (phone ? 0.62 : 0.54) : 0.5), (cellH - labelSize * 2 - 14) * 0.84)))
    readonly property int pages: items.length <= per0 ? 1 : 1 + Math.ceil((items.length - per0) / per)
    readonly property var alphaChars: ["#", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z"]
    readonly property bool alphaShown: pages >= 5 && (apps.group === "all" || searching) && !folderOverlay.open && !editing

    property bool searchOpen: false
    property int selected: -1
    property real wheelSum: 0
    property bool scrubbing: false
    property string heroTime: ""
    property string heroDate: ""
    property var alphaIndex: ({})
    property bool alphaScrubbing: false
    property string alphaActive: ""
    property real alphaY: 0
    property bool editMode: false
    readonly property bool editing: editMode && home && homeLayout && !searching
    property bool dragActive: false
    property int dragFromIndex: -1
    property var dragApp: ({})
    property real dragX: 0
    property real dragY: 0
    property int dragHoverIndex: -1
    property string dragAction: ""
    property int dragInsertIndex: -1
    property bool dragInsertAfter: false
    property int edgeFlipDir: 0

    function pageStart(p) {
        return p <= 0 ? 0 : per0 + (p - 1) * per
    }

    function pageCount(p) {
        return Math.max(0, Math.min(p === 0 ? per0 : per, items.length - pageStart(p)))
    }

    function pageForItem(i) {
        return i < per0 ? 0 : 1 + Math.floor((i - per0) / per)
    }

    function findFolder(id) {
        if (!id)
            return null
        for (let i = 0; i < items.length; i++) {
            const it = items[i]
            if (it && it.type === "folder" && it.id === id)
                return it
        }
        return null
    }

    function refreshHeroClock() {
        const now = new Date()
        heroTime = Qt.formatTime(now, Qt.locale().timeFormat(Locale.ShortFormat).replace(/[:.]ss/, ""))
        heroDate = Qt.formatDate(now, "dddd, MMMM d")
    }

    function rebuildAlphaIndex() {
        const map = {}
        const list = root.items
        for (let i = 0; i < list.length; i++) {
            const raw = (list[i].name || "").trim()
            if (raw.length === 0)
                continue
            const ch = raw.charAt(0).toUpperCase()
            const key = ch >= "A" && ch <= "Z" ? ch : "#"
            if (map[key] === undefined)
                map[key] = i
        }
        root.alphaIndex = map
    }

    function jumpToAlpha(ch) {
        const map = root.alphaIndex
        if (map[ch] !== undefined) {
            pageTo(pageForItem(map[ch]))
            return
        }
        const pos = alphaChars.indexOf(ch)
        for (let d = 1; d < alphaChars.length; d++) {
            if (pos + d < alphaChars.length && map[alphaChars[pos + d]] !== undefined) {
                pageTo(pageForItem(map[alphaChars[pos + d]]))
                return
            }
            if (pos - d >= 0 && map[alphaChars[pos - d]] !== undefined) {
                pageTo(pageForItem(map[alphaChars[pos - d]]))
                return
            }
        }
    }

    function pageTo(p) {
        pager.currentIndex = Math.max(0, Math.min(pages - 1, p))
    }

    function select(i) {
        if (items.length === 0) {
            selected = -1
            return
        }
        selected = Math.max(0, Math.min(items.length - 1, i))
        pageTo(pageForItem(selected))
    }

    function move(d) {
        if (selected < 0) {
            select(pageStart(pager.currentIndex))
            return
        }
        const next = selected + d
        if (next < 0 || next >= items.length)
            return
        select(next)
    }

    function launch(i) {
        if (i >= 0 && i < items.length) {
            const it = items[i]
            if (it && it.type === "folder")
                folderOverlay.openFolder(it.id, false)
            else if (it && it.id)
                apps.launch(it.id)
        }
    }

    function stepGroup(d) {
        const g = apps.groups
        let at = 0
        for (let i = 0; i < g.length; i++) {
            if (g[i].id === apps.group)
                at = i
        }
        apps.group = g[(at + d + g.length) % g.length].id
    }

    function openSearch() {
        if (root.editMode)
            root.exitEditMode()
        menu.close()
        folderPicker.close()
        folderOverlay.close()
        searchOpen = true
        input.forceActiveFocus()
    }

    function closeSearch() {
        searchOpen = false
        if (input.text !== "")
            input.text = ""
        if (apps.group !== "all")
            apps.group = "all"
        if (root.home)
            stage.forceActiveFocus()
    }

    function enterEditMode() {
        if (!home || !homeLayout || searching)
            return
        searchOpen = false
        menu.close()
        folderPicker.close()
        folderOverlay.close()
        if (input.activeFocus)
            stage.forceActiveFocus()
        editMode = true
    }

    function exitEditMode() {
        cancelDrag()
        editMode = false
    }

    function beginDrag(idx, appObj, cx, cy) {
        if (!editing || !appObj || !appObj.id)
            return
        menu.close()
        dragFromIndex = idx
        dragApp = appObj
        dragX = cx
        dragY = cy
        dragHoverIndex = -1
        dragAction = ""
        dragInsertIndex = -1
        dragInsertAfter = false
        dragActive = true
        updateDragTarget(cx, cy)
    }

    function moveDrag(cx, cy) {
        if (!dragActive)
            return
        dragX = cx
        dragY = cy
        updateDragTarget(cx, cy)
    }

    function updateDragTarget(sx, sy) {
        if (!dragActive)
            return
        const p = pager.currentIndex
        if (sx < 44 && p > 0) {
            if (edgeFlipDir !== -1) {
                edgeFlipDir = -1
                edgeFlipTimer.restart()
            }
        } else if (sx > root.fw - 44 && p < root.pages - 1) {
            if (edgeFlipDir !== 1) {
                edgeFlipDir = 1
                edgeFlipTimer.restart()
            }
        } else {
            edgeFlipDir = 0
            edgeFlipTimer.stop()
        }
        const hasHero = p === 0 && root.heroShown
        const gridX = Math.round((root.fw - root.cols * root.cellW) / 2)
        const gridY = root.gridTop + (hasHero ? root.cellH : 0)
        const maxRows = hasHero ? Math.max(1, root.rows - 1) : root.rows
        const relX = sx - gridX
        const relY = sy - gridY
        if (relY < -root.cellH * 0.35 || relY > maxRows * root.cellH + root.cellH * 0.35) {
            dragHoverIndex = -1
            dragAction = ""
            dragInsertIndex = -1
            dragInsertAfter = false
            return
        }
        const c = Math.max(0, Math.min(root.cols - 1, Math.floor(relX / root.cellW)))
        const r = Math.max(0, Math.min(maxRows - 1, Math.floor(relY / root.cellH)))
        const localIdx = r * root.cols + c
        const first = root.pageStart(p)
        const count = root.pageCount(p)
        if (count <= 0) {
            dragHoverIndex = -1
            dragAction = ""
            dragInsertIndex = -1
            dragInsertAfter = false
            return
        }
        if (localIdx >= count) {
            const lastIdx = Math.min(root.items.length - 1, first + count - 1)
            const rawSlot = lastIdx + 1
            const toIdx = Math.max(0, Math.min(root.items.length - 1, dragFromIndex < rawSlot ? rawSlot - 1 : rawSlot))
            if (toIdx === dragFromIndex) {
                dragHoverIndex = -1
                dragAction = ""
                dragInsertIndex = -1
                dragInsertAfter = false
            } else {
                dragHoverIndex = lastIdx
                dragAction = "reorder"
                dragInsertIndex = toIdx
                dragInsertAfter = true
            }
            return
        }
        const targetIdx = first + localIdx
        if (targetIdx === dragFromIndex || targetIdx < 0 || targetIdx >= root.items.length) {
            dragHoverIndex = -1
            dragAction = ""
            dragInsertIndex = -1
            dragInsertAfter = false
            return
        }
        const targetItem = root.items[targetIdx]
        const cellLocalX = Math.max(0, Math.min(1, (relX - c * root.cellW) / Math.max(1, root.cellW)))
        const canMerge = dragApp && dragApp.type !== "folder" && targetItem && targetItem.id
        if (canMerge && cellLocalX >= 0.25 && cellLocalX <= 0.75) {
            dragHoverIndex = targetIdx
            dragAction = "merge"
            dragInsertIndex = -1
            dragInsertAfter = false
            return
        }
        const after = cellLocalX >= 0.5
        const rawSlot = after ? targetIdx + 1 : targetIdx
        const toIdx = Math.max(0, Math.min(root.items.length - 1, dragFromIndex < rawSlot ? rawSlot - 1 : rawSlot))
        if (toIdx === dragFromIndex) {
            dragHoverIndex = -1
            dragAction = ""
            dragInsertIndex = -1
            dragInsertAfter = false
        } else {
            dragHoverIndex = targetIdx
            dragAction = "reorder"
            dragInsertIndex = toIdx
            dragInsertAfter = after
        }
    }

    function cancelDrag() {
        edgeFlipTimer.stop()
        edgeFlipDir = 0
        dragActive = false
        dragFromIndex = -1
        dragApp = ({})
        dragHoverIndex = -1
        dragAction = ""
        dragInsertIndex = -1
        dragInsertAfter = false
    }

    function finishDrag() {
        edgeFlipTimer.stop()
        edgeFlipDir = 0
        const active = dragActive
        const fromIdx = dragFromIndex
        const dragged = dragApp
        const hoverIdx = dragHoverIndex
        const action = dragAction
        const insertIdx = dragInsertIndex
        dragActive = false
        dragFromIndex = -1
        dragApp = ({})
        dragHoverIndex = -1
        dragAction = ""
        dragInsertIndex = -1
        dragInsertAfter = false
        if (!active || !dragged || !dragged.id)
            return
        if (action === "merge" && hoverIdx >= 0 && hoverIdx < items.length && hoverIdx !== fromIdx && dragged.type !== "folder") {
            const target = items[hoverIdx]
            if (target && target.id) {
                if (target.type === "folder")
                    apps.addToFolder(dragged.id, target.id)
                else
                    apps.createFolderWith("Folder", target.id, dragged.id)
            }
        } else if (action === "reorder" && insertIdx >= 0 && insertIdx !== fromIdx) {
            apps.moveItemTo(dragged.id, insertIdx)
        }
    }

    function stageKey(e) {
        key(e)
        if (e.accepted)
            return
        if (root.home && !folderOverlay.open && !folderPicker.visible && !menu.visible) {
            const noMod = (e.modifiers & (Qt.ControlModifier | Qt.AltModifier | Qt.MetaModifier)) === 0
            if (noMod && e.key !== Qt.Key_Delete && e.text && e.text.length > 0 && e.text.charCodeAt(0) !== 127 && e.text.trim().length > 0) {
                root.openSearch()
                input.insert(input.cursorPosition, e.text)
                e.accepted = true
            }
        }
    }

    function key(e) {
        if (menu.visible) {
            menu.key(e)
            e.accepted = true
            return
        }
        if (folderPicker.visible) {
            if (e.key === Qt.Key_Escape) {
                folderPicker.close()
                e.accepted = true
            }
            return
        }
        if (folderOverlay.open) {
            if (e.key === Qt.Key_Escape) {
                folderOverlay.close()
                e.accepted = true
            }
            return
        }
        const jump = (e.modifiers & (Qt.ControlModifier | Qt.MetaModifier)) !== 0
        switch (e.key) {
        case Qt.Key_Escape:
            if (root.editMode) {
                root.exitEditMode()
            } else if (root.home && root.searchActive) {
                root.closeSearch()
            } else if (input.text !== "") {
                input.text = ""
                if (root.home)
                    stage.forceActiveFocus()
            } else if (root.home && input.activeFocus) {
                stage.forceActiveFocus()
            } else {
                apps.hide()
            }
            break
        case Qt.Key_Return:
        case Qt.Key_Enter:
            if (selected >= 0)
                launch(selected)
            else if (searching && items.length > 0)
                launch(0)
            break
        case Qt.Key_Left:
            if (jump)
                pageTo(pager.currentIndex - 1)
            else
                move(-1)
            break
        case Qt.Key_Right:
            if (jump)
                pageTo(pager.currentIndex + 1)
            else
                move(1)
            break
        case Qt.Key_Up:
            move(-cols)
            break
        case Qt.Key_Down:
            move(cols)
            break
        case Qt.Key_PageUp:
            pageTo(pager.currentIndex - 1)
            break
        case Qt.Key_PageDown:
            pageTo(pager.currentIndex + 1)
            break
        case Qt.Key_Tab:
            stepGroup(1)
            break
        case Qt.Key_Backtab:
            stepGroup(-1)
            break
        case Qt.Key_Menu:
            if (selected >= 0) {
                const cell = cellAt(selected)
                if (cell) {
                    const p = cell.mapToItem(stage, cell.width / 2, cell.height * 0.7)
                    menu.popup(items[selected], p.x, p.y, selected, "")
                }
            }
            break
        default:
            return
        }
        e.accepted = true
    }

    function cellAt(i) {
        const p = pageForItem(i)
        const page = pager.itemAtIndex(p)
        return page ? page.cell(i - pageStart(p)) : null
    }

    function opened() {
        closing.stop()
        searchOpen = false
        exitEditMode()
        menu.close()
        folderPicker.close()
        folderOverlay.close()
        refreshHeroClock()
        rebuildAlphaIndex()
        selected = -1
        wheelSum = 0
        if (pager.currentIndex >= pages)
            pager.currentIndex = 0
        if (content.opacity < 0.01)
            content.scale = reduce || lean || home ? 1 : (windowed ? 0.94 : 1.08)
        if (root.Window.width > 1) {
            opening.restart()
        } else {
            pendingOpen = true
            openFallback.restart()
        }
        if (home)
            stage.forceActiveFocus()
        else
            input.forceActiveFocus()
        syncPanel()
    }

    property bool pendingOpen: false

    function startPendingOpen() {
        if (!pendingOpen)
            return
        pendingOpen = false
        openFallback.stop()
        if (apps.shown)
            opening.restart()
    }

    Timer {
        id: openFallback
        interval: 150
        onTriggered: root.startPendingOpen()
    }

    Timer {
        id: edgeFlipTimer
        interval: 550
        repeat: true
        onTriggered: {
            if (!root.dragActive || root.edgeFlipDir === 0) {
                stop()
                return
            }
            const next = pager.currentIndex + root.edgeFlipDir
            if (next < 0 || next >= root.pages) {
                root.edgeFlipDir = 0
                stop()
                return
            }
            root.pageTo(next)
            root.updateDragTarget(root.dragX, root.dragY)
        }
    }

    Timer {
        id: heroClockTimer
        interval: 30000
        repeat: true
        running: apps.shown && root.heroShown && root.visible && pager.currentIndex === 0
        triggeredOnStart: true
        onTriggered: root.refreshHeroClock()
    }

    Connections {
        target: root.Window.window
        function onWidthChanged() {
            if (root.Window.width > 1)
                root.startPendingOpen()
        }
    }

    onHomeChanged: {
        searchOpen = false
        if (!home)
            exitEditMode()
        if (home && apps.shown) {
            content.opacity = 1
            content.scale = 1
            refreshHeroClock()
            if (!searching)
                stage.forceActiveFocus()
        }
        syncPanel()
    }

    Component.onCompleted: {
        refreshHeroClock()
        rebuildAlphaIndex()
        if (apps.shown) {
            content.opacity = 1
            content.scale = 1
            opened()
        }
    }

    function syncPanel() {
        if (apps.shown)
            apps.setPanel(fx, fy, windowed ? fw : 0, windowed ? fh : 0, panelRadius)
    }

    onFxChanged: syncPanel()
    onFyChanged: syncPanel()
    onFwChanged: syncPanel()
    onFhChanged: syncPanel()
    onWindowedChanged: syncPanel()

    function closed() {
        pendingOpen = false
        openFallback.stop()
        opening.stop()
        searchOpen = false
        exitEditMode()
        menu.close()
        folderPicker.close()
        folderOverlay.close()
        closing.restart()
    }

    Connections {
        target: apps
        function onShownChanged() {
            if (apps.shown)
                root.opened()
            else
                root.closed()
        }
        function onQueryChanged() {
            if (input.text !== apps.query)
                input.text = apps.query
            if (root.searching) {
                root.searchOpen = true
                root.exitEditMode()
                folderOverlay.close()
                folderPicker.close()
            }
            root.selected = root.searching && root.items.length > 0 ? 0 : -1
            pager.currentIndex = 0
        }
        function onGroupChanged() {
            if (apps.group !== "all") {
                root.searchOpen = true
                root.exitEditMode()
                folderOverlay.close()
                folderPicker.close()
            }
            root.selected = root.searching && root.items.length > 0 ? 0 : -1
            pager.currentIndex = 0
        }
        function onItemsChanged() {
            root.rebuildAlphaIndex()
            if (pager.currentIndex >= root.pages)
                pager.currentIndex = Math.max(0, root.pages - 1)
            if (folderOverlay.folderId !== "" && !root.findFolder(folderOverlay.folderId))
                folderOverlay.folderId = ""
            if (root.selected >= root.items.length)
                root.selected = root.items.length - 1
            if (root.searching && root.selected < 0 && root.items.length > 0)
                root.selected = 0
        }
    }

    Component {
        id: steadyCursor
        Rectangle {
            width: 1
            height: input.font.pixelSize + 3
            color: root.ink
            visible: input.cursorVisible
        }
    }

    ParallelAnimation {
        id: opening
        NumberAnimation { target: backdrop; property: "opacity"; to: 1; duration: root.reduce ? 0 : (root.lean ? 110 : 170); easing.type: Easing.OutCubic }
        NumberAnimation { target: content; property: "opacity"; to: 1; duration: root.reduce ? 0 : (root.lean ? 110 : 180); easing.type: Easing.OutCubic }
        NumberAnimation { target: content; property: "scale"; to: 1; duration: root.reduce || root.lean ? 0 : 210; easing.type: Easing.OutCubic }
    }

    SequentialAnimation {
        id: closing
        ParallelAnimation {
            NumberAnimation { target: backdrop; property: "opacity"; to: 0; duration: root.reduce ? 0 : (root.lean ? 100 : 150); easing.type: Easing.InCubic }
            NumberAnimation { target: content; property: "opacity"; to: 0; duration: root.reduce ? 0 : (root.lean ? 90 : 140); easing.type: Easing.InCubic }
            NumberAnimation { target: content; property: "scale"; to: root.reduce || root.lean ? 1 : (root.windowed ? 0.96 : 1.05); duration: root.reduce || root.lean ? 0 : 160; easing.type: Easing.InCubic }
        }
        ScriptAction { script: if (!apps.shown) apps.finishHide() }
    }

    Item {
        id: stage
        width: root.sw
        height: root.sh
        focus: true
        Keys.onPressed: e => root.stageKey(e)

        Item {
            id: backdrop
            anchors.fill: parent
            opacity: 0
            visible: !root.windowed && !root.home

            Rectangle {
                anchors.fill: parent
                color: root.dark ? "#1f2026" : "#dfe2e8"
            }

            Image {
                anchors.fill: parent
                source: apps.wallpaper
                sourceSize.width: Math.round(root.sw)
                sourceSize.height: Math.round(root.sh)
                fillMode: Image.Stretch
                asynchronous: true
                smooth: !root.lean
                cache: false
                visible: status === Image.Ready
            }

            Rectangle {
                anchors.fill: parent
                color: root.dark ? Qt.rgba(0, 0, 0, 0.3) : Qt.rgba(1, 1, 1, 0.3)
            }
        }

        Rectangle {
            anchors.fill: parent
            visible: root.home && opacity > 0.01
            opacity: root.searchActive ? 1 : 0
            color: root.dark ? Qt.rgba(0.06, 0.06, 0.09, 0.56) : Qt.rgba(0.08, 0.09, 0.12, 0.42)
            Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
        }

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: {
                if (root.home) {
                    if (root.editMode)
                        root.exitEditMode()
                    if (root.searchActive)
                        root.closeSearch()
                    else if (input.activeFocus)
                        stage.forceActiveFocus()
                } else {
                    apps.hide()
                }
            }
        }

        Item {
            id: content
            x: root.fx
            y: root.fy
            width: root.fw
            height: root.fh
            opacity: 0
            transformOrigin: Item.Center

            Repeater {
                model: root.windowed ? (root.lean ? [{ s: 4, o: 0.08 }] : [{ s: 36, o: 0.022 }, { s: 22, o: 0.032 }, { s: 12, o: 0.045 }, { s: 4, o: 0.06 }]) : []
                delegate: Rectangle {
                    required property var modelData
                    x: -modelData.s / 2
                    y: -modelData.s / 2 + modelData.s / 5
                    width: root.fw + modelData.s
                    height: root.fh + modelData.s
                    radius: root.panelRadius + modelData.s / 2
                    color: Qt.rgba(0, 0, 0, root.dark ? modelData.o * 1.6 : modelData.o)
                }
            }

            Rectangle {
                id: panel
                anchors.fill: parent
                visible: root.windowed
                radius: root.panelRadius
                color: root.dark ? Qt.rgba(0.12, 0.12, 0.14, root.lean ? 0.97 : 0.62) : Qt.rgba(0.96, 0.96, 0.97, root.lean ? 0.98 : 0.66)
                border.width: 1
                border.color: root.dark ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(1, 1, 1, 0.7)

                Rectangle {
                    anchors.fill: parent
                    anchors.margins: 1
                    radius: root.panelRadius - 1
                    color: "transparent"
                    border.width: 1
                    border.color: root.dark ? Qt.rgba(1, 1, 1, 0.04) : Qt.rgba(0, 0, 0, 0.06)
                }
            }

            MouseArea {
                anchors.fill: parent
                enabled: root.windowed
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: input.forceActiveFocus()
            }

            Item {
                id: searchBarRow
                x: Math.round((root.fw - width) / 2)
                y: root.fieldTop
                width: root.fieldWidth
                height: root.fieldHeight
                opacity: root.searchActive && !root.editing ? 1 : 0
                visible: opacity > 0.01
                enabled: root.searchActive && !root.editing
                Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }

                Rectangle {
                    id: field
                    x: 0
                    y: 0
                    width: root.home ? Math.max(160, searchBarRow.width - cancelBtn.width - 8) : searchBarRow.width
                    height: root.fieldHeight
                    radius: height / 2
                    color: root.home ? Qt.rgba(0.12, 0.13, 0.17, root.dark ? 0.62 : 0.44) : (root.dark ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(1, 1, 1, 0.62))
                    border.width: 1
                    border.color: root.home ? Qt.rgba(1, 1, 1, input.activeFocus ? 0.34 : 0.22) : (root.dark ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(0, 0, 0, 0.07))

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.IBeamCursor
                        onClicked: {
                            if (root.editMode)
                                root.exitEditMode()
                            input.forceActiveFocus()
                        }
                    }

                    Item {
                        id: glass
                        x: 13
                        width: 15
                        height: 15
                        anchors.verticalCenter: parent.verticalCenter
                        opacity: root.dark || root.home ? 0.7 : 0.5

                        Rectangle {
                            x: 0
                            y: 0
                            width: 11
                            height: 11
                            radius: 5.5
                            color: "transparent"
                            border.width: 1.7
                            border.color: root.ink
                        }

                        Rectangle {
                            x: 9.6
                            y: 8.4
                            width: 1.9
                            height: 6
                            radius: 1
                            color: root.ink
                            rotation: -45
                            transformOrigin: Item.Top
                        }
                    }

                    TextInput {
                        id: input
                        anchors.left: glass.right
                        anchors.leftMargin: 8
                        anchors.right: clear.left
                        anchors.rightMargin: 6
                        anchors.verticalCenter: parent.verticalCenter
                        font.pixelSize: 15
                        color: root.ink
                        selectionColor: root.accent
                        selectedTextColor: "#ffffff"
                        clip: true
                        focus: !root.home
                        cursorVisible: activeFocus && apps.shown
                        cursorDelegate: root.lean ? steadyCursor : null
                        onTextChanged: apps.query = text
                        onActiveFocusChanged: {
                            if (activeFocus && root.editMode)
                                root.exitEditMode()
                        }
                        Keys.onPressed: e => root.key(e)

                        Text {
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            text: root.home ? "Search apps" : "Search"
                            font: input.font
                            elide: Text.ElideRight
                            maximumLineCount: 1
                            color: root.home ? Qt.rgba(1, 1, 1, 0.72) : (root.dark ? Qt.rgba(1, 1, 1, 0.55) : Qt.rgba(0, 0, 0, 0.42))
                            visible: input.text === ""
                        }
                    }

                    Item {
                        id: clear
                        anchors.right: parent.right
                        anchors.rightMargin: 9
                        anchors.verticalCenter: parent.verticalCenter
                        width: input.text === "" ? 0 : 18
                        height: 18
                        visible: input.text !== ""

                        Rectangle {
                            anchors.fill: parent
                            radius: width / 2
                            color: root.dark || root.home ? Qt.rgba(1, 1, 1, clearArea.pressed ? 0.6 : 0.42) : Qt.rgba(0, 0, 0, clearArea.pressed ? 0.45 : 0.3)
                        }

                        Repeater {
                            model: [45, -45]
                            delegate: Rectangle {
                                required property int modelData
                                anchors.centerIn: parent
                                width: 1.6
                                height: 8
                                radius: 0.8
                                rotation: modelData
                                color: root.dark || root.home ? "#2a2a2e" : "#ffffff"
                            }
                        }

                        MouseArea {
                            id: clearArea
                            anchors.centerIn: parent
                            width: Touch.hit(28)
                            height: Touch.hit(28)
                            onClicked: {
                                input.text = ""
                                input.forceActiveFocus()
                            }
                        }
                    }
                }

                Rectangle {
                    id: cancelBtn
                    visible: root.home
                    anchors.right: parent.right
                    y: 0
                    width: root.home ? Math.max(66, cancelLabel.implicitWidth + 24) : 0
                    height: root.fieldHeight
                    radius: height / 2
                    scale: cancelArea.pressed ? 0.95 : 1.0
                    color: cancelArea.pressed ? Qt.rgba(1, 1, 1, 0.28) : Qt.rgba(0.14, 0.15, 0.2, root.dark ? 0.58 : 0.42)
                    border.width: 1
                    border.color: Qt.rgba(1, 1, 1, 0.22)
                    Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 80; easing.type: Easing.OutCubic } }

                    Text {
                        id: cancelLabel
                        anchors.centerIn: parent
                        text: "Cancel"
                        font.pixelSize: 14
                        font.weight: Font.Medium
                        color: "#ffffff"
                    }

                    MouseArea {
                        id: cancelArea
                        anchors.fill: parent
                        onClicked: root.closeSearch()
                    }
                }
            }

            Rectangle {
                id: donePill
                anchors.right: parent.right
                anchors.rightMargin: root.phone ? 16 : 24
                y: root.fieldTop
                height: root.fieldHeight
                width: Math.max(76, doneLabel.implicitWidth + 32)
                radius: height / 2
                opacity: root.editing ? 1 : 0
                visible: opacity > 0.01
                enabled: root.editing
                scale: doneArea.pressed ? 0.94 : 1.0
                color: doneArea.pressed ? Qt.rgba(1, 1, 1, 0.42) : Qt.rgba(0.16, 0.16, 0.2, root.dark ? 0.68 : 0.5)
                border.width: 1
                border.color: Qt.rgba(1, 1, 1, 0.32)
                Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 140; easing.type: Easing.OutCubic } }
                Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 80; easing.type: Easing.OutCubic } }

                Text {
                    id: doneLabel
                    anchors.centerIn: parent
                    text: "Done"
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                    color: "#ffffff"
                }

                MouseArea {
                    id: doneArea
                    anchors.fill: parent
                    onClicked: root.exitEditMode()
                }
            }

            Flickable {
                id: chipStrip
                x: Math.round((root.fw - width) / 2)
                y: root.chipTop
                width: Math.min(root.fw - (root.phone ? 28 : 48), chipRow.width)
                height: root.chipHeight
                opacity: root.searchActive && !root.editing ? 1 : 0
                visible: opacity > 0.01
                enabled: root.searchActive && !root.editing
                Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                contentWidth: chipRow.width
                contentHeight: height
                interactive: chipRow.width > width && root.searchActive && !root.editing
                boundsBehavior: Flickable.StopAtBounds
                clip: chipRow.width > width

                Row {
                    id: chipRow
                    spacing: 8

                    Repeater {
                        model: apps.groups
                        delegate: Rectangle {
                            id: chip
                            required property var modelData
                            readonly property bool on: apps.group === modelData.id
                            height: root.chipHeight
                            width: Math.round(chipLabel.implicitWidth + 28)
                            radius: height / 2
                            scale: chipArea.pressed ? 0.95 : 1.0
                            Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 80; easing.type: Easing.OutCubic } }
                            color: on ? (root.dark || root.home ? Qt.rgba(1, 1, 1, 0.92) : Qt.rgba(0, 0, 0, 0.76))
                                      : root.home ? Qt.rgba(0.12, 0.12, 0.15, chipArea.pressed ? 0.56 : 0.36)
                                      : (root.dark ? Qt.rgba(1, 1, 1, chipArea.pressed ? 0.24 : chipArea.containsMouse ? 0.18 : 0.12)
                                                   : Qt.rgba(1, 1, 1, chipArea.pressed ? 0.85 : chipArea.containsMouse ? 0.72 : 0.55))
                            border.width: on ? 0 : (root.home ? 1 : root.dark ? 0 : 1)
                            border.color: root.home ? Qt.rgba(1, 1, 1, 0.18) : Qt.rgba(0, 0, 0, 0.06)

                            Text {
                                id: chipLabel
                                anchors.centerIn: parent
                                text: chip.modelData.title
                                font.pixelSize: 13
                                font.weight: chip.on ? Font.DemiBold : Font.Medium
                                color: chip.on ? (root.dark || root.home ? "#1d1d1f" : "#ffffff") : (root.dark || root.home ? Qt.rgba(1, 1, 1, 0.94) : Qt.rgba(0, 0, 0, 0.78))
                            }

                            MouseArea {
                                id: chipArea
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: {
                                    apps.group = chip.modelData.id
                                    if (!root.home)
                                        input.forceActiveFocus()
                                }
                            }
                        }
                    }
                }
            }

            ListView {
                id: pager
                x: 0
                y: root.gridTop
                width: root.fw
                height: root.availH
                clip: root.windowed
                interactive: !root.dragActive
                orientation: ListView.Horizontal
                snapMode: ListView.SnapOneItem
                highlightRangeMode: ListView.StrictlyEnforceRange
                preferredHighlightBegin: 0
                preferredHighlightEnd: width
                highlightMoveDuration: root.reduce ? 0 : (root.lean ? 150 : 190)
                highlightMoveVelocity: -1
                flickDeceleration: 2800
                maximumFlickVelocity: 4200
                boundsBehavior: Flickable.DragOverBounds
                cacheBuffer: Math.round(root.fw * (root.dragActive ? Math.min(4, Math.max(2, root.pages)) : (root.lean ? 1 : 2)))
                model: root.pages
                currentIndex: 0
                visible: root.items.length > 0
                onCurrentIndexChanged: {
                    if (root.dragActive)
                        root.updateDragTarget(root.dragX, root.dragY)
                }

                delegate: Item {
                    id: page
                    required property int index
                    readonly property bool hasHero: index === 0 && root.heroShown
                    readonly property int first: root.pageStart(index)
                    width: pager.width
                    height: pager.height

                    function cell(i) {
                        return cells.itemAt(i)
                    }

                    TapHandler {
                        enabled: !root.windowed
                        onTapped: {
                            if (root.home) {
                                if (root.editMode)
                                    root.exitEditMode()
                                if (root.searchActive)
                                    root.closeSearch()
                                else if (input.activeFocus)
                                    stage.forceActiveFocus()
                            } else {
                                apps.hide()
                            }
                        }
                    }

                    DragHandler {
                        enabled: root.home && !root.searchActive && !root.editing
                        target: null
                        xAxis.enabled: false
                        yAxis.enabled: true
                        onActiveChanged: {
                            if (!active && translation.y > 48)
                                root.openSearch()
                        }
                    }

                    Item {
                        id: heroHeader
                        visible: page.hasHero
                        x: 0
                        y: 0
                        width: page.width
                        height: page.hasHero ? root.cellH : 0

                        Column {
                            anchors.centerIn: parent
                            spacing: 3

                            Item {
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: heroTimeText.implicitWidth
                                height: heroTimeText.implicitHeight

                                Text {
                                    x: 0
                                    y: 2
                                    text: heroTimeText.text
                                    font: heroTimeText.font
                                    color: Qt.rgba(0, 0, 0, 0.38)
                                }

                                Text {
                                    id: heroTimeText
                                    text: root.heroTime
                                    font.pixelSize: Math.round(Math.min(60, Math.max(40, root.cellH * 0.48)))
                                    font.weight: Font.Light
                                    color: "#ffffff"
                                }
                            }

                            Item {
                                anchors.horizontalCenter: parent.horizontalCenter
                                width: heroDateText.implicitWidth
                                height: heroDateText.implicitHeight

                                Text {
                                    x: 0
                                    y: 1
                                    text: heroDateText.text
                                    font: heroDateText.font
                                    color: Qt.rgba(0, 0, 0, 0.42)
                                }

                                Text {
                                    id: heroDateText
                                    text: root.heroDate
                                    font.pixelSize: Math.round(Math.min(17, Math.max(13, root.cellH * 0.14)))
                                    font.weight: Font.Medium
                                    font.letterSpacing: 0.25
                                    color: Qt.rgba(1, 1, 1, 0.9)
                                }
                            }
                        }
                    }

                    Grid {
                        x: Math.round((page.width - root.cols * root.cellW) / 2)
                        y: page.hasHero ? root.cellH : 0
                        columns: root.cols

                        Repeater {
                            id: cells
                            model: root.pageCount(page.index)
                            delegate: Item {
                                id: cell
                                required property int index
                                readonly property int at: page.first + index
                                readonly property var app: root.items[at] || ({})
                                readonly property bool isFolder: app.type === "folder"
                                readonly property var previewIcons: app.previewIcons || []
                                readonly property bool picked: root.selected === at
                                readonly property bool isDragged: root.dragActive && root.dragFromIndex === at
                                readonly property bool isMergeTarget: root.dragActive && root.dragHoverIndex === at && root.dragAction === "merge"
                                readonly property bool isReorderTarget: root.dragActive && root.dragHoverIndex === at && root.dragAction === "reorder"
                                readonly property real wiggleAmp: index % 2 === 0 ? 2.1 : -2.1
                                readonly property int wiggleDur: 120 + (index % 3) * 16
                                readonly property real block: root.iconSize + 8 + Math.ceil(root.labelSize * 1.3)
                                width: root.cellW
                                height: root.cellH
                                opacity: isDragged ? 0.22 : 1

                                Rectangle {
                                    x: Math.round((cell.width - width) / 2)
                                    y: Math.round((cell.height - cell.block) / 2) - 8
                                    width: Math.min(cell.width - 6, root.iconSize + 34)
                                    height: cell.block + 16
                                    radius: Math.round(root.iconSize * 0.2)
                                    color: root.dark ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(0, 0, 0, 0.08)
                                    visible: cell.picked
                                }

                                Rectangle {
                                    id: mergeRing
                                    visible: cell.isMergeTarget
                                    x: tileVisual.x - 7
                                    y: tileVisual.y - 7
                                    width: root.iconSize + 14
                                    height: root.iconSize + 14
                                    radius: Math.round((root.iconSize + 14) * 0.26)
                                    color: Qt.rgba(1, 1, 1, 0.2)
                                    border.width: 2.5
                                    border.color: root.accent
                                }

                                Rectangle {
                                    id: insertBar
                                    visible: cell.isReorderTarget
                                    x: root.dragInsertAfter ? cell.width - 5 : 1
                                    y: tileVisual.y - 4
                                    width: 4
                                    height: root.iconSize + 8
                                    radius: 2
                                    color: root.accent
                                    border.width: 0.5
                                    border.color: Qt.rgba(1, 1, 1, 0.7)
                                }

                                Item {
                                    id: tileVisual
                                    x: Math.round((cell.width - root.iconSize) / 2)
                                    y: Math.round((cell.height - cell.block) / 2)
                                    width: root.iconSize
                                    height: root.iconSize
                                    transformOrigin: Item.Center
                                    scale: cell.isMergeTarget ? 1.08 : (hit.pressed ? 0.90 : 1.0)
                                    opacity: hit.pressed ? 0.82 : 1
                                    Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                    SequentialAnimation {
                                        id: wiggleAnim
                                        running: apps.shown && root.editing && !root.reduce && !root.lean && !cell.isDragged && page.index === pager.currentIndex && tileVisual.visible
                                        loops: Animation.Infinite
                                        NumberAnimation { target: tileVisual; property: "rotation"; to: cell.wiggleAmp; duration: cell.wiggleDur; easing.type: Easing.InOutSine }
                                        NumberAnimation { target: tileVisual; property: "rotation"; to: -cell.wiggleAmp; duration: cell.wiggleDur * 2; easing.type: Easing.InOutSine }
                                        NumberAnimation { target: tileVisual; property: "rotation"; to: 0; duration: cell.wiggleDur; easing.type: Easing.InOutSine }
                                        onRunningChanged: {
                                            if (!running)
                                                tileVisual.rotation = 0
                                        }
                                    }

                                    Kirigami.Icon {
                                        id: icon
                                        visible: !cell.isFolder
                                        anchors.fill: parent
                                        source: cell.app.icon || "application-x-executable"
                                        fallback: "application-x-executable"
                                        roundToIconSize: false
                                        animated: false
                                        smooth: !root.lean
                                    }

                                    Rectangle {
                                        id: folderTile
                                        visible: cell.isFolder
                                        anchors.fill: parent
                                        radius: Math.round(root.iconSize * 0.24)
                                        color: root.dark ? Qt.rgba(0.18, 0.19, 0.24, root.lean ? 0.84 : 0.56) : Qt.rgba(0.95, 0.96, 0.98, root.lean ? 0.80 : 0.48)
                                        border.width: 1
                                        border.color: Qt.rgba(1, 1, 1, root.dark ? 0.28 : 0.52)

                                        Grid {
                                            id: folderPreviewGrid
                                            readonly property int pad: Math.max(5, Math.round(root.iconSize * 0.13))
                                            readonly property int gap: Math.max(3, Math.round(root.iconSize * 0.08))
                                            readonly property int mini: Math.max(12, Math.floor((root.iconSize - pad * 2 - gap) / 2))
                                            readonly property int boxSize: mini * 2 + gap
                                            x: Math.round((parent.width - boxSize) / 2)
                                            y: Math.round((parent.height - boxSize) / 2)
                                            width: boxSize
                                            height: boxSize
                                            columns: 2
                                            spacing: gap

                                            Repeater {
                                                model: Math.min(4, cell.previewIcons.length)
                                                delegate: Kirigami.Icon {
                                                    required property int index
                                                    width: folderPreviewGrid.mini
                                                    height: folderPreviewGrid.mini
                                                    source: cell.previewIcons[index] || "application-x-executable"
                                                    fallback: "application-x-executable"
                                                    roundToIconSize: false
                                                    animated: false
                                                }
                                            }
                                        }
                                    }
                                }

                                Text {
                                    x: label.x
                                    y: label.y + 1
                                    width: label.width
                                    text: label.text
                                    font: label.font
                                    maximumLineCount: 1
                                    elide: Text.ElideRight
                                    horizontalAlignment: Text.AlignHCenter
                                    color: Qt.rgba(0, 0, 0, root.home ? 0.62 : 0.42)
                                    visible: root.dark || root.home
                                }

                                Text {
                                    id: label
                                    x: root.phone ? 4 : 6
                                    y: tileVisual.y + root.iconSize + 8
                                    width: cell.width - (root.phone ? 8 : 12)
                                    text: cell.app.name || ""
                                    font.pixelSize: root.labelSize
                                    font.weight: Font.Medium
                                    maximumLineCount: 1
                                    elide: Text.ElideRight
                                    horizontalAlignment: Text.AlignHCenter
                                    color: root.dark || root.home ? "#ffffff" : "#1d1d1f"
                                }

                                MouseArea {
                                    id: hit
                                    property real pressX: 0
                                    property real pressY: 0
                                    property bool draggingTile: false
                                    property bool draggedOnce: false
                                    x: Math.round((cell.width - width) / 2)
                                    y: tileVisual.y - 6
                                    width: Math.min(cell.width, Math.max(root.iconSize + 24, label.implicitWidth + 12))
                                    height: cell.block + 12
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    pressAndHoldInterval: 520
                                    preventStealing: root.editing
                                    onPressed: m => {
                                        pressX = m.x
                                        pressY = m.y
                                        draggingTile = false
                                        draggedOnce = false
                                    }
                                    onPositionChanged: m => {
                                        if (!root.editing || (m.buttons & Qt.LeftButton) === 0)
                                            return
                                        if (!draggingTile && (Math.abs(m.x - pressX) > 8 || Math.abs(m.y - pressY) > 8)) {
                                            draggingTile = true
                                            draggedOnce = true
                                            const p = mapToItem(content, m.x, m.y)
                                            root.beginDrag(cell.at, cell.app, p.x, p.y)
                                        } else if (draggingTile) {
                                            const p = mapToItem(content, m.x, m.y)
                                            root.moveDrag(p.x, p.y)
                                        }
                                    }
                                    onReleased: {
                                        if (draggingTile) {
                                            draggingTile = false
                                            root.finishDrag()
                                        }
                                    }
                                    onCanceled: {
                                        if (draggingTile) {
                                            draggingTile = false
                                            root.cancelDrag()
                                        }
                                    }
                                    onClicked: m => {
                                        if (draggedOnce) {
                                            draggedOnce = false
                                            return
                                        }
                                        if (m.button === Qt.RightButton) {
                                            const p = mapToItem(stage, m.x, m.y)
                                            menu.popup(cell.app, p.x, p.y, cell.at, "")
                                        } else if (root.editing) {
                                            if (cell.isFolder)
                                                folderOverlay.openFolder(cell.app.id, false)
                                        } else if (cell.isFolder) {
                                            folderOverlay.openFolder(cell.app.id, false)
                                        } else {
                                            root.launch(cell.at)
                                        }
                                    }
                                    onPressAndHold: m => {
                                        if (draggingTile || root.dragActive)
                                            return
                                        const p = mapToItem(stage, m.x, m.y)
                                        menu.popup(cell.app, p.x, p.y, cell.at, "")
                                    }
                                }
                            }
                        }
                    }
                }
            }

            MouseArea {
                x: pager.x
                y: pager.y
                width: pager.width
                height: pager.height
                acceptedButtons: Qt.NoButton
                onWheel: w => {
                    const horizontal = Math.abs(w.angleDelta.x) > Math.abs(w.angleDelta.y)
                    if (horizontal && w.pixelDelta.x !== 0) {
                        w.accepted = false
                        return
                    }
                    if (wheelGate.running)
                        return
                    root.wheelSum += horizontal ? w.angleDelta.x : w.angleDelta.y
                    if (Math.abs(root.wheelSum) >= 90) {
                        root.pageTo(pager.currentIndex + (root.wheelSum < 0 ? 1 : -1))
                        root.wheelSum = 0
                        wheelGate.restart()
                    }
                }

                Timer {
                    id: wheelGate
                    interval: root.reduce ? 140 : (root.lean ? 200 : 240)
                }
            }

            Rectangle {
                id: alphaRail
                readonly property int slotH: Math.max(10, Math.min(18, Math.floor((root.availH - 16) / root.alphaChars.length)))
                visible: root.alphaShown && slotH >= 10
                anchors.right: parent.right
                anchors.rightMargin: root.phone ? 2 : 8
                y: root.gridTop + Math.round((root.availH - height) / 2)
                width: 22
                height: slotH * root.alphaChars.length + 10
                radius: 11
                color: root.dark || root.home ? Qt.rgba(0.12, 0.12, 0.15, root.alphaScrubbing ? 0.64 : 0.34) : Qt.rgba(1, 1, 1, root.alphaScrubbing ? 0.78 : 0.45)
                border.width: 1
                border.color: root.dark || root.home ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(0, 0, 0, 0.08)

                Column {
                    anchors.centerIn: parent
                    spacing: 0

                    Repeater {
                        model: root.alphaChars
                        delegate: Item {
                            required property string modelData
                            readonly property bool hasKey: root.alphaIndex[modelData] !== undefined
                            readonly property bool active: root.alphaScrubbing && root.alphaActive === modelData
                            width: alphaRail.width
                            height: alphaRail.slotH

                            Text {
                                anchors.centerIn: parent
                                text: parent.modelData
                                font.pixelSize: Math.max(8, Math.min(11, alphaRail.slotH - 2))
                                font.weight: parent.active ? Font.Bold : Font.DemiBold
                                color: parent.active ? root.accent : (root.dark || root.home ? "#ffffff" : "#1d1d1f")
                                opacity: parent.active ? 1 : (parent.hasKey ? 0.92 : 0.34)
                            }
                        }
                    }
                }

                MouseArea {
                    anchors.fill: parent
                    anchors.leftMargin: -6
                    anchors.rightMargin: -4
                    function handleY(my) {
                        const rel = my - 5
                        const idx = Math.max(0, Math.min(root.alphaChars.length - 1, Math.floor(rel / alphaRail.slotH)))
                        const ch = root.alphaChars[idx]
                        root.alphaActive = ch
                        root.alphaY = alphaRail.y + 5 + idx * alphaRail.slotH + alphaRail.slotH / 2
                        root.jumpToAlpha(ch)
                    }
                    onPressed: m => {
                        root.alphaScrubbing = true
                        handleY(m.y)
                    }
                    onPositionChanged: m => {
                        if (pressed)
                            handleY(m.y)
                    }
                    onReleased: root.alphaScrubbing = false
                    onCanceled: root.alphaScrubbing = false
                }
            }

            Rectangle {
                id: alphaBubble
                width: 48
                height: 48
                radius: 24
                x: alphaRail.x - width - 12
                y: Math.round(Math.max(root.gridTop, Math.min(root.gridTop + root.availH - height, root.alphaY - height / 2)))
                color: Qt.rgba(0.1, 0.1, 0.13, 0.84)
                border.width: 1
                border.color: Qt.rgba(1, 1, 1, 0.22)
                opacity: root.alphaScrubbing && root.alphaShown ? 1 : 0
                visible: opacity > 0.01
                Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 100 } }

                Text {
                    anchors.centerIn: parent
                    text: root.alphaActive
                    font.pixelSize: 22
                    font.weight: Font.Bold
                    color: "#ffffff"
                }
            }

            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                y: root.gridTop + Math.round(root.availH * 0.32)
                text: root.searching ? "No Results" : "No Apps"
                font.pixelSize: 22
                font.weight: Font.Medium
                color: root.dark ? Qt.rgba(1, 1, 1, 0.6) : Qt.rgba(0, 0, 0, 0.45)
                visible: apps.loaded && root.items.length === 0
            }

            Rectangle {
                id: scrubBadge
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: dotsPill.top
                anchors.bottomMargin: 8
                width: scrubText.implicitWidth + 24
                height: 28
                radius: 14
                color: Qt.rgba(0.1, 0.1, 0.12, 0.78)
                border.width: 1
                border.color: Qt.rgba(1, 1, 1, 0.18)
                opacity: root.scrubbing && root.pages > 1 ? 1 : 0
                visible: opacity > 0.01
                Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 120 } }

                Text {
                    id: scrubText
                    anchors.centerIn: parent
                    text: "Page " + (pager.currentIndex + 1) + " of " + root.pages
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    color: "#ffffff"
                }
            }

            Rectangle {
                id: dotsPill
                readonly property int maxSlots: 9
                readonly property int slotCount: Math.min(root.pages, maxSlots)
                readonly property int startPage: Math.max(0, Math.min(root.pages - slotCount, pager.currentIndex - Math.floor(slotCount / 2)))
                anchors.horizontalCenter: parent.horizontalCenter
                y: root.restingHome ? Math.round(searchPill.y - height - 10) : Math.round(root.fh - root.bottomInset - root.dotsArea / 2 - height / 2)
                width: dots.width + (root.home ? 16 : 0)
                height: root.home ? Math.max(24, dots.height) : dots.height
                radius: height / 2
                color: root.home ? Qt.rgba(0.12, 0.13, 0.17, root.scrubbing ? 0.56 : 0.30) : "transparent"
                border.width: root.home ? 1 : 0
                border.color: Qt.rgba(1, 1, 1, 0.16)
                visible: root.pages > 1

                Row {
                    id: dots
                    anchors.centerIn: parent
                    spacing: 0

                    Repeater {
                        model: dotsPill.slotCount
                        delegate: Item {
                            id: dot
                            required property int index
                            readonly property int pageIndex: dotsPill.startPage + index
                            readonly property bool current: pager.currentIndex === pageIndex
                            readonly property bool edgeSmall: (index === 0 && dotsPill.startPage > 0) || (index === dotsPill.slotCount - 1 && dotsPill.startPage + dotsPill.slotCount < root.pages)
                            width: root.home ? 18 : Touch.hit(18)
                            height: root.home ? 24 : Touch.hit(18)

                            Rectangle {
                                anchors.centerIn: parent
                                width: dot.current ? 8 : dot.edgeSmall ? 5 : 7
                                height: width
                                radius: width / 2
                                color: dot.current ? (root.dark || root.home ? Qt.rgba(1, 1, 1, 0.96) : Qt.rgba(0, 0, 0, 0.62))
                                                   : (root.dark || root.home ? Qt.rgba(1, 1, 1, 0.36) : Qt.rgba(0, 0, 0, 0.2))
                                Behavior on color { enabled: !root.reduce; ColorAnimation { duration: 150 } }
                                Behavior on width { enabled: !root.reduce; NumberAnimation { duration: 120 } }
                            }
                        }
                    }
                }

                MouseArea {
                    anchors.fill: parent
                    anchors.margins: root.home ? -8 : 0
                    property bool dragged: false
                    property real startX: 0
                    function scrubTo(mx) {
                        const pad = root.home ? 8 : 0
                        const span = Math.max(1, dotsPill.width - pad * 2)
                        const t = Math.max(0, Math.min(1, (mx - pad) / span))
                        root.pageTo(Math.round(t * (root.pages - 1)))
                    }
                    onPressed: m => {
                        dragged = false
                        startX = m.x
                        if (root.pages > dotsPill.maxSlots)
                            root.scrubbing = true
                    }
                    onPositionChanged: m => {
                        if (!pressed)
                            return
                        if (Math.abs(m.x - startX) > 6) {
                            dragged = true
                            root.scrubbing = true
                        }
                        if (dragged)
                            scrubTo(m.x)
                    }
                    onReleased: m => {
                        if (!dragged) {
                            const localX = m.x - dots.x
                            const slot = Math.max(0, Math.min(dotsPill.slotCount - 1, Math.floor(localX / Math.max(1, dots.width / dotsPill.slotCount))))
                            root.pageTo(dotsPill.startPage + slot)
                        }
                        root.scrubbing = false
                        dragged = false
                    }
                    onCanceled: {
                        root.scrubbing = false
                        dragged = false
                    }
                }
            }

            Rectangle {
                id: searchPill
                anchors.horizontalCenter: parent.horizontalCenter
                y: Math.round(root.fh - root.bottomInset - height - 10)
                width: Math.max(106, searchPillRow.implicitWidth + 30)
                height: 34
                radius: 17
                opacity: root.restingHome ? 1 : 0
                visible: opacity > 0.01
                enabled: root.restingHome
                scale: searchPillArea.pressed ? 0.95 : 1.0
                color: searchPillArea.pressed ? Qt.rgba(1, 1, 1, 0.26) : (root.dark ? Qt.rgba(0.14, 0.15, 0.2, root.lean ? 0.72 : 0.48) : Qt.rgba(0.14, 0.15, 0.2, 0.36))
                border.width: 1
                border.color: Qt.rgba(1, 1, 1, searchPillArea.pressed ? 0.38 : 0.24)
                Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 85; easing.type: Easing.OutCubic } }

                Row {
                    id: searchPillRow
                    anchors.centerIn: parent
                    spacing: 6

                    Item {
                        width: 13
                        height: 13
                        anchors.verticalCenter: parent.verticalCenter
                        opacity: 0.9

                        Rectangle {
                            x: 0
                            y: 0
                            width: 9.5
                            height: 9.5
                            radius: 4.75
                            color: "transparent"
                            border.width: 1.6
                            border.color: "#ffffff"
                        }

                        Rectangle {
                            x: 8.2
                            y: 7.2
                            width: 1.7
                            height: 5
                            radius: 0.85
                            color: "#ffffff"
                            rotation: -45
                            transformOrigin: Item.Top
                        }
                    }

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Search"
                        font.pixelSize: 13
                        font.weight: Font.Medium
                        color: Qt.rgba(1, 1, 1, 0.94)
                    }
                }

                MouseArea {
                    id: searchPillArea
                    anchors.fill: parent
                    anchors.topMargin: -6
                    anchors.bottomMargin: -6
                    anchors.leftMargin: -8
                    anchors.rightMargin: -8
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.openSearch()
                }
            }

            Item {
                id: dragGhost
                visible: root.dragActive
                z: 50
                width: root.iconSize + 24
                height: root.iconSize + 24
                x: Math.round(root.dragX - width / 2)
                y: Math.round(root.dragY - height / 2)
                scale: root.dragAction === "merge" ? 0.96 : 1.12
                opacity: 0.9
                Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 110; easing.type: Easing.OutCubic } }

                Rectangle {
                    anchors.centerIn: parent
                    width: root.iconSize + 16
                    height: root.iconSize + 16
                    radius: Math.round(root.iconSize * 0.28)
                    color: root.dark ? Qt.rgba(0.14, 0.14, 0.18, 0.55) : Qt.rgba(1, 1, 1, 0.45)
                    border.width: 1
                    border.color: Qt.rgba(1, 1, 1, 0.32)
                }

                Kirigami.Icon {
                    visible: root.dragApp.type !== "folder"
                    anchors.centerIn: parent
                    width: root.iconSize
                    height: root.iconSize
                    source: root.dragApp.icon || "application-x-executable"
                    fallback: "application-x-executable"
                    roundToIconSize: false
                    animated: false
                }

                Rectangle {
                    visible: root.dragApp.type === "folder"
                    anchors.centerIn: parent
                    width: root.iconSize
                    height: root.iconSize
                    radius: Math.round(root.iconSize * 0.24)
                    color: root.dark ? Qt.rgba(0.18, 0.18, 0.22, 0.72) : Qt.rgba(0.95, 0.96, 0.98, 0.64)
                    border.width: 1
                    border.color: Qt.rgba(1, 1, 1, 0.38)

                    Grid {
                        id: dragGhostGrid
                        readonly property int pad: Math.max(5, Math.round(root.iconSize * 0.13))
                        readonly property int gap: Math.max(3, Math.round(root.iconSize * 0.08))
                        readonly property int mini: Math.max(12, Math.floor((root.iconSize - pad * 2 - gap) / 2))
                        anchors.centerIn: parent
                        columns: 2
                        spacing: gap

                        Repeater {
                            model: root.dragApp.previewIcons ? Math.min(4, root.dragApp.previewIcons.length) : 0
                            delegate: Kirigami.Icon {
                                required property int index
                                width: dragGhostGrid.mini
                                height: dragGhostGrid.mini
                                source: (root.dragApp.previewIcons && root.dragApp.previewIcons[index]) || "application-x-executable"
                                fallback: "application-x-executable"
                                roundToIconSize: false
                                animated: false
                            }
                        }
                    }
                }

                Rectangle {
                    visible: root.dragAction === "merge"
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: 2
                    width: 22
                    height: 22
                    radius: 11
                    color: root.accent
                    border.width: 1.5
                    border.color: "#ffffff"

                    Text {
                        anchors.centerIn: parent
                        text: "+"
                        font.pixelSize: 14
                        font.weight: Font.Bold
                        color: "#ffffff"
                    }
                }
            }
        }

        Item {
            id: folderOverlay
            anchors.fill: parent
            property string folderId: ""
            readonly property var folder: root.findFolder(folderId)
            readonly property bool open: folderId !== "" && folder !== null
            readonly property var folderApps: open && folder.apps ? folder.apps : []
            readonly property int folderCols: root.phone ? 3 : 4
            opacity: open ? 1 : 0
            visible: opacity > 0.01
            Behavior on opacity { enabled: !root.reduce; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }

            function openFolder(id, editTitle) {
                menu.close()
                folderPicker.close()
                folderId = id
                const f = root.findFolder(id)
                folderTitleInput.text = f && f.name ? f.name : "Folder"
                if (editTitle) {
                    folderTitleInput.forceActiveFocus()
                    folderTitleInput.selectAll()
                }
            }

            function commitTitle() {
                if (folderId === "")
                    return
                const clean = folderTitleInput.text.trim()
                if (clean !== "")
                    apps.renameFolder(folderId, clean)
                else if (folder && folder.name)
                    folderTitleInput.text = folder.name
            }

            function close() {
                if (folderId !== "")
                    commitTitle()
                folderTitleInput.focus = false
                folderId = ""
                if (root.home)
                    stage.forceActiveFocus()
                else if (apps.shown)
                    input.forceActiveFocus()
            }

            onFolderChanged: {
                if (folder && !folderTitleInput.activeFocus)
                    folderTitleInput.text = folder.name || "Folder"
            }

            Rectangle {
                anchors.fill: parent
                color: root.dark ? Qt.rgba(0.04, 0.04, 0.06, 0.58) : Qt.rgba(0.06, 0.08, 0.12, 0.44)
            }

            MouseArea {
                anchors.fill: parent
                enabled: folderOverlay.open
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: folderOverlay.close()
            }

            Item {
                id: folderCardWrap
                readonly property int cardW: Math.round(Math.min(root.fw - 28, root.phone ? root.fw - 28 : Math.max(380, Math.min(540, root.fw * 0.48))))
                readonly property int cellSideW: Math.floor((cardW - 36) / folderOverlay.folderCols)
                readonly property int cellSideH: root.iconSize + Math.ceil(root.labelSize * 1.4) + 28
                readonly property int gridRows: Math.max(1, Math.ceil(folderOverlay.folderApps.length / folderOverlay.folderCols))
                readonly property int cardH: Math.round(Math.min(root.fh - 96, Math.max(244, 92 + gridRows * cellSideH + 20)))
                width: cardW
                height: cardH
                anchors.centerIn: parent
                anchors.verticalCenterOffset: folderTitleInput.activeFocus ? -Math.round(root.keyboardInset * 0.45) : 0
                scale: folderOverlay.open ? 1 : (root.reduce ? 1 : 0.92)
                Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }
                Behavior on anchors.verticalCenterOffset { enabled: !root.reduce; NumberAnimation { duration: 150; easing.type: Easing.OutCubic } }

                Repeater {
                    model: root.lean ? [{ s: 6, o: 0.08 }] : [{ s: 32, o: 0.025 }, { s: 18, o: 0.038 }, { s: 8, o: 0.055 }]
                    delegate: Rectangle {
                        required property var modelData
                        x: -modelData.s / 2
                        y: -modelData.s / 2 + modelData.s / 4
                        width: folderCardWrap.width + modelData.s
                        height: folderCardWrap.height + modelData.s
                        radius: 28 + modelData.s / 2
                        color: Qt.rgba(0, 0, 0, root.dark ? modelData.o * 1.8 : modelData.o)
                    }
                }

                Rectangle {
                    id: folderCard
                    anchors.fill: parent
                    radius: 28
                    color: root.dark ? Qt.rgba(0.14, 0.14, 0.17, root.lean ? 0.96 : 0.84) : Qt.rgba(0.95, 0.96, 0.98, root.lean ? 0.96 : 0.88)
                    border.width: 1
                    border.color: root.dark ? Qt.rgba(1, 1, 1, 0.2) : Qt.rgba(1, 1, 1, 0.72)

                    MouseArea {
                        anchors.fill: parent
                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                        onClicked: {
                            if (folderTitleInput.activeFocus) {
                                folderOverlay.commitTitle()
                                folderTitleInput.focus = false
                            }
                        }
                    }

                    Rectangle {
                        id: titlePill
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: 14
                        width: Math.min(parent.width - 40, Math.max(140, folderTitleInput.contentWidth + 36))
                        height: Touch.hit(38)
                        radius: height / 2
                        color: folderTitleInput.activeFocus ? (root.dark ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(0, 0, 0, 0.08)) : (root.dark ? Qt.rgba(1, 1, 1, 0.06) : Qt.rgba(0, 0, 0, 0.04))
                        border.width: 1
                        border.color: folderTitleInput.activeFocus ? (root.dark ? Qt.rgba(1, 1, 1, 0.28) : Qt.rgba(0, 0, 0, 0.16)) : "transparent"

                        TextInput {
                            id: folderTitleInput
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            verticalAlignment: TextInput.AlignVCenter
                            horizontalAlignment: TextInput.AlignHCenter
                            font.pixelSize: root.phone ? 18 : 20
                            font.weight: Font.DemiBold
                            maximumLength: 32
                            color: root.dark ? "#ffffff" : "#1d1d1f"
                            selectionColor: root.accent
                            selectedTextColor: "#ffffff"
                            clip: true
                            onEditingFinished: folderOverlay.commitTitle()
                            Keys.onReturnPressed: {
                                folderOverlay.commitTitle()
                                focus = false
                            }
                            Keys.onEnterPressed: {
                                folderOverlay.commitTitle()
                                focus = false
                            }
                            Keys.onEscapePressed: {
                                if (folderOverlay.folder && folderOverlay.folder.name)
                                    text = folderOverlay.folder.name
                                focus = false
                            }
                        }
                    }

                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: titlePill.y + titlePill.height + 4
                        text: folderOverlay.folderApps.length + (folderOverlay.folderApps.length === 1 ? " app" : " apps")
                        font.pixelSize: 12
                        font.weight: Font.Medium
                        color: root.dark ? Qt.rgba(1, 1, 1, 0.56) : Qt.rgba(0, 0, 0, 0.48)
                    }

                    GridView {
                        id: folderGrid
                        x: 18
                        y: titlePill.y + titlePill.height + 26
                        width: parent.width - 36
                        height: parent.height - y - 14
                        clip: true
                        flickDeceleration: 2600
                        cellWidth: folderCardWrap.cellSideW
                        cellHeight: folderCardWrap.cellSideH
                        model: folderOverlay.folderApps

                        delegate: Item {
                            id: fCell
                            required property var modelData
                            required property int index
                            readonly property real block: root.iconSize + 6 + Math.ceil(root.labelSize * 1.3)
                            width: folderGrid.cellWidth
                            height: folderGrid.cellHeight

                            Kirigami.Icon {
                                id: fIcon
                                x: Math.round((fCell.width - root.iconSize) / 2)
                                y: Math.round((fCell.height - fCell.block) / 2)
                                width: root.iconSize
                                height: root.iconSize
                                source: fCell.modelData.icon || "application-x-executable"
                                fallback: "application-x-executable"
                                roundToIconSize: false
                                animated: false
                                smooth: !root.lean
                                scale: fHit.pressed ? 0.90 : 1.0
                                opacity: fHit.pressed ? 0.82 : 1
                                Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }
                            }

                            Text {
                                id: fLabel
                                x: 4
                                y: fIcon.y + root.iconSize + 6
                                width: fCell.width - 8
                                text: fCell.modelData.name || ""
                                font.pixelSize: root.labelSize
                                font.weight: Font.Medium
                                maximumLineCount: 1
                                elide: Text.ElideRight
                                horizontalAlignment: Text.AlignHCenter
                                color: root.dark ? "#ffffff" : "#1d1d1f"
                            }

                            MouseArea {
                                id: fHit
                                anchors.fill: parent
                                acceptedButtons: Qt.LeftButton | Qt.RightButton
                                pressAndHoldInterval: 520
                                onClicked: m => {
                                    if (m.button === Qt.RightButton) {
                                        const p = mapToItem(stage, m.x, m.y)
                                        menu.popup(fCell.modelData, p.x, p.y, fCell.index, folderOverlay.folderId)
                                    } else {
                                        folderOverlay.close()
                                        apps.launch(fCell.modelData.id)
                                    }
                                }
                                onPressAndHold: m => {
                                    const p = mapToItem(stage, m.x, m.y)
                                    menu.popup(fCell.modelData, p.x, p.y, fCell.index, folderOverlay.folderId)
                                }
                            }
                        }
                    }
                }
            }
        }

        Item {
            id: folderPicker
            anchors.fill: parent
            property var targetApp: ({})
            visible: false

            function open(app) {
                if (!app || !app.id)
                    return
                targetApp = app
                visible = true
            }

            function close() {
                visible = false
            }

            Rectangle {
                anchors.fill: parent
                color: Qt.rgba(0, 0, 0, 0.36)
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onClicked: folderPicker.close()
            }

            Rectangle {
                id: pickerCard
                anchors.centerIn: parent
                width: Math.min(root.fw - 40, 300)
                height: Math.min(root.fh - 96, 108 + Math.min(6, root.folders.length) * Touch.hit(38))
                radius: 20
                color: root.dark ? Qt.rgba(0.16, 0.16, 0.19, 0.96) : Qt.rgba(0.96, 0.96, 0.98, 0.97)
                border.width: 1
                border.color: root.dark ? Qt.rgba(1, 1, 1, 0.18) : Qt.rgba(0, 0, 0, 0.1)

                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                }

                Text {
                    id: pickerTitle
                    anchors.horizontalCenter: parent.horizontalCenter
                    y: 14
                    text: "Add to Folder"
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    color: root.dark ? "#ffffff" : "#1d1d1f"
                }

                ListView {
                    id: pickerList
                    x: 10
                    y: 44
                    width: parent.width - 20
                    height: parent.height - 100
                    clip: true
                    spacing: 4
                    model: root.folders

                    delegate: Rectangle {
                        required property var modelData
                        width: pickerList.width
                        height: Touch.hit(34)
                        radius: 10
                        color: pickerRowArea.pressed ? root.accent : (pickerRowArea.containsMouse ? (root.dark ? Qt.rgba(1, 1, 1, 0.12) : Qt.rgba(0, 0, 0, 0.07)) : "transparent")

                        Text {
                            anchors.left: parent.left
                            anchors.leftMargin: 12
                            anchors.right: countBadge.left
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            text: parent.modelData.name || "Folder"
                            font.pixelSize: 14
                            font.weight: Font.Medium
                            elide: Text.ElideRight
                            color: pickerRowArea.pressed ? "#ffffff" : (root.dark ? "#ffffff" : "#1d1d1f")
                        }

                        Text {
                            id: countBadge
                            anchors.right: parent.right
                            anchors.rightMargin: 12
                            anchors.verticalCenter: parent.verticalCenter
                            text: String(parent.modelData.count || 0)
                            font.pixelSize: 12
                            color: pickerRowArea.pressed ? "#ffffff" : (root.dark ? Qt.rgba(1, 1, 1, 0.55) : Qt.rgba(0, 0, 0, 0.45))
                        }

                        MouseArea {
                            id: pickerRowArea
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                const appId = folderPicker.targetApp.id
                                const fid = parent.modelData.id
                                folderPicker.close()
                                apps.addToFolder(appId, fid)
                            }
                        }
                    }
                }

                Rectangle {
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                    anchors.margins: 10
                    height: Touch.hit(36)
                    radius: 10
                    color: newFolderArea.pressed ? root.accent : (root.dark ? Qt.rgba(1, 1, 1, 0.12) : Qt.rgba(0, 0, 0, 0.08))

                    Text {
                        anchors.centerIn: parent
                        text: "New Folder"
                        font.pixelSize: 14
                        font.weight: Font.DemiBold
                        color: newFolderArea.pressed ? "#ffffff" : (root.dark ? "#ffffff" : "#1d1d1f")
                    }

                    MouseArea {
                        id: newFolderArea
                        anchors.fill: parent
                        onClicked: {
                            const appId = folderPicker.targetApp.id
                            folderPicker.close()
                            const fid = apps.createFolder("Folder", appId)
                            if (fid)
                                folderOverlay.openFolder(fid, true)
                        }
                    }
                }
            }
        }

        MouseArea {
            anchors.fill: parent
            visible: menu.visible
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onPressed: menu.close()
        }

        Item {
            id: menu
            property var app: ({})
            property int itemIndex: -1
            property string inFolder: ""
            property int current: -1
            property bool pinned: false
            readonly property bool isFolder: app && app.type === "folder"
            readonly property bool canReorderTop: root.homeLayout && inFolder === "" && itemIndex >= 0
            readonly property bool canMoveLeft: canReorderTop ? itemIndex > 0 : (inFolder !== "" && itemIndex > 0)
            readonly property bool canMoveRight: {
                if (canReorderTop)
                    return itemIndex >= 0 && itemIndex < root.items.length - 1
                if (inFolder !== "") {
                    const f = root.findFolder(inFolder)
                    return f && f.apps && itemIndex >= 0 && itemIndex < f.apps.length - 1
                }
                return false
            }
            readonly property var rows: {
                if (isFolder) {
                    const list = [
                        { id: "openFolder", text: "Open Folder" },
                        { id: "renameFolder", text: "Rename Folder" }
                    ]
                    if (canReorderTop) {
                        list.push({ id: "-" })
                        list.push(root.editing ? { id: "doneEdit", text: "Done Editing" } : { id: "editHome", text: "Edit Home Screen" })
                        if (canMoveLeft)
                            list.push({ id: "moveLeft", text: "Move Left" })
                        if (canMoveRight)
                            list.push({ id: "moveRight", text: "Move Right" })
                    }
                    list.push({ id: "-" })
                    list.push({ id: "dissolveFolder", text: "Ungroup Folder" })
                    return list
                }
                if (!root.home) {
                    return [
                        { id: "open", text: "Open" },
                        { id: "-" },
                        { id: "pin", text: "Keep in Dock", check: true },
                        { id: "reveal", text: "Show in Files" },
                        { id: "-" },
                        { id: "uninstall", text: "Uninstall…" }
                    ]
                }
                const list = [{ id: "open", text: "Open" }]
                if (canReorderTop) {
                    list.push({ id: "-" })
                    list.push(root.editing ? { id: "doneEdit", text: "Done Editing" } : { id: "editHome", text: "Edit Home Screen" })
                    if (canMoveLeft)
                        list.push({ id: "moveLeft", text: "Move Left" })
                    if (canMoveRight)
                        list.push({ id: "moveRight", text: "Move Right" })
                    if (root.folders.length > 0)
                        list.push({ id: "addToFolder", text: "Add to Folder…" })
                    list.push({ id: "newFolder", text: "New Folder" })
                } else if (inFolder !== "") {
                    list.push({ id: "-" })
                    if (canMoveLeft)
                        list.push({ id: "moveLeft", text: "Move Left" })
                    if (canMoveRight)
                        list.push({ id: "moveRight", text: "Move Right" })
                    list.push({ id: "removeFromFolder", text: "Remove from Folder" })
                }
                list.push({ id: "-" })
                list.push({ id: "reveal", text: "Show in Files" })
                list.push({ id: "-" })
                list.push({ id: "uninstall", text: "Uninstall…" })
                return list
            }
            readonly property int rowHeight: Math.max(Touch.hit(24), root.home ? 44 : 24)
            readonly property int headerHeight: root.home && app && app.name ? 36 : 0
            readonly property int cornerRadius: root.home ? 16 : 11
            visible: false
            width: Math.max(root.home ? 228 : 204, Math.ceil(menuMetrics.advanceWidth) + 56)
            height: menuColumn.height + 12
            transformOrigin: Item.Center

            ParallelAnimation {
                id: menuPopAnim
                NumberAnimation { target: menu; property: "opacity"; from: 0; to: 1; duration: root.reduce ? 0 : (root.lean ? 100 : 130); easing.type: Easing.OutCubic }
                NumberAnimation { target: menu; property: "scale"; from: root.reduce ? 1 : 0.94; to: 1; duration: root.reduce ? 0 : (root.lean ? 100 : 140); easing.type: Easing.OutCubic }
            }

            TextMetrics {
                id: menuMetrics
                font.pixelSize: root.home ? 14 : 13
                text: "Remove from Folder"
            }

            function popup(app, px, py, idx, folderId) {
                if (!app || !app.id)
                    return
                menu.app = app
                menu.itemIndex = idx === undefined ? -1 : idx
                menu.inFolder = folderId || ""
                menu.pinned = app.type === "folder" ? false : apps.pinned(app.id)
                menu.current = -1
                let estH = 12 + menu.headerHeight
                for (let i = 0; i < menu.rows.length; i++)
                    estH += menu.rows[i].id === "-" ? 11 : menu.rowHeight
                const maxY = stage.height - root.bottomInset - 8
                x = Math.round(Math.max(8, Math.min(px, stage.width - width - 8)))
                y = Math.round(py + estH > maxY ? Math.max(8, Math.min(maxY - estH, py - estH)) : Math.max(8, py))
                visible = true
                if (root.reduce) {
                    opacity = 1
                    scale = 1
                } else {
                    menuPopAnim.restart()
                }
            }

            function close() {
                menuPopAnim.stop()
                visible = false
                opacity = 1
                scale = 1
            }

            function activate(id) {
                const a = menu.app
                const folderId = menu.inFolder
                const wasPinned = menu.pinned
                close()
                if (id === "open") {
                    folderOverlay.close()
                    apps.launch(a.id)
                } else if (id === "openFolder") {
                    folderOverlay.openFolder(a.id, false)
                } else if (id === "renameFolder") {
                    folderOverlay.openFolder(a.id, true)
                } else if (id === "dissolveFolder") {
                    if (folderOverlay.folderId === a.id)
                        folderOverlay.close()
                    apps.dissolveFolder(a.id)
                } else if (id === "editHome") {
                    root.enterEditMode()
                } else if (id === "doneEdit") {
                    root.exitEditMode()
                } else if (id === "moveLeft") {
                    if (folderId !== "")
                        apps.moveInFolder(folderId, a.id, -1)
                    else
                        apps.moveItem(a.id, -1)
                } else if (id === "moveRight") {
                    if (folderId !== "")
                        apps.moveInFolder(folderId, a.id, 1)
                    else
                        apps.moveItem(a.id, 1)
                } else if (id === "newFolder") {
                    const fid = apps.createFolder("Folder", a.id)
                    if (fid)
                        folderOverlay.openFolder(fid, true)
                } else if (id === "addToFolder") {
                    folderPicker.open(a)
                } else if (id === "removeFromFolder") {
                    apps.removeFromFolder(a.id, folderId)
                } else if (id === "pin") {
                    apps.setPinned(a.id, !wasPinned)
                } else if (id === "reveal") {
                    folderOverlay.close()
                    apps.reveal(a.id)
                } else if (id === "uninstall") {
                    folderOverlay.close()
                    apps.uninstall(a.id)
                }
            }

            function step(d) {
                let i = current
                for (let n = 0; n < rows.length; n++) {
                    i = (i + d + rows.length) % rows.length
                    if (rows[i].id !== "-") {
                        current = i
                        return
                    }
                }
            }

            function key(e) {
                if (e.key === Qt.Key_Escape)
                    close()
                else if (e.key === Qt.Key_Down)
                    step(1)
                else if (e.key === Qt.Key_Up)
                    step(-1)
                else if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && current >= 0)
                    activate(rows[current].id)
            }

            Repeater {
                model: root.lean ? [{ s: 4, o: 0.09 }] : [{ s: 28, o: 0.018 }, { s: 20, o: 0.024 }, { s: 13, o: 0.032 }, { s: 7, o: 0.042 }, { s: 2, o: 0.06 }]
                delegate: Rectangle {
                    required property var modelData
                    x: -modelData.s / 2
                    y: -modelData.s / 2 + modelData.s / 4
                    width: menu.width + modelData.s
                    height: menu.height + modelData.s
                    radius: menu.cornerRadius + modelData.s / 2
                    color: Qt.rgba(0, 0, 0, root.dark ? modelData.o * 2 : modelData.o)
                }
            }

            Rectangle {
                anchors.fill: parent
                radius: menu.cornerRadius
                color: root.dark ? Qt.rgba(0.17, 0.17, 0.18, 0.97) : Qt.rgba(0.965, 0.965, 0.97, 0.98)
                border.width: 1
                border.color: root.dark ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(0, 0, 0, 0.1)
            }

            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
            }

            Column {
                id: menuColumn
                x: 6
                y: 6

                Item {
                    visible: menu.headerHeight > 0
                    width: menu.width - 12
                    height: menu.headerHeight

                    Text {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: 14
                        anchors.rightMargin: 14
                        anchors.verticalCenter: parent.verticalCenter
                        text: menu.app && menu.app.name ? menu.app.name : ""
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                        color: root.dark ? Qt.rgba(1, 1, 1, 0.62) : Qt.rgba(0, 0, 0, 0.54)
                    }

                    Rectangle {
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        anchors.bottom: parent.bottom
                        height: 1
                        color: root.dark ? Qt.rgba(1, 1, 1, 0.1) : Qt.rgba(0, 0, 0, 0.08)
                    }
                }

                Repeater {
                    model: menu.rows
                    delegate: Item {
                        id: row
                        required property var modelData
                        required property int index
                        readonly property bool sep: modelData.id === "-"
                        readonly property bool hot: menu.current === index || rowArea.pressed
                        width: menu.width - 12
                        height: sep ? 11 : menu.rowHeight

                        Rectangle {
                            visible: row.sep
                            x: 10
                            width: parent.width - 20
                            height: 1
                            anchors.verticalCenter: parent.verticalCenter
                            color: root.dark ? Qt.rgba(1, 1, 1, 0.12) : Qt.rgba(0, 0, 0, 0.1)
                        }

                        Rectangle {
                            anchors.fill: parent
                            visible: !row.sep && row.hot
                            radius: root.home ? 10 : 6
                            color: root.accent
                        }

                        Text {
                            visible: !row.sep && row.modelData.check === true && menu.pinned
                            x: 9
                            anchors.verticalCenter: parent.verticalCenter
                            text: "✓"
                            font.pixelSize: 12
                            font.weight: Font.Bold
                            color: row.hot ? "#ffffff" : root.ink
                        }

                        Text {
                            id: rowText
                            visible: !row.sep
                            x: root.home ? 14 : 24
                            anchors.verticalCenter: parent.verticalCenter
                            text: row.modelData.text || ""
                            font.pixelSize: root.home ? 14 : 13
                            color: row.hot ? "#ffffff" : (root.dark ? Qt.rgba(1, 1, 1, 0.9) : Qt.rgba(0, 0, 0, 0.86))
                        }

                        MouseArea {
                            id: rowArea
                            anchors.fill: parent
                            enabled: !row.sep
                            hoverEnabled: true
                            onEntered: menu.current = row.index
                            onExited: if (menu.current === row.index) menu.current = -1
                            onClicked: menu.activate(row.modelData.id)
                        }
                    }
                }
            }
        }
    }
}
