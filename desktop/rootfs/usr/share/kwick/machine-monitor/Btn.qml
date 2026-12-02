import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: b
    property string text
    property string glyph
    property bool primary: false
    property bool danger: false
    property bool flat: false
    property bool enabled: true
    property string tip
    signal clicked()
    implicitWidth: Math.max(text === "" ? implicitHeight : 0, row.implicitWidth + (text === "" ? 12 : Look.win ? 24 : 22))
    implicitHeight: Touch.hit(Look.mac ? 28 : 32)
    radius: Look.controlRadius
    opacity: enabled ? 1 : 0.4
    color: primary ? (area.pressed ? Qt.darker(danger ? Look.bad : Look.fill, 1.15) : area.containsMouse ? Qt.darker(danger ? Look.bad : Look.fill, 1.07) : (danger ? Look.bad : Look.fill))
                   : flat ? (area.pressed ? Look.pressed : area.containsMouse ? Look.hover : "transparent")
                   : (area.pressed ? Qt.tint(Look.card, Look.pressed) : area.containsMouse ? Qt.tint(Look.card, Look.hover) : Look.card)
    border.width: !primary && !flat ? 1 : 0
    border.color: Look.win ? Look.fieldStroke : Look.cardStroke

    RowLayout {
        id: row
        anchors.centerIn: parent
        spacing: 6
        Glyph {
            visible: b.glyph !== ""
            name: b.glyph
            size: Look.mac ? 15 : 16
            stroke: 1.7
            color: lbl.color
        }
        Text {
            id: lbl
            visible: b.text !== ""
            text: b.text
            color: b.primary ? (Look.win && !b.danger ? Look.onAccent : "#ffffff") : b.danger ? Look.bad : Look.text
            font.family: Look.sans
            font.pixelSize: Look.win ? 14 : 13
            font.weight: Look.gnu ? Font.Bold : Look.mac && b.primary ? Font.DemiBold : Font.Normal
        }
    }

    MouseArea {
        id: area
        anchors.fill: parent
        anchors.leftMargin: (b.width - Touch.hit(b.width)) / 2
        anchors.rightMargin: (b.width - Touch.hit(b.width)) / 2
        anchors.topMargin: (b.height - Touch.hit(b.height)) / 2
        anchors.bottomMargin: (b.height - Touch.hit(b.height)) / 2
        hoverEnabled: true
        enabled: b.enabled
        cursorShape: Qt.PointingHandCursor
        onClicked: b.clicked()
    }
}
