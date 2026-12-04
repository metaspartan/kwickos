import QtQuick

Item {
    id: swipe

    property real span: parent ? Math.max(1, parent.width) : 1
    property real edgeWidth: 28
    property real threshold: 0.30
    property real fastVelocity: 0.45
    property bool efficient: false
    property bool reduceMotion: false
    property real offset: 0
    property bool settling: false

    readonly property real progress: Math.max(0, Math.min(1, offset / Math.max(1, span)))
    readonly property bool active: handler.active || settling

    property real lastX: 0
    property real lastTime: 0
    property real velocity: 0

    signal triggered()

    anchors.left: parent ? parent.left : undefined
    anchors.top: parent ? parent.top : undefined
    anchors.bottom: parent ? parent.bottom : undefined
    width: edgeWidth
    z: 10

    onVisibleChanged: {
        if (!visible) {
            finishAnim.stop()
            cancelAnim.stop()
            settling = false
            offset = 0
            velocity = 0
        }
    }

    NumberAnimation {
        id: finishAnim
        target: swipe
        property: "offset"
        to: swipe.span
        duration: Touch.navMs(swipe.efficient, swipe.reduceMotion)
        easing.type: Easing.OutCubic
        onFinished: {
            swipe.settling = false
            swipe.offset = 0
            swipe.velocity = 0
            swipe.triggered()
        }
    }

    NumberAnimation {
        id: cancelAnim
        target: swipe
        property: "offset"
        to: 0
        duration: Touch.navMs(swipe.efficient, swipe.reduceMotion)
        easing.type: Easing.OutCubic
        onFinished: {
            swipe.settling = false
            swipe.velocity = 0
        }
    }

    DragHandler {
        id: handler
        target: null
        enabled: swipe.visible && !swipe.settling
        yAxis.enabled: false
        xAxis.minimum: 0
        dragThreshold: 8

        onActiveChanged: {
            if (active) {
                finishAnim.stop()
                cancelAnim.stop()
                swipe.lastX = Math.max(0, translation.x)
                swipe.lastTime = Date.now()
                swipe.velocity = 0
                swipe.offset = Math.min(swipe.span, swipe.lastX)
            } else if (!swipe.settling) {
                var commit = swipe.offset > swipe.span * swipe.threshold || (swipe.offset > 24 && swipe.velocity > swipe.fastVelocity)
                if (commit) {
                    if (swipe.reduceMotion) {
                        swipe.offset = 0
                        swipe.velocity = 0
                        swipe.triggered()
                    } else {
                        swipe.settling = true
                        finishAnim.to = swipe.span
                        finishAnim.restart()
                    }
                } else if (swipe.offset > 0) {
                    if (swipe.reduceMotion) {
                        swipe.offset = 0
                        swipe.velocity = 0
                    } else {
                        swipe.settling = true
                        cancelAnim.restart()
                    }
                }
            }
        }

        onTranslationChanged: {
            if (!active)
                return
            var cur = Math.max(0, Math.min(swipe.span, translation.x))
            var now = Date.now()
            var dt = now - swipe.lastTime
            if (dt > 0) {
                var inst = (cur - swipe.lastX) / dt
                swipe.velocity = swipe.velocity * 0.4 + inst * 0.6
                swipe.lastX = cur
                swipe.lastTime = now
            }
            swipe.offset = cur
        }
    }
}
