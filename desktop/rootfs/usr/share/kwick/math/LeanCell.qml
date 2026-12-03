pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Item {
    id: cell
    required property int index
    required property string uid
    required property string text
    property var app: null
    property var check: null
    readonly property var lean: app ? app.lean : ({})
    readonly property var install: app ? app.install : null
    readonly property bool installed: !!lean.installed
    readonly property var messages: check && check.messages ? check.messages : []
    readonly property int errors: messages.filter(function (m) { return m.severity === "error" }).length
    readonly property int warnings: messages.filter(function (m) { return m.severity === "warning" }).length
    implicitHeight: card.height + 14
    height: implicitHeight

    function focusAt(pos) {
        if (!installed)
            return
        editor.forceActiveFocus()
        editor.cursorPosition = Math.max(0, Math.min(pos < 0 ? editor.text.length : pos, editor.text.length))
    }

    function requestCheck() {
        if (app && installed)
            app.leanCheck(cell.uid, editor.text, cursorLine(), cursorCol())
    }

    function cursorLine() {
        return editor.text.slice(0, editor.cursorPosition).split("\n").length - 1
    }

    function cursorCol() {
        var before = editor.text.slice(0, editor.cursorPosition)
        return before.length - (before.lastIndexOf("\n") + 1)
    }

    function lineStart(n) {
        var pos = 0
        for (var i = 0; i < n; i++) {
            var k = editor.text.indexOf("\n", pos)
            if (k < 0)
                return editor.text.length
            pos = k + 1
        }
        return pos
    }

    onTextChanged: if (editor.text !== cell.text) editor.text = cell.text
    onInstalledChanged: if (installed) requestCheck()
    Component.onCompleted: if (installed) checkTimer.restart()

    Timer {
        id: checkTimer
        interval: 650
        onTriggered: cell.requestCheck()
    }

    Rectangle {
        id: card
        y: 4
        width: parent.width
        height: col.implicitHeight + 24
        radius: Look.radius
        color: Look.card
        border.width: 1
        border.color: editor.activeFocus ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.6) : Look.cardStroke

        ColumnLayout {
            id: col
            x: 14
            y: 12
            width: card.width - 28
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Glyph {
                    name: "lean"
                    size: 18
                    color: Look.accentText
                }
                Text {
                    text: "Lean 4"
                    color: Look.text
                    font.family: Look.sans
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                }
                Rectangle {
                    visible: cell.installed && !!cell.check
                    Layout.preferredHeight: 20
                    Layout.preferredWidth: statusText.implicitWidth + 16
                    radius: 10
                    color: cell.check && cell.check.busy ? Look.hover : cell.errors ? Look.badBg : cell.warnings ? Look.warnBg : Look.goodBg
                    Text {
                        id: statusText
                        anchors.centerIn: parent
                        text: !cell.check ? "" : cell.check.busy ? "Checking…" : cell.check.error ? "Couldn't check" : cell.errors ? cell.errors + (cell.errors === 1 ? " error" : " errors") : cell.warnings ? cell.warnings + (cell.warnings === 1 ? " warning" : " warnings") : "No errors"
                        color: cell.check && cell.check.busy ? Look.sub : cell.errors ? Look.bad : cell.warnings ? Look.warn : Look.good
                        font.family: Look.sans
                        font.pixelSize: 11
                        font.weight: Font.DemiBold
                    }
                }
                Text {
                    visible: cell.installed && !!cell.lean.version
                    text: cell.lean.version || ""
                    color: Look.faint
                    font.family: Look.sans
                    font.pixelSize: 11
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }
                Item {
                    visible: !(cell.installed && !!cell.lean.version)
                    Layout.fillWidth: true
                }
                Btn {
                    flat: true
                    glyph: "trash"
                    onClicked: if (cell.app) cell.app.removeCell(cell.index)
                }
            }

            ColumnLayout {
                visible: !cell.installed
                Layout.fillWidth: true
                spacing: 8
                Text {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: "Lean checks proofs as you type and shows the goals at your cursor. It isn't installed yet. Math installs it for you into ~/.elan with elan, about " + (cell.lean.downloadMB || 230) + " MB to download and about " + ((cell.lean.diskMB || 1500) / 1000).toFixed(1) + " GB on disk. You can remove it any time."
                    color: Look.sub
                    font.family: Look.sans
                    font.pixelSize: 13
                    lineHeight: 1.15
                }
                RowLayout {
                    visible: !cell.install
                    spacing: 8
                    Btn {
                        primary: true
                        glyph: "download"
                        text: "Install Lean"
                        onClicked: if (cell.app) cell.app.installLean()
                    }
                    Text {
                        visible: !!(cell.app && cell.app.installError)
                        text: cell.app && cell.app.installError ? cell.app.installError : ""
                        color: Look.bad
                        font.family: Look.sans
                        font.pixelSize: 12
                        elide: Text.ElideRight
                        Layout.maximumWidth: 420
                    }
                }
                ColumnLayout {
                    visible: !!cell.install
                    Layout.fillWidth: true
                    spacing: 6
                    RowLayout {
                        Layout.fillWidth: true
                        Text {
                            text: cell.install ? cell.install.stage || "Installing" : ""
                            color: Look.text
                            font.family: Look.sans
                            font.pixelSize: 13
                            Layout.fillWidth: true
                        }
                        Text {
                            text: cell.install ? Math.round((cell.install.progress || 0) * 100) + "%" : ""
                            color: Look.sub
                            font.family: Look.sans
                            font.pixelSize: 12
                        }
                        Btn {
                            flat: true
                            text: "Cancel"
                            onClicked: if (cell.app) cell.app.cancelInstall()
                        }
                    }
                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 6
                        Rectangle {
                            anchors.fill: parent
                            radius: 3
                            color: Look.hover
                        }
                        Rectangle {
                            height: parent.height
                            width: Math.max(height, parent.width * (cell.install ? cell.install.progress || 0 : 0))
                            radius: 3
                            color: Look.accent
                            Behavior on width { NumberAnimation { duration: 200 } }
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(64, editor.contentHeight + 20)
                radius: Look.controlRadius
                color: Look.code
                border.width: 1
                border.color: Look.cardStroke
                opacity: cell.installed ? 1 : 0.6

                Repeater {
                    model: cell.messages.filter(function (m) { return m.severity === "error" || m.severity === "warning" })
                    delegate: Rectangle {
                        required property var modelData
                        readonly property rect r: editor.positionToRectangle(cell.lineStart(modelData.line))
                        x: 1
                        y: editor.y + r.y
                        width: parent.width - 2
                        height: r.height
                        color: modelData.severity === "error" ? Qt.rgba(Look.bad.r, Look.bad.g, Look.bad.b, 0.12) : Qt.rgba(Look.warn.r, Look.warn.g, Look.warn.b, 0.12)
                    }
                }

                Column {
                    x: 8
                    y: editor.y
                    Repeater {
                        model: Math.max(1, editor.lineCount)
                        delegate: Text {
                            required property int index
                            height: editor.contentHeight / Math.max(1, editor.lineCount)
                            width: 22
                            horizontalAlignment: Text.AlignRight
                            text: index + 1
                            color: Look.faint
                            font.family: Look.codeFont
                            font.pixelSize: 11
                            verticalAlignment: Text.AlignVCenter
                        }
                    }
                }

                TextEdit {
                    id: editor
                    x: 40
                    y: 10
                    width: parent.width - 50
                    text: cell.text
                    color: Look.text
                    selectionColor: Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.35)
                    selectedTextColor: Look.text
                    font.family: Look.codeFont
                    font.pixelSize: 14
                    wrapMode: TextEdit.Wrap
                    selectByMouse: true
                    tabStopDistance: 28
                    onTextChanged: {
                        if (cell.app && text !== cell.text)
                            cell.app.setText(cell.index, text)
                        checkTimer.restart()
                    }
                    onCursorPositionChanged: if (activeFocus) checkTimer.restart()
                    Keys.onPressed: (e) => {
                        if (!cell.app)
                            return
                        if (e.key === Qt.Key_Up && cell.cursorLine() === 0) {
                            cell.app.focusCell(cell.index - 1, -1)
                            e.accepted = true
                        } else if (e.key === Qt.Key_Down && cell.cursorLine() === editor.text.split("\n").length - 1) {
                            cell.app.focusCell(cell.index + 1, 0)
                            e.accepted = true
                        } else if (e.key === Qt.Key_Tab) {
                            editor.insert(editor.cursorPosition, "  ")
                            e.accepted = true
                        } else if (e.key === Qt.Key_Escape) {
                            cell.app.focusCell(cell.index + 1, 0)
                            e.accepted = true
                        }
                    }
                }
            }

            Repeater {
                model: cell.messages
                delegate: RowLayout {
                    id: messageRow
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 8
                    Rectangle {
                        Layout.alignment: Qt.AlignTop
                        Layout.topMargin: 6
                        Layout.preferredWidth: 7
                        Layout.preferredHeight: 7
                        radius: 3.5
                        color: messageRow.modelData.severity === "error" ? Look.bad : messageRow.modelData.severity === "warning" ? Look.warn : Look.accentText
                    }
                    Text {
                        Layout.alignment: Qt.AlignTop
                        text: (messageRow.modelData.line + 1) + ":" + (messageRow.modelData.col + 1)
                        color: Look.faint
                        font.family: Look.codeFont
                        font.pixelSize: 12
                    }
                    Text {
                        Layout.fillWidth: true
                        text: messageRow.modelData.text
                        color: messageRow.modelData.severity === "info" ? Look.text : Look.sub
                        font.family: Look.codeFont
                        font.pixelSize: 12
                        wrapMode: Text.Wrap
                        textFormat: Text.PlainText
                    }
                }
            }

            ColumnLayout {
                visible: !!cell.check && ((cell.check.goals && cell.check.goals.length > 0) || !!cell.check.term)
                Layout.fillWidth: true
                spacing: 4
                Text {
                    text: cell.check && cell.check.goals && cell.check.goals.length > 1 ? cell.check.goals.length + " goals at the cursor" : "Goal at the cursor"
                    color: Look.sub
                    font.family: Look.sans
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                }
                Repeater {
                    model: cell.check ? (cell.check.goals && cell.check.goals.length ? cell.check.goals : cell.check.term ? [cell.check.term] : []) : []
                    delegate: Rectangle {
                        id: goalBox
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredHeight: goalText.implicitHeight + 14
                        radius: Look.controlRadius
                        color: Look.code
                        Text {
                            id: goalText
                            x: 10
                            y: 7
                            width: parent.width - 20
                            text: String(goalBox.modelData)
                            color: Look.text
                            font.family: Look.codeFont
                            font.pixelSize: 13
                            wrapMode: Text.Wrap
                            textFormat: Text.PlainText
                        }
                    }
                }
            }
        }
    }
}
