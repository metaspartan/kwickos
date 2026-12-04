import QtQuick
import QtQuick.Effects

Item {
    id: arr
    property var box
    readonly property var rects: box ? box.layoutRects() : []
    readonly property real margin: width < 460 ? 18 : 30
    readonly property var bounds: {
        var b = { x: 0, y: 0, w: 1, h: 1 }
        if (!rects.length)
            return b
        var x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9
        rects.forEach(function (r) {
            x0 = Math.min(x0, r.x); y0 = Math.min(y0, r.y)
            x1 = Math.max(x1, r.x + r.w); y1 = Math.max(y1, r.y + r.h)
        })
        return { x: x0, y: y0, w: Math.max(1, x1 - x0), h: Math.max(1, y1 - y0) }
    }
    readonly property real fit: Math.max(0.01, Math.min((width - 2 * margin) / bounds.w, (height - 2 * margin) / bounds.h, rects.length === 1 ? (width * 0.5) / bounds.w : 1))
    readonly property real ox: (width - bounds.w * fit) / 2 - bounds.x * fit
    readonly property real oy: (height - bounds.h * fit) / 2 - bounds.y * fit
    readonly property bool efficient: typeof Platform !== "undefined" && Platform.efficient === true
    readonly property bool movable: rects.length > 1

    Repeater {
        model: arr.rects
        delegate: Item {
            id: d
            required property var modelData
            readonly property bool mirror: modelData.mirrorOf !== ""
            readonly property bool chosen: arr.box.sel !== null && arr.box.sel.name === modelData.name
            property real dx: 0
            property real dy: 0
            property bool dragging: false
            x: Math.round(arr.ox + modelData.x * arr.fit + dx + (mirror ? 7 : 0))
            y: Math.round(arr.oy + modelData.y * arr.fit + dy + (mirror ? 7 : 0))
            width: Math.max(18, Math.round(modelData.w * arr.fit))
            height: Math.max(12, Math.round(modelData.h * arr.fit))
            z: dragging ? 10 : mirror ? 0 : chosen ? 2 : 1

            Rectangle {
                id: shade
                anchors.fill: parent
                anchors.topMargin: 2
                anchors.bottomMargin: -2
                radius: 5
                color: Theme.light ? "#26000000" : "#66000000"
            }

            Rectangle {
                anchors.fill: parent
                radius: 5
                gradient: Gradient {
                    GradientStop { position: 0; color: Theme.light ? "#b9c3d9" : "#4a5068" }
                    GradientStop { position: 1; color: Theme.light ? "#7d88a6" : "#23263a" }
                }
                visible: wall.status !== Image.Ready
            }

            Image {
                id: wall
                anchors.fill: parent
                visible: arr.efficient && status === Image.Ready
                asynchronous: true
                cache: true
                fillMode: Image.PreserveAspectCrop
                sourceSize.width: arr.efficient ? 320 : 480
                source: arr.box.wallpaper !== "" ? "file://" + arr.box.wallpaper : ""
            }

            Rectangle {
                id: clipShape
                anchors.fill: parent
                radius: 5
                visible: false
                layer.enabled: !arr.efficient
            }

            MultiEffect {
                anchors.fill: parent
                source: wall
                visible: !arr.efficient && wall.status === Image.Ready
                maskEnabled: true
                maskSource: clipShape
                maskThresholdMin: 0.5
                maskSpreadAtMin: 1.0
                saturation: d.mirror ? -0.4 : 0
                brightness: d.mirror ? -0.15 : 0
            }

            Rectangle {
                visible: d.modelData.main && !d.mirror
                readonly property bool atBottom: Sys.layout === "windows"
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: d.chosen ? 3 : atBottom ? 0 : 1
                anchors.rightMargin: d.chosen ? 3 : atBottom ? 0 : 1
                y: atBottom ? parent.height - height - (d.chosen ? 3 : 0) : (d.chosen ? 3 : 1)
                height: Math.max(5, Math.round(d.height * (atBottom ? 0.075 : 0.05)))
                topLeftRadius: atBottom ? 0 : 4
                topRightRadius: atBottom ? 0 : 4
                bottomLeftRadius: atBottom ? 5 : 0
                bottomRightRadius: atBottom ? 5 : 0
                color: Sys.layout === "macos" ? "#e6ffffff" : Sys.layout === "windows" ? "#d9202020" : "#e61a1b26"
            }

            Rectangle {
                anchors.fill: parent
                radius: 5
                color: "transparent"
                border.width: 1
                border.color: Theme.light ? "#40000000" : "#33ffffff"
            }

            Rectangle {
                anchors.fill: parent
                radius: 5
                color: "transparent"
                border.width: 3
                border.color: Theme.accent
                visible: d.chosen && !d.mirror
            }

            Rectangle {
                anchors.centerIn: parent
                visible: !d.mirror && d.width > 44 && d.height > 26
                width: Math.min(parent.width - 10, nameText.implicitWidth + 14)
                height: nameText.implicitHeight + 6
                radius: height / 2
                color: "#80000000"
                Text {
                    id: nameText
                    anchors.centerIn: parent
                    width: Math.min(implicitWidth, parent.width - 12)
                    text: d.modelData.label
                    color: "#ffffff"
                    elide: Text.ElideRight
                    font.family: Theme.sans
                    font.pixelSize: 11
                    font.weight: Font.Medium
                }
            }

            MouseArea {
                anchors.fill: parent
                enabled: !d.mirror
                preventStealing: true
                hoverEnabled: true
                cursorShape: arr.movable ? (d.dragging ? Qt.ClosedHandCursor : Qt.OpenHandCursor) : Qt.PointingHandCursor
                property point origin
                onPressed: (m) => {
                    origin = mapToItem(arr, m.x, m.y)
                    arr.box.selectedName = d.modelData.name
                }
                onPositionChanged: (m) => {
                    if (!pressed || !arr.movable)
                        return
                    var p = mapToItem(arr, m.x, m.y)
                    var mx = p.x - origin.x, my = p.y - origin.y
                    if (!d.dragging && Math.abs(mx) + Math.abs(my) < 5)
                        return
                    d.dragging = true
                    d.dx = mx
                    d.dy = my
                }
                onReleased: {
                    if (!d.dragging)
                        return
                    var nx = d.modelData.x + d.dx / arr.fit, ny = d.modelData.y + d.dy / arr.fit
                    d.dragging = false
                    if (!arr.box.dropAt(d.modelData.name, nx, ny, arr.fit)) {
                        d.dx = 0
                        d.dy = 0
                    }
                }
                onCanceled: { d.dragging = false; d.dx = 0; d.dy = 0 }
            }
        }
    }
}
