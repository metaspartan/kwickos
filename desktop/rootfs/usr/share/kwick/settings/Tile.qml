import QtQuick

Rectangle {
    id: t
    property string glyph: "wifi"
    property real glyphScale: 0.74
    property bool round: false
    implicitWidth: 30
    implicitHeight: 30
    radius: round ? width / 2 : Math.round(width * 0.24)
    color: "#0a84ff"
    Behavior on color { ColorAnimation { duration: 160 } }
    Image {
        visible: t.glyph !== ""
        anchors.centerIn: parent
        width: Math.round(t.width * t.glyphScale)
        height: width
        source: t.glyph === "" ? "" : t.glyph.indexOf("/") >= 0 ? t.glyph : "icons/g-" + t.glyph + ".svg"
        sourceSize.width: width * 2
        sourceSize.height: height * 2
        smooth: true
    }
}
