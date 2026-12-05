import QtQuick
import KwickCapture

Item {
    id: sheet
    property bool shown: false
    property var flow: ({})
    property var menu
    property var modes: []
    property int stamp: 0
    visible: shown

    Look { id: look }

    readonly property string kind: flow.mode === "recordSelection" || flow.mode === "recordScreen" ? "video" : flow.mode === "text" ? "text" : "image"

    function open(current) {
        flow = Object.assign({ actions: [], destination: "", command: "" }, current)
        flow.actions = (current.actions || []).slice()
        stamp++
        shown = true
        nameField.setValue(flow.name || "")
        commandField.setValue(flow.command || "")
        nameField.focusField()
    }
    function close() {
        shown = false
    }
    function toggle(action, on) {
        const list = flow.actions.filter(a => a !== action)
        if (on)
            list.push(action)
        flow.actions = list
        stamp++
    }
    function has(action) {
        stamp
        return (flow.actions || []).indexOf(action) >= 0
    }
    function setMode(mode) {
        const before = kind
        flow.mode = mode
        const after = mode === "recordSelection" || mode === "recordScreen" ? "video" : mode === "text" ? "text" : "image"
        if (before !== after) {
            const allowed = Capture.prefs.catalog(after).map(c => c.id)
            flow.actions = flow.actions.filter(a => allowed.indexOf(a) >= 0)
        }
        flow = Object.assign({}, flow)
        stamp++
    }
    function save() {
        flow.name = nameField.value.trim()
        flow.command = commandField.value
        Capture.prefs.saveWorkflow(flow)
        shown = false
    }

    Rectangle {
        anchors.fill: parent
        color: look.shade
        MouseArea {
            anchors.fill: parent
            onWheel: wheel => wheel.accepted = true
        }
    }

    Keys.onEscapePressed: sheet.close()

    Rectangle {
        width: Math.min(560, sheet.width - 32)
        height: Math.min(sheet.height - 40, body.implicitHeight + 140)
        anchors.centerIn: parent
        radius: look.radius + 2
        color: look.mac ? look.content : look.card
        border.width: 1
        border.color: look.popupStroke

        Text {
            id: heading
            x: 22
            y: 20
            text: sheet.flow.id ? "Edit Workflow" : "New Workflow"
            color: look.text
            font.family: look.sans
            font.pixelSize: 17
            font.weight: Font.Bold
        }

        Flickable {
            anchors.top: heading.bottom
            anchors.topMargin: 16
            anchors.bottom: footer.top
            width: parent.width
            contentHeight: body.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            Column {
                id: body
                x: 22
                width: parent.width - 44
                spacing: 8

                Text { text: "Name"; color: look.text; font.family: look.sans; font.pixelSize: look.uiSize; font.weight: Font.Medium }
                Field {
                    id: nameField
                    width: parent.width
                    placeholder: "Upload a Selection"
                }
                Text { topPadding: 8; text: "Capture"; color: look.text; font.family: look.sans; font.pixelSize: look.uiSize; font.weight: Font.Medium }
                Choice {
                    width: Math.min(parent.width, 260)
                    menu: sheet.menu
                    options: sheet.modes
                    current: { sheet.stamp; return sheet.flow.mode }
                    onPicked: value => sheet.setMode(value)
                }
                Text { topPadding: 8; text: "Then"; color: look.text; font.family: look.sans; font.pixelSize: look.uiSize; font.weight: Font.Medium }
                Rectangle {
                    width: parent.width
                    height: actionColumn.implicitHeight
                    radius: look.radius
                    color: look.card
                    border.width: 1
                    border.color: look.cardStroke
                    Column {
                        id: actionColumn
                        width: parent.width
                        Repeater {
                            model: { sheet.stamp; return Capture.prefs.catalog(sheet.kind) }
                            SettingRow {
                                required property var modelData
                                required property int index
                                title: modelData.title
                                icon: modelData.icon
                                last: index === Capture.prefs.catalog(sheet.kind).length - 1
                                Switch {
                                    checked: sheet.has(parent.parent.modelData.id)
                                    onToggled: on => sheet.toggle(parent.parent.modelData.id, on)
                                }
                            }
                        }
                    }
                }
                Text {
                    visible: sheet.has("upload")
                    text: "Upload to"
                    color: look.text
                    font.family: look.sans
                    font.pixelSize: look.uiSize
                    font.weight: Font.Medium
                }
                Choice {
                    visible: sheet.has("upload")
                    width: Math.min(parent.width, 260)
                    menu: sheet.menu
                    options: {
                        sheet.stamp
                        const out = [{ value: "", label: "Default destination" }]
                        const list = Capture.destinations.accepting(sheet.kind)
                        for (let i = 0; i < list.length; ++i)
                            out.push({ value: list[i].id, label: list[i].name })
                        return out
                    }
                    current: { sheet.stamp; return sheet.flow.destination || "" }
                    onPicked: value => {
                        sheet.flow.destination = value
                        sheet.stamp++
                    }
                }
                Text {
                    visible: sheet.has("command")
                    text: "Command"
                    color: look.text
                    font.family: look.sans
                    font.pixelSize: look.uiSize
                    font.weight: Font.Medium
                }
                Field {
                    id: commandField
                    visible: sheet.has("command")
                    width: parent.width
                    mono: true
                    placeholder: sheet.kind === "text" ? "notify-send \"Copied\" {text}" : "optipng {path}"
                }
                Item { width: 1; height: 6 }
            }
        }

        Item {
            id: footer
            anchors.bottom: parent.bottom
            width: parent.width
            height: 64
            Rectangle {
                width: parent.width
                height: 1
                color: look.line
            }
            Btn {
                visible: sheet.flow.id !== undefined && sheet.flow.id !== ""
                x: 22
                anchors.verticalCenter: parent.verticalCenter
                text: "Delete"
                destructive: true
                onClicked: {
                    Capture.prefs.removeWorkflow(sheet.flow.id)
                    sheet.close()
                }
            }
            Row {
                anchors.right: parent.right
                anchors.rightMargin: 22
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                Btn { text: "Cancel"; onClicked: sheet.close() }
                Btn { text: "Save"; primary: true; onClicked: sheet.save() }
            }
        }
    }
}
