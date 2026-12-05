import QtQuick
import KwickCapture

Item {
    id: sheet
    property bool shown: false
    property string type: ""
    property var existing: null
    property var fields: []
    property var values: ({})
    property var menu
    property string error: ""
    property int stamp: 0
    signal saved(string id, bool test)
    visible: shown

    Look { id: look }

    function open(kind, current) {
        type = kind
        existing = current
        fields = Capture.destinations.fields(kind)
        const v = {}
        for (let i = 0; i < fields.length; ++i) {
            const f = fields[i]
            if (current && current[f.key] !== undefined && f.kind !== "secret" && f.kind !== "json")
                v[f.key] = current[f.key]
            else if (f.fallback !== undefined)
                v[f.key] = f.fallback
            else
                v[f.key] = ""
        }
        if (current)
            v.name = current.name
        values = v
        error = ""
        stamp++
        shown = true
        if (current && kind === "custom")
            Capture.revealSecret(current.id, "definition")
    }
    function close() {
        shown = false
    }
    function set(key, value) {
        values[key] = value
    }
    function fileChosen(purpose, path) {
        if (shown && path !== "") {
            values[purpose] = path
            stamp++
        }
    }
    function providerChanged(provider) {
        const regions = { aws: "us-east-1", r2: "auto", b2: "us-west-004", minio: "us-east-1" }
        const paths = { aws: false, r2: true, b2: false, minio: true, other: true }
        if (regions[provider] !== undefined && (values.region === "" || values.region === undefined || values.region === "auto" || values.region === "us-east-1" || values.region === "us-west-004"))
            values.region = regions[provider]
        if (paths[provider] !== undefined)
            values.pathStyle = paths[provider]
        stamp++
    }
    function placeholderFor(f) {
        if (f.key === "endpoint") {
            const p = values.provider
            if (p === "r2")
                return "https://ACCOUNT_ID.r2.cloudflarestorage.com"
            if (p === "b2")
                return "https://s3.us-west-004.backblazeb2.com"
            if (p === "minio")
                return "http://minio.local:9000"
        }
        if (f.kind === "secret" && existing)
            return "Saved in your keyring. Type to replace it."
        return f.placeholder || ""
    }
    function submit(test) {
        const out = Object.assign({}, values)
        out.type = type
        if (existing)
            out.id = existing.id
        if (type === "custom" && (out.definition || "").trim() === "" && !existing) {
            error = "Paste the uploader definition first."
            return
        }
        const id = Capture.destinations.store(out)
        if (id === "") {
            error = "The destination could not be saved."
            return
        }
        shown = false
        saved(id, test)
    }

    Connections {
        target: Capture
        function onSecretRevealed(id, key, value) {
            if (sheet.shown && sheet.existing && sheet.existing.id === id && key === "definition") {
                sheet.values.definition = value
                sheet.stamp++
            }
        }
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
        id: card
        width: Math.min(580, sheet.width - 32)
        height: Math.min(sheet.height - 40, body.implicitHeight + footer.height + head.height + 8)
        anchors.centerIn: parent
        radius: look.radius + 2
        color: look.mac ? look.content : look.card
        border.width: 1
        border.color: look.popupStroke

        Item {
            id: head
            width: parent.width
            height: 62
            Text {
                x: 22
                y: 20
                text: (sheet.existing ? "Edit " : "Add ") + Capture.destinations.typeName(sheet.type)
                color: look.text
                font.family: look.sans
                font.pixelSize: 17
                font.weight: Font.Bold
            }
        }

        Flickable {
            id: scroller
            anchors.top: head.bottom
            anchors.bottom: footer.top
            width: parent.width
            contentHeight: body.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            Column {
                id: body
                x: 22
                width: parent.width - 44
                spacing: 14

                Repeater {
                    model: sheet.fields
                    Column {
                        id: fieldBlock
                        required property var modelData
                        width: body.width
                        spacing: 6
                        readonly property bool inline: modelData.kind === "bool"
                        visible: !(modelData.key === "passphrase" && (sheet.values.keyFile || "") === "" && sheet.stamp >= 0)

                        Item {
                            width: parent.width
                            height: Math.max(labelText.implicitHeight, fieldBlock.inline ? 26 : 0)
                            Text {
                                id: labelText
                                width: parent.width - (fieldBlock.inline ? 60 : 0)
                                anchors.verticalCenter: parent.verticalCenter
                                text: fieldBlock.modelData.label
                                color: look.text
                                font.family: look.sans
                                font.pixelSize: look.uiSize
                                font.weight: Font.Medium
                                wrapMode: Text.Wrap
                            }
                            Switch {
                                visible: fieldBlock.inline
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                checked: { sheet.stamp; const v = sheet.values[fieldBlock.modelData.key]; return v === true || v === "true" }
                                onToggled: on => {
                                    sheet.set(fieldBlock.modelData.key, on)
                                    sheet.stamp++
                                }
                            }
                        }

                        Row {
                        width: parent.width
                        spacing: 8
                        visible: ["text", "secret", "number", "path", "json"].indexOf(fieldBlock.modelData.kind) >= 0
                        Field {
                            id: entryField
                            width: parent.width - (fieldBlock.modelData.kind === "path" ? 96 : 0)
                            secret: fieldBlock.modelData.kind === "secret"
                            multiline: fieldBlock.modelData.kind === "json"
                            mono: fieldBlock.modelData.kind === "json"
                            implicitHeight: multiline ? 220 : look.controlHeight + 2
                            placeholder: { sheet.stamp; return sheet.placeholderFor(fieldBlock.modelData) }
                            property int seen: -1
                            function sync() {
                                const v = sheet.values[fieldBlock.modelData.key]
                                setValue(v === undefined || v === null ? "" : String(v))
                                seen = sheet.stamp
                            }
                            Component.onCompleted: sync()
                            Connections {
                                target: sheet
                                function onStampChanged() {
                                    if (!entryField.editing)
                                        entryField.sync()
                                }
                            }
                            onEdited: {
                                if (seen === sheet.stamp)
                                    sheet.set(fieldBlock.modelData.key, fieldBlock.modelData.kind === "number" ? (parseInt(value) || 0) : value)
                            }
                        }
                        Btn {
                            visible: fieldBlock.modelData.kind === "path"
                            width: 88
                            text: "Choose…"
                            onClicked: Capture.chooseFile(fieldBlock.modelData.key)
                        }
                        }

                        Choice {
                            visible: fieldBlock.modelData.kind === "choice"
                            width: Math.min(parent.width, 260)
                            menu: sheet.menu
                            options: fieldBlock.modelData.options || []
                            current: { sheet.stamp; return sheet.values[fieldBlock.modelData.key] }
                            onPicked: value => {
                                sheet.set(fieldBlock.modelData.key, value)
                                if (fieldBlock.modelData.key === "provider")
                                    sheet.providerChanged(value)
                                else
                                    sheet.stamp++
                            }
                        }

                        Text {
                            visible: (fieldBlock.modelData.help || "") !== ""
                            width: parent.width
                            text: fieldBlock.modelData.help || ""
                            color: look.sub
                            font.family: look.sans
                            font.pixelSize: look.small
                            wrapMode: Text.Wrap
                            lineHeight: 1.08
                        }
                    }
                }

                Text {
                    visible: sheet.error !== ""
                    width: parent.width
                    text: sheet.error
                    color: look.bad
                    font.family: look.sans
                    font.pixelSize: look.small
                    wrapMode: Text.Wrap
                }
                Item { width: 1; height: 4 }
            }
        }

        Rectangle {
            id: footer
            anchors.bottom: parent.bottom
            width: parent.width
            height: footerFlow.implicitHeight + 24
            color: "transparent"
            Rectangle {
                width: parent.width
                height: 1
                color: look.line
            }
            Flow {
                id: footerFlow
                x: 16
                y: 12
                width: parent.width - 32
                layoutDirection: Qt.RightToLeft
                spacing: 8
                Btn { text: "Save"; primary: true; onClicked: sheet.submit(false) }
                Btn { text: card.width < 460 ? "Test" : "Save and Test"; onClicked: sheet.submit(true) }
                Btn { text: "Cancel"; onClicked: sheet.close() }
                Btn {
                    visible: sheet.existing !== null
                    text: "Remove"
                    destructive: true
                    onClicked: {
                        Capture.destinations.remove(sheet.existing.id)
                        sheet.close()
                    }
                }
            }
        }
    }
}
