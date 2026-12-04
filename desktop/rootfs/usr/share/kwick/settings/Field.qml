import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: f
    property alias text: input.text
    property string placeholder: ""
    property bool password: false
    property bool reveal: false
    property bool mono: false
    property bool readOnly: false
    property bool error: false
    property alias input: input
    property int maximumLength: 256
    signal accepted()
    signal edited()
    signal editingFinished()
    Layout.fillWidth: true
    Layout.minimumWidth: 0
    implicitWidth: 200
    implicitHeight: Touch.hit(28)
    radius: 7
    color: f.readOnly ? "transparent" : Theme.field
    border.width: f.readOnly ? 0 : 1
    border.color: f.error ? Theme.bad : input.activeFocus ? Theme.accent : Theme.lineStrong
    opacity: enabled ? 1 : 0.55

    function focusField() {
        input.forceActiveFocus()
        input.selectAll()
    }

    TextInput {
        id: input
        anchors.left: parent.left
        anchors.leftMargin: f.readOnly ? 0 : 9
        anchors.right: eye.visible ? eye.left : parent.right
        anchors.rightMargin: eye.visible ? 2 : 9
        anchors.verticalCenter: parent.verticalCenter
        verticalAlignment: TextInput.AlignVCenter
        color: Theme.text
        font.family: f.mono ? Theme.mono : Theme.sans
        font.pixelSize: 13
        selectionColor: Theme.textSelection
        selectedTextColor: Theme.text
        selectByMouse: true
        clip: true
        readOnly: f.readOnly
        maximumLength: f.maximumLength
        echoMode: f.password && !f.reveal ? TextInput.Password : TextInput.Normal
        passwordCharacter: "•"
        inputMethodHints: f.password ? Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhNoAutoUppercase : Qt.ImhNone
        onAccepted: f.accepted()
        onTextEdited: f.edited()
        onEditingFinished: f.editingFinished()
        Text {
            visible: input.text.length === 0 && !input.inputMethodComposing
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            text: f.placeholder
            color: Theme.faint
            font: input.font
            elide: Text.ElideRight
        }
    }

    Item {
        id: eye
        visible: f.password && !f.readOnly
        anchors.right: parent.right
        anchors.rightMargin: 3
        anchors.verticalCenter: parent.verticalCenter
        width: Touch.hit(26)
        height: Touch.hit(22)
        Canvas {
            anchors.centerIn: parent
            width: 18
            height: 12
            property color ink: eyeArea.containsMouse ? Theme.text : Theme.sub
            property bool open: f.reveal
            onInkChanged: requestPaint()
            onOpenChanged: requestPaint()
            onPaint: {
                var g = getContext("2d")
                g.reset()
                g.strokeStyle = String(ink)
                g.fillStyle = String(ink)
                g.lineWidth = 1.4
                g.beginPath()
                g.moveTo(1, 6)
                g.quadraticCurveTo(9, -2.5, 17, 6)
                g.quadraticCurveTo(9, 14.5, 1, 6)
                g.stroke()
                g.beginPath()
                g.arc(9, 6, 2.3, 0, Math.PI * 2)
                g.fill()
                if (!open) {
                    g.beginPath()
                    g.moveTo(3, 11)
                    g.lineTo(15, 1)
                    g.stroke()
                }
            }
        }
        MouseArea { id: eyeArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: f.reveal = !f.reveal }
    }
}
