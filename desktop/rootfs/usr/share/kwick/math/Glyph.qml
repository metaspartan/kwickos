import QtQuick
import QtQuick.Shapes

Item {
    id: g
    property string name
    property color color: Look.text
    property real size: 18
    property real stroke: 1.7
    property bool filled: false
    implicitWidth: size
    implicitHeight: size

    readonly property var paths: ({
        plus: "M12 5v14 M5 12h14",
        minus: "M5 12h14",
        close: "M6 6l12 12 M18 6L6 18",
        check: "M5 12.5l4.5 4.5L19 7.5",
        warning: "M12 4.2L2.9 19.8h18.2z M12 10v4.6 M12 17.2v.1",
        info: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M12 10.8v5.4 M12 7.6v.1",
        trash: "M5 7h14 M9.5 7V4.5h5V7 M7 7l1 13h8l1-13",
        copy: "M8.5 8.5h11v11h-11z M15.5 8.5V4.5h-11v11h4",
        more: "M5.5 12h.1 M12 12h.1 M18.5 12h.1",
        sidebar: "M3.5 5h17v14h-17z M9.5 5v14",
        note: "M6 3.5h8.5l3.5 3.5v13.5H6z M14.5 3.5V7h3.5 M9 11.5h6 M9 15h6",
        compose: "M4.5 6.5h8 M4.5 19.5h15v-8 M17.6 4.2l2.2 2.2-8.3 8.3-3 .8.8-3z",
        chart: "M4 19.5h16 M4 4.5v15 M6.5 15.5c2.5-6 4.5-9 6.5-9s3.5 5 6.5 5",
        lean: "M5 19.5L12 4.5l7 15 M8.2 12.6h7.6 M12 4.5v15",
        matrix: "M7 4.5H4.5v15H7 M17 4.5h2.5v15H17 M9 9h.1 M15 9h.1 M9 15h.1 M15 15h.1",
        func: "M14.5 4.5c-2.5 0-3.3 1.6-3.8 4l-2 10c-.4 2-1.3 3-3.2 3 M7.5 10.5h7",
        zoomin: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.4 15.4L20.2 20.2 M7.8 10.5h5.4 M10.5 7.8v5.4",
        zoomout: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.4 15.4L20.2 20.2 M7.8 10.5h5.4",
        reset: "M4.5 12a7.5 7.5 0 1 0 2.2-5.3 M4.5 4.5v4h4",
        download: "M12 4v11 M7.5 10.5L12 15l4.5-4.5 M5 19.5h14",
        search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.4 15.4L20.2 20.2",
        help: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M9.5 9.5a2.6 2.6 0 1 1 3.6 2.4c-.8.4-1.1.9-1.1 1.7v.6 M12 17v.1",
        down: "M5 9l7 7 7-7",
        refresh: "M19.5 5.5v5h-5 M19.2 10.5A7.6 7.6 0 1 0 17.6 17"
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
