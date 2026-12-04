import QtQuick

Item {
    id: pr

    property Flickable view: null
    property bool refreshing: false
    property color accent: "#0a84ff"
    property color surface: "#2c2c2e"
    property color borderColor: Qt.rgba(1, 1, 1, 0.14)
    property real triggerDistance: 64
    property bool armed: false

    readonly property real pull: view && view.contentY < 0 ? Math.min(triggerDistance * 1.4, -view.contentY) : 0
    readonly property real progress: Math.max(0, Math.min(1, pull / Math.max(1, triggerDistance)))

    signal triggered()

    anchors.horizontalCenter: parent ? parent.horizontalCenter : undefined
    y: refreshing ? 10 : Math.min(14, pull * 0.45 - height)
    width: 34
    height: 34
    z: 8
    visible: enabled && (pull > 6 || refreshing)
    opacity: refreshing ? 1 : Math.min(1, progress * 1.35)

    Connections {
        target: pr.view
        enabled: pr.enabled
        function onContentYChanged() {
            if (pr.view && pr.view.dragging && pr.pull >= pr.triggerDistance)
                pr.armed = true
        }
        function onDraggingChanged() {
            if (!pr.view)
                return
            if (!pr.view.dragging) {
                if (pr.armed && !pr.refreshing) {
                    pr.armed = false
                    pr.triggered()
                } else {
                    pr.armed = false
                }
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: pr.surface
        border.width: 1
        border.color: pr.borderColor

        Canvas {
            id: ring
            anchors.centerIn: parent
            width: 18
            height: 18
            property real p: pr.refreshing ? 0.72 : pr.progress
            property color ink: pr.accent
            onPChanged: requestPaint()
            onInkChanged: requestPaint()
            RotationAnimation on rotation {
                from: 0
                to: 360
                duration: 750
                loops: Animation.Infinite
                running: pr.visible && pr.refreshing && Qt.application.state === Qt.ApplicationActive
            }
            onPaint: {
                var ctx = getContext("2d")
                ctx.reset()
                ctx.lineWidth = 2.2
                ctx.lineCap = "round"
                ctx.strokeStyle = String(ink)
                ctx.beginPath()
                ctx.arc(width / 2, height / 2, width / 2 - 2, -Math.PI / 2, -Math.PI / 2 + Math.PI * 2 * Math.max(0.12, p))
                ctx.stroke()
            }
        }
    }
}
