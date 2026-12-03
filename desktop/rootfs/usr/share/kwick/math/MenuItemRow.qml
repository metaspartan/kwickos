import QtQuick
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: mi
    property string label
    property string hint
    property string glyph
    signal triggered()
    width: Math.max(220, rowContent.implicitWidth + 24)
    height: visible ? Touch.grow(30, 12) : 0
    radius: Look.controlRadius
    color: ma.containsMouse ? (Look.mac ? Look.accent : Look.hover) : "transparent"

    Row {
        id: rowContent
        x: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 8
        Glyph {
            visible: mi.glyph !== ""
            anchors.verticalCenter: parent.verticalCenter
            name: mi.glyph
            size: 15
            color: ma.containsMouse && Look.mac ? "#ffffff" : Look.sub
        }
        Text {
            text: mi.label
            color: ma.containsMouse && Look.mac ? "#ffffff" : Look.text
            font.family: Look.sans
            font.pixelSize: 13
        }
        Text {
            visible: mi.hint !== ""
            width: Math.min(implicitWidth, 160)
            text: mi.hint
            elide: Text.ElideRight
            color: ma.containsMouse && Look.mac ? Qt.rgba(1, 1, 1, 0.75) : Look.faint
            font.family: Look.codeFont
            font.pixelSize: 12
        }
    }

    MouseArea {
        id: ma
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: mi.triggered()
    }
}
