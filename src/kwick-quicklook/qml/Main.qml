import QtQuick
import QtQuick.Window
import KwickQuickLook

Rectangle {
    id: root

    readonly property bool dark: ql.dark
    readonly property bool efficient: ql.efficient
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
    readonly property bool compact: width < 600
    readonly property bool touch: compact || ql.touchMode
    readonly property int barHeight: touch ? 54 : 46
    readonly property int bottomBarHeight: compact ? 56 : 0
    readonly property string sans: "Inter"
    readonly property string mono: "JetBrains Mono"

    function glyph(name, tint) {
        return "image://glyph/" + name + "/" + tint.toString().substring(1)
    }

    property var extraMeta: []
    property bool infoOpen: false
    readonly property var allMeta: ql.meta.concat(extraMeta)

    function preferred() {
        const aw = Screen.desktopAvailableWidth > 0 ? Screen.desktopAvailableWidth : (Screen.width > 0 ? Screen.width : 1280)
        const ah = Screen.desktopAvailableHeight > 0 ? Screen.desktopAvailableHeight : (Screen.height > 0 ? Screen.height : 800)
        const smallScreen = aw < 720 || ah < 600
        const maxW = smallScreen ? Math.max(300, aw - 16) : Math.round(aw * 0.85)
        const maxH = smallScreen ? Math.max(280, ah - 24) : Math.round(ah * 0.85)
        const minW = Math.min(smallScreen ? 320 : 420, maxW)
        const chromeH = smallScreen ? 110 : barHeight
        let sz
        const k = ql.kind
        if (k === "image" || k === "animation" || k === "raw" || k === "svg") {
            let w = ql.imageSize.width > 0 ? ql.imageSize.width : 800
            let h = ql.imageSize.height > 0 ? ql.imageSize.height : 600
            const floor = k === "svg" ? (smallScreen ? 300 : 560) : 240
            const s = Math.max(1, Math.min(w, h) < floor ? floor / Math.min(w, h) : 1)
            sz = Qt.size(Math.max(minW, w * s), h * s + chromeH)
        } else if (k === "pdf" || k === "comic" || (k === "office" && ql.pdf !== "")) {
            const pw = Math.min(820, maxW)
            sz = Qt.size(pw, ql.pageSize.width > 0 ? pw * ql.pageSize.height / ql.pageSize.width + chromeH + 40 : 1100)
        } else if (k === "text" || k === "markdown" || k === "document" || k === "book") {
            sz = Qt.size(880, 680)
        } else if (k === "model") {
            sz = Qt.size(960, 720)
        } else if (k === "video") {
            sz = Qt.size(1024, 576 + chromeH)
        } else if (k === "audio") {
            sz = Qt.size(560, 380)
        } else if (k === "font") {
            sz = Qt.size(780, 560)
        } else if (k === "archive" || k === "folder") {
            sz = Qt.size(640, 580)
        } else {
            sz = Qt.size(560, 380)
        }
        return Qt.size(Math.min(maxW, Math.max(minW, Math.round(sz.width))), Math.min(maxH, Math.max(260, Math.round(sz.height))))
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
            visible: !root.compact && (ql.count > 1 || ql.kind !== "")
            ToolGlyph { theme: root; icon: "prev"; tip: "Previous"; onClicked: ql.step(-1, 4) }
            ToolGlyph { theme: root; icon: "next"; tip: "Next"; onClicked: ql.step(1, 5) }
        }

        Column {
            anchors.left: nav.visible ? nav.right : parent.left
            anchors.leftMargin: nav.visible ? 10 : 14
            anchors.right: actions.left
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            spacing: 1
            Text {
                width: parent.width
                text: ql.name
                color: root.label
                font.family: root.sans
                font.pixelSize: root.compact ? 14 : 13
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
            spacing: root.compact ? 6 : 4
            ToolGlyph { theme: root; icon: "info"; tip: "Info (I)"; active: root.infoOpen; onClicked: root.infoOpen = !root.infoOpen }
            ToolGlyph { visible: !root.compact; theme: root; icon: "reveal"; tip: "Show in Files"; onClicked: ql.reveal() }
            ToolGlyph { visible: !root.compact; theme: root; icon: "nearby"; tip: "Send Nearby…"; onClicked: ql.share() }
            ToolGlyph { visible: !root.compact; theme: root; icon: "share"; tip: "Copy"; onClicked: { ql.copyPath(); copied.restart() } }
            ToolGlyph { visible: !root.compact; theme: root; icon: "expand"; tip: "Full Screen"; onClicked: ql.toggleFullScreen() }
            Rectangle {
                id: openButton
                visible: ql.appName !== ""
                anchors.verticalCenter: parent.verticalCenter
                height: root.touch ? 44 : 28
                width: Math.max(root.touch ? 64 : 56, openLabel.implicitWidth + (root.touch ? 28 : 26))
                radius: root.touch ? Math.round(root.small + 3) : root.small
                color: openArea.pressed ? Qt.darker(root.accent, 1.15) : openArea.containsMouse ? Qt.lighter(root.accent, 1.08) : root.accent
                Text {
                    id: openLabel
                    anchors.centerIn: parent
                    text: bar.width < 760 ? "Open" : "Open with " + ql.appName
                    color: "#ffffff"
                    font.family: root.sans
                    font.pixelSize: root.touch ? 13 : 12
                    font.weight: Font.Medium
                    renderType: Text.NativeRendering
                }
                MouseArea {
                    id: openArea
                    anchors.centerIn: parent
                    width: parent.width
                    height: Math.max(parent.height, 44)
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: ql.open()
                }
            }
        }
    }

    Item {
        id: stage
        anchors.top: bar.bottom
        anchors.left: parent.left
        anchors.right: root.infoOpen && !root.compact ? panel.left : parent.right
        anchors.bottom: bottomBar.visible ? bottomBar.top : parent.bottom

        Loader {
            objectName: "body"
            id: body
            anchors.fill: parent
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

        DragHandler {
            id: swipeNav
            target: null
            yAxis.enabled: false
            maximumPointCount: 1
            acceptedDevices: PointerDevice.TouchScreen
            enabled: ql.kind !== "model" && !(body.item && body.item.zoom !== undefined && body.item.zoom > 1.05) && !(body.item && body.item.pinching === true) && !root.infoOpen
            property real lastDx: 0
            onActiveTranslationChanged: {
                if (active)
                    lastDx = activeTranslation.x
            }
            onActiveChanged: {
                if (active) {
                    lastDx = 0
                } else {
                    if (lastDx <= -60)
                        ql.step(1, 5)
                    else if (lastDx >= 60)
                        ql.step(-1, 4)
                    lastDx = 0
                }
            }
        }
    }

    Rectangle {
        id: bottomBar
        visible: root.compact
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: root.bottomBarHeight
        color: root.toolbar
        z: 4

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: root.hairline
        }

        Row {
            anchors.centerIn: parent
            spacing: Math.max(4, Math.min(20, Math.floor((bottomBar.width - 24 - 6 * 44) / 5)))
            ToolGlyph { theme: root; touch: true; tipAbove: true; icon: "prev"; tip: "Previous"; enabled: ql.count > 1 || ql.kind !== ""; onClicked: ql.step(-1, 4) }
            ToolGlyph { theme: root; touch: true; tipAbove: true; icon: "next"; tip: "Next"; enabled: ql.count > 1 || ql.kind !== ""; onClicked: ql.step(1, 5) }
            ToolGlyph { theme: root; touch: true; tipAbove: true; icon: "reveal"; tip: "Show in Files"; onClicked: ql.reveal() }
            ToolGlyph { theme: root; touch: true; tipAbove: true; icon: "nearby"; tip: "Send Nearby…"; onClicked: ql.share() }
            ToolGlyph { theme: root; touch: true; tipAbove: true; icon: "share"; tip: "Copy"; onClicked: { ql.copyPath(); copied.restart() } }
            ToolGlyph { theme: root; touch: true; tipAbove: true; icon: "expand"; tip: "Full Screen"; onClicked: ql.toggleFullScreen() }
        }
    }

    Shortcut { sequences: ["I", "Ctrl+I"]; onActivated: root.infoOpen = !root.infoOpen }

    Rectangle {
        visible: root.infoOpen && root.compact
        anchors.top: bar.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: bottomBar.top
        z: 7
        color: Qt.rgba(0, 0, 0, root.dark ? 0.45 : 0.25)
        MouseArea {
            anchors.fill: parent
            onClicked: root.infoOpen = false
        }
    }

    Rectangle {
        id: panel
        visible: root.infoOpen
        anchors.top: bar.bottom
        anchors.right: parent.right
        anchors.bottom: bottomBar.visible ? bottomBar.top : parent.bottom
        width: root.compact ? Math.min(320, root.width) : Math.min(300, Math.max(220, root.width * 0.32))
        z: root.compact ? 8 : 1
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
