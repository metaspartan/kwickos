import QtQuick
import KwickCapture

Rectangle {
    id: root
    property string selected: ""
    property int rev: 0
    property string flashText: ""
    property bool detailOpen: false
    readonly property var detail: { root.rev; return root.selected !== "" ? Capture.history.get(root.selected) : ({}) }
    readonly property bool hasDetail: detail.entryId !== undefined
    readonly property bool narrow: width < 820
    readonly property bool singlePane: width < 600
    readonly property bool showFullDetail: singlePane && detailOpen && hasDetail
    readonly property var filters: [
        { value: "all", label: "All" },
        { value: "image", label: "Screenshots" },
        { value: "video", label: "Recordings" },
        { value: "text", label: "Text" },
        { value: "uploaded", label: "Uploaded" }
    ]
    readonly property var uploadJobs: { root.rev; return Capture.uploads.jobs.filter(j => j.state === "running" || j.state === "queued" || j.state === "waiting" || j.state === "retrying") }

    Look { id: look }

    color: look.content
    focus: true
    Component.onCompleted: {
        grid.forceActiveFocus()
        if (grid.count > 0)
            root.selected = Capture.history.idAt(0)
    }

    Connections {
        target: Capture.history
        function onChanged() { root.rev++ }
        function onCountChanged() {
            if (root.selected !== "" && Capture.history.indexOf(root.selected) < 0) {
                root.selected = grid.count > 0 ? Capture.history.idAt(Math.min(grid.currentIndex, grid.count - 1)) : ""
                if (root.selected === "")
                    root.detailOpen = false
            }
        }
    }
    Connections {
        target: Capture.uploads
        function onJobsChanged() { root.rev++ }
    }
    Connections {
        target: Capture
        function onFlashCopied(what) {
            root.flash(what.indexOf("://") > 0 ? "Link Copied" : "Copied")
        }
    }

    function flash(text) {
        flashText = text
        flashTimer.restart()
    }
    Timer {
        id: flashTimer
        interval: 1400
        onTriggered: root.flashText = ""
    }

    function kindName(kind) {
        return kind === "video" ? "Screen Recording" : kind === "text" ? "Text" : "Screenshot"
    }

    function destinationItems(id, kind) {
        const list = []
        const accepting = Capture.destinations.accepting(kind === "video" ? "video" : kind)
        for (let i = 0; i < accepting.length; ++i) {
            const d = accepting[i]
            list.push({ text: d.name, icon: "cloud", act: function () { Capture.uploadEntry(id, d.id) } })
        }
        if (list.length === 0)
            list.push({ text: "Add a Destination…", icon: "plus", act: function () { Capture.openSettings("destinations") } })
        return list
    }

    function entryMenu(id, x, y) {
        const e = Capture.history.get(id)
        if (e.entryId === undefined)
            return
        const items = []
        items.push({ text: e.kind === "text" ? "Copy Text" : e.kind === "video" ? "Copy File" : "Copy Image", icon: "copy", act: function () { Capture.copyEntry(id) } })
        if (e.url !== "")
            items.push({ text: "Copy Link", icon: "link", act: function () { Capture.copyLink(e.url) } })
        if (e.kind === "image") {
            items.push({ separator: true })
            items.push({ text: "Open in Markup", icon: "markup", act: function () { Capture.markupEntry(id) } })
            items.push({ text: "Open in KwickPhoto", icon: "photo", act: function () { Capture.photoEntry(id) } })
            items.push({ text: "Pin to Screen", icon: "pin", act: function () { Capture.pinEntry(id) } })
        } else if (e.kind === "video") {
            items.push({ separator: true })
            items.push({ text: "Play", icon: "play", act: function () { Capture.openEntry(id) } })
        }
        if (e.path !== "")
            items.push({ text: "Show in Files", icon: "folder", act: function () { Capture.revealEntry(id) } })
        items.push({ separator: true })
        items.push({ text: "Upload", icon: "upload", act: function () { Capture.uploadEntry(id, "") } })
        const dests = Capture.destinations.accepting(e.kind)
        if (dests.length > 1)
            items.push({ text: "Upload To…", icon: "cloud", act: function () { menu.openAt(x, y, root.destinationItems(id, e.kind)) } })
        items.push({ separator: true })
        items.push({ text: "Remove from History", icon: "close", act: function () { Capture.deleteEntry(id, false) } })
        if (e.path !== "" && !e.temporary)
            items.push({ text: "Move File to Trash", icon: "trash", destructive: true, act: function () { Capture.deleteEntry(id, true) } })
        menu.openAt(x, y, items)
    }

    Keys.onPressed: event => {
        if ((event.key === Qt.Key_Escape || event.key === Qt.Key_Back) && root.showFullDetail) {
            root.detailOpen = false
        } else if (event.matches(StandardKey.Find)) {
            search.focusField()
        } else if (event.matches(StandardKey.Copy) && root.selected !== "") {
            Capture.copyEntry(root.selected)
        } else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && root.selected !== "") {
            Capture.openEntry(root.selected)
        } else if (event.key === Qt.Key_Delete && root.selected !== "") {
            Capture.deleteEntry(root.selected, false)
        } else if (event.key === Qt.Key_W && (event.modifiers & Qt.ControlModifier)) {
            Capture.closeWindow(root.Window.window)
        } else {
            return
        }
        event.accepted = true
    }

    Rectangle {
        id: header
        width: parent.width
        height: look.headerHeight + (root.narrow ? 48 : 0)
        color: look.header
        z: 3

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: look.line
        }

        Column {
            x: root.singlePane ? 14 : 18
            y: (look.headerHeight - height) / 2
            spacing: 0
            Text {
                text: "History"
                color: look.text
                font.family: look.sans
                font.pixelSize: look.win ? 18 : 15
                font.weight: look.win ? Font.DemiBold : Font.Bold
            }
            Text {
                text: { root.rev; return Capture.history.total === 1 ? "1 capture" : Capture.history.total + " captures" }
                color: look.sub
                font.family: look.sans
                font.pixelSize: 11
            }
        }

        Flickable {
            id: filterFlick
            x: root.narrow ? 0 : Math.round((parent.width - filterRow.implicitWidth) / 2)
            y: root.narrow ? look.headerHeight : Math.round((look.headerHeight - height) / 2)
            width: root.narrow ? parent.width : filterRow.implicitWidth
            height: root.narrow ? 46 : Math.max(30, filterRow.implicitHeight)
            contentWidth: filterRow.implicitWidth + (root.narrow ? 28 : 0)
            contentHeight: height
            interactive: root.narrow && contentWidth > width
            flickableDirection: Flickable.HorizontalFlick
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Row {
                id: filterRow
                x: root.narrow ? 14 : 0
                anchors.verticalCenter: parent.verticalCenter
                spacing: look.mac && !root.narrow ? 0 : 6
                Repeater {
                    model: root.filters
                    Rectangle {
                        id: seg
                        required property var modelData
                        required property int index
                        readonly property bool on: Capture.history.filter === modelData.value
                        width: segText.implicitWidth + (root.narrow ? 26 : 22)
                        height: root.narrow ? 34 : (look.mac ? 24 : 30)
                        radius: root.narrow ? 17 : (look.mac ? 6 : look.win ? 4 : 15)
                        color: on ? (look.mac ? look.control : look.win ? look.hover : look.sideSelected) : segArea.containsMouse ? look.hover : "transparent"
                        border.width: on && look.mac ? 1 : 0
                        border.color: look.controlStroke
                        Rectangle {
                            visible: look.win && seg.on
                            anchors.bottom: parent.bottom
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: 16
                            height: 3
                            radius: 1.5
                            color: look.accent
                        }
                        Text {
                            id: segText
                            anchors.centerIn: parent
                            text: seg.modelData.label
                            color: seg.on ? look.text : look.sub
                            font.family: look.sans
                            font.pixelSize: root.narrow ? look.uiSize : look.uiSize - 1
                            font.weight: seg.on ? Font.DemiBold : Font.Normal
                        }
                        MouseArea {
                            id: segArea
                            anchors.centerIn: parent
                            width: parent.width
                            height: Math.max(parent.height, 44)
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: Capture.history.filter = seg.modelData.value
                        }
                    }
                }
            }
        }

        Row {
            anchors.right: parent.right
            anchors.rightMargin: root.singlePane ? 10 : 14
            y: (look.headerHeight - height) / 2
            spacing: 6
            Field {
                id: search
                anchors.verticalCenter: parent.verticalCenter
                width: root.singlePane ? Math.max(100, Math.min(180, root.width - 170)) : (root.narrow ? 170 : 220)
                icon: "search"
                placeholder: "Search"
                clearable: true
                onEdited: Capture.history.query = value
                Component.onCompleted: setValue(Capture.history.query)
            }
            Btn {
                anchors.verticalCenter: parent.verticalCenter
                icon: "gear"
                iconSize: 18
                flat: true
                touch: root.narrow || look.touch
                width: root.narrow || look.touch ? 44 : look.controlHeight + 4
                onClicked: Capture.openSettings("history")
            }
        }
    }

    GridView {
        id: grid
        visible: !root.showFullDetail
        anchors.top: header.bottom
        anchors.left: parent.left
        anchors.bottom: activity.top
        width: parent.width - (detailPane.visible && !root.singlePane ? detailPane.width : 0)
        clip: true
        leftMargin: root.singlePane ? 10 : 14
        rightMargin: root.singlePane ? 10 : 14
        topMargin: 12
        bottomMargin: 14
        readonly property int padX: leftMargin + rightMargin
        readonly property int columns: root.singlePane ? (width >= 320 ? 2 : 1) : Math.max(1, Math.floor((width - padX) / 214))
        cellWidth: Math.floor((width - padX) / columns)
        cellHeight: Math.round(cellWidth * 0.625) + 58
        model: Capture.history
        boundsBehavior: Flickable.StopAtBounds
        keyNavigationEnabled: true
        currentIndex: Capture.history.indexOf(root.selected)
        onCurrentIndexChanged: {
            if (currentIndex >= 0 && activeFocus)
                root.selected = Capture.history.idAt(currentIndex)
        }

        delegate: Item {
            id: cell
            required property int index
            required property string entryId
            required property string kind
            required property string name
            required property string thumb
            required property string path
            required property string text
            required property string timeText
            required property string sizeText
            required property string url
            readonly property bool chosen: root.selected === entryId
            width: grid.cellWidth
            height: grid.cellHeight

            Item {
                id: card
                x: 6
                y: 6
                width: parent.width - 12
                height: parent.height - 12

                Drag.active: dragArea.dragging
                Drag.dragType: Drag.Automatic
                Drag.supportedActions: Qt.CopyAction
                Drag.mimeData: cell.kind === "text" ? { "text/plain": cell.text } : { "text/uri-list": "file://" + encodeURI(cell.path) + "\r\n" }
                Drag.imageSource: cell.thumb
                Drag.onDragFinished: dragArea.dragging = false

                Rectangle {
                    id: frame
                    width: parent.width
                    height: Math.round(width * 0.625)
                    radius: look.radius
                    color: look.light ? "#e6e6e9" : "#2f2f32"
                    border.width: cell.chosen ? 3 : 1
                    border.color: cell.chosen ? look.accent : look.cardStroke
                    clip: true

                    Image {
                        id: picture
                        anchors.fill: parent
                        anchors.margins: cell.chosen ? 3 : 1
                        source: cell.thumb
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        cache: true
                        smooth: true
                        sourceSize.width: look.efficient ? 320 : 480
                        visible: status === Image.Ready && cell.kind !== "text"
                    }
                    Text {
                        visible: cell.kind === "text"
                        anchors.fill: parent
                        anchors.margins: 12
                        text: cell.text
                        color: look.text
                        font.family: look.sans
                        font.pixelSize: 11
                        wrapMode: Text.Wrap
                        elide: Text.ElideRight
                        lineHeight: 1.1
                    }
                    Glyph {
                        visible: cell.kind !== "text" && picture.status !== Image.Ready
                        anchors.centerIn: parent
                        name: cell.kind === "video" ? "play" : "photo"
                        width: 30
                        height: 30
                        tint: look.faint
                    }
                    Rectangle {
                        visible: cell.kind === "video" && picture.status === Image.Ready
                        anchors.centerIn: parent
                        width: 38
                        height: 38
                        radius: 19
                        color: Qt.rgba(0, 0, 0, 0.45)
                        Glyph {
                            anchors.centerIn: parent
                            anchors.horizontalCenterOffset: 1
                            name: "play"
                            width: 18
                            height: 18
                            tint: "#ffffff"
                        }
                    }
                    Rectangle {
                        visible: cell.url !== ""
                        anchors.right: parent.right
                        anchors.top: parent.top
                        anchors.margins: 7
                        width: 22
                        height: 22
                        radius: 11
                        color: Qt.rgba(0, 0, 0, 0.5)
                        Glyph {
                            anchors.centerIn: parent
                            name: "link"
                            width: 13
                            height: 13
                            tint: "#ffffff"
                        }
                    }
                }

                Text {
                    anchors.top: frame.bottom
                    anchors.topMargin: 6
                    width: parent.width
                    text: cell.name
                    color: look.text
                    font.family: look.sans
                    font.pixelSize: 12
                    font.weight: Font.Medium
                    elide: Text.ElideMiddle
                    horizontalAlignment: look.mac ? Text.AlignHCenter : Text.AlignLeft
                }
                Text {
                    anchors.top: frame.bottom
                    anchors.topMargin: 22
                    width: parent.width
                    text: cell.timeText + "  ·  " + cell.sizeText
                    color: look.sub
                    font.family: look.sans
                    font.pixelSize: 11
                    elide: Text.ElideRight
                    horizontalAlignment: look.mac ? Text.AlignHCenter : Text.AlignLeft
                }
            }

            MouseArea {
                id: dragArea
                property point start
                property bool dragging: false
                anchors.fill: card
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                cursorShape: Qt.PointingHandCursor
                onPressed: mouse => {
                    start = Qt.point(mouse.x, mouse.y)
                    root.selected = cell.entryId
                    grid.currentIndex = cell.index
                    grid.forceActiveFocus()
                    if (mouse.button === Qt.RightButton) {
                        const p = mapToItem(root, mouse.x, mouse.y)
                        root.entryMenu(cell.entryId, p.x, p.y)
                    }
                }
                onPositionChanged: mouse => {
                    if (pressed && !dragging && !root.singlePane && (mouse.buttons & Qt.LeftButton) && Math.abs(mouse.x - start.x) + Math.abs(mouse.y - start.y) > 10) {
                        if (cell.kind !== "text" || cell.text !== "")
                            dragging = true
                    }
                }
                onClicked: mouse => {
                    if (mouse.button === Qt.LeftButton && root.singlePane) {
                        root.selected = cell.entryId
                        grid.currentIndex = cell.index
                        root.detailOpen = true
                    }
                }
                onDoubleClicked: mouse => {
                    if (mouse.button === Qt.LeftButton && !root.singlePane)
                        Capture.openEntry(cell.entryId)
                }
            }
        }

        Rectangle {
            parent: grid
            visible: grid.contentHeight > grid.height
            anchors.right: parent.right
            anchors.rightMargin: 3
            y: grid.visibleArea.yPosition * grid.height + 4
            width: 5
            height: Math.max(30, grid.visibleArea.heightRatio * grid.height - 8)
            radius: 2.5
            color: look.faint
            opacity: grid.moving ? 0.8 : 0.35
        }
    }

    Column {
        visible: grid.count === 0
        anchors.centerIn: grid
        spacing: 8
        Glyph {
            anchors.horizontalCenter: parent.horizontalCenter
            name: Capture.history.query !== "" ? "search" : "history"
            width: 44
            height: 44
            tint: look.faint
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: Capture.history.query !== "" ? "No Results" : Capture.history.filter === "all" ? "No Captures Yet" : "Nothing Here Yet"
            color: look.text
            font.family: look.sans
            font.pixelSize: 17
            font.weight: Font.DemiBold
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            width: Math.min(320, grid.width - 40)
            horizontalAlignment: Text.AlignHCenter
            text: Capture.history.query !== "" ? "Try another word, an app name or part of a link." : "Screenshots, recordings and copied text show up here. Press Print or Meta+Shift+S to capture."
            color: look.sub
            font.family: look.sans
            font.pixelSize: 12
            wrapMode: Text.Wrap
        }
    }

    Rectangle {
        id: detailPane
        visible: root.hasDetail && (!root.singlePane || root.detailOpen)
        property real swipeOffset: 0
        x: root.singlePane ? swipeOffset : parent.width - width
        y: root.singlePane ? 0 : header.height
        width: root.singlePane ? parent.width : (root.narrow ? Math.min(300, Math.round(parent.width * 0.42)) : 352)
        height: activity.y - y
        z: root.singlePane ? 5 : 1
        color: look.mac ? look.sidebar : look.header

        Behavior on swipeOffset {
            enabled: !backDrag.active
            NumberAnimation { duration: look.efficient || look.reduceMotion ? 0 : 180; easing.type: Easing.OutCubic }
        }

        Rectangle {
            visible: !root.singlePane
            width: 1
            height: parent.height
            color: look.line
        }

        Rectangle {
            id: detailBar
            visible: root.singlePane
            width: parent.width
            height: visible ? 54 : 0
            color: look.header
            z: 2

            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: look.line
            }

            Rectangle {
                id: backButton
                x: 8
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(76, backRow.implicitWidth + 20)
                height: 44
                radius: look.controlRadius + 2
                color: backArea.pressed ? look.pressed : backArea.containsMouse ? look.hover : "transparent"

                Row {
                    id: backRow
                    anchors.centerIn: parent
                    spacing: 4
                    Glyph {
                        anchors.verticalCenter: parent.verticalCenter
                        name: "chevron"
                        rotation: 90
                        width: 14
                        height: 14
                        tint: look.accentText
                    }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Back"
                        color: look.accentText
                        font.family: look.sans
                        font.pixelSize: 15
                        font.weight: Font.Medium
                    }
                }

                MouseArea {
                    id: backArea
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.detailOpen = false
                }
            }

            Text {
                anchors.left: backButton.right
                anchors.leftMargin: 8
                anchors.right: topMoreButton.left
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                text: root.detail.name || ""
                color: look.text
                font.family: look.sans
                font.pixelSize: 14
                font.weight: Font.DemiBold
                elide: Text.ElideMiddle
                horizontalAlignment: Text.AlignHCenter
            }

            Btn {
                id: topMoreButton
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                icon: "more"
                iconSize: 18
                flat: true
                touch: true
                width: 44
                onClicked: {
                    const p = topMoreButton.mapToItem(root, 0, topMoreButton.height + 4)
                    root.entryMenu(root.selected, p.x, p.y)
                }
            }
        }

        Flickable {
            id: detailFlick
            anchors.top: detailBar.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.leftMargin: root.singlePane ? 0 : 1
            contentHeight: detailColumn.implicitHeight + 32
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            Column {
                id: detailColumn
                x: root.singlePane ? 14 : 18
                y: 16
                width: parent.width - x * 2
                spacing: 14

                Rectangle {
                    width: parent.width
                    height: root.detail.kind === "text" ? Math.min(220, previewText.implicitHeight + 28) : Math.round(width * Math.min(0.9, Math.max(0.45, (root.detail.imageHeight || 10) / Math.max(1, root.detail.imageWidth || 16))))
                    radius: look.radius
                    color: look.light ? "#e6e6e9" : "#2f2f32"
                    border.width: 1
                    border.color: look.cardStroke
                    clip: true
                    Image {
                        id: bigPreview
                        anchors.fill: parent
                        anchors.margins: 1
                        visible: root.detail.kind !== "text"
                        source: root.detail.kind === "image" ? "file://" + encodeURI(root.detail.path || "") : (root.detail.thumb || "")
                        fillMode: Image.PreserveAspectFit
                        asynchronous: true
                        sourceSize.width: look.efficient ? 480 : 640
                        cache: true
                    }
                    Text {
                        id: previewText
                        visible: root.detail.kind === "text"
                        anchors.fill: parent
                        anchors.margins: 14
                        text: root.detail.text || ""
                        color: look.text
                        font.family: look.sans
                        font.pixelSize: 12
                        wrapMode: Text.Wrap
                        elide: Text.ElideRight
                    }
                }

                Column {
                    width: parent.width
                    spacing: 2
                    Text {
                        width: parent.width
                        text: root.detail.name || ""
                        color: look.text
                        font.family: look.sans
                        font.pixelSize: 14
                        font.weight: Font.DemiBold
                        wrapMode: Text.WrapAnywhere
                        maximumLineCount: 3
                        elide: Text.ElideRight
                    }
                    Text {
                        width: parent.width
                        text: root.kindName(root.detail.kind) + "  ·  " + (root.detail.timeText || "")
                        color: look.sub
                        font.family: look.sans
                        font.pixelSize: 12
                    }
                }

                Row {
                    id: actionRow
                    readonly property int count: root.detail.kind === "text" ? 2 : 3
                    readonly property int moreW: moreButton.visible ? moreButton.width + spacing : 0
                    readonly property real cell: Math.floor((width - moreW - (count - 1) * spacing) / count)
                    width: parent.width
                    spacing: 6
                    Btn {
                        width: actionRow.cell
                        touch: root.narrow || look.touch
                        text: "Copy"
                        icon: "copy"
                        onClicked: Capture.copyEntry(root.selected)
                    }
                    Btn {
                        visible: root.detail.kind === "image"
                        width: actionRow.cell
                        touch: root.narrow || look.touch
                        text: "Markup"
                        icon: "markup"
                        onClicked: Capture.markupEntry(root.selected)
                    }
                    Btn {
                        visible: root.detail.kind === "video"
                        width: actionRow.cell
                        touch: root.narrow || look.touch
                        text: "Play"
                        icon: "play"
                        onClicked: Capture.openEntry(root.selected)
                    }
                    Btn {
                        id: uploadButton
                        width: actionRow.cell
                        touch: root.narrow || look.touch
                        text: "Upload"
                        icon: "upload"
                        primary: true
                        onClicked: {
                            const kind = root.detail.kind
                            if (Capture.destinations.accepting(kind).length > 1)
                                menu.open(uploadButton, root.destinationItems(root.selected, kind), 200)
                            else
                                Capture.uploadEntry(root.selected, "")
                        }
                    }
                    Btn {
                        id: moreButton
                        visible: !root.singlePane
                        icon: "more"
                        iconSize: 18
                        touch: root.narrow || look.touch
                        width: root.narrow || look.touch ? 44 : look.controlHeight + 6
                        onClicked: {
                            const p = moreButton.mapToItem(root, 0, moreButton.height + 4)
                            root.entryMenu(root.selected, p.x, p.y)
                        }
                    }
                }

                Column {
                    width: parent.width
                    spacing: 0
                    Repeater {
                        model: {
                            const d = root.detail
                            const rows = []
                            if (d.imageWidth > 0)
                                rows.push({ k: "Dimensions", v: d.imageWidth + " × " + d.imageHeight })
                            rows.push({ k: d.kind === "text" ? "Length" : "Size", v: d.sizeText || "" })
                            if (d.app)
                                rows.push({ k: "App", v: d.app })
                            if (d.windowTitle)
                                rows.push({ k: "Window", v: d.windowTitle })
                            if (d.folder)
                                rows.push({ k: "Folder", v: Capture.prefs.homeShort(d.folder), reveal: true })
                            return rows
                        }
                        Item {
                            required property var modelData
                            width: parent.width
                            height: Math.max(30, valueText.implicitHeight + 12)
                            Text {
                                y: 6
                                width: 82
                                text: parent.modelData.k
                                color: look.sub
                                font.family: look.sans
                                font.pixelSize: 12
                            }
                            Text {
                                id: valueText
                                x: 88
                                y: 6
                                width: parent.width - 88
                                text: parent.modelData.v
                                color: parent.modelData.reveal ? look.accentText : look.text
                                font.family: look.sans
                                font.pixelSize: 12
                                wrapMode: Text.WrapAnywhere
                                maximumLineCount: 3
                                elide: Text.ElideRight
                                MouseArea {
                                    anchors.fill: parent
                                    enabled: parent.parent.modelData.reveal === true
                                    cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                                    onClicked: Capture.revealEntry(root.selected)
                                }
                            }
                            Rectangle {
                                anchors.bottom: parent.bottom
                                width: parent.width
                                height: 1
                                color: look.line
                            }
                        }
                    }
                }

                Text {
                    visible: (root.detail.uploads || []).length > 0
                    text: "Links"
                    color: look.sub
                    font.family: look.sans
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                }
                Repeater {
                    model: root.detail.uploads || []
                    Rectangle {
                        required property var modelData
                        width: detailColumn.width
                        height: linkColumn.implicitHeight + 16
                        radius: look.controlRadius + 2
                        color: look.card
                        border.width: 1
                        border.color: look.cardStroke
                        Column {
                            id: linkColumn
                            x: 10
                            y: 8
                            width: parent.width - 54
                            spacing: 2
                            Text {
                                width: parent.width
                                text: parent.parent.modelData.url
                                color: look.accentText
                                font.family: look.sans
                                font.pixelSize: 12
                                elide: Text.ElideMiddle
                                MouseArea {
                                    anchors.fill: parent
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: Capture.openUrl(parent.text)
                                }
                            }
                            Text {
                                width: parent.width
                                text: parent.parent.modelData.name + "  ·  " + parent.parent.modelData.timeText
                                color: look.sub
                                font.family: look.sans
                                font.pixelSize: 11
                                elide: Text.ElideRight
                            }
                        }
                        Btn {
                            anchors.right: parent.right
                            anchors.rightMargin: 6
                            anchors.verticalCenter: parent.verticalCenter
                            icon: "copy"
                            flat: true
                            touch: root.narrow
                            width: root.narrow ? 44 : 32
                            onClicked: Capture.copyLink(parent.modelData.url)
                        }
                    }
                }
            }
        }

        DragHandler {
            id: backDrag
            target: null
            enabled: root.singlePane && root.detailOpen
            yAxis.enabled: false
            property bool fromEdge: false
            onActiveChanged: {
                if (active) {
                    fromEdge = centroid.pressPosition.x <= 48
                } else {
                    if (fromEdge && detailPane.swipeOffset >= Math.min(96, detailPane.width * 0.28))
                        root.detailOpen = false
                    detailPane.swipeOffset = 0
                    fromEdge = false
                }
            }
            onActiveTranslationChanged: {
                if (active && fromEdge)
                    detailPane.swipeOffset = Math.max(0, activeTranslation.x)
            }
        }
    }

    Rectangle {
        id: activity
        anchors.bottom: parent.bottom
        width: parent.width
        height: root.uploadJobs.length > 0 ? 44 : 0
        visible: height > 0
        color: look.header
        Behavior on height { NumberAnimation { duration: look.efficient || look.reduceMotion ? 0 : 160 } }
        Rectangle {
            width: parent.width
            height: 1
            color: look.line
        }
        Row {
            x: 16
            anchors.verticalCenter: parent.verticalCenter
            spacing: 12
            Glyph {
                name: "upload"
                width: 18
                height: 18
                anchors.verticalCenter: parent.verticalCenter
                tint: look.accent
            }
            Text {
                anchors.verticalCenter: parent.verticalCenter
                text: root.uploadJobs.length === 1 ? "Uploading " + root.uploadJobs[0].name + " to " + root.uploadJobs[0].destinationName : "Uploading " + root.uploadJobs.length + " files"
                color: look.text
                font.family: look.sans
                font.pixelSize: 12
                width: Math.max(80, Math.min(implicitWidth, root.width - (root.singlePane ? 150 : 260)))
                elide: Text.ElideMiddle
            }
            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: root.singlePane ? 80 : 160
                height: 5
                radius: 2.5
                color: look.line
                Rectangle {
                    height: parent.height
                    radius: 2.5
                    color: look.accent
                    width: parent.width * Math.max(0.03, root.uploadJobs.length > 0 ? root.uploadJobs[0].progress : 0)
                    Behavior on width { NumberAnimation { duration: look.efficient || look.reduceMotion ? 0 : 200 } }
                }
            }
        }
    }

    Rectangle {
        visible: root.flashText !== ""
        z: 10
        anchors.horizontalCenter: root.showFullDetail ? root.horizontalCenter : grid.horizontalCenter
        anchors.bottom: activity.top
        anchors.bottomMargin: 18
        width: flashLabel.implicitWidth + 32
        height: 32
        radius: 16
        color: look.light ? Qt.rgba(0.12, 0.12, 0.13, 0.9) : Qt.rgba(0.95, 0.95, 0.96, 0.92)
        Text {
            id: flashLabel
            anchors.centerIn: parent
            text: root.flashText
            color: look.light ? "#ffffff" : "#000000"
            font.family: look.sans
            font.pixelSize: 13
            font.weight: Font.Medium
        }
    }

    Popup {
        id: menu
        anchors.fill: parent
        z: 20
    }
}
