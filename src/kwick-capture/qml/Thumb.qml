import QtQuick
import KwickCapture

Item {
    id: root
    property int edge: 0
    readonly property int pad: 22
    readonly property size fit: {
        const s = Capture.thumbSize
        const maxW = 216
        const maxH = 150
        if (s.width <= 0 || s.height <= 0)
            return Qt.size(maxW, 135)
        const k = Math.min(maxW / s.width, maxH / s.height, 1)
        return Qt.size(Math.max(56, Math.round(s.width * k)), Math.max(40, Math.round(s.height * k)))
    }
    property real swipe: 0
    property bool leaving: false

    Palette { id: pal }

    readonly property bool hovering: area.containsMouse || closeArea.containsMouse || shareArea.containsMouse || uploadArea.containsMouse || stripHover.hovered
    readonly property bool showStrip: hovering && Capture.recentShots.length > 0 && !area.dragging

    function syncMask() {
        const rects = [Qt.rect(root.width - card.width - root.pad - root.edge - 12, card.y - 12, card.width + 24, card.height + 24)]
        if (showStrip)
            rects.push(Qt.rect(strip.x - 6, strip.y - 6, strip.width + 12, strip.height + 14))
        Capture.setMask(root.Window.window, rects)
    }
    onWidthChanged: syncMask()
    onHeightChanged: syncMask()
    onShowStripChanged: syncMask()
    onHoveringChanged: Capture.thumbHold(hovering)
    Component.onCompleted: syncMask()

    Item {
        id: strip
        visible: root.showStrip
        height: 46
        width: stripRow.width
        x: Math.round(root.width - width - root.pad - root.edge)
        y: card.y - height - 12
        onXChanged: root.syncMask()
        onYChanged: root.syncMask()
        onWidthChanged: root.syncMask()

        HoverHandler {
            id: stripHover
        }

        Row {
            id: stripRow
            spacing: 6
            Repeater {
                model: Capture.recentShots
                Item {
                    id: mini
                    required property var modelData
                    width: Math.round(46 * Math.max(0.75, Math.min(1.8, (modelData.imageWidth || 16) / Math.max(1, modelData.imageHeight || 10))))
                    height: 46
                    Rectangle {
                        anchors.fill: parent
                        anchors.margins: -2
                        radius: 8
                        color: "transparent"
                        border.width: 2
                        border.color: Qt.rgba(0, 0, 0, 0.12)
                    }
                    Image {
                        anchors.fill: parent
                        source: mini.modelData.thumb
                        fillMode: Image.PreserveAspectCrop
                        sourceSize: Qt.size(160, 100)
                        smooth: true
                        asynchronous: true
                        cache: true
                    }
                    Rectangle {
                        anchors.fill: parent
                        radius: 6
                        color: miniArea.containsMouse ? Qt.rgba(1, 1, 1, 0.12) : "transparent"
                        border.width: 1
                        border.color: miniArea.containsMouse ? pal.accent : Qt.rgba(1, 1, 1, 0.3)
                    }
                    MouseArea {
                        id: miniArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            Capture.copyEntry(mini.modelData.entryId)
                            root.copied = mini.modelData.entryId
                            copiedTimer.restart()
                        }
                        onDoubleClicked: Capture.openEntry(mini.modelData.entryId)
                    }
                    Rectangle {
                        visible: root.copied === mini.modelData.entryId
                        anchors.centerIn: parent
                        width: 22
                        height: 22
                        radius: 11
                        color: pal.accent
                        Glyph {
                            anchors.centerIn: parent
                            name: "check"
                            width: 13
                            height: 13
                            tint: "#ffffff"
                        }
                    }
                }
            }
            Rectangle {
                width: 46
                height: 46
                radius: 8
                color: historyArea.pressed ? pal.pressed : pal.dark ? "#3a3a3c" : "#ffffff"
                border.width: 1
                border.color: pal.border
                Glyph {
                    anchors.centerIn: parent
                    name: "history"
                    width: 20
                    height: 20
                    tint: pal.label
                }
                MouseArea {
                    id: historyArea
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: {
                        Capture.thumbDismiss()
                        Capture.openHistory()
                    }
                }
            }
        }
    }

    property string copied: ""
    Timer {
        id: copiedTimer
        interval: 1200
        onTriggered: root.copied = ""
    }

    Item {
        id: card
        width: root.fit.width
        height: root.fit.height
        x: root.width - width - root.pad - root.edge + root.swipe
        y: root.height - height - root.pad - root.edge
        opacity: 1 - Math.max(0, root.swipe) / 220
        onYChanged: root.syncMask()
        onWidthChanged: root.syncMask()
        onHeightChanged: root.syncMask()
        Behavior on x { enabled: !area.pressed; NumberAnimation { duration: pal.efficient || pal.reduceMotion ? 0 : 180; easing.type: Easing.OutCubic } }

        Drag.active: area.dragging
        Drag.dragType: Drag.Automatic
        Drag.supportedActions: Qt.CopyAction
        Drag.mimeData: { "text/uri-list": "file://" + encodeURI(Capture.thumbPath) + "\r\n" }
        Drag.imageSource: Capture.thumbSource
        Drag.onDragFinished: dropAction => {
            area.dragging = false
            if (dropAction !== Qt.IgnoreAction)
                Capture.thumbDismiss()
        }

        Repeater {
            model: pal.efficient ? 0 : 6
            Rectangle {
                required property int index
                readonly property real spread: (index + 1) * 2.5
                x: -spread
                y: -spread + 4 + index
                width: card.width + 2 * spread
                height: card.height + 2 * spread
                radius: 7 + spread
                color: "transparent"
                border.width: 2.5
                border.color: Qt.rgba(0, 0, 0, 0.09 * (1 - index / 6))
            }
        }

        Image {
            anchors.fill: parent
            visible: !Capture.thumbVideo
            source: Capture.thumbSource
            sourceSize: Qt.size(root.fit.width * 2, root.fit.height * 2)
            asynchronous: true
            smooth: true
            mipmap: !pal.efficient
            cache: false
        }

        Rectangle {
            anchors.fill: parent
            visible: Capture.thumbVideo
            radius: 7
            gradient: Gradient {
                GradientStop { position: 0; color: "#3a3d46" }
                GradientStop { position: 1; color: "#1c1d22" }
            }
            Column {
                anchors.centerIn: parent
                spacing: 8
                Rectangle {
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: 44
                    height: 44
                    radius: 22
                    color: Qt.rgba(1, 1, 1, 0.16)
                    Canvas {
                        anchors.fill: parent
                        onPaint: {
                            const ctx = getContext("2d")
                            ctx.reset()
                            ctx.fillStyle = "#ffffff"
                            ctx.beginPath()
                            ctx.moveTo(17, 13)
                            ctx.lineTo(32, 22)
                            ctx.lineTo(17, 31)
                            ctx.closePath()
                            ctx.fill()
                        }
                    }
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: "Screen Recording"
                    color: "#ffffff"
                    font.family: pal.sans
                    font.pixelSize: 12
                    font.weight: Font.Medium
                }
            }
        }

        Rectangle {
            anchors.fill: parent
            radius: 7
            color: "transparent"
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.22)
        }

        Rectangle {
            id: closer
            visible: area.containsMouse || closeArea.containsMouse
            x: -9
            y: -9
            width: 22
            height: 22
            radius: 11
            color: pal.dark ? "#3a3a3c" : "#ffffff"
            border.width: 1
            border.color: pal.border
            Glyph {
                anchors.centerIn: parent
                name: "close"
                width: 10
                height: 10
                tint: pal.label
            }
            MouseArea {
                id: closeArea
                anchors.fill: parent
                anchors.margins: -4
                hoverEnabled: true
                onClicked: Capture.thumbDismiss()
            }
        }

        Rectangle {
            id: uploader
            visible: area.containsMouse || closeArea.containsMouse || shareArea.containsMouse || uploadArea.containsMouse
            x: card.width - width - 38
            y: card.height - height - 6
            width: 26
            height: 26
            radius: 13
            color: uploadArea.pressed ? pal.pressed : pal.dark ? "#3a3a3c" : "#ffffff"
            border.width: 1
            border.color: pal.border
            Glyph {
                anchors.centerIn: parent
                name: "upload"
                width: 15
                height: 15
                tint: pal.label
            }
            MouseArea {
                id: uploadArea
                anchors.fill: parent
                anchors.margins: -3
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: Capture.thumbUpload()
            }
        }

        Rectangle {
            id: sharer
            visible: area.containsMouse || closeArea.containsMouse || shareArea.containsMouse || uploadArea.containsMouse
            x: card.width - width - 6
            y: card.height - height - 6
            width: 26
            height: 26
            radius: 13
            color: shareArea.pressed ? Qt.darker(pal.accent, 1.15) : pal.accent
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, 0.35)
            Glyph {
                anchors.centerIn: parent
                anchors.verticalCenterOffset: -1
                name: "share"
                width: 14
                height: 14
                tint: "#ffffff"
            }
            MouseArea {
                id: shareArea
                anchors.fill: parent
                anchors.margins: -3
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: Capture.thumbShare()
            }
        }
    }

    MouseArea {
        id: area
        property point start
        property bool swiping: false
        property bool dragging: false
        property bool moved: false
        x: card.x - root.swipe
        y: card.y
        width: card.width
        height: card.height
        z: -1
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onPressed: mouse => {
            start = Qt.point(mouse.x, mouse.y)
            swiping = false
            moved = false
        }
        onPositionChanged: mouse => {
            if (!pressed || dragging)
                return
            const dx = mouse.x - start.x
            const dy = mouse.y - start.y
            if (!swiping && !moved && Math.abs(dx) + Math.abs(dy) > 8) {
                moved = true
                if (dx > 0 && Math.abs(dy) < dx * 0.7)
                    swiping = true
                else
                    dragging = true
            }
            if (swiping)
                root.swipe = Math.max(-12, dx)
        }
        onReleased: {
            if (swiping) {
                swiping = false
                if (root.swipe > 60) {
                    root.swipe = 320
                    Capture.thumbDismiss()
                } else {
                    root.swipe = 0
                }
            } else if (!moved) {
                Capture.thumbOpen()
            }
        }
    }
}
