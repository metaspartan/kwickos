import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: side
    property var app
    readonly property string none: String.fromCharCode(1)
    property string renaming: none
    color: Look.sidebar

    Rectangle {
        visible: !Look.win
        anchors.right: parent.right
        width: 1
        height: parent.height
        color: Look.mac ? (Look.light ? "#d9d9db" : "#000000") : Look.headerStroke
        z: 2
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Item {
            Layout.fillWidth: true
            Layout.preferredHeight: Math.max(Look.headerHeight, Touch.hit(44) + 8)
            Rectangle {
                visible: Look.gnu
                anchors.fill: parent
                color: Look.sidebar
                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.headerStroke }
            }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Look.win ? 12 : 10
                anchors.rightMargin: 8
                spacing: 4
                Btn {
                    visible: Look.win
                    Layout.fillWidth: true
                    primary: true
                    glyph: "compose"
                    text: "New note"
                    onClicked: { side.app.sidebarDrawer = false; side.app.newNote() }
                }
                ToolBtn {
                    visible: Look.gnu
                    glyph: "folderplus"
                    tip: "New Folder"
                    onClicked: side.app.newFolder("")
                }
                Text {
                    visible: Look.gnu
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: "Notes"
                    color: Look.text
                    font.family: Look.sans
                    font.pixelSize: 14
                    font.weight: Font.Bold
                }
                Item { visible: Look.mac; Layout.fillWidth: true }
                ToolBtn {
                    visible: !Look.win
                    glyph: "sidebar"
                    tip: "Hide Sidebar"
                    onClicked: side.app.hideSidebar()
                }
            }
        }

        ListView {
            id: lv
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: side.app.sideItems
            footer: Item { width: lv.width; height: Look.gnu ? Touch.homeInset + 8 : 8 }
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            header: Item {
                width: lv.width
                height: Look.mac ? 30 : Look.win ? 6 : 8
                Text {
                    visible: Look.mac
                    x: 18
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 6
                    text: "On My Computer"
                    color: Look.faint
                    font.family: Look.sans
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                }
            }
            delegate: Item {
                id: row
                required property var modelData
                required property int index
                readonly property bool on: side.app.folder === modelData.id
                readonly property bool user: modelData.id !== "*" && modelData.id !== "" && modelData.id !== ".trash"
                width: lv.width
                height: Touch.hit(Look.mac ? 28 : Look.win ? 36 : 38) + (modelData.gap ? 10 : 0)

                Rectangle {
                    id: bg
                    x: Look.win ? 6 : 10
                    width: parent.width - x * 2
                    y: row.modelData.gap ? 10 : 0
                    height: parent.height - y
                    radius: Look.mac ? 6 : Look.win ? 4 : 6
                    color: drop.containsDrag && row.modelData.id !== "*" ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.3) : row.on ? Look.selected : area.containsMouse && !Look.mac ? Look.hover : "transparent"
                    border.width: drop.containsDrag && row.modelData.id !== "*" ? 2 : 0
                    border.color: Look.accent

                    Rectangle {
                        visible: Look.win && row.on
                        width: 3
                        height: 16
                        radius: 1.5
                        color: Look.accent
                        anchors.left: parent.left
                        anchors.verticalCenter: parent.verticalCenter
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: (Look.mac ? 8 : 12) + row.modelData.depth * 14
                        anchors.rightMargin: 10
                        spacing: Look.mac ? 7 : 12
                        Glyph {
                            name: row.modelData.glyph
                            size: Look.mac ? 17 : 18
                            stroke: 1.6
                            color: row.modelData.id === ".trash" && Look.mac ? Look.glyph : Look.folderGlyph
                        }
                        Text {
                            visible: side.renaming !== row.modelData.id
                            Layout.fillWidth: true
                            text: row.modelData.name
                            color: Look.text
                            font.family: Look.sans
                            font.pixelSize: Look.uiSize
                            font.weight: row.on && !Look.mac ? Font.DemiBold : Font.Normal
                            elide: Text.ElideRight
                        }
                        Rectangle {
                            visible: side.renaming === row.modelData.id
                            Layout.fillWidth: true
                            implicitHeight: 22
                            radius: 4
                            color: Look.mac ? (Look.light ? "#ffffff" : "#1e1e1e") : Look.field
                            border.width: 2
                            border.color: Qt.rgba(Look.systemAccent.r, Look.systemAccent.g, Look.systemAccent.b, 0.6)
                            TextInput {
                                id: rename
                                anchors.fill: parent
                                anchors.leftMargin: 5
                                anchors.rightMargin: 5
                                verticalAlignment: TextInput.AlignVCenter
                                color: Look.text
                                font.family: Look.sans
                                font.pixelSize: Look.uiSize
                                selectByMouse: true
                                selectionColor: Look.selection
                                clip: true
                                property bool done: false
                                onVisibleChanged: if (visible) { done = false; text = row.modelData.name; forceActiveFocus(); selectAll() }
                                onAccepted: { done = true; side.renaming = side.none; side.app.renameFolder(row.modelData.id, text) }
                                onActiveFocusChanged: if (!activeFocus && visible && !done) { done = true; side.renaming = side.none; side.app.renameFolder(row.modelData.id, text) }
                                Keys.onEscapePressed: { done = true; side.renaming = side.none }
                            }
                        }
                        Text {
                            visible: row.modelData.count > 0 && side.renaming !== row.modelData.id
                            text: row.modelData.count
                            color: Look.faint
                            font.family: Look.sans
                            font.pixelSize: Look.mac ? 12 : 12
                        }
                    }
                }

                MouseArea {
                    id: area
                    anchors.fill: bg
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    cursorShape: Qt.PointingHandCursor
                    onClicked: function (m) {
                        side.app.pickFolder(row.modelData.id)
                        if (m.button === Qt.RightButton)
                            side.app.folderMenu(row.modelData, area, m.x, m.y)
                        else
                            side.app.sidebarDrawer = false
                    }
                    onDoubleClicked: if (row.user) side.renaming = row.modelData.id
                }

                DropArea {
                    id: drop
                    anchors.fill: bg
                    keys: ["kwick-note"]
                    enabled: row.modelData.id !== "*"
                    onDropped: function (d) {
                        side.app.dropOnFolder(row.modelData.id)
                        d.accept()
                    }
                }
            }
        }

        Rectangle {
            visible: !Look.gnu
            Layout.fillWidth: true
            Layout.preferredHeight: Touch.hit(Look.mac ? 40 : 46)
            Layout.bottomMargin: Touch.homeInset
            color: "transparent"
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Look.mac ? 14 : 12
                anchors.rightMargin: 10
                Rectangle {
                    implicitWidth: nf.implicitWidth + 14
                    implicitHeight: Touch.hit(26)
                    radius: Look.controlRadius
                    color: nfa.pressed ? Look.pressed : nfa.containsMouse ? Look.hover : "transparent"
                    RowLayout {
                        id: nf
                        anchors.centerIn: parent
                        spacing: 6
                        Glyph { name: Look.mac ? "plus" : "folderplus"; size: Look.mac ? 14 : 17; stroke: 1.8; color: Look.sub }
                        Text { text: "New Folder"; color: Look.sub; font.family: Look.sans; font.pixelSize: Look.uiSize }
                    }
                    MouseArea { id: nfa; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: side.app.newFolder("") }
                }
                Item { Layout.fillWidth: true }
            }
        }
    }
}
