import QtQuick
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

Item {
    id: root

    readonly property bool dark: apps.dark
    readonly property bool reduce: apps.reduceMotion
    readonly property bool lean: apps.efficient === true
    readonly property color ink: dark ? "#ffffff" : "#1d1d1f"
    readonly property color accent: apps.accent.valid ? apps.accent : (dark ? "#0a84ff" : "#007aff")
    readonly property real sw: Math.max(1, apps.stage.width)
    readonly property real sh: Math.max(1, apps.stage.height)
    readonly property var items: apps.items
    readonly property bool searching: apps.query.trim() !== ""
    readonly property bool windowed: apps.style === "window"
    readonly property real fw: windowed ? Math.round(Math.min(sw - 48, Math.max(640, sw * 0.76))) : sw
    readonly property real fh: windowed ? Math.round(Math.min(sh - 32, Math.max(460, sh * 0.86))) : sh
    readonly property real fx: Math.round((sw - fw) / 2)
    readonly property real fy: Math.round((sh - fh) / 2)
    readonly property int panelRadius: 28

    readonly property int fieldHeight: Touch.hit(36)
    readonly property int fieldWidth: Math.round(Math.min(460, Math.max(260, fw * 0.24)))
    readonly property int fieldTop: Math.round(Math.max(22, fh * 0.042))
    readonly property int chipHeight: Touch.hit(28)
    readonly property int chipTop: fieldTop + fieldHeight + 14
    readonly property int gridTop: chipTop + chipHeight + Math.round(Math.max(16, fh * 0.03))
    readonly property int dotsArea: Math.round(Math.max(windowed ? 44 : 56, fh * 0.075))
    readonly property real availW: Math.round(windowed ? fw * 0.9 : sw * (sw > 1200 ? 0.8 : 0.92))
    readonly property real availH: Math.max(200, fh - gridTop - dotsArea)
    readonly property int cols: Math.max(4, Math.min(7, Math.floor(availW / 130)))
    readonly property int rows: Math.max(3, Math.min(5, Math.floor(availH / 115)))
    readonly property int per: cols * rows
    readonly property real cellW: Math.floor(availW / cols)
    readonly property real cellH: Math.floor(availH / rows)
    readonly property int labelSize: Math.round(Math.max(12, Math.min(14, cellW * 0.065)))
    readonly property int iconSize: Math.round(Math.max(48, Math.min(128, cellW * 0.5, (cellH - labelSize * 2 - 12) * 0.86)))
    readonly property int pages: Math.max(1, Math.ceil(items.length / per))

    property int selected: -1
    property real wheelSum: 0

    function pageTo(p) {
        pager.currentIndex = Math.max(0, Math.min(pages - 1, p))
    }

    function select(i) {
        if (items.length === 0) {
            selected = -1
            return
        }
        selected = Math.max(0, Math.min(items.length - 1, i))
        pageTo(Math.floor(selected / per))
    }

    function move(d) {
        if (selected < 0) {
            select(pager.currentIndex * per)
            return
        }
        const next = selected + d
        if (next < 0 || next >= items.length)
            return
        select(next)
    }

    function launch(i) {
        if (i >= 0 && i < items.length)
            apps.launch(items[i].id)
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

    function key(e) {
        if (menu.visible) {
            menu.key(e)
            e.accepted = true
            return
        }
        const jump = (e.modifiers & (Qt.ControlModifier | Qt.MetaModifier)) !== 0
        switch (e.key) {
        case Qt.Key_Escape:
            if (input.text !== "")
                input.text = ""
            else
                apps.hide()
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
                    menu.popup(items[selected], p.x, p.y)
                }
            }
            break
        default:
            return
        }
        e.accepted = true
    }

    function cellAt(i) {
        const page = pager.itemAtIndex(Math.floor(i / per))
        return page ? page.cell(i % per) : null
    }

    function opened() {
        closing.stop()
        menu.close()
        selected = -1
        wheelSum = 0
        if (pager.currentIndex >= pages)
            pager.currentIndex = 0
        if (content.opacity < 0.01)
            content.scale = reduce || lean ? 1 : (windowed ? 0.94 : 1.08)
        if (root.Window.width > 1) {
            opening.restart()
        } else {
            pendingOpen = true
            openFallback.restart()
        }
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

    Connections {
        target: root.Window.window
        function onWidthChanged() {
            if (root.Window.width > 1)
                root.startPendingOpen()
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
        menu.close()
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
            root.selected = root.searching && root.items.length > 0 ? 0 : -1
            pager.currentIndex = 0
        }
        function onGroupChanged() {
            root.selected = root.searching && root.items.length > 0 ? 0 : -1
            pager.currentIndex = 0
        }
        function onItemsChanged() {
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
        NumberAnimation { target: backdrop; property: "opacity"; to: 1; duration: root.reduce || root.lean ? 140 : 220; easing.type: Easing.OutCubic }
        NumberAnimation { target: content; property: "opacity"; to: 1; duration: root.reduce || root.lean ? 140 : 260; easing.type: Easing.OutCubic }
        NumberAnimation { target: content; property: "scale"; to: 1; duration: root.reduce || root.lean ? 0 : 320; easing.type: Easing.OutCubic }
    }

    SequentialAnimation {
        id: closing
        ParallelAnimation {
            NumberAnimation { target: backdrop; property: "opacity"; to: 0; duration: root.reduce ? 140 : 220; easing.type: Easing.InCubic }
            NumberAnimation { target: content; property: "opacity"; to: 0; duration: root.reduce ? 120 : 180; easing.type: Easing.InCubic }
            NumberAnimation { target: content; property: "scale"; to: root.reduce || root.lean ? 1 : (root.windowed ? 0.96 : 1.06); duration: root.reduce || root.lean ? 0 : 220; easing.type: Easing.InCubic }
        }
        ScriptAction { script: if (!apps.shown) apps.finishHide() }
    }

    Item {
        id: stage
        width: root.sw
        height: root.sh

        Item {
            id: backdrop
            anchors.fill: parent
            opacity: 0
            visible: !root.windowed

            Rectangle {
                anchors.fill: parent
                color: root.dark ? "#1f2026" : "#dfe2e8"
            }

            Image {
                anchors.fill: parent
                source: apps.wallpaper
                fillMode: Image.Stretch
                smooth: true
                cache: false
                visible: status === Image.Ready
            }

            Rectangle {
                anchors.fill: parent
                color: root.dark ? Qt.rgba(0, 0, 0, 0.3) : Qt.rgba(1, 1, 1, 0.3)
            }
        }

        MouseArea {
            anchors.fill: parent
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onClicked: apps.hide()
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
                model: root.windowed ? [{ s: 36, o: 0.022 }, { s: 22, o: 0.032 }, { s: 12, o: 0.045 }, { s: 4, o: 0.06 }] : []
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

            Rectangle {
                id: field
                x: Math.round((root.fw - width) / 2)
                y: root.fieldTop
                width: root.fieldWidth
                height: root.fieldHeight
                radius: height / 2
                color: root.dark ? Qt.rgba(1, 1, 1, 0.14) : Qt.rgba(1, 1, 1, 0.62)
                border.width: 1
                border.color: root.dark ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(0, 0, 0, 0.07)

                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.IBeamCursor
                    onClicked: input.forceActiveFocus()
                }

                Item {
                    id: glass
                    x: 13
                    width: 15
                    height: 15
                    anchors.verticalCenter: parent.verticalCenter
                    opacity: root.dark ? 0.62 : 0.5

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
                    focus: true
                    cursorVisible: activeFocus && apps.shown
                    cursorDelegate: root.lean ? steadyCursor : null
                    onTextChanged: apps.query = text
                    Keys.onPressed: e => root.key(e)

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Search"
                        font: input.font
                        color: root.dark ? Qt.rgba(1, 1, 1, 0.55) : Qt.rgba(0, 0, 0, 0.42)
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
                        color: root.dark ? Qt.rgba(1, 1, 1, clearArea.pressed ? 0.6 : 0.42) : Qt.rgba(0, 0, 0, clearArea.pressed ? 0.45 : 0.3)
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
                            color: root.dark ? "#2a2a2e" : "#ffffff"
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

            Flickable {
                id: chipStrip
                x: Math.round((root.fw - width) / 2)
                y: root.chipTop
                width: Math.min(root.fw - 32, chipRow.width)
                height: root.chipHeight
                contentWidth: chipRow.width
                contentHeight: height
                interactive: chipRow.width > width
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
                            color: on ? (root.dark ? Qt.rgba(1, 1, 1, 0.9) : Qt.rgba(0, 0, 0, 0.76))
                                      : (root.dark ? Qt.rgba(1, 1, 1, chipArea.pressed ? 0.24 : chipArea.containsMouse ? 0.18 : 0.12)
                                                   : Qt.rgba(1, 1, 1, chipArea.pressed ? 0.85 : chipArea.containsMouse ? 0.72 : 0.55))
                            border.width: on || root.dark ? 0 : 1
                            border.color: Qt.rgba(0, 0, 0, 0.06)

                            Text {
                                id: chipLabel
                                anchors.centerIn: parent
                                text: chip.modelData.title
                                font.pixelSize: 13
                                font.weight: chip.on ? Font.DemiBold : Font.Medium
                                color: chip.on ? (root.dark ? "#1d1d1f" : "#ffffff") : (root.dark ? Qt.rgba(1, 1, 1, 0.9) : Qt.rgba(0, 0, 0, 0.78))
                            }

                            MouseArea {
                                id: chipArea
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: {
                                    apps.group = chip.modelData.id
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
                orientation: ListView.Horizontal
                snapMode: ListView.SnapOneItem
                highlightRangeMode: ListView.StrictlyEnforceRange
                preferredHighlightBegin: 0
                preferredHighlightEnd: width
                highlightMoveDuration: root.reduce ? 0 : 340
                highlightMoveVelocity: -1
                boundsBehavior: Flickable.DragOverBounds
                cacheBuffer: Math.round(root.fw * 2)
                model: root.pages
                currentIndex: 0
                visible: root.items.length > 0

                delegate: Item {
                    id: page
                    required property int index
                    readonly property int first: index * root.per
                    width: pager.width
                    height: pager.height

                    function cell(i) {
                        return cells.itemAt(i)
                    }

                    TapHandler {
                        enabled: !root.windowed
                        onTapped: apps.hide()
                    }

                    Grid {
                        x: Math.round((page.width - root.cols * root.cellW) / 2)
                        columns: root.cols

                        Repeater {
                            id: cells
                            model: Math.max(0, Math.min(root.per, root.items.length - page.first))
                            delegate: Item {
                                id: cell
                                required property int index
                                readonly property int at: page.first + index
                                readonly property var app: root.items[at] || ({})
                                readonly property bool picked: root.selected === at
                                readonly property real block: root.iconSize + 8 + Math.ceil(root.labelSize * 1.3)
                                width: root.cellW
                                height: root.cellH

                                Rectangle {
                                    x: Math.round((cell.width - width) / 2)
                                    y: Math.round((cell.height - cell.block) / 2) - 8
                                    width: Math.min(cell.width - 6, root.iconSize + 34)
                                    height: cell.block + 16
                                    radius: Math.round(root.iconSize * 0.2)
                                    color: root.dark ? Qt.rgba(1, 1, 1, 0.16) : Qt.rgba(0, 0, 0, 0.08)
                                    visible: cell.picked
                                }

                                Kirigami.Icon {
                                    id: icon
                                    x: Math.round((cell.width - root.iconSize) / 2)
                                    y: Math.round((cell.height - cell.block) / 2)
                                    width: root.iconSize
                                    height: root.iconSize
                                    source: cell.app.icon || "application-x-executable"
                                    fallback: "application-x-executable"
                                    roundToIconSize: false
                                    animated: false
                                    scale: hit.pressed ? 0.93 : 1
                                    opacity: hit.pressed ? 0.78 : 1
                                    Behavior on scale { enabled: !root.reduce; NumberAnimation { duration: 90 } }
                                }

                                Text {
                                    x: label.x
                                    y: label.y + 1
                                    width: label.width
                                    text: label.text
                                    font: label.font
                                    elide: Text.ElideRight
                                    horizontalAlignment: Text.AlignHCenter
                                    color: Qt.rgba(0, 0, 0, 0.42)
                                    visible: root.dark
                                }

                                Text {
                                    id: label
                                    x: 6
                                    y: icon.y + root.iconSize + 8
                                    width: cell.width - 12
                                    text: cell.app.name || ""
                                    font.pixelSize: root.labelSize
                                    font.weight: Font.Medium
                                    elide: Text.ElideRight
                                    horizontalAlignment: Text.AlignHCenter
                                    color: root.dark ? "#ffffff" : "#1d1d1f"
                                }

                                MouseArea {
                                    id: hit
                                    x: Math.round((cell.width - width) / 2)
                                    y: icon.y - 6
                                    width: Math.min(cell.width, Math.max(root.iconSize + 24, label.implicitWidth + 12))
                                    height: cell.block + 12
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    pressAndHoldInterval: 520
                                    onClicked: m => {
                                        if (m.button === Qt.RightButton) {
                                            const p = mapToItem(stage, m.x, m.y)
                                            menu.popup(cell.app, p.x, p.y)
                                        } else {
                                            root.launch(cell.at)
                                        }
                                    }
                                    onPressAndHold: m => {
                                        const p = mapToItem(stage, m.x, m.y)
                                        menu.popup(cell.app, p.x, p.y)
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
                    interval: root.reduce ? 200 : 380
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

            Row {
                id: dots
                anchors.horizontalCenter: parent.horizontalCenter
                y: Math.round(root.fh - root.dotsArea / 2 - height / 2)
                spacing: 0
                visible: root.pages > 1

                Repeater {
                    model: root.pages
                    delegate: Item {
                        id: dot
                        required property int index
                        width: Touch.hit(18)
                        height: Touch.hit(18)

                        Rectangle {
                            anchors.centerIn: parent
                            width: 7
                            height: 7
                            radius: 3.5
                            color: pager.currentIndex === dot.index ? (root.dark ? Qt.rgba(1, 1, 1, 0.92) : Qt.rgba(0, 0, 0, 0.62))
                                                                    : (root.dark ? Qt.rgba(1, 1, 1, 0.32) : Qt.rgba(0, 0, 0, 0.2))
                            Behavior on color { enabled: !root.reduce; ColorAnimation { duration: 150 } }
                        }

                        MouseArea {
                            anchors.fill: parent
                            onClicked: root.pageTo(dot.index)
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
            property int current: -1
            property bool pinned: false
            readonly property var rows: [
                { id: "open", text: "Open" },
                { id: "-" },
                { id: "pin", text: "Keep in Dock", check: true },
                { id: "reveal", text: "Show in Files" },
                { id: "-" },
                { id: "uninstall", text: "Uninstall…" }
            ]
            readonly property int rowHeight: Touch.hit(24)
            visible: false
            width: Math.max(190, Math.ceil(menuMetrics.advanceWidth) + 64)
            height: menuColumn.height + 12

            TextMetrics {
                id: menuMetrics
                font.pixelSize: 13
                text: "Show in Files"
            }

            function popup(app, px, py) {
                if (!app || !app.id)
                    return
                menu.app = app
                menu.pinned = apps.pinned(app.id)
                menu.current = -1
                x = Math.round(Math.max(8, Math.min(px, stage.width - width - 8)))
                y = Math.round(py + height + 8 > stage.height ? Math.max(8, py - height) : py)
                visible = true
            }

            function close() {
                visible = false
            }

            function activate(id) {
                const a = menu.app
                close()
                if (id === "open")
                    apps.launch(a.id)
                else if (id === "pin")
                    apps.setPinned(a.id, !menu.pinned)
                else if (id === "reveal")
                    apps.reveal(a.id)
                else if (id === "uninstall")
                    apps.uninstall(a.id)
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
                model: [{ s: 28, o: 0.018 }, { s: 20, o: 0.024 }, { s: 13, o: 0.032 }, { s: 7, o: 0.042 }, { s: 2, o: 0.06 }]
                delegate: Rectangle {
                    required property var modelData
                    x: -modelData.s / 2
                    y: -modelData.s / 2 + modelData.s / 4
                    width: menu.width + modelData.s
                    height: menu.height + modelData.s
                    radius: 11 + modelData.s / 2
                    color: Qt.rgba(0, 0, 0, root.dark ? modelData.o * 2 : modelData.o)
                }
            }

            Rectangle {
                anchors.fill: parent
                radius: 11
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

                Repeater {
                    model: menu.rows
                    delegate: Item {
                        id: row
                        required property var modelData
                        required property int index
                        readonly property bool sep: modelData.id === "-"
                        readonly property bool hot: menu.current === index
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
                            radius: 6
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
                            x: 24
                            anchors.verticalCenter: parent.verticalCenter
                            text: row.modelData.text || ""
                            font.pixelSize: 13
                            color: row.hot ? "#ffffff" : (root.dark ? Qt.rgba(1, 1, 1, 0.9) : Qt.rgba(0, 0, 0, 0.86))
                        }

                        MouseArea {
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
