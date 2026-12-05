import QtQuick
import KwickCapture

Rectangle {
    id: field
    property alias text: input.text
    property string placeholder
    property bool secret: false
    property bool multiline: false
    property bool mono: false
    property string icon
    property bool clearable: false
    readonly property bool editing: multiline ? area.activeFocus : input.activeFocus
    signal accepted()
    signal edited()

    Look { id: look }

    function insert(token) {
        if (multiline) {
            area.insert(area.cursorPosition, token)
            area.forceActiveFocus()
        } else {
            input.insert(input.cursorPosition, token)
            input.forceActiveFocus()
        }
    }
    function focusField() {
        if (multiline)
            area.forceActiveFocus()
        else
            input.forceActiveFocus()
    }

    property string value: multiline ? area.text : input.text
    function setValue(v) {
        if (multiline)
            area.text = v
        else
            input.text = v
    }

    implicitWidth: 260
    implicitHeight: multiline ? 132 : (look.touch ? 44 : look.controlHeight + (look.win ? 0 : 2))
    radius: look.controlRadius
    color: look.field
    border.width: editing ? (look.mac ? 3 : look.gnu ? 2 : 1) : (look.gnu ? 0 : 1)
    border.color: editing ? (look.mac ? Qt.rgba(look.accent.r, look.accent.g, look.accent.b, 0.55) : look.accent) : look.fieldStroke
    clip: true

    Rectangle {
        visible: look.win
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: field.editing ? 2 : 1
        color: field.editing ? look.accent : (look.light ? Qt.rgba(0, 0, 0, 0.45) : Qt.rgba(1, 1, 1, 0.5))
    }

    Glyph {
        id: leading
        visible: field.icon !== ""
        name: field.icon
        width: 15
        height: 15
        x: 9
        anchors.verticalCenter: parent.verticalCenter
        tint: look.sub
    }

    TextInput {
        id: input
        visible: !field.multiline
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: field.icon !== "" ? 30 : 10
        anchors.rightMargin: field.clearable && text !== "" ? 30 : 10
        color: look.text
        selectionColor: Qt.rgba(look.accent.r, look.accent.g, look.accent.b, 0.4)
        selectedTextColor: look.text
        font.family: field.mono ? look.mono : look.sans
        font.pixelSize: look.uiSize
        echoMode: field.secret ? TextInput.Password : TextInput.Normal
        passwordCharacter: "•"
        clip: true
        selectByMouse: true
        onAccepted: field.accepted()
        onTextEdited: field.edited()
    }

    Text {
        visible: !field.multiline && input.text === "" && field.placeholder !== ""
        anchors.fill: input
        verticalAlignment: Text.AlignVCenter
        text: field.placeholder
        color: look.faint
        font.family: input.font.family
        font.pixelSize: look.uiSize
        elide: Text.ElideRight
    }

    Rectangle {
        visible: field.clearable && input.text !== "" && !field.multiline
        width: 16
        height: 16
        radius: 8
        anchors.right: parent.right
        anchors.rightMargin: 8
        anchors.verticalCenter: parent.verticalCenter
        color: look.faint
        Glyph {
            anchors.centerIn: parent
            name: "close"
            width: 8
            height: 8
            tint: look.field
        }
        MouseArea {
            anchors.fill: parent
            anchors.margins: -6
            onClicked: {
                input.text = ""
                field.edited()
            }
        }
    }

    Flickable {
        id: flick
        visible: field.multiline
        anchors.fill: parent
        anchors.margins: 8
        contentWidth: width
        contentHeight: area.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        function ensureVisible(r) {
            if (contentY >= r.y)
                contentY = r.y
            else if (contentY + height <= r.y + r.height)
                contentY = r.y + r.height - height
        }
        TextEdit {
            id: area
            width: flick.width
            color: look.text
            selectionColor: Qt.rgba(look.accent.r, look.accent.g, look.accent.b, 0.4)
            selectedTextColor: look.text
            font.family: field.mono ? look.mono : look.sans
            font.pixelSize: look.small
            wrapMode: TextEdit.Wrap
            selectByMouse: true
            onCursorRectangleChanged: flick.ensureVisible(cursorRectangle)
            onTextChanged: field.edited()
        }
        Text {
            visible: area.text === "" && field.placeholder !== ""
            width: flick.width
            text: field.placeholder
            color: look.faint
            font.family: area.font.family
            font.pixelSize: look.small
            wrapMode: Text.Wrap
        }
    }
}
