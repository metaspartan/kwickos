import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

Popup {
    id: menu
    property var items: []
    signal picked(string id)
    padding: Look.win ? 4 : 5
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    implicitWidth: Math.max(200, col.implicitWidth + padding * 2)
    height: parent ? Math.min(implicitHeight, parent.height - 8) : implicitHeight

    function openAt(item, x, y) {
        const p = item.mapToItem(menu.parent, x, y)
        menu.x = Math.max(4, Math.min(p.x, menu.parent.width - menu.implicitWidth - 4))
        menu.y = Math.max(4, Math.min(p.y, menu.parent.height - menu.implicitHeight - 4))
        menu.open()
    }

    background: Rectangle {
        radius: Look.mac ? 9 : Look.win ? 8 : 10
        color: Look.popup
        border.width: 1
        border.color: Look.light ? Qt.rgba(0, 0, 0, 0.12) : Qt.rgba(1, 1, 1, 0.1)
    }

    contentItem: Flickable {
        implicitWidth: col.implicitWidth
        implicitHeight: col.implicitHeight
        contentWidth: width
        contentHeight: col.implicitHeight
        interactive: contentHeight > height + 1
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

        ColumnLayout {
            id: col
            width: parent.width
            spacing: 0
            Repeater {
                model: menu.items
                delegate: Item {
                    id: entry
                    required property var modelData
                    readonly property bool sep: !!modelData.separator
                    readonly property bool head: !!modelData.header
                    Layout.fillWidth: true
                    implicitWidth: label.implicitWidth + 56
                    implicitHeight: sep ? 9 : head ? 24 : Touch.hit(Look.win ? 32 : Look.mac ? 24 : 30)
                    Rectangle {
                        visible: entry.sep
                        anchors.verticalCenter: parent.verticalCenter
                        x: 8
                        width: parent.width - 16
                        height: 1
                        color: Look.line
                    }
                    Rectangle {
                        visible: !entry.sep && !entry.head
                        anchors.fill: parent
                        radius: Look.mac ? 5 : Look.win ? 4 : 6
                        color: area.containsMouse && entry.modelData.enabled !== false ? (Look.mac ? Look.fill : Look.hover) : "transparent"
                    }
                    Glyph {
                        visible: !!entry.modelData.checked
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        name: "check"
                        size: 13
                        stroke: 2
                        color: area.containsMouse && Look.mac ? "#ffffff" : Look.text
                    }
                    Text {
                        id: label
                        visible: !entry.sep
                        x: 28
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.label || ""
                        color: entry.head ? Look.sub : entry.modelData.enabled === false ? Look.faint : area.containsMouse && Look.mac ? "#ffffff" : entry.modelData.danger ? Look.bad : Look.text
                        font.family: Look.sans
                        font.pixelSize: entry.head ? Look.small : Look.body
                        font.weight: entry.head ? Font.DemiBold : Font.Normal
                    }
                    MouseArea {
                        id: area
                        anchors.fill: parent
                        enabled: !entry.sep && !entry.head && entry.modelData.enabled !== false
                        hoverEnabled: true
                        onClicked: {
                            menu.close()
                            menu.picked(entry.modelData.id)
                        }
                    }
                }
            }
        }
    }
}
