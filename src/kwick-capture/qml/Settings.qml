import QtQuick
import KwickCapture

Rectangle {
    id: root
    property string page: "general"
    property int rev: 0
    property bool drawer: false
    property var shortcuts: []
    property bool shortcutsLoaded: false
    property var tests: ({})
    property string keyNote: ""
    property string bannerText: ""
    property bool bannerError: false
    readonly property bool narrow: width < 720
    readonly property var pages: [
        { id: "general", title: "General", icon: "gear", tint: "#8e8e93" },
        { id: "after", title: "After Capture", icon: "bolt", tint: "#ff9f0a" },
        { id: "workflows", title: "Workflows", icon: "play", tint: "#30b158" },
        { id: "destinations", title: "Destinations", icon: "cloud", tint: "#0a84ff" },
        { id: "shortcuts", title: "Shortcuts", icon: "keyboard", tint: "#8e8e93" },
        { id: "history", title: "History", icon: "history", tint: "#bf5af2" }
    ]
    readonly property var modes: [
        { value: "selection", label: "Selection" },
        { value: "window", label: "Window" },
        { value: "screen", label: "Entire Screen" },
        { value: "last", label: "Last Selection" },
        { value: "text", label: "Text in a Selection" },
        { value: "recordSelection", label: "Record a Selection" },
        { value: "recordScreen", label: "Record the Screen" }
    ]

    Look { id: look }

    color: look.window
    focus: true

    function pageTitle(id) {
        for (let i = 0; i < pages.length; ++i) {
            if (pages[i].id === id)
                return pages[i].title
        }
        return ""
    }
    function show(text, error) {
        bannerText = text
        bannerError = error
        bannerTimer.restart()
    }
    function kindOfMode(mode) {
        return mode === "recordSelection" || mode === "recordScreen" ? "video" : mode === "text" ? "text" : "image"
    }
    function modeLabel(mode) {
        for (let i = 0; i < modes.length; ++i) {
            if (modes[i].value === mode)
                return modes[i].label
        }
        return mode
    }
    function actionTitle(type, id) {
        const list = Capture.prefs.catalog(type)
        for (let i = 0; i < list.length; ++i) {
            if (list[i].id === id)
                return list[i].title
        }
        return id
    }
    function destinationOptions(kind, withDefault) {
        rev
        const out = []
        if (withDefault) {
            const fallback = Capture.destinations.defaultFor(kind)
            const name = fallback !== "" ? Capture.destinations.get(fallback).name : "none set"
            out.push({ value: "", label: "Default (" + name + ")" })
        }
        const list = Capture.destinations.accepting(kind)
        for (let i = 0; i < list.length; ++i)
            out.push({ value: list[i].id, label: list[i].name })
        return out
    }
    function chordText(list) {
        if (!list || list.length === 0)
            return "None"
        return list.join(", ").replace(/Meta/g, look.mac ? "⌘" : look.win ? "Win" : "Super")
    }

    onPageChanged: {
        drawer = false
        flick.contentY = 0
        if (page === "shortcuts" && !shortcutsLoaded)
            Capture.loadShortcuts()
    }
    property string demo: ""
    Component.onCompleted: {
        if (page === "shortcuts")
            Capture.loadShortcuts()
        if (demo.indexOf("sheet/") === 0) {
            const list = Capture.destinations.list
            const found = list.filter(d => d.type === demo.substring(6))
            sheet.open(demo.substring(6), found.length ? found[0] : null)
        } else if (demo === "workflow") {
            flowSheet.open(Capture.prefs.workflows[0])
        } else if (demo === "keys") {
            recorder.open("capture.area", "Capture an Area")
            recorder.chord = "Meta+Shift"
        }
    }

    Connections {
        target: Capture.prefs
        function onChanged() { root.rev++ }
        function onWorkflowsChanged() { root.rev++ }
    }
    Connections {
        target: Capture.destinations
        function onChanged() { root.rev++ }
    }
    Connections {
        target: Capture.history
        function onCountChanged() { root.rev++ }
    }
    Connections {
        target: Capture
        function onMessage(text, error) { root.show(text, error) }
        function onDestinationTested(id, ok, detail) {
            const t = Object.assign({}, root.tests)
            t[id] = { busy: false, ok: ok, detail: detail }
            root.tests = t
        }
        function onShortcutsLoaded(actions) {
            root.shortcuts = actions
            root.shortcutsLoaded = true
        }
        function onShortcutResult(action, ok, detail) {
            if (ok) {
                recorder.close()
                root.keyNote = ""
            } else {
                recorder.fail(detail)
            }
        }
        function onFileChosen(purpose, path) {
            if (purpose === "sxcu-path")
                return
            sheet.fileChosen(purpose, path)
        }
    }

    Timer {
        id: bannerTimer
        interval: 6000
        onTriggered: root.bannerText = ""
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_W && (event.modifiers & Qt.ControlModifier)) {
            Capture.closeWindow(root.Window.window)
            event.accepted = true
        }
    }

    Rectangle {
        id: sidebar
        visible: !root.narrow || root.drawer
        z: root.narrow ? 20 : 1
        width: look.sidebarWidth
        height: parent.height
        color: look.sidebar

        Rectangle {
            anchors.right: parent.right
            width: 1
            height: parent.height
            color: look.line
            visible: !look.win
        }

        Column {
            x: look.mac ? 10 : 8
            y: look.mac ? 18 : 14
            width: parent.width - 2 * x
            spacing: look.win ? 4 : 2

            Item {
                width: parent.width
                height: look.win ? 44 : 40
                Row {
                    x: look.mac ? 8 : 10
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 9
                    Image {
                        width: 26
                        height: 26
                        source: "qrc:/qt/qml/KwickCapture/kwick-capture.svg"
                        sourceSize: Qt.size(52, 52)
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Capture"
                        color: look.text
                        font.family: look.sans
                        font.pixelSize: look.win ? 15 : 14
                        font.weight: Font.DemiBold
                    }
                }
            }

            Repeater {
                model: root.pages
                Rectangle {
                    id: nav
                    required property var modelData
                    readonly property bool on: root.page === modelData.id
                    width: parent.width
                    height: root.narrow || look.touch ? 44 : (look.win ? 40 : look.gnu ? 42 : 34)
                    radius: look.mac ? 7 : look.win ? 5 : 8
                    color: on ? look.sideSelected : navArea.containsMouse ? look.hover : "transparent"

                    Rectangle {
                        visible: look.win && nav.on
                        x: 0
                        anchors.verticalCenter: parent.verticalCenter
                        width: 3
                        height: 16
                        radius: 1.5
                        color: look.accent
                    }
                    Rectangle {
                        id: navBadge
                        x: look.win ? 14 : 8
                        anchors.verticalCenter: parent.verticalCenter
                        width: 22
                        height: 22
                        radius: look.mac ? 6 : 11
                        color: look.mac ? nav.modelData.tint : "transparent"
                        Glyph {
                            anchors.centerIn: parent
                            name: nav.modelData.icon
                            width: look.mac ? 15 : 18
                            height: look.mac ? 15 : 18
                            tint: look.mac ? "#ffffff" : look.text
                        }
                    }
                    Text {
                        x: navBadge.x + navBadge.width + (look.mac ? 9 : 12)
                        anchors.verticalCenter: parent.verticalCenter
                        text: nav.modelData.title
                        color: look.text
                        font.family: look.sans
                        font.pixelSize: look.uiSize
                        font.weight: nav.on && !look.mac ? Font.DemiBold : Font.Normal
                    }
                    MouseArea {
                        id: navArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.page = nav.modelData.id
                    }
                }
            }
        }
    }

    Rectangle {
        visible: root.narrow && root.drawer
        anchors.fill: parent
        z: 19
        color: look.shade
        MouseArea {
            anchors.fill: parent
            onClicked: root.drawer = false
        }
    }

    Item {
        id: main
        x: root.narrow ? 0 : sidebar.width
        width: parent.width - x
        height: parent.height

        Rectangle {
            id: header
            width: parent.width
            height: look.headerHeight + (look.win ? 12 : 0)
            color: look.mac ? look.content : look.window
            z: 2
            Rectangle {
                visible: !look.win
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: look.line
            }
            Btn {
                id: drawerButton
                visible: root.narrow
                x: 10
                anchors.verticalCenter: parent.verticalCenter
                icon: "gear"
                flat: true
                touch: true
                width: 44
                onClicked: root.drawer = !root.drawer
            }
            Text {
                x: root.narrow ? drawerButton.x + drawerButton.width + 8 : (look.win ? 30 : 24)
                anchors.verticalCenter: parent.verticalCenter
                anchors.verticalCenterOffset: look.win ? 4 : 0
                text: root.pageTitle(root.page)
                color: look.text
                font.family: look.sans
                font.pixelSize: look.win ? 26 : look.gnu ? 16 : 17
                font.weight: look.win ? Font.DemiBold : Font.Bold
            }
        }

        Rectangle {
            anchors.top: header.bottom
            width: parent.width
            anchors.bottom: parent.bottom
            color: look.content
        }

        Flickable {
            id: flick
            anchors.top: header.bottom
            anchors.bottom: parent.bottom
            width: parent.width
            contentHeight: pageLoader.height + 56
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            Loader {
                id: pageLoader
                readonly property int pad: root.narrow ? 14 : (look.win ? 30 : 24)
                x: Math.max(pad, (flick.width - 760) / 2)
                y: root.narrow ? 14 : 22
                width: Math.min(760, flick.width - 2 * pad)
                sourceComponent: root.page === "after" ? afterPage : root.page === "workflows" ? workflowsPage : root.page === "destinations" ? destinationsPage : root.page === "shortcuts" ? shortcutsPage : root.page === "history" ? historyPage : generalPage
            }
        }

        Rectangle {
            visible: flick.contentHeight > flick.height
            anchors.right: parent.right
            anchors.rightMargin: 3
            y: flick.y + flick.visibleArea.yPosition * flick.height + 4
            width: 5
            height: Math.max(30, flick.visibleArea.heightRatio * flick.height - 8)
            radius: 2.5
            color: look.faint
            opacity: flick.moving ? 0.8 : 0.3
        }
    }

    Component {
        id: generalPage
        Column {
            spacing: 24
            Section {
                title: "Saving"
                SettingRow {
                    title: "Save screenshots to"
                    subtitle: { root.rev; return Capture.saveTo === "clipboard" ? "Screenshots are only copied. History keeps a private copy." : Capture.saveTo === "desktop" ? "~/Desktop" : Capture.prefs.homeShort(Capture.prefs.imageFolder) }
                    Choice {
                        width: 190
                        menu: popup
                        options: [{ value: "pictures", label: "Screenshots Folder" }, { value: "desktop", label: "Desktop" }, { value: "clipboard", label: "Clipboard Only" }]
                        current: Capture.saveTo
                        onPicked: value => Capture.saveTo = value
                    }
                }
                SettingRow {
                    title: "Screenshots folder"
                    subtitle: { root.rev; return Capture.prefs.homeShort(Capture.prefs.imageFolder) }
                    Btn { text: "Choose…"; onClicked: Capture.chooseFolder("image") }
                }
                SettingRow {
                    title: "Screen recordings folder"
                    subtitle: { root.rev; return Capture.prefs.homeShort(Capture.prefs.videoFolder) }
                    last: true
                    Btn { text: "Choose…"; onClicked: Capture.chooseFolder("video") }
                }
            }
            Section {
                title: "File Names"
                note: "Use / to make folders, for example {year}/{month}/Screenshot {time}. {app} and {title} come from the window that was in front."
                Repeater {
                    model: [{ kind: "image", title: "Screenshots" }, { kind: "video", title: "Screen recordings", last: true }]
                    SettingRow {
                        id: nameRow
                        required property var modelData
                        title: modelData.title
                        stacked: true
                        last: modelData.last === true
                        Column {
                            width: parent.width
                            spacing: 8
                            Field {
                                id: patternField
                                width: parent.width
                                mono: true
                                placeholder: nameRow.modelData.kind === "video" ? "Screen Recording {date} at {time}" : "Screenshot {date} at {time}"
                                Component.onCompleted: setValue(nameRow.modelData.kind === "video" ? Capture.prefs.videoPattern : Capture.prefs.imagePattern)
                                onEdited: {
                                    if (nameRow.modelData.kind === "video")
                                        Capture.prefs.videoPattern = value
                                    else
                                        Capture.prefs.imagePattern = value
                                }
                            }
                            Text {
                                width: parent.width
                                text: { root.rev; return "Example: " + Capture.prefs.preview(patternField.value === "" ? patternField.placeholder : patternField.value, nameRow.modelData.kind) }
                                color: look.sub
                                font.family: look.sans
                                font.pixelSize: look.small
                                elide: Text.ElideMiddle
                            }
                            Flow {
                                width: parent.width
                                spacing: 6
                                Repeater {
                                    model: ["{date}", "{time}", "{app}", "{title}", "{counter}", "{type}", "{year}", "{month}", "{day}", "{width}", "{height}", "{random}"]
                                    Rectangle {
                                        required property string modelData
                                        width: chip.implicitWidth + (look.touch ? 22 : 16)
                                        height: look.touch ? 34 : 24
                                        radius: height / 2
                                        color: chipArea.containsMouse ? look.pressed : look.hover
                                        Text {
                                            id: chip
                                            anchors.centerIn: parent
                                            text: parent.modelData
                                            color: look.text
                                            font.family: look.mono
                                            font.pixelSize: look.touch ? 12 : 11
                                        }
                                        MouseArea {
                                            id: chipArea
                                            anchors.centerIn: parent
                                            width: parent.width
                                            height: Math.max(parent.height, 44)
                                            hoverEnabled: true
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: patternField.insert(parent.modelData)
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Section {
                title: "System Tray"
                SettingRow {
                    title: "Show Capture in the system tray"
                    subtitle: "Recent captures, uploads, workflows and history, one click away. Capture then stays running."
                    last: true
                    Switch {
                        checked: { root.rev; return Capture.prefs.tray }
                        onToggled: on => Capture.setTray(on)
                    }
                }
            }
            Section {
                title: "Uploads"
                SettingRow {
                    title: "Copy the link when an upload finishes"
                    last: true
                    Switch {
                        checked: { root.rev; return Capture.prefs.copyLink }
                        onToggled: on => Capture.prefs.copyLink = on
                    }
                }
            }
        }
    }

    Component {
        id: afterPage
        Column {
            spacing: 24
            Repeater {
                model: [{ type: "image", title: "Screenshots" }, { type: "video", title: "Screen Recordings" }, { type: "text", title: "Copied Text" }]
                Section {
                    id: typeSection
                    required property var modelData
                    title: modelData.title
                    note: modelData.type === "image" ? "Where screenshots are saved is set in General." : modelData.type === "text" ? "Text comes from Copy Text and from screenshots with “Copy the text in it”." : ""
                    Repeater {
                        model: Capture.prefs.catalog(typeSection.modelData.type)
                        Column {
                            id: actionBlock
                            required property var modelData
                            required property int index
                            readonly property string type: typeSection.modelData.type
                            readonly property bool on: { root.rev; return Capture.prefs.actions(type).indexOf(modelData.id) >= 0 }
                            readonly property bool lastOne: index === Capture.prefs.catalog(type).length - 1
                            width: parent.width
                            SettingRow {
                                title: actionBlock.modelData.title
                                subtitle: actionBlock.modelData.detail
                                icon: actionBlock.modelData.icon
                                last: actionBlock.lastOne && !(actionBlock.on && (actionBlock.modelData.id === "command" || actionBlock.modelData.id === "upload"))
                                Switch {
                                    checked: actionBlock.on
                                    onToggled: on => Capture.prefs.setAction(actionBlock.type, actionBlock.modelData.id, on)
                                }
                            }
                            SettingRow {
                                visible: actionBlock.on && actionBlock.modelData.id === "upload"
                                height: visible ? implicitHeight : 0
                                title: "Upload to"
                                subtitle: { root.rev; return Capture.destinations.accepting(actionBlock.type).length === 0 ? "Add a destination first." : "" }
                                last: actionBlock.lastOne
                                Choice {
                                    width: 230
                                    menu: popup
                                    options: root.destinationOptions(actionBlock.type, true)
                                    current: { root.rev; return Capture.prefs.destination(actionBlock.type) }
                                    onPicked: value => Capture.prefs.setDestination(actionBlock.type, value)
                                }
                            }
                            SettingRow {
                                visible: actionBlock.on && actionBlock.modelData.id === "command"
                                height: visible ? implicitHeight : 0
                                title: "Command"
                                subtitle: actionBlock.type === "text" ? "Runs with /bin/sh. {text} is the text, which is also on standard input." : "Runs with /bin/sh. {path}, {folder} and {name} describe the file."
                                stacked: true
                                last: actionBlock.lastOne
                                Field {
                                    width: parent.width
                                    mono: true
                                    placeholder: actionBlock.type === "text" ? "notify-send \"Copied\" {text}" : "optipng {path}"
                                    Component.onCompleted: setValue(Capture.prefs.command(actionBlock.type))
                                    onEdited: Capture.prefs.setCommand(actionBlock.type, value)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Component {
        id: workflowsPage
        Column {
            spacing: 24
            Section {
                title: "Workflows"
                note: "A workflow is a capture with its own actions. Run one from the tray menu, or give it a key in Keyboard settings with the command kwick-capture --workflow followed by its id."
                Repeater {
                    model: { root.rev; return Capture.prefs.workflows }
                    SettingRow {
                        id: flowRow
                        required property var modelData
                        required property int index
                        title: modelData.name
                        subtitle: {
                            const kind = root.kindOfMode(modelData.mode)
                            const acts = (modelData.actions || []).map(a => root.actionTitle(kind, a))
                            return root.modeLabel(modelData.mode) + "  →  " + (acts.length ? acts.join(", ") : "nothing") + "\nkwick-capture --workflow " + modelData.id
                        }
                        icon: "play"
                        iconTint: "#30b158"
                        last: index === Capture.prefs.workflows.length - 1
                        Row {
                            spacing: 6
                            Btn { text: "Run"; onClicked: Capture.runWorkflow(flowRow.modelData.id) }
                            Btn { text: "Edit"; onClicked: flowSheet.open(flowRow.modelData) }
                        }
                    }
                }
                SettingRow {
                    visible: { root.rev; return Capture.prefs.workflows.length === 0 }
                    height: visible ? implicitHeight : 0
                    title: "No workflows yet"
                    last: true
                }
            }
            Btn {
                text: "New Workflow"
                icon: "plus"
                primary: true
                onClicked: flowSheet.open({ name: "", mode: "selection", actions: ["upload"], destination: "", command: "" })
            }
        }
    }

    Component {
        id: destinationsPage
        Column {
            spacing: 24
            Rectangle {
                visible: Capture.keyringMemory
                width: parent.width
                height: keyringText.implicitHeight + 20
                radius: look.radius
                color: look.light ? "#fff4ce" : "#433519"
                Text {
                    id: keyringText
                    x: 14
                    y: 10
                    width: parent.width - 28
                    text: "No keyring is available, so passwords and keys are kept only until Capture quits. They are never written to a settings file."
                    color: look.text
                    font.family: look.sans
                    font.pixelSize: look.small
                    wrapMode: Text.Wrap
                }
            }
            Section {
                title: "Upload Destinations"
                note: "Passwords, keys and custom uploader definitions are stored in your keyring, never in plain settings files."
                Repeater {
                    model: { root.rev; return Capture.destinations.list }
                    SettingRow {
                        id: destRow
                        required property var modelData
                        required property int index
                        readonly property var test: root.tests[modelData.id]
                        title: modelData.name
                        subtitle: {
                            const bits = [modelData.typeName]
                            if (modelData.summary)
                                bits.push(modelData.summary)
                            const names = { image: "screenshots", video: "recordings", text: "text", url: "short links" }
                            const d = (modelData.defaultFor || []).map(k => names[k] || k)
                            let line = bits.join("  ·  ")
                            if (d.length)
                                line += "\nDefault for " + d.join(", ")
                            if (test && test.busy)
                                line += "\nTesting…"
                            else if (test)
                                line += (test.ok ? "\nTest upload worked: " : "\nTest failed: ") + test.detail
                            return line
                        }
                        icon: modelData.type === "custom" ? "link" : "cloud"
                        iconTint: test && !test.busy ? (test.ok ? look.good : look.bad) : look.accent
                        last: index === Capture.destinations.list.length - 1
                        Row {
                            spacing: 6
                            Btn {
                                text: "Test"
                                busy: destRow.test !== undefined && destRow.test.busy === true
                                onClicked: {
                                    const t = Object.assign({}, root.tests)
                                    t[destRow.modelData.id] = { busy: true }
                                    root.tests = t
                                    Capture.testDestination(destRow.modelData.id)
                                }
                            }
                            Btn { text: "Edit"; onClicked: sheet.open(destRow.modelData.type, destRow.modelData) }
                        }
                    }
                }
                SettingRow {
                    visible: { root.rev; return Capture.destinations.list.length === 0 }
                    height: visible ? implicitHeight : 0
                    title: "No destinations yet"
                    subtitle: "Add one to upload captures and copy their links."
                    last: true
                }
            }
            Flow {
                width: parent.width
                spacing: 8
                Btn {
                    id: addButton
                    text: "Add Destination"
                    icon: "plus"
                    primary: true
                    onClicked: {
                        const items = []
                        const types = Capture.destinations.types
                        for (let i = 0; i < types.length; ++i) {
                            const t = types[i]
                            items.push({ text: t.name, icon: t.type === "sxcu" ? "plus" : t.type.indexOf("preset:") === 0 ? "link" : "cloud", act: function () {
                                if (t.type === "sxcu")
                                    Capture.importSxcu()
                                else if (t.type.indexOf("preset:") === 0)
                                    Capture.destinations.addPreset(t.type.substring(7))
                                else
                                    sheet.open(t.type, null)
                            } })
                        }
                        popup.open(addButton, items, 260)
                    }
                }
                Btn {
                    text: "Import .sxcu…"
                    onClicked: Capture.importSxcu()
                }
            }
            Section {
                title: "Defaults"
                SettingRow {
                    title: "Screenshots"
                    Choice {
                        width: 220
                        menu: popup
                        placeholder: "None"
                        options: root.destinationOptions("image", false)
                        current: { root.rev; return Capture.destinations.defaults.image }
                        onPicked: value => Capture.destinations.setDefault("image", value)
                    }
                }
                SettingRow {
                    title: "Screen recordings"
                    Choice {
                        width: 220
                        menu: popup
                        placeholder: "None"
                        options: root.destinationOptions("video", false)
                        current: { root.rev; return Capture.destinations.defaults.video }
                        onPicked: value => Capture.destinations.setDefault("video", value)
                    }
                }
                SettingRow {
                    title: "Text"
                    Choice {
                        width: 220
                        menu: popup
                        placeholder: "None"
                        options: root.destinationOptions("text", false)
                        current: { root.rev; return Capture.destinations.defaults.text }
                        onPicked: value => Capture.destinations.setDefault("text", value)
                    }
                }
                SettingRow {
                    title: "Link shortener"
                    subtitle: "Any custom uploader of the URL shortener type, or the Link Shortener preset."
                    Choice {
                        width: 220
                        menu: popup
                        options: [{ value: "", label: "None" }].concat(root.destinationOptions("url", false))
                        current: { root.rev; return Capture.destinations.defaults.url }
                        onPicked: value => Capture.destinations.setDefault("url", value)
                    }
                }
                SettingRow {
                    title: "Shorten links after uploading"
                    last: true
                    Switch {
                        enabled: { root.rev; return Capture.destinations.defaults.url !== "" }
                        checked: { root.rev; return Capture.destinations.shorten }
                        onToggled: on => Capture.destinations.shorten = on
                    }
                }
            }
        }
    }

    Component {
        id: shortcutsPage
        Column {
            spacing: 24
            Section {
                title: "Keyboard Shortcuts"
                note: "These work everywhere on this desktop. Click a shortcut to change it, then press the new keys."
                Repeater {
                    model: root.shortcuts
                    SettingRow {
                        id: keyRow
                        required property var modelData
                        required property int index
                        title: modelData.title
                        subtitle: modelData.subtitle || ""
                        last: index === root.shortcuts.length - 1
                        Row {
                            spacing: 6
                            Btn {
                                text: root.chordText(keyRow.modelData.chords)
                                onClicked: recorder.open(keyRow.modelData.id, keyRow.modelData.title)
                            }
                            Btn {
                                visible: keyRow.modelData.custom === true
                                text: "Reset"
                                flat: true
                                onClicked: Capture.resetShortcut(keyRow.modelData.id)
                            }
                        }
                    }
                }
                SettingRow {
                    visible: root.shortcuts.length === 0
                    height: visible ? implicitHeight : 0
                    title: root.shortcutsLoaded ? "Shortcuts are not available" : "Loading…"
                    subtitle: root.shortcutsLoaded ? "kwick-keys could not be run on this system." : ""
                    last: true
                }
            }
        }
    }

    Component {
        id: historyPage
        Column {
            spacing: 24
            Section {
                title: "History"
                SettingRow {
                    title: "Keep a history of captures"
                    subtitle: "Screenshots, recordings and copied text, with previews and upload links."
                    Switch {
                        checked: { root.rev; return Capture.prefs.historyEnabled }
                        onToggled: on => Capture.prefs.historyEnabled = on
                    }
                }
                SettingRow {
                    title: "Keep captures for"
                    Choice {
                        width: 170
                        menu: popup
                        options: [{ value: 7, label: "1 Week" }, { value: 30, label: "30 Days" }, { value: 90, label: "90 Days" }, { value: 365, label: "1 Year" }, { value: 0, label: "Forever" }]
                        current: { root.rev; return Capture.prefs.keepDays }
                        onPicked: value => {
                            Capture.prefs.keepDays = value
                            Capture.pruneHistory()
                        }
                    }
                }
                SettingRow {
                    title: "Use at most"
                    Choice {
                        width: 170
                        menu: popup
                        options: [{ value: 0.5, label: "500 MB" }, { value: 1, label: "1 GB" }, { value: 2, label: "2 GB" }, { value: 5, label: "5 GB" }, { value: 10, label: "10 GB" }, { value: 0, label: "No Limit" }]
                        current: { root.rev; return Capture.prefs.keepGB }
                        onPicked: value => {
                            Capture.prefs.keepGB = value
                            Capture.pruneHistory()
                        }
                    }
                }
                SettingRow {
                    title: "Delete the files of expired captures"
                    subtitle: "When off, only the history entry and its preview go away and your saved files stay. Captures copied to the clipboard only are always removed."
                    last: true
                    Switch {
                        checked: { root.rev; return Capture.prefs.deleteFiles }
                        onToggled: on => Capture.prefs.deleteFiles = on
                    }
                }
            }
            Section {
                SettingRow {
                    id: statsRow
                    title: { root.rev; return Capture.history.total === 1 ? "1 capture" : Capture.history.total + " captures" }
                    subtitle: { root.rev; return Capture.formatBytes(Capture.history.totalBytes) + " in files" }
                    last: true
                    Row {
                        spacing: 6
                        Btn { text: "Open History"; onClicked: Capture.openHistory() }
                        Btn {
                            id: clearButton
                            text: "Clear…"
                            destructive: true
                            onClicked: popup.open(clearButton, [
                                { text: "Clear History, Keep Files", act: function () { Capture.history.clear(false) } },
                                { text: "Clear History and Move Files to Trash", destructive: true, act: function () { Capture.history.clear(true) } }
                            ], 300)
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        visible: root.bannerText !== ""
        z: 30
        anchors.horizontalCenter: main.horizontalCenter
        anchors.horizontalCenterOffset: root.narrow ? 0 : sidebar.width / 2
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 18
        width: Math.min(main.width - 40, bannerLabel.implicitWidth + 36)
        height: bannerLabel.implicitHeight + 18
        radius: look.radius
        color: root.bannerError ? look.bad : (look.light ? Qt.rgba(0.12, 0.12, 0.13, 0.92) : Qt.rgba(0.95, 0.95, 0.96, 0.94))
        Text {
            id: bannerLabel
            anchors.centerIn: parent
            width: Math.min(implicitWidth, main.width - 76)
            text: root.bannerText
            color: root.bannerError || look.light ? "#ffffff" : "#000000"
            font.family: look.sans
            font.pixelSize: look.small + 1
            wrapMode: Text.Wrap
        }
        MouseArea {
            anchors.fill: parent
            onClicked: root.bannerText = ""
        }
    }

    DestinationSheet {
        id: sheet
        anchors.fill: parent
        z: 40
        menu: popup
        onSaved: (id, test) => {
            if (test) {
                const t = Object.assign({}, root.tests)
                t[id] = { busy: true }
                root.tests = t
                Capture.testDestination(id)
            }
        }
    }

    WorkflowSheet {
        id: flowSheet
        anchors.fill: parent
        z: 40
        menu: popup
        modes: root.modes
    }

    KeyRecorder {
        id: recorder
        anchors.fill: parent
        z: 45
    }

    Popup {
        id: popup
        anchors.fill: parent
        z: 50
    }
}
