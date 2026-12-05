import QtQuick
import QtQuick.Shapes

Item {
    id: g
    property string name
    property color color: Look.text
    property real size: 17
    property real stroke: 1.75
    property bool filled: false
    implicitWidth: size
    implicitHeight: size

    readonly property var paths: ({
        open: "M3.5 7A1.5 1.5 0 0 1 5 5.5h4.2l2 2H19A1.5 1.5 0 0 1 20.5 9v8.5A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z",
        save: "M5 4h11l3 3v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1z M8 4v5h7V4 M8 20v-6h8v6",
        undo: "M9 14L4.5 9.5 9 5 M4.5 9.5h10a5 5 0 0 1 0 10h-3",
        redo: "M15 14l4.5-4.5L15 5 M19.5 9.5h-10a5 5 0 0 0 0 10h3",
        search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.4 15.4L20.2 20.2",
        replace: "M4 8h11 M12 5l3 3-3 3 M20 16H9 M12 13l-3 3 3 3",
        wrap: "M4 6h16 M4 12h12a3 3 0 0 1 0 6h-4 M14 15.5L11.5 18 14 20.5 M4 18h4",
        plus: "M12 5v14 M5 12h14",
        close: "M6.5 6.5l11 11 M17.5 6.5l-11 11",
        more: "M5.5 12h.1 M12 12h.1 M18.5 12h.1",
        up: "M6 14.5l6-6 6 6",
        down: "M6 9.5l6 6 6-6",
        check: "M5 12.5l4.5 4.5L19 7.5",
        file: "M6 3.5h8l4 4v13H6z M14 3.5v4h4",
        code: "M8 7l-5 5 5 5 M16 7l5 5-5 5",
        indent: "M4 6h16 M11 10.5h9 M11 14.5h9 M4 18.5h16 M4 10l3 2.5L4 15",
        warning: "M12 4.2L2.9 19.8h18.2z M12 10v4.6 M12 17.2v.1"
    })

    Shape {
        anchors.centerIn: parent
        width: 24
        height: 24
        scale: g.size / 24
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: g.color
            strokeWidth: g.stroke * 24 / g.size
            fillColor: g.filled ? g.color : "transparent"
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: g.paths[g.name] || "" }
        }
    }
}
