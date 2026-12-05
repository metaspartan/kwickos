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
        keypad: "M6 5.2a1.3 1.3 0 1 0 .01 0z M12 5.2a1.3 1.3 0 1 0 .01 0z M18 5.2a1.3 1.3 0 1 0 .01 0z M6 10.6a1.3 1.3 0 1 0 .01 0z M12 10.6a1.3 1.3 0 1 0 .01 0z M18 10.6a1.3 1.3 0 1 0 .01 0z M6 16a1.3 1.3 0 1 0 .01 0z M12 16a1.3 1.3 0 1 0 .01 0z M18 16a1.3 1.3 0 1 0 .01 0z M12 20.6a1.3 1.3 0 1 0 .01 0z",
        recents: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17z M12 7.5v4.8l3.2 2",
        messages: "M4.5 6.2A2.2 2.2 0 0 1 6.7 4h10.6a2.2 2.2 0 0 1 2.2 2.2v8.2a2.2 2.2 0 0 1-2.2 2.2H10l-4.2 3.2v-3.2h-.3A1 1 0 0 1 4.5 15.6z",
        contacts: "M12 11.2a3.6 3.6 0 1 0 0-7.2 3.6 3.6 0 0 0 0 7.2z M5.2 19.6c.7-3.4 3.4-5.4 6.8-5.4s6.1 2 6.8 5.4",
        handset: "M6.8 3.8c.8 0 1.5.4 1.9 1.1l1.7 3.3c.3.7.2 1.5-.3 2l-1.5 1.7a12.5 12.5 0 0 0 5.5 5.5l1.7-1.5c.5-.5 1.3-.6 2-.3l3.3 1.7c.7.4 1.1 1.1 1.1 1.9v1.8c0 1.4-1.2 2.5-2.6 2.3-7.8-.9-14.1-7.2-15-15-.2-1.4.9-2.6 2.3-2.6z",
        hangup: "M3.2 14.3c2.4-2.4 5.5-3.6 8.8-3.6s6.4 1.2 8.8 3.6c.8.8.8 2.1 0 2.9l-1.1 1.1c-.7.7-1.9.8-2.7.2l-2.3-1.7a1.5 1.5 0 0 1-.6-1.2v-1.2c-1.4-.3-2.8-.3-4.2 0v1.2c0 .5-.2.9-.6 1.2l-2.3 1.7c-.8.6-2 .5-2.7-.2l-1.1-1.1c-.8-.8-.8-2.1 0-2.9z",
        micoff: "M9.2 6.8a2.8 2.8 0 0 1 5.6 0v4.4a2.8 2.8 0 0 1-5.6 0z M6.2 11.5a5.8 5.8 0 0 0 11.6 0 M12 17.3v3.2 M9 20.5h6 M4.2 4.2l15.6 15.6",
        speaker: "M4.5 9.5h3.6l4.6-3.8v12.6l-4.6-3.8H4.5z M15.8 8.8a4.5 4.5 0 0 1 0 6.4 M18.3 6.3a8 8 0 0 1 0 11.4",
        pause: "M8.2 5.5v13 M15.8 5.5v13",
        plus: "M12 5v14 M5 12h14",
        backspace: "M9.5 6.5h9a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-9L4.5 12z M12 9.8l4.4 4.4 M16.4 9.8L12 14.2",
        send: "M4.5 12h14.5 M13.2 6.2L19 12l-5.8 5.8",
        back: "M15 5L8 12l7 7",
        search: "M10.5 4.5a6 6 0 1 0 0 12 6 6 0 0 0 0-12z M15.2 15.2l4.5 4.5",
        trash: "M5 7h14 M9.5 7V4.8h5V7 M7 7l1 12.5h8L17 7",
        incoming: "M17.5 6.5l-11 11 M6.5 10.5v7h7",
        outgoing: "M6.5 17.5l11-11 M10.5 6.5h7v7",
        missed: "M5.5 7.5l6.5 6.5 6.5-6.5 M13.5 7.5h5v5",
        check: "M5 12.5l4.5 4.5L19 7.5",
        close: "M6 6l12 12 M18 6L6 18",
        sim: "M7 3.8h6.8l3.7 3.7v12.7H7z M10 11.5h4v4.8h-4z"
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
