import QtQuick
import "file:///usr/share/kwick/qml/touch"

Item {
    id: st
    property var columns: []
    property var rows: []
    property var shown: []
    property string empty: ""
    readonly property bool live: visible && !Mon.hidden
    readonly property real fixedWidth: {
        let w = 0
        for (const c of columns)
            if (c.w > 0) w += c.w
        return w
    }
    readonly property real inset: Look.mac ? 0 : 6
    readonly property int rowHeight: Touch.hit(Look.mac ? 22 : Look.win ? 34 : 32)

    onRowsChanged: if (live) shown = rows
    onLiveChanged: if (live) shown = rows
    Component.onCompleted: if (live) shown = rows

    function colWidth(c) {
        return c.w > 0 ? c.w : Math.max(140, width - fixedWidth - inset * 2)
    }

    Rectangle {
        id: head
        width: parent.width
        height: Touch.hit(Look.mac ? 24 : 32)
        color: Look.mac ? Look.window : "transparent"
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.line }
        Row {
            x: st.inset
            height: parent.height
            Repeater {
                model: st.columns
                delegate: Item {
                    required property var modelData
                    required property int index
                    width: st.colWidth(modelData)
                    height: head.height
                    Rectangle {
                        visible: Look.mac && parent.index > 0
                        width: 1
                        height: parent.height - 8
                        anchors.verticalCenter: parent.verticalCenter
                        color: Look.line
                    }
                    Text {
                        anchors.fill: parent
                        anchors.leftMargin: 8
                        anchors.rightMargin: 10
                        verticalAlignment: Text.AlignVCenter
                        horizontalAlignment: parent.modelData.align === "right" ? Text.AlignRight : Text.AlignLeft
                        text: parent.modelData.title
                        color: Look.win ? Look.sub : Look.text
                        elide: Text.ElideRight
                        font.family: Look.sans
                        font.pixelSize: Look.mac ? 11 : 12
                        font.weight: Look.mac || Look.gnu ? Font.DemiBold : Font.Normal
                    }
                }
            }
        }
    }

    ListView {
        id: lv
        anchors.top: head.bottom
        anchors.topMargin: Look.mac ? 0 : 4
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        model: st.shown.length
        Text {
            anchors.centerIn: parent
            visible: st.shown.length === 0 && st.empty !== ""
            text: st.empty
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: Look.body
        }
        delegate: Item {
            id: r
            required property int index
            readonly property var rowData: st.shown[index] || ({})
            width: lv.width
            height: st.rowHeight
            Rectangle {
                visible: Look.mac
                anchors.fill: parent
                color: r.index % 2 ? Look.stripe : "transparent"
            }
            Rectangle {
                visible: !Look.mac && ha.containsMouse
                anchors.fill: parent
                anchors.leftMargin: st.inset
                anchors.rightMargin: st.inset
                anchors.topMargin: 1
                anchors.bottomMargin: 1
                radius: Look.win ? 4 : 6
                color: Look.hover
            }
            Row {
                x: st.inset
                height: parent.height
                Repeater {
                    model: st.columns
                    delegate: Item {
                        id: cell
                        required property var modelData
                        width: st.colWidth(modelData)
                        height: r.height
                        StackBar {
                            visible: !!cell.modelData.bar
                            anchors.verticalCenter: parent.verticalCenter
                            x: 8
                            width: parent.width - 18
                            implicitHeight: 6
                            total: 1
                            parts: cell.modelData.bar ? [{ v: cell.modelData.bar(r.rowData), c: cell.modelData.bar(r.rowData) > 0.9 ? Look.bad : Look.accent }] : []
                        }
                        Text {
                            visible: !cell.modelData.bar
                            anchors.fill: parent
                            anchors.leftMargin: 8
                            anchors.rightMargin: 10
                            verticalAlignment: Text.AlignVCenter
                            horizontalAlignment: cell.modelData.align === "right" ? Text.AlignRight : Text.AlignLeft
                            text: cell.modelData.fmt ? cell.modelData.fmt(r.rowData) : ""
                            color: Look.text
                            elide: Text.ElideRight
                            font.family: Look.sans
                            font.pixelSize: Look.body
                            font.features: { "tnum": 1 }
                        }
                    }
                }
            }
            MouseArea { id: ha; anchors.fill: parent; hoverEnabled: true }
        }
    }
}
