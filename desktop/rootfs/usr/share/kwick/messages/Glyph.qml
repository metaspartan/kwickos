import QtQuick
import QtQuick.Shapes

Item {
    id: g
    property string name: ""
    property color color: Look.text
    property real size: 20
    property real stroke: 1.8
    property bool filled: false
    implicitWidth: size
    implicitHeight: size

    readonly property var paths: ({
        messages: "M4.5 6.2A2.2 2.2 0 0 1 6.7 4h10.6a2.2 2.2 0 0 1 2.2 2.2v8.2a2.2 2.2 0 0 1-2.2 2.2H10l-4.2 3.2v-3.2h-.3A1 1 0 0 1 4.5 15.6z",
        handset: "M6.8 3.8c.8 0 1.5.4 1.9 1.1l1.7 3.3c.3.7.2 1.5-.3 2l-1.5 1.7a12.5 12.5 0 0 0 5.5 5.5l1.7-1.5c.5-.5 1.3-.6 2-.3l3.3 1.7c.7.4 1.1 1.1 1.1 1.9v1.8c0 1.4-1.2 2.5-2.6 2.3-7.8-.9-14.1-7.2-15-15-.2-1.4.9-2.6 2.3-2.6z",
        plus: "M12 5v14 M5 12h14",
        send: "M12 18.5V5.5 M6.5 11L12 5.5L17.5 11",
        back: "M15 5L8 12l7 7",
        chevron: "M9.5 6.5L15 12l-5.5 5.5",
        search: "M10.5 4.5a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M15.2 15.2l4.5 4.5",
        close: "M6 6l12 12 M18 6L6 18",
        sim: "M7 3.8h6.8l3.7 3.7v12.7H7z M10 11.5h4v4.8h-4z",
        contacts: "M12 11.2a3.6 3.6 0 1 0 0-7.2 3.6 3.6 0 0 0 0 7.2z M5.2 19.6c.7-3.4 3.4-5.4 6.8-5.4s6.1 2 6.8 5.4"
    })

    Shape {
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: g.size / 24
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: g.color
            strokeWidth: g.stroke * 24 / Math.max(1, g.size)
            fillColor: g.filled ? g.color : "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: g.paths[g.name] || "" }
        }
    }
}
