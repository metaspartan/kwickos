import QtQuick
import QtQuick.Window

Item {
    id: view
    required property var theme
    property real zoom: 1
    property real crispZoom: 1
    readonly property bool animated: ql.kind === "animation"
    readonly property bool vector: ql.kind === "svg"
    readonly property real dpr: Screen.devicePixelRatio > 0 ? Screen.devicePixelRatio : 1
    readonly property Item shown: animated ? moving : still

    clip: true

    onZoomChanged: crispTimer.restart()

    Timer {
        id: crispTimer
        interval: 160
        onTriggered: view.crispZoom = view.zoom
    }

    Flickable {
        id: flick
        anchors.fill: parent
        contentWidth: Math.max(width, view.shown.paintedWidth * view.zoom)
        contentHeight: Math.max(height, view.shown.paintedHeight * view.zoom)
        interactive: view.zoom > 1
        boundsBehavior: Flickable.StopAtBounds

        AnimatedImage {
            id: moving
            visible: view.animated
            width: flick.width * view.zoom
            height: flick.height * view.zoom
            source: view.animated ? ql.imageSource : ""
            fillMode: Image.PreserveAspectFit
            autoTransform: true
            asynchronous: true
            cache: false
            smooth: true
            mipmap: true
            playing: view.animated
        }

        Image {
            id: still
            visible: !view.animated
            width: flick.width * view.zoom
            height: flick.height * view.zoom
            source: view.animated ? "" : ql.imageSource
            fillMode: Image.PreserveAspectFit
            autoTransform: true
            asynchronous: true
            cache: false
            smooth: true
            mipmap: !view.vector
            sourceSize: view.vector ? Qt.size(Math.ceil(flick.width * view.dpr), Math.ceil(flick.height * view.dpr))
                                    : Qt.size(Math.min(ql.imageSize.width > 0 ? ql.imageSize.width : 4096, 4096), Math.min(ql.imageSize.height > 0 ? ql.imageSize.height : 4096, 4096))
        }

        Image {
            id: crisp
            visible: view.vector && view.crispZoom > 1 && status === Image.Ready
            width: still.width
            height: still.height
            source: view.vector && view.crispZoom > 1 ? ql.imageSource : ""
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            cache: false
            smooth: true
            sourceSize: Qt.size(Math.min(16384, Math.ceil(flick.width * view.crispZoom * view.dpr)), Math.min(16384, Math.ceil(flick.height * view.crispZoom * view.dpr)))
        }
    }

    Text {
        anchors.centerIn: parent
        visible: view.shown.status === Image.Error
        text: "This image can't be previewed"
        color: view.theme.secondary
        font.family: view.theme.sans
        font.pixelSize: 14
    }

    Text {
        anchors.centerIn: parent
        visible: view.shown.status === Image.Loading && ql.kind === "raw"
        text: "Developing…"
        color: view.theme.secondary
        font.family: view.theme.sans
        font.pixelSize: 14
    }

    WheelHandler {
        acceptedModifiers: Qt.ControlModifier
        onWheel: event => view.zoom = Math.max(1, Math.min(view.vector ? 32 : 8, view.zoom * (event.angleDelta.y > 0 ? 1.15 : 1 / 1.15)))
    }

    PinchHandler {
        target: null
        onScaleChanged: delta => view.zoom = Math.max(1, Math.min(view.vector ? 32 : 8, view.zoom * delta))
    }

    TapHandler {
        acceptedButtons: Qt.LeftButton
        onDoubleTapped: view.zoom = view.zoom > 1 ? 1 : (view.vector ? 4 : 2)
    }

    Shortcut { sequences: ["+", "=", "Ctrl++", "Ctrl+="]; onActivated: view.zoom = Math.min(view.vector ? 32 : 8, view.zoom * 1.25) }
    Shortcut { sequences: ["-", "Ctrl+-"]; onActivated: view.zoom = Math.max(1, view.zoom / 1.25) }
    Shortcut { sequences: ["0", "Ctrl+0"]; onActivated: view.zoom = 1 }

    Connections {
        target: ql
        function onCurrentChanged() {
            view.zoom = 1
            view.crispZoom = 1
        }
    }
}
