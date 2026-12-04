import QtQuick
import QtQuick.Layouts

RowLayout {
    id: r
    property string label
    property string value
    property bool mono: false
    property int labelWidth: 140
    Layout.fillWidth: true
    visible: value !== ""
    spacing: 12
    Text {
        Layout.preferredWidth: r.width > 0 ? Math.min(r.labelWidth, Math.max(84, Math.round(r.width * 0.36))) : r.labelWidth
        Layout.alignment: Qt.AlignTop
        text: r.label
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
        horizontalAlignment: Text.AlignRight
        topPadding: 1
    }
    TextEdit {
        Layout.fillWidth: true
        text: r.value
        readOnly: true
        selectByMouse: true
        color: Theme.text
        font.family: r.mono ? Theme.mono : Theme.sans
        font.pixelSize: r.mono ? 12 : 13
        wrapMode: TextEdit.Wrap
        selectionColor: Theme.textSelection
        selectedTextColor: Theme.text
    }
}
