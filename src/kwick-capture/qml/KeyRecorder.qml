import QtQuick
import KwickCapture

Item {
    id: recorder
    property bool shown: false
    property string action: ""
    property string title: ""
    property string chord: ""
    property string error: ""
    property bool waiting: false
    visible: shown

    Look { id: look }

    function open(id, name) {
        action = id
        title = name
        chord = ""
        error = ""
        waiting = false
        shown = true
        catcher.forceActiveFocus()
    }
    function close() {
        shown = false
    }
    function fail(detail) {
        waiting = false
        error = detail
    }
    function keyName(key, text) {
        if (key >= Qt.Key_F1 && key <= Qt.Key_F24)
            return "F" + (key - Qt.Key_F1 + 1)
        const named = {}
        named[Qt.Key_Print] = "Print"
        named[Qt.Key_Space] = "Space"
        named[Qt.Key_Return] = "Return"
        named[Qt.Key_Enter] = "Enter"
        named[Qt.Key_Tab] = "Tab"
        named[Qt.Key_Left] = "Left"
        named[Qt.Key_Right] = "Right"
        named[Qt.Key_Up] = "Up"
        named[Qt.Key_Down] = "Down"
        named[Qt.Key_Home] = "Home"
        named[Qt.Key_End] = "End"
        named[Qt.Key_PageUp] = "PgUp"
        named[Qt.Key_PageDown] = "PgDown"
        named[Qt.Key_Insert] = "Ins"
        named[Qt.Key_Delete] = "Del"
        named[Qt.Key_Pause] = "Pause"
        named[Qt.Key_ScrollLock] = "ScrollLock"
        if (named[key] !== undefined)
            return named[key]
        if ((key >= Qt.Key_A && key <= Qt.Key_Z) || (key >= Qt.Key_0 && key <= Qt.Key_9))
            return String.fromCharCode(key)
        const symbols = {}
        symbols[Qt.Key_Minus] = "-"
        symbols[Qt.Key_Equal] = "="
        symbols[Qt.Key_Comma] = ","
        symbols[Qt.Key_Period] = "."
        symbols[Qt.Key_Slash] = "/"
        symbols[Qt.Key_Semicolon] = ";"
        symbols[Qt.Key_Apostrophe] = "'"
        symbols[Qt.Key_BracketLeft] = "["
        symbols[Qt.Key_BracketRight] = "]"
        symbols[Qt.Key_Backslash] = "\\"
        symbols[Qt.Key_QuoteLeft] = "`"
        return symbols[key] !== undefined ? symbols[key] : ""
    }
    function modifierText(m) {
        const parts = []
        if (m & Qt.MetaModifier)
            parts.push("Meta")
        if (m & Qt.ControlModifier)
            parts.push("Ctrl")
        if (m & Qt.AltModifier)
            parts.push("Alt")
        if (m & Qt.ShiftModifier)
            parts.push("Shift")
        return parts
    }
    function pretty(text) {
        return text.replace(/Meta/g, look.mac ? "⌘" : look.win ? "Win" : "Super")
    }

    Rectangle {
        anchors.fill: parent
        color: look.shade
        MouseArea {
            anchors.fill: parent
            onClicked: recorder.close()
        }
    }

    Item {
        id: catcher
        focus: recorder.shown
        Keys.onPressed: event => {
            event.accepted = true
            if (recorder.waiting)
                return
            if (event.key === Qt.Key_Escape && event.modifiers === Qt.NoModifier) {
                recorder.close()
                return
            }
            if ((event.key === Qt.Key_Backspace || event.key === Qt.Key_Delete) && event.modifiers === Qt.NoModifier) {
                recorder.chord = "none"
                recorder.waiting = true
                Capture.setShortcut(recorder.action, "", false)
                return
            }
            const mods = recorder.modifierText(event.modifiers)
            const name = recorder.keyName(event.key, event.text)
            if (name === "") {
                recorder.chord = mods.join("+")
                return
            }
            recorder.chord = mods.concat([name]).join("+")
            recorder.error = ""
            recorder.waiting = true
            Capture.setShortcut(recorder.action, recorder.chord, false)
        }
        Keys.onReleased: event => {
            event.accepted = true
            if (!recorder.waiting && recorder.chord !== "" && recorder.chord.indexOf("+") < 0 && recorder.keyName(event.key, "") === "")
                recorder.chord = ""
        }
    }

    Rectangle {
        width: Math.min(440, recorder.width - 32)
        height: column.implicitHeight + 44
        anchors.centerIn: parent
        radius: look.radius + 2
        color: look.mac ? look.content : look.card
        border.width: 1
        border.color: look.popupStroke
        MouseArea {
            anchors.fill: parent
        }

        Column {
            id: column
            x: 22
            y: 22
            width: parent.width - 44
            spacing: 14
            Text {
                width: parent.width
                text: recorder.title
                color: look.text
                font.family: look.sans
                font.pixelSize: 16
                font.weight: Font.Bold
                wrapMode: Text.Wrap
            }
            Rectangle {
                width: parent.width
                height: 64
                radius: look.radius
                color: look.field
                border.width: 2
                border.color: recorder.error !== "" ? look.bad : look.accent
                Text {
                    anchors.centerIn: parent
                    text: recorder.chord === "" ? "Press the new shortcut" : recorder.chord === "none" ? "No shortcut" : recorder.pretty(recorder.chord)
                    color: recorder.chord === "" ? look.faint : look.text
                    font.family: look.sans
                    font.pixelSize: recorder.chord === "" ? 14 : 20
                    font.weight: Font.DemiBold
                }
            }
            Text {
                width: parent.width
                text: recorder.error !== "" ? recorder.error : "Backspace removes the shortcut. Escape cancels."
                color: recorder.error !== "" ? look.bad : look.sub
                font.family: look.sans
                font.pixelSize: look.small
                wrapMode: Text.Wrap
            }
            Row {
                anchors.right: parent.right
                spacing: 8
                Btn { text: "Cancel"; onClicked: recorder.close() }
                Btn {
                    visible: recorder.error !== "" && recorder.chord !== ""
                    text: "Use Anyway"
                    primary: true
                    onClicked: {
                        recorder.waiting = true
                        recorder.error = ""
                        Capture.setShortcut(recorder.action, recorder.chord, true)
                    }
                }
            }
        }
    }
}
