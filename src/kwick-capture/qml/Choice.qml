import QtQuick
import KwickCapture

Rectangle {
    id: choice
    property var options: []
    property var current
    property var menu
    property string placeholder: "Choose"
    property bool enabled: true
    signal picked(var value)

    Look { id: look }

    readonly property string label: {
        for (let i = 0; i < options.length; ++i) {
            if (options[i].value === current)
                return options[i].label
        }
        return placeholder
    }

    implicitWidth: Math.max(150, text.implicitWidth + 44)
    implicitHeight: look.touch ? 44 : look.controlHeight
    radius: look.controlRadius
    opacity: enabled ? 1 : 0.45
    color: area.pressed ? Qt.darker(look.control, look.light ? 1.06 : 0.9) : area.containsMouse ? Qt.lighter(look.control, look.light ? 1.0 : 1.1) : look.control
    border.width: look.gnu ? 0 : 1
    border.color: look.controlStroke

    Text {
        id: text
        x: 11
        width: parent.width - 40
        anchors.verticalCenter: parent.verticalCenter
        text: choice.label
        color: look.text
        font.family: look.sans
        font.pixelSize: look.uiSize
        elide: Text.ElideRight
    }

    Rectangle {
        visible: look.mac
        width: 18
        height: 18
        radius: 5
        anchors.right: parent.right
        anchors.rightMargin: 5
        anchors.verticalCenter: parent.verticalCenter
        color: look.accent
        Glyph {
            anchors.centerIn: parent
            name: "chevron"
            width: 10
            height: 10
            tint: "#ffffff"
        }
    }
    Glyph {
        visible: !look.mac
        anchors.right: parent.right
        anchors.rightMargin: 11
        anchors.verticalCenter: parent.verticalCenter
        name: "chevron"
        width: 11
        height: 11
        tint: look.sub
    }

    MouseArea {
        id: area
        anchors.centerIn: parent
        width: parent.width
        height: Math.max(parent.height, 44)
        hoverEnabled: true
        enabled: choice.enabled && choice.menu
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            const list = []
            for (let i = 0; i < choice.options.length; ++i) {
                const o = choice.options[i]
                if (o.separator) {
                    list.push({ separator: true })
                    continue
                }
                list.push({ text: o.label, checked: o.value === choice.current, act: function () { choice.picked(o.value) } })
            }
            choice.menu.open(choice, list, choice.width)
        }
    }
}
