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
        compose: "M12.5 4.5H6.5a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-6 M17.8 3.7a1.6 1.6 0 0 1 2.3 2.3L12 14.1l-3 .8.8-3z",
        folder: "M3.5 6.5A1.5 1.5 0 0 1 5 5h4.2l2 2H19a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z",
        folderplus: "M3.5 6.5A1.5 1.5 0 0 1 5 5h4.2l2 2H19a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z M12 10.5v5 M9.5 13h5",
        move: "M3.5 6.5A1.5 1.5 0 0 1 5 5h4.2l2 2H19a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z M9 13h6.5 M13 10.5l2.5 2.5-2.5 2.5",
        allnotes: "M4 8h16v11H4z M6.5 5h11 M4 12.5h4.2l1.3 2h5l1.3-2H20",
        notes: "M6 3.5h8l4 4v13H6z M14 3.5v4h4 M9 12h6 M9 15.5h6",
        trash: "M5 7h14 M9.5 7V4.5h5V7 M7 7l1 13h8l1-13 M10.3 10.5v6 M13.7 10.5v6",
        restore: "M4.5 9.5h9.5a5 5 0 0 1 0 10H9 M8 6L4.5 9.5 8 13",
        search: "M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13z M15.4 15.4L20.2 20.2",
        pin: "M9 3.8h6l-.9 5.4 3.4 3.3v1.6h-11v-1.6l3.4-3.3z M12 14.1v6.1",
        unpin: "M9 3.8h6l-.9 5.4 3.4 3.3v1.6h-11v-1.6l3.4-3.3z M12 14.1v6.1 M4.5 4.5l15 15",
        checklist: "M6 5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z M11 7.5h9.5 M6 14a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z M11 16.5h9.5 M4.9 7.6l.8.8 1.5-1.6",
        bullets: "M9.5 6.5H20 M9.5 12H20 M9.5 17.5H20 M4.8 6.5h.1 M4.8 12h.1 M4.8 17.5h.1",
        numbers: "M3.8 5.2l1.4-.9v4.4 M3.6 13c.2-1 2.6-1.2 2.5.4-.1.9-2.5 1.9-2.5 3.1h2.6 M9.5 6.5H20 M9.5 12H20 M9.5 17.5H20",
        attach: "M19 11.5l-7.2 7.2a4.5 4.5 0 0 1-6.4-6.4l7.8-7.8a3 3 0 0 1 4.2 4.2l-7.6 7.6a1.5 1.5 0 0 1-2.1-2.1l6.9-6.9",
        photo: "M4 5.5h16v13H4z M4 15l4.5-4.5 4 4 2.5-2.5 5 5 M15.5 9.2h.1",
        link: "M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1.2 1.2 M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1.2-1.2",
        share: "M8.5 9.5h-2v10h11v-10h-2 M12 3.5v11 M8.5 7L12 3.5 15.5 7",
        sidebar: "M3.5 5h17v14h-17z M9.5 5v14 M5.6 8.5h1.8 M5.6 11h1.8",
        more: "M5.5 12h.1 M12 12h.1 M18.5 12h.1",
        menu: "M4.5 7h15 M4.5 12h15 M4.5 17h15",
        back: "M15 4.5L7.5 12l7.5 7.5",
        right: "M9.5 6l6 6-6 6",
        down: "M6 9.5l6 6 6-6",
        check: "M5 12.5l4.5 4.5L19 7.5",
        close: "M6 6l12 12 M18 6L6 18",
        plus: "M12 5v14 M5 12h14",
        table: "M4 5h16v14H4z M4 10h16 M4 14.5h16 M10 5v14",
        export: "M12 4v11 M7.5 10.5L12 15l4.5-4.5 M5 19.5h14",
        duplicate: "M8.5 8.5h11v11h-11z M5 15.5v-11h11",
        sort: "M7.5 5v14 M4.5 16l3 3 3-3 M16.5 19V5 M13.5 8l3-3 3 3",
        undo: "M9 14L4.5 9.5 9 5 M4.5 9.5h10a5 5 0 0 1 0 10h-3",
        redo: "M15 14l4.5-4.5L15 5 M19.5 9.5h-10a5 5 0 0 0 0 10h3",
        indent: "M4 5.5h16 M11 10h9 M11 14h9 M4 18.5h16 M4 9.5L7 12l-3 2.5",
        outdent: "M4 5.5h16 M11 10h9 M11 14h9 M4 18.5h16 M7 9.5L4 12l3 2.5",
        code: "M8 7l-5 5 5 5 M16 7l5 5-5 5",
        mail: "M3.5 6h17v12h-17z M3.5 6.5l8.5 6.5 8.5-6.5",
        nearby: "M12 18.8h.1 M8.6 15.4a4.8 4.8 0 0 1 6.8 0 M5.4 12.2a9.3 9.3 0 0 1 13.2 0",
        reveal: "M3.5 7A1.5 1.5 0 0 1 5 5.5h4l2 2h7.5A1.5 1.5 0 0 1 20 9v1 M3.5 7v11h14.5l2.5-7.5H6.5L3.5 18",
        copy: "M8.5 8.5h11v11h-11z M5 15.5v-11h11",
        info: "M12 3.2a8.8 8.8 0 1 0 0 17.6 8.8 8.8 0 0 0 0-17.6z M12 10.8v5.4 M12 7.6v.1",
        warning: "M12 4.2L2.9 19.8h18.2z M12 10v4.6 M12 17.2v.1",
        text: "M5 6.5V5h14v1.5 M12 5v14 M9.5 19h5",
        style: "M3.5 18.5l5-13h1l5 13 M5.3 14h7.4 M15.5 11.6c.6-1 1.5-1.5 2.6-1.5 1.6 0 2.4.9 2.4 2.5v5.9 M20.5 14.2c-3.4-.2-5.2.6-5.2 2.3 0 1.1.8 1.9 2 1.9 1.6 0 3.2-1.1 3.2-3.3"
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
