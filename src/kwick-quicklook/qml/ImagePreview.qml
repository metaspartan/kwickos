import QtQuick
import QtQuick.Window

Item {
    id: view
    required property var theme
    property real zoom: 1
    property real crispZoom: 1
    readonly property bool pinching: pinch.active
    readonly property bool animated: ql.kind === "animation"
    readonly property bool vector: ql.kind === "svg"
    readonly property real dpr: Screen.devicePixelRatio > 0 ? Screen.devicePixelRatio : 1
    readonly property Item shown: animated ? moving : still
    readonly property real imgRatio: shown.implicitWidth > 0 && shown.implicitHeight > 0 ? shown.implicitWidth / shown.implicitHeight : (flick.width / Math.max(1, flick.height))
    readonly property real fitW: (flick.width / Math.max(1, flick.height)) > imgRatio ? flick.height * imgRatio : flick.width
    readonly property real fitH: (flick.width / Math.max(1, flick.height)) > imgRatio ? flick.height : flick.width / Math.max(0.001, imgRatio)

    clip: true

    onZoomChanged: crispTimer.restart()

    function zoomAt(targetZoom, focalX, focalY) {
        const maxZ = view.vector ? 32 : 8
        const next = Math.max(1, Math.min(maxZ, targetZoom))
        if (Math.abs(next - view.zoom) < 0.0001)
            return
        const oldZoom = view.zoom
        const oldW = view.fitW * oldZoom
        const oldH = view.fitH * oldZoom
        const oldCW = Math.max(flick.width, oldW)
        const oldCH = Math.max(flick.height, oldH)
        const oldImgX = Math.max(0, (oldCW - oldW) / 2)
        const oldImgY = Math.max(0, (oldCH - oldH) / 2)
        const relX = (flick.contentX + focalX - oldImgX) / Math.max(1, oldW)
        const relY = (flick.contentY + focalY - oldImgY) / Math.max(1, oldH)
        view.zoom = next
        const newW = view.fitW * next
        const newH = view.fitH * next
        const newCW = Math.max(flick.width, newW)
        const newCH = Math.max(flick.height, newH)
        const newImgX = Math.max(0, (newCW - newW) / 2)
        const newImgY = Math.max(0, (newCH - newH) / 2)
        flick.contentX = Math.max(0, Math.min(newCW - flick.width, newImgX + relX * newW - focalX))
        flick.contentY = Math.max(0, Math.min(newCH - flick.height, newImgY + relY * newH - focalY))
    }

    Timer {
        id: crispTimer
        interval: 160
        onTriggered: view.crispZoom = view.zoom
    }

    Flickable {
        id: flick
        anchors.fill: parent
        contentWidth: Math.max(width, view.fitW * view.zoom)
        contentHeight: Math.max(height, view.fitH * view.zoom)
        interactive: view.zoom > 1.01 && !pinch.active
        boundsBehavior: Flickable.StopAtBounds

        AnimatedImage {
            id: moving
            visible: view.animated
            x: Math.max(0, (flick.contentWidth - width) / 2)
            y: Math.max(0, (flick.contentHeight - height) / 2)
            width: view.fitW * view.zoom
            height: view.fitH * view.zoom
            source: view.animated ? ql.imageSource : ""
            fillMode: Image.PreserveAspectFit
            autoTransform: true
            asynchronous: true
            cache: false
            smooth: true
            mipmap: !view.theme.efficient
            playing: view.animated && ql.shown && Qt.application.state === Qt.ApplicationActive
        }

        Image {
            id: still
            visible: !view.animated
            x: Math.max(0, (flick.contentWidth - width) / 2)
            y: Math.max(0, (flick.contentHeight - height) / 2)
            width: view.fitW * view.zoom
            height: view.fitH * view.zoom
            source: view.animated ? "" : ql.imageSource
            fillMode: Image.PreserveAspectFit
            autoTransform: true
            asynchronous: true
            cache: false
            smooth: true
            mipmap: !view.vector && !view.theme.efficient
            sourceSize: view.vector ? Qt.size(Math.ceil(flick.width * view.dpr), Math.ceil(flick.height * view.dpr))
                                    : Qt.size(Math.min(ql.imageSize.width > 0 ? ql.imageSize.width : (view.theme.efficient ? 2048 : 4096), view.theme.efficient ? 2048 : 4096), Math.min(ql.imageSize.height > 0 ? ql.imageSize.height : (view.theme.efficient ? 2048 : 4096), view.theme.efficient ? 2048 : 4096))
        }

        Image {
            id: crisp
            visible: view.vector && view.crispZoom > 1 && status === Image.Ready
            x: still.x
            y: still.y
            width: still.width
            height: still.height
            source: view.vector && view.crispZoom > 1 ? ql.imageSource : ""
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            cache: false
            smooth: true
            sourceSize: Qt.size(Math.min(view.theme.efficient ? 4096 : 16384, Math.ceil(view.fitW * view.crispZoom * view.dpr)), Math.min(view.theme.efficient ? 4096 : 16384, Math.ceil(view.fitH * view.crispZoom * view.dpr)))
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
        onWheel: event => view.zoomAt(view.zoom * (event.angleDelta.y > 0 ? 1.15 : 1 / 1.15), event.x, event.y)
    }

    PinchHandler {
        id: pinch
        target: null
        property real startZoom: 1
        onActiveChanged: {
            if (active) {
                startZoom = view.zoom
            } else if (view.zoom < 1.03) {
                view.zoom = 1
                flick.contentX = 0
                flick.contentY = 0
            }
        }
        onActiveScaleChanged: {
            if (active)
                view.zoomAt(startZoom * activeScale, centroid.position.x, centroid.position.y)
        }
    }

    TapHandler {
        acceptedButtons: Qt.LeftButton
        onDoubleTapped: eventPoint => {
            if (view.zoom > 1.01) {
                view.zoom = 1
                flick.contentX = 0
                flick.contentY = 0
            } else {
                view.zoomAt(view.vector ? 4 : 2, eventPoint.position.x, eventPoint.position.y)
            }
        }
    }

    Shortcut { sequences: ["+", "=", "Ctrl++", "Ctrl+="]; onActivated: view.zoomAt(view.zoom * 1.25, flick.width / 2, flick.height / 2) }
    Shortcut { sequences: ["-", "Ctrl+-"]; onActivated: view.zoomAt(view.zoom / 1.25, flick.width / 2, flick.height / 2) }
    Shortcut {
        sequences: ["0", "Ctrl+0"]
        onActivated: {
            view.zoom = 1
            flick.contentX = 0
            flick.contentY = 0
        }
    }

    Connections {
        target: ql
        function onCurrentChanged() {
            view.zoom = 1
            view.crispZoom = 1
            flick.contentX = 0
            flick.contentY = 0
        }
    }
}
