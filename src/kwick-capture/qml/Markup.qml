import QtQuick
import KwickCapture

Rectangle {
    id: root
    property string path
    property bool temporary: false
    property string popup: ""
    property string flashText: ""
    readonly property bool compact: width < 820
    readonly property bool touch: compact || pal.touch
    readonly property int btnSize: touch ? 44 : 40
    readonly property var tools: [
        { id: "select", icon: "select", tip: "Select and Move" },
        { id: "pen", icon: "pen", tip: "Sketch" },
        { id: "highlighter", icon: "highlighter", tip: "Highlight" },
        { id: "line", icon: "line", tip: "Line" },
        { id: "arrow", icon: "arrow", tip: "Arrow" },
        { id: "rect", icon: "rect", tip: "Rectangle" },
        { id: "ellipse", icon: "ellipse", tip: "Oval" },
        { id: "text", icon: "type", tip: "Text" },
        { id: "redact", icon: "redact", tip: "Redact" },
        { id: "crop", icon: "crop", tip: "Crop" }
    ]
    readonly property var swatches: ["#ff3b30", "#ff9500", "#ffcc00", "#34c759", "#0a84ff", "#af52de", "#000000", "#ffffff"]
    readonly property var widths: [2, 4, 8]

    Palette { id: pal }

    color: pal.window
    focus: true
    Component.onCompleted: canvas.forceActiveFocus()

    function flash(text) {
        flashText = text
        flashTimer.restart()
    }
    function commitText() {
        if (textEntry.visible) {
            canvas.addText(textEntry.x, textEntry.y, textEdit.text)
            textEdit.text = ""
            textEntry.visible = false
            canvas.forceActiveFocus()
        }
    }
    function save() {
        commitText()
        Capture.markupSave(canvas, root.temporary ? "" : root.path)
        if (!root.temporary)
            flash("Saved")
    }

    Connections {
        target: Capture
        function onFlashCopied(what) {
            if (what === "image")
                root.flash("Copied")
        }
    }
    Timer {
        id: flashTimer
        interval: 1500
        onTriggered: root.flashText = ""
    }

    Shortcut { sequences: [StandardKey.Undo]; enabled: !textEntry.visible; onActivated: canvas.undo() }
    Shortcut { sequences: ["Ctrl+Shift+Z", StandardKey.Redo]; enabled: !textEntry.visible; onActivated: canvas.redo() }
    Shortcut { sequences: [StandardKey.Copy]; enabled: !textEntry.visible; onActivated: Capture.markupCopy(canvas) }
    Shortcut { sequences: [StandardKey.Save]; onActivated: root.save() }
    Shortcut { sequences: ["Ctrl+Shift+S"]; onActivated: { root.commitText(); Capture.markupSaveAs(canvas, root.path) } }
    Shortcut { sequences: ["Ctrl+W"]; onActivated: Capture.markupClose(root.Window.window) }
    Shortcut { sequences: ["Delete", "Backspace"]; enabled: !textEntry.visible && canvas.hasSelection; onActivated: canvas.deleteSelected() }
    Shortcut { sequences: ["Return", "Enter"]; enabled: canvas.cropPending && !textEntry.visible; onActivated: canvas.applyCrop() }
    Shortcut {
        sequences: ["Escape"]
        enabled: !textEntry.visible
        onActivated: {
            if (root.popup !== "")
                root.popup = ""
            else if (canvas.cropPending)
                canvas.cancelCrop()
            else if (canvas.tool !== "select")
                canvas.tool = "select"
        }
    }

    Rectangle {
        id: toolbar
        width: parent.width
        height: root.touch ? 58 : 54
        color: pal.toolbar
        z: 2

        Rectangle {
            anchors.bottom: parent.bottom
            width: parent.width
            height: 1
            color: pal.hairline
        }

        Row {
            id: toolRow
            x: 10
            anchors.verticalCenter: parent.verticalCenter
            spacing: 2

            Repeater {
                model: root.compact ? [] : root.tools
                ToolButton {
                    id: toolButton
                    required property var modelData
                    icon: modelData.icon
                    iconSize: 20
                    width: root.btnSize
                    height: 40
                    checked: canvas.tool === modelData.id
                    onClicked: {
                        root.commitText()
                        root.popup = ""
                        canvas.tool = modelData.id
                    }
                    onHoveredChanged: {
                        tipBox.target = hovered ? toolButton : null
                        tipBox.text = hovered ? modelData.tip : ""
                    }
                }
            }

            Item {
                visible: !root.compact
                width: 10
                height: 36
                Rectangle { anchors.centerIn: parent; width: 1; height: 20; color: pal.hairline }
            }

            ToolButton {
                id: colorButton
                visible: !root.compact
                width: 44
                height: 40
                checked: root.popup === "color"
                onClicked: root.popup = root.popup === "color" ? "" : "color"
                onHoveredChanged: {
                    tipBox.target = hovered ? colorButton : null
                    tipBox.text = hovered ? "Color" : ""
                }
                Rectangle {
                    anchors.centerIn: parent
                    width: 20
                    height: 20
                    radius: 10
                    color: canvas.color
                    border.width: 1
                    border.color: pal.border
                }
            }

            ToolButton {
                id: widthButton
                visible: !root.compact
                width: 44
                height: 40
                checked: root.popup === "width"
                onClicked: root.popup = root.popup === "width" ? "" : "width"
                onHoveredChanged: {
                    tipBox.target = hovered ? widthButton : null
                    tipBox.text = hovered ? "Line Width" : ""
                }
                Column {
                    anchors.centerIn: parent
                    spacing: 3
                    Repeater {
                        model: [1, 2, 4]
                        Rectangle {
                            required property int modelData
                            width: 18
                            height: modelData
                            radius: modelData / 2
                            color: pal.label
                        }
                    }
                }
            }

            Item {
                visible: !root.compact
                width: 10
                height: 36
                Rectangle { anchors.centerIn: parent; width: 1; height: 20; color: pal.hairline }
            }

            ToolButton {
                id: undoButton
                icon: "undo"
                iconSize: 20
                width: root.btnSize
                height: root.btnSize
                enabled: canvas.canUndo
                onClicked: canvas.undo()
                onHoveredChanged: {
                    tipBox.target = hovered ? undoButton : null
                    tipBox.text = hovered ? "Undo" : ""
                }
            }
            ToolButton {
                id: redoButton
                icon: "redo"
                iconSize: 20
                width: root.btnSize
                height: root.btnSize
                enabled: canvas.canRedo
                onClicked: canvas.redo()
                onHoveredChanged: {
                    tipBox.target = hovered ? redoButton : null
                    tipBox.text = hovered ? "Redo" : ""
                }
            }
        }

        Row {
            id: actionRow
            anchors.right: parent.right
            anchors.rightMargin: 10
            anchors.verticalCenter: parent.verticalCenter
            spacing: root.compact ? 4 : 6

            Text {
                anchors.verticalCenter: parent.verticalCenter
                visible: root.flashText !== "" && (!root.compact || root.width >= 500)
                text: root.flashText
                color: pal.secondary
                font.family: pal.sans
                font.pixelSize: 12
                rightPadding: 4
            }

            Row {
                visible: canvas.cropPending
                spacing: 6
                anchors.verticalCenter: parent.verticalCenter
                ToolButton {
                    text: "Cancel"
                    height: root.touch ? 44 : 34
                    onClicked: canvas.cancelCrop()
                }
                Rectangle {
                    width: Math.max(64, cropText.implicitWidth + 24)
                    height: root.touch ? 44 : 34
                    radius: 8
                    color: cropArea.pressed ? Qt.darker(pal.accent, 1.15) : pal.accent
                    Text {
                        id: cropText
                        anchors.centerIn: parent
                        text: "Crop"
                        color: "#ffffff"
                        font.family: pal.sans
                        font.pixelSize: 13
                        font.weight: Font.Medium
                    }
                    MouseArea {
                        id: cropArea
                        anchors.centerIn: parent
                        width: parent.width
                        height: Math.max(parent.height, 44)
                        onClicked: canvas.applyCrop()
                    }
                }
                Item { width: 4; height: 34 }
            }

            ToolButton {
                id: shareButton
                visible: !(root.compact && canvas.cropPending && root.width < 520)
                icon: "share"
                iconSize: 20
                width: root.btnSize
                height: root.btnSize
                onClicked: {
                    root.commitText()
                    Capture.markupShare(canvas, root.path)
                }
                onHoveredChanged: {
                    tipBox.target = hovered ? shareButton : null
                    tipBox.text = hovered ? "Show in Folder" : ""
                }
            }
            ToolButton {
                id: copyButton
                visible: !(root.compact && canvas.cropPending && root.width < 460)
                icon: "copy"
                iconSize: 20
                width: root.btnSize
                height: root.btnSize
                onClicked: {
                    root.commitText()
                    Capture.markupCopy(canvas)
                }
                onHoveredChanged: {
                    tipBox.target = hovered ? copyButton : null
                    tipBox.text = hovered ? "Copy" : ""
                }
            }
            ToolButton {
                id: saveAsButton
                visible: !(root.compact && canvas.cropPending && root.width < 520)
                icon: "save"
                iconSize: 20
                width: root.btnSize
                height: root.btnSize
                onClicked: {
                    root.commitText()
                    Capture.markupSaveAs(canvas, root.path)
                }
                onHoveredChanged: {
                    tipBox.target = hovered ? saveAsButton : null
                    tipBox.text = hovered ? "Save As…" : ""
                }
            }
            Rectangle {
                width: Math.max(root.touch ? 64 : 58, doneText.implicitWidth + 28)
                height: root.touch ? 44 : 34
                radius: 8
                anchors.verticalCenter: parent.verticalCenter
                color: doneArea.pressed ? Qt.darker(pal.accent, 1.15) : doneArea.containsMouse ? Qt.lighter(pal.accent, 1.08) : pal.accent
                Text {
                    id: doneText
                    anchors.centerIn: parent
                    text: root.temporary ? "Save…" : "Save"
                    color: "#ffffff"
                    font.family: pal.sans
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                }
                MouseArea {
                    id: doneArea
                    anchors.centerIn: parent
                    width: parent.width
                    height: Math.max(parent.height, 44)
                    hoverEnabled: true
                    onClicked: root.save()
                }
            }
        }
    }

    Rectangle {
        id: toolDock
        visible: root.compact
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: visible ? 58 : 0
        color: pal.toolbar
        z: 2

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: pal.hairline
        }

        Flickable {
            id: dockFlick
            anchors.fill: parent
            contentWidth: dockRow.implicitWidth + 20
            contentHeight: height
            flickableDirection: Flickable.HorizontalFlick
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Row {
                id: dockRow
                x: Math.max(10, Math.round((dockFlick.width - implicitWidth) / 2))
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Repeater {
                    model: root.compact ? root.tools : []
                    ToolButton {
                        required property var modelData
                        icon: modelData.icon
                        iconSize: 22
                        width: 44
                        height: 44
                        checked: canvas.tool === modelData.id
                        onClicked: {
                            root.commitText()
                            root.popup = ""
                            canvas.tool = modelData.id
                        }
                    }
                }

                Item {
                    width: 8
                    height: 36
                    Rectangle { anchors.centerIn: parent; width: 1; height: 22; color: pal.hairline }
                }

                ToolButton {
                    id: dockColorButton
                    width: 44
                    height: 44
                    checked: root.popup === "color"
                    onClicked: root.popup = root.popup === "color" ? "" : "color"
                    Rectangle {
                        anchors.centerIn: parent
                        width: 22
                        height: 22
                        radius: 11
                        color: canvas.color
                        border.width: 1
                        border.color: pal.border
                    }
                }

                ToolButton {
                    id: dockWidthButton
                    width: 44
                    height: 44
                    checked: root.popup === "width"
                    onClicked: root.popup = root.popup === "width" ? "" : "width"
                    Column {
                        anchors.centerIn: parent
                        spacing: 3
                        Repeater {
                            model: [1, 2, 4]
                            Rectangle {
                                required property int modelData
                                width: 20
                                height: modelData
                                radius: modelData / 2
                                color: pal.label
                            }
                        }
                    }
                }
            }
        }
    }

    Item {
        id: stage
        anchors.top: toolbar.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: toolDock.visible ? toolDock.top : parent.bottom

        Rectangle {
            readonly property rect r: canvas.imageRect
            x: canvas.x + r.x - 1
            y: canvas.y + r.y - 1
            width: r.width + 2
            height: r.height + 2
            color: "transparent"
            border.width: 1
            border.color: pal.hairline
        }

        MarkupCanvas {
            id: canvas
            objectName: "canvas"
            anchors.fill: parent
            anchors.margins: root.compact ? 10 : 22
            accent: pal.accent
            focus: true
            onTextRequested: (x, y, size) => {
                root.commitText()
                textEntry.x = x + canvas.x
                textEntry.y = y + canvas.y
                textEdit.font.pixelSize = size
                textEntry.visible = true
                textEdit.forceActiveFocus()
            }
            onToolChanged: if (tool !== "text") root.commitText()
        }

        Item {
            id: textEntry
            visible: false
            width: Math.max(80, textEdit.contentWidth + 12)
            height: textEdit.contentHeight + 8
            Rectangle {
                anchors.fill: parent
                anchors.margins: -2
                color: "transparent"
                border.width: 1
                border.color: pal.accent
                radius: 3
            }
            TextEdit {
                id: textEdit
                x: 0
                y: 0
                width: Math.max(80, contentWidth + 4)
                color: canvas.color
                font.family: "Inter"
                font.weight: Font.DemiBold
                selectionColor: Qt.rgba(pal.accent.r, pal.accent.g, pal.accent.b, 0.4)
                Keys.onPressed: event => {
                    if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && !(event.modifiers & Qt.ShiftModifier)) {
                        root.commitText()
                        event.accepted = true
                    } else if (event.key === Qt.Key_Escape) {
                        textEdit.text = ""
                        textEntry.visible = false
                        canvas.forceActiveFocus()
                        event.accepted = true
                    }
                }
            }
        }

        MouseArea {
            anchors.fill: parent
            visible: root.popup !== ""
            onClicked: root.popup = ""
        }

        PanelBox {
            visible: root.popup === "color"
            fill: pal.menu
            radius: 10
            rings: 4
            readonly property Item anchorBtn: root.compact ? dockColorButton : colorButton
            x: Math.max(8, Math.min(stage.width - width - 8, anchorBtn.mapToItem(stage, 0, 0).x - 8))
            y: root.compact ? Math.max(8, stage.height - height - 8) : 6
            width: swatchGrid.implicitWidth + 24
            height: swatchGrid.implicitHeight + 24
            Grid {
                id: swatchGrid
                anchors.centerIn: parent
                columns: 4
                spacing: root.compact ? 10 : 8
                Repeater {
                    model: root.swatches
                    Rectangle {
                        required property string modelData
                        width: root.compact ? 38 : 28
                        height: width
                        radius: width / 2
                        color: modelData
                        border.width: canvas.color.toString() === modelData ? 2 : 1
                        border.color: canvas.color.toString() === modelData ? pal.accent : pal.border
                        MouseArea {
                            anchors.centerIn: parent
                            width: Math.max(parent.width, 44)
                            height: Math.max(parent.height, 44)
                            onClicked: {
                                canvas.color = parent.modelData
                                root.popup = ""
                            }
                        }
                    }
                }
            }
        }

        PanelBox {
            visible: root.popup === "width"
            fill: pal.menu
            radius: 10
            rings: 4
            readonly property Item anchorBtn: root.compact ? dockWidthButton : widthButton
            x: Math.max(8, Math.min(stage.width - width - 8, anchorBtn.mapToItem(stage, 0, 0).x - 8))
            y: root.compact ? Math.max(8, stage.height - height - 8) : 6
            width: root.compact ? 148 : 120
            height: widthColumn.implicitHeight + 12
            Column {
                id: widthColumn
                x: 6
                y: 6
                width: parent.width - 12
                Repeater {
                    model: root.widths
                    Rectangle {
                        required property int modelData
                        width: widthColumn.width
                        height: root.compact ? 44 : 30
                        radius: 6
                        color: widthArea.containsMouse ? pal.accent : "transparent"
                        Glyph {
                            name: "check"
                            visible: canvas.strokeWidth === parent.modelData
                            width: 13
                            height: 13
                            x: 8
                            anchors.verticalCenter: parent.verticalCenter
                            tint: widthArea.containsMouse ? "#ffffff" : pal.label
                        }
                        Rectangle {
                            x: 30
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width - 42
                            height: parent.modelData
                            radius: height / 2
                            color: widthArea.containsMouse ? "#ffffff" : pal.label
                        }
                        MouseArea {
                            id: widthArea
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                canvas.strokeWidth = parent.modelData
                                root.popup = ""
                            }
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        id: tipBox
        property Item target: null
        property string text: ""
        z: 5
        visible: target !== null && text !== "" && root.popup === ""
        readonly property point at: target ? target.mapToItem(root, target.width / 2, target.height) : Qt.point(0, 0)
        x: Math.round(Math.max(4, Math.min(root.width - width - 4, at.x - width / 2)))
        y: at.y + 8
        width: tipLabel.implicitWidth + 16
        height: 24
        radius: 6
        color: pal.menu
        border.width: 1
        border.color: pal.border
        Text {
            id: tipLabel
            anchors.centerIn: parent
            text: tipBox.text
            color: pal.label
            font.family: pal.sans
            font.pixelSize: 12
        }
    }
}
