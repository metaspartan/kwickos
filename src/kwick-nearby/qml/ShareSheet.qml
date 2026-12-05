import QtQuick

Rectangle {
    id: root
    implicitWidth: 600
    implicitHeight: 452
    color: look.window
    focus: true

    readonly property bool compact: width < 480
    readonly property bool touch: compact || look.touch
    readonly property int pad: compact ? 14 : 20
    property string pinFor: ""
    property string pinAlias: ""
    readonly property var devices: Nearby.devices

    Look { id: look }

    Keys.onEscapePressed: {
        if (visibility.open)
            visibility.open = false
        else if (root.pinFor !== "")
            root.pinFor = ""
        else
            Nearby.closeSheet()
    }

    Component.onCompleted: if (composer.visible) draftEdit.forceActiveFocus()

    onDevicesChanged: {
        for (let i = 0; i < devices.length; i++) {
            if (devices[i].state === "pin" && root.pinFor === "") {
                root.pinFor = devices[i].id
                root.pinAlias = devices[i].alias
                pinField.text = ""
                pinField.forceActiveFocus()
            }
        }
    }

    Item {
        id: header
        anchors.left: parent.left
        anchors.right: parent.right
        height: root.compact ? headerTop.height + addButton.height + root.pad * 2 + 10 : 82

        Item {
            id: headerTop
            anchors.top: parent.top
            anchors.topMargin: root.compact ? root.pad : 0
            anchors.left: parent.left
            anchors.right: parent.right
            height: root.compact ? Math.max(preview.implicitHeight, titleColumn.implicitHeight) : parent.height

            ItemPreview {
                id: preview
                x: root.pad
                anchors.verticalCenter: parent.verticalCenter
                pal: look
                items: Nearby.items
                text: Nearby.items.length === 0 && Nearby.draft.trim() !== ""
            }

            Column {
                id: titleColumn
                x: preview.x + preview.implicitWidth + 12
                width: Math.max(40, (root.compact ? parent.width - root.pad : addButton.x - 12) - x)
                anchors.verticalCenter: parent.verticalCenter
                spacing: 3
                Text {
                    width: parent.width
                    text: Nearby.itemsTitle
                    color: look.label
                    font.family: look.sans
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                    elide: Text.ElideMiddle
                }
                Text {
                    width: parent.width
                    text: Nearby.itemsSubtitle
                    color: look.secondary
                    font.family: look.sans
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
            }
        }

        PushButton {
            id: addButton
            pal: look
            touch: root.touch
            x: root.compact ? root.pad : parent.width - width - root.pad
            y: root.compact ? headerTop.y + headerTop.height + 10 : Math.round((parent.height - height) / 2)
            width: root.compact ? parent.width - root.pad * 2 : implicitWidth
            glyph: "plus"
            text: Nearby.items.length > 0 ? "Add" : "Choose Files…"
            onClicked: Nearby.chooseFiles()
        }
    }

    Rectangle {
        id: rule
        anchors.top: header.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        height: 1
        color: look.hairline
    }

    Rectangle {
        id: composer
        visible: Nearby.composing && Nearby.items.length === 0
        anchors.top: rule.bottom
        anchors.topMargin: root.compact ? 10 : 14
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.leftMargin: root.pad
        anchors.rightMargin: root.pad
        height: visible ? (root.compact ? 74 : 70) : 0
        radius: Math.round(look.small + 1)
        color: look.field
        border.width: 1
        border.color: draftEdit.activeFocus ? Qt.rgba(look.accent.r, look.accent.g, look.accent.b, 0.7) : look.border

        Flickable {
            id: flick
            anchors.fill: parent
            anchors.margins: 9
            contentHeight: draftEdit.contentHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            TextEdit {
                id: draftEdit
                width: flick.width
                height: Math.max(flick.height, contentHeight)
                focus: composer.visible
                text: Nearby.draft
                color: look.label
                selectionColor: look.accent
                selectedTextColor: "#ffffff"
                font.family: look.sans
                font.pixelSize: root.compact ? 14 : 13
                wrapMode: TextEdit.Wrap
                onTextChanged: if (text !== Nearby.draft) Nearby.draft = text
                onCursorRectangleChanged: {
                    if (cursorRectangle.y + cursorRectangle.height > flick.contentY + flick.height)
                        flick.contentY = cursorRectangle.y + cursorRectangle.height - flick.height
                }
            }
            Text {
                width: flick.width
                visible: draftEdit.text === "" && !draftEdit.preeditText
                text: "Type a message, or choose files to share"
                color: look.tertiary
                font.family: look.sans
                font.pixelSize: root.compact ? 14 : 13
                wrapMode: Text.WordWrap
            }
        }
    }

    Item {
        id: body
        anchors.top: composer.visible ? composer.bottom : rule.bottom
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: footer.top

        Text {
            id: sectionLabel
            x: root.pad
            y: 12
            text: "Nearby"
            color: look.secondary
            font.family: look.sans
            font.pixelSize: 11
            font.weight: Font.DemiBold
        }

        Text {
            anchors.right: parent.right
            anchors.rightMargin: root.pad
            anchors.verticalCenter: sectionLabel.verticalCenter
            visible: root.devices.length > 0
            text: Nearby.searching ? "Searching…" : ""
            color: look.tertiary
            font.family: look.sans
            font.pixelSize: 11
        }

        Flickable {
            id: grid
            anchors.top: sectionLabel.bottom
            anchors.topMargin: 6
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.leftMargin: root.compact ? 10 : 14
            anchors.rightMargin: root.compact ? 10 : 14
            contentHeight: flow.implicitHeight + 12
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            visible: root.devices.length > 0

            readonly property int gap: root.compact ? 6 : 4
            readonly property int cols: Math.max(1, Math.floor((width + gap) / (root.compact ? 108 : 122)))
            readonly property int tileW: root.compact ? Math.max(96, Math.floor((width - (cols - 1) * gap) / cols)) : 118

            Flow {
                id: flow
                readonly property int shownCols: Math.min(grid.cols, Math.max(1, root.devices.length))
                width: Math.min(grid.width, shownCols * grid.tileW + Math.max(0, shownCols - 1) * grid.gap)
                anchors.horizontalCenter: parent.horizontalCenter
                spacing: grid.gap
                Repeater {
                    model: root.devices
                    DeviceTile {
                        id: tile
                        required property var modelData
                        width: grid.tileW
                        device: modelData
                        pal: look
                        enabled: Nearby.canSend || tile.busy
                        opacity: enabled ? 1 : 0.55
                        onActivated: {
                            if (tile.busy)
                                Nearby.cancelSend(modelData.id)
                            else if (modelData.state === "pin") {
                                root.pinFor = modelData.id
                                root.pinAlias = modelData.alias
                            } else
                                Nearby.send(modelData.id)
                        }
                    }
                }
            }
        }

        Column {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: 4
            width: Math.max(40, body.width - root.pad * 2)
            visible: root.devices.length === 0
            spacing: root.compact ? 8 : 10
            Radar {
                anchors.horizontalCenter: parent.horizontalCenter
                pal: look
                width: root.compact ? (composer.visible ? 84 : 104) : (composer.visible ? 112 : 136)
                height: width
                active: Nearby.searching || root.devices.length === 0
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: Nearby.networkProblem !== "" ? "Send Nearby Is Unavailable" : "Looking for Nearby Devices…"
                color: look.label
                font.family: look.sans
                font.pixelSize: 13
                font.weight: Font.DemiBold
            }
            Text {
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(380, parent.width)
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
                text: Nearby.networkProblem !== "" ? Nearby.networkProblem : "Open LocalSend or Send Nearby on the other device. Both devices need to be on the same network."
                color: look.secondary
                font.family: look.sans
                font.pixelSize: 12
                lineHeight: 1.1
            }
        }
    }

    Rectangle {
        id: footer
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: root.compact ? 110 : (root.touch ? 64 : 54)
        color: look.toolbar

        Rectangle {
            anchors.top: parent.top
            width: parent.width
            height: 1
            color: look.hairline
        }

        Row {
            id: discoverRow
            x: root.pad
            y: root.compact ? 8 : Math.round((parent.height - height) / 2)
            width: root.compact ? parent.width - root.pad * 2 : Math.max(80, doneButton.x - root.pad - 12)
            spacing: 4
            Text {
                id: discoverLabel
                anchors.verticalCenter: parent.verticalCenter
                text: root.compact ? "Discoverable by:" : "Allow me to be discovered by:"
                color: look.secondary
                font.family: look.sans
                font.pixelSize: 12
            }
            Rectangle {
                id: visibilityButton
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(visRow.implicitWidth + 16, Math.max(60, discoverRow.width - discoverLabel.implicitWidth - 4))
                height: root.touch ? 44 : 30
                radius: 6
                color: visArea.pressed ? look.pressed : visArea.containsMouse || visibility.open ? look.hover : "transparent"
                Row {
                    id: visRow
                    anchors.centerIn: parent
                    width: Math.min(implicitWidth, parent.width - 12)
                    spacing: 4
                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.min(implicitWidth, Math.max(24, visRow.width - 14))
                        text: Nearby.visibilityText
                        color: look.accent
                        font.family: look.sans
                        font.pixelSize: root.touch ? 13 : 12
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                    Glyph {
                        anchors.verticalCenter: parent.verticalCenter
                        name: "chevron"
                        width: 10
                        height: 10
                        tint: look.accent
                    }
                }
                MouseArea {
                    id: visArea
                    anchors.centerIn: parent
                    width: Math.max(parent.width, 44)
                    height: Math.max(parent.height, 44)
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: visibility.open = !visibility.open
                }
            }
        }

        PushButton {
            id: doneButton
            pal: look
            touch: root.touch
            x: root.compact ? root.pad : parent.width - width - 16
            y: root.compact ? footer.height - height - 12 : Math.round((parent.height - height) / 2)
            width: root.compact ? parent.width - root.pad * 2 : implicitWidth
            text: "Done"
            onClicked: Nearby.closeSheet()
        }
    }

    Rectangle {
        anchors.fill: parent
        visible: root.pinFor !== ""
        color: Qt.rgba(0, 0, 0, look.dark ? 0.45 : 0.25)
        z: 50
        MouseArea { anchors.fill: parent }

        Rectangle {
            anchors.centerIn: parent
            width: Math.min(320, parent.width - root.pad * 2)
            height: pinColumn.implicitHeight + 36
            radius: look.radius
            color: look.panel
            border.width: 1
            border.color: look.border

            Column {
                id: pinColumn
                anchors.centerIn: parent
                width: parent.width - 32
                spacing: 12
                Glyph {
                    anchors.horizontalCenter: parent.horizontalCenter
                    name: "lock"
                    width: 30
                    height: 30
                    tint: look.accent
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: "Enter the PIN for " + root.pinAlias
                    color: look.label
                    font.family: look.sans
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: "This device only accepts files from senders who know its PIN."
                    color: look.secondary
                    font.family: look.sans
                    font.pixelSize: 12
                }
                Rectangle {
                    width: parent.width
                    height: root.touch ? 44 : 34
                    radius: Math.round(look.small)
                    color: look.field
                    border.width: 1
                    border.color: pinField.activeFocus ? look.accent : look.border
                    TextInput {
                        id: pinField
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 10
                        verticalAlignment: TextInput.AlignVCenter
                        horizontalAlignment: TextInput.AlignHCenter
                        color: look.label
                        font.family: look.sans
                        font.pixelSize: 16
                        font.letterSpacing: 4
                        maximumLength: 12
                        echoMode: TextInput.Normal
                        onAccepted: sendPin.clicked()
                    }
                }
                Row {
                    anchors.right: parent.right
                    spacing: 8
                    PushButton {
                        pal: look
                        touch: root.touch
                        text: "Cancel"
                        onClicked: {
                            Nearby.cancelSend(root.pinFor)
                            root.pinFor = ""
                        }
                    }
                    PushButton {
                        id: sendPin
                        pal: look
                        touch: root.touch
                        primary: true
                        text: "Send"
                        enabled: pinField.text.length >= 4
                        onClicked: {
                            Nearby.submitPin(root.pinFor, pinField.text)
                            root.pinFor = ""
                        }
                    }
                }
            }
        }
    }

    VisibilityMenu {
        id: visibility
        pal: look
        anchorItem: visibilityButton
    }
}
