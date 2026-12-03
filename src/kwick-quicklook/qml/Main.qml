import QtQuick
import KwickQuickLook

Rectangle {
    id: root

    readonly property bool dark: ql.dark
    readonly property color accent: ql.accent
    readonly property color ink: dark ? "#ffffff" : "#000000"
    readonly property color label: Qt.rgba(ink.r, ink.g, ink.b, dark ? 0.92 : 0.86)
    readonly property color secondary: Qt.rgba(ink.r, ink.g, ink.b, dark ? 0.55 : 0.5)
    readonly property color tertiary: Qt.rgba(ink.r, ink.g, ink.b, dark ? 0.3 : 0.28)
    readonly property color hairline: Qt.rgba(ink.r, ink.g, ink.b, dark ? 0.1 : 0.09)
    readonly property color hover: Qt.rgba(ink.r, ink.g, ink.b, dark ? 0.09 : 0.055)
    readonly property color pressed: Qt.rgba(ink.r, ink.g, ink.b, dark ? 0.15 : 0.1)
    readonly property color window: dark ? "#1e1e1e" : "#f5f5f5"
    readonly property color toolbar: dark ? "#2a2a2a" : "#ececec"
    readonly property color card: dark ? "#292929" : "#ffffff"
    readonly property real ratio: Math.max(0.8, Math.min(1.3, ql.radius / 10))
    readonly property real small: Math.round(7 * ratio)
    readonly property int barHeight: 46
    readonly property string sans: "Inter"
    readonly property string mono: "JetBrains Mono"

    function glyph(name, tint) {
        return "image://glyph/" + name + "/" + tint.toString().substring(1)
    }

    property var extraMeta: []
    property bool infoOpen: false
    readonly property var allMeta: ql.meta.concat(extraMeta)

    function preferred() {
        const k = ql.kind
        if (k === "image" || k === "animation" || k === "raw" || k === "svg") {
            let w = ql.imageSize.width > 0 ? ql.imageSize.width : 800
            let h = ql.imageSize.height > 0 ? ql.imageSize.height : 600
            const floor = k === "svg" ? 560 : 240
            const s = Math.max(1, Math.min(w, h) < floor ? floor / Math.min(w, h) : 1)
            return Qt.size(Math.max(420, w * s), h * s + barHeight)
        }
        if (k === "pdf" || k === "comic" || (k === "office" && ql.pdf !== ""))
            return Qt.size(820, ql.pageSize.width > 0 ? 820 * ql.pageSize.height / ql.pageSize.width + barHeight + 40 : 1100)
        if (k === "text" || k === "markdown" || k === "document" || k === "book")
            return Qt.size(880, 680)
        if (k === "model")
            return Qt.size(960, 720)
        if (k === "video")
            return Qt.size(1024, 576 + barHeight)
        if (k === "audio")
            return Qt.size(560, 380)
        if (k === "font")
            return Qt.size(780, 560)
        if (k === "archive" || k === "folder")
            return Qt.size(640, 580)
        return Qt.size(560, 380)
    }

    color: window
    focus: true

    Connections {
        target: ql
        function onCurrentChanged() {
            root.extraMeta = []
            body.choose()
            if (ql.index >= 0) {
                const p = root.preferred()
                ql.fit(p.width, p.height, ql.kind === "image" || ql.kind === "animation" || ql.kind === "video" || ql.kind === "raw" || ql.kind === "svg")
            }
        }
        function onContentChanged() {
            if (ql.index >= 0 && (ql.kind === "office" || ql.kind === "info")) {
                body.choose()
                const p = root.preferred()
                ql.fit(p.width, p.height, false)
            }
        }
    }

    Shortcut { sequences: ["Escape", "Space", "Ctrl+W"]; onActivated: ql.close() }
    Shortcut { sequence: "Left"; onActivated: ql.step(-1, 4) }
    Shortcut { sequence: "Right"; onActivated: ql.step(1, 5) }
    Shortcut { sequence: "Up"; onActivated: ql.step(-1, 2) }
    Shortcut { sequence: "Down"; onActivated: ql.step(1, 3) }
    Shortcut { sequences: ["Return", "Enter", "Ctrl+O"]; onActivated: ql.open() }
    Shortcut { sequences: ["F", "F11"]; onActivated: ql.toggleFullScreen() }
    Shortcut {
        sequence: "Ctrl+C"
        enabled: ql.kind !== "text" && ql.kind !== "markdown" && ql.kind !== "document" && ql.kind !== "book"
        onActivated: {
            ql.copyPath()
            copied.restart()
        }
    }

    Timer {
        id: copied
        interval: 1400
    }

    Rectangle {
        id: bar
        width: parent.width
        height: root.barHeight
        color: root.toolbar

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: root.hairline
        }

        Row {
            id: nav
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2
            visible: ql.count > 1 || ql.kind !== ""
            ToolGlyph { theme: root; icon: "prev"; tip: "Previous"; onClicked: ql.step(-1, 4) }
            ToolGlyph { theme: root; icon: "next"; tip: "Next"; onClicked: ql.step(1, 5) }
        }

        Column {
            anchors.left: nav.right
            anchors.leftMargin: 10
            anchors.right: actions.left
            anchors.rightMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            spacing: 1
            Text {
                width: parent.width
                text: ql.name
                color: root.label
                font.family: root.sans
                font.pixelSize: 13
                font.weight: Font.DemiBold
                elide: Text.ElideMiddle
                renderType: Text.NativeRendering
            }
            Text {
                width: parent.width
                text: copied.running ? "Copied to Clipboard" : (ql.count > 1 ? (ql.index + 1) + " of " + ql.count + "  ·  " : "") + ql.details
                color: copied.running ? root.accent : root.secondary
                font.family: root.sans
                font.pixelSize: 11
                elide: Text.ElideRight
                renderType: Text.NativeRendering
            }
        }

        Row {
            id: actions
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            spacing: 4
            ToolGlyph { theme: root; icon: "info"; tip: "Info (I)"; active: root.infoOpen; onClicked: root.infoOpen = !root.infoOpen }
            ToolGlyph { theme: root; icon: "reveal"; tip: "Show in Files"; onClicked: ql.reveal() }
            ToolGlyph { theme: root; icon: "nearby"; tip: "Send Nearby…"; onClicked: ql.share() }
            ToolGlyph { theme: root; icon: "share"; tip: "Copy"; onClicked: { ql.copyPath(); copied.restart() } }
            ToolGlyph { theme: root; icon: "expand"; tip: "Full Screen"; onClicked: ql.toggleFullScreen() }
            Rectangle {
                id: openButton
                visible: ql.appName !== ""
                anchors.verticalCenter: parent.verticalCenter
                height: 28
                width: openLabel.implicitWidth + 26
                radius: root.small
                color: openArea.pressed ? Qt.darker(root.accent, 1.15) : openArea.containsMouse ? Qt.lighter(root.accent, 1.08) : root.accent
                Text {
                    id: openLabel
                    anchors.centerIn: parent
                    text: bar.width < 760 ? "Open" : "Open with " + ql.appName
                    color: "#ffffff"
                    font.family: root.sans
                    font.pixelSize: 12
                    font.weight: Font.Medium
                    renderType: Text.NativeRendering
                }
                MouseArea {
                    id: openArea
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: ql.open()
                }
            }
        }
    }


    Loader {
        objectName: "body"
        id: body
        anchors.top: bar.bottom
        anchors.left: parent.left
        anchors.right: root.infoOpen ? panel.left : parent.right
        anchors.bottom: parent.bottom
        asynchronous: false
        property string current: ""

        function choose() {
            let file = ""
            let props = { theme: root }
            switch (ql.kind) {
            case "image":
            case "animation":
            case "raw":
            case "svg":
                file = "ImagePreview.qml"
                break
            case "pdf":
            case "comic":
                file = "PdfPreview.qml"
                break
            case "office":
                file = ql.pdf !== "" ? "PdfPreview.qml" : ql.busy ? "PdfPreview.qml" : "InfoPreview.qml"
                break
            case "text":
                file = "TextPreview.qml"
                props.markdown = false
                break
            case "markdown":
            case "document":
            case "book":
                file = "TextPreview.qml"
                props.markdown = true
                break
            case "video":
            case "audio":
                file = "MediaPreview.qml"
                break
            case "archive":
            case "folder":
                file = "ListPreview.qml"
                break
            case "font":
                file = "FontPreview.qml"
                break
            case "model":
                file = "ModelPreview.qml"
                break
            case "":
                break
            default:
                file = "InfoPreview.qml"
            }
            const key = file + (props.markdown === undefined ? "" : String(props.markdown))
            if (key === current)
                return
            current = key
            if (file === "")
                source = ""
            else
                setSource(Qt.resolvedUrl(file), props)
        }
    }

    Shortcut { sequences: ["I", "Ctrl+I"]; onActivated: root.infoOpen = !root.infoOpen }

    Rectangle {
        id: panel
        visible: root.infoOpen
        anchors.top: bar.bottom
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        width: Math.min(300, Math.max(220, root.width * 0.32))
        color: root.toolbar

        Rectangle {
            width: 1
            height: parent.height
            color: root.hairline
        }

        ListView {
            id: metaList
            anchors.fill: parent
            anchors.leftMargin: 1
            topMargin: 14
            bottomMargin: 14
            clip: true
            model: root.allMeta
            boundsBehavior: Flickable.StopAtBounds
            header: Text {
                width: metaList.width
                leftPadding: 16
                bottomPadding: 10
                text: "Info"
                color: root.label
                font.family: root.sans
                font.pixelSize: 13
                font.weight: Font.DemiBold
                renderType: Text.NativeRendering
            }
            delegate: Item {
                required property var modelData
                width: metaList.width
                height: valueText.implicitHeight + 10
                Text {
                    id: labelText
                    x: 16
                    y: 4
                    width: 96
                    text: modelData.label
                    color: root.secondary
                    horizontalAlignment: Text.AlignRight
                    elide: Text.ElideRight
                    font.family: root.sans
                    font.pixelSize: 11
                    renderType: Text.NativeRendering
                }
                Text {
                    id: valueText
                    anchors.left: labelText.right
                    anchors.leftMargin: 10
                    anchors.right: parent.right
                    anchors.rightMargin: 16
                    y: 4
                    text: modelData.value
                    color: root.label
                    wrapMode: Text.Wrap
                    maximumLineCount: 4
                    elide: Text.ElideRight
                    font.family: root.sans
                    font.pixelSize: 11
                    font.features: { "tnum": 1 }
                    renderType: Text.NativeRendering
                }
            }
        }
    }
}
