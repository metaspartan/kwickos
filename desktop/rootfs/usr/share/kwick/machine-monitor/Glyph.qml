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
        cpu: "M7.5 7.5h9v9h-9z M10 4v3.5 M14 4v3.5 M10 16.5V20 M14 16.5V20 M4 10h3.5 M4 14h3.5 M16.5 10H20 M16.5 14H20",
        memory: "M3.5 8h17v8h-17z M7 8v8 M10.5 8v8 M14 8v8 M17.5 8v8 M5.5 16v3 M18.5 16v3",
        gpu: "M3 6.5h18v11H3z M3 6.5V4.5 M7 17.5v2 M11 17.5v2 M16 12a2.8 2.8 0 1 1-5.6 0 2.8 2.8 0 0 1 5.6 0z M6.5 10h1.5 M6.5 14h1.5",
        disk: "M4 6.5c0-1.6 3.6-2.8 8-2.8s8 1.2 8 2.8v11c0 1.6-3.6 2.8-8 2.8s-8-1.2-8-2.8z M4 6.5c0 1.6 3.6 2.8 8 2.8s8-1.2 8-2.8 M4 12c0 1.6 3.6 2.8 8 2.8s8-1.2 8-2.8",
        network: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M3.2 12h17.6 M12 3.2c2.4 2.5 3.6 5.5 3.6 8.8s-1.2 6.3-3.6 8.8c-2.4-2.5-3.6-5.5-3.6-8.8S9.6 5.7 12 3.2z",
        wifi: "M2.8 9.2a13.5 13.5 0 0 1 18.4 0 M6 12.6a8.8 8.8 0 0 1 12 0 M9.2 16a4.2 4.2 0 0 1 5.6 0 M12 19.4v.1",
        ethernet: "M4 6h16v10H4z M8 16v3h8v-3 M8 9v3 M11 9v3 M14 9v3 M17 9v3",
        energy: "M13 2.8L5.5 13.2h6l-1 8 7.5-10.4h-6z",
        battery: "M3.5 7.5h15v9h-15z M18.5 10.5h2v3h-2 M6 10h6v4H6z",
        processes: "M4 5.5h16 M4 10h16 M4 14.5h16 M4 19h10",
        performance: "M3 13h4l2.5-6 4 11 2.5-5H21",
        history: "M4.5 12a7.5 7.5 0 1 0 2.2-5.3 M4.2 4.2v3.6h3.6 M12 8v4.5l3 2",
        details: "M4 5.5h2 M9 5.5h11 M4 10h2 M9 10h11 M4 14.5h2 M9 14.5h11 M4 19h2 M9 19h11",
        system: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M8 12h8 M12 8v8",
        search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.4 15.4L20.2 20.2",
        close: "M6 6l12 12 M18 6L6 18",
        stop: "M8.3 3.5h7.4l4.8 4.8v7.4l-4.8 4.8H8.3l-4.8-4.8V8.3z M9.2 9.2l5.6 5.6 M14.8 9.2l-5.6 5.6",
        info: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M12 10.8v5.4 M12 7.6v.1",
        more: "M5.5 12h.1 M12 12h.1 M18.5 12h.1",
        menu: "M4 7h16 M4 12h16 M4 17h16",
        right: "M9 5.5l6.5 6.5L9 18.5",
        down: "M5.5 9l6.5 6.5L18.5 9",
        up: "M5.5 15l6.5-6.5 6.5 6.5",
        check: "M5 12.5l4.5 4.5L19 7.5",
        filter: "M4 5.5h16l-6.2 7.2v5.6l-3.6 1.8v-7.4z",
        app: "M4.5 4.5h6v6h-6z M13.5 4.5h6v6h-6z M4.5 13.5h6v6h-6z M13.5 13.5h6v6h-6z",
        gear: "M12 8.8a3.2 3.2 0 1 0 0 6.4 3.2 3.2 0 0 0 0-6.4z M12 3.2v2.4 M12 18.4v2.4 M3.2 12h2.4 M18.4 12h2.4 M5.8 5.8l1.7 1.7 M16.5 16.5l1.7 1.7 M5.8 18.2l1.7-1.7 M16.5 7.5l1.7-1.7",
        warning: "M12 4.2L2.9 19.8h18.2z M12 10v4.6 M12 17.2v.1",
        lock: "M6.5 10.5h11v9.5h-11z M8.6 10.5V8a3.4 3.4 0 0 1 6.8 0v2.5",
        folder: "M3.5 6.2h6l2 2h9v10.6h-17z",
        plug: "M9 3.5v4.5 M15 3.5v4.5 M6.5 8h11v3.5a5.5 5.5 0 0 1-11 0z M12 17v3.5",
        clock: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M12 7.5V12l3 2"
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
