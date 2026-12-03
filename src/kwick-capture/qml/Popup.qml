import QtQuick
import KwickCapture

Item {
    id: popup
    property var items: []
    property bool shown: false
    property real menuX: 0
    property real menuY: 0
    property real minWidth: 180
    property int current: -1
    z: 1000
    visible: shown

    Look { id: look }

    function open(anchor, list, width) {
        items = list
        minWidth = width || 180
        current = -1
        const p = anchor.mapToItem(popup, 0, anchor.height + 4)
        const h = box.implicitHeight
        const w = Math.max(minWidth, box.implicitWidth)
        menuX = Math.max(8, Math.min(p.x, popup.width - w - 8))
        menuY = p.y + h > popup.height - 8 ? Math.max(8, p.y - anchor.height - 8 - h) : p.y
        shown = true
        popup.forceActiveFocus()
    }
    function openAt(px, py, list) {
        items = list
        minWidth = 200
        current = -1
        const h = box.implicitHeight
        const w = Math.max(minWidth, box.implicitWidth)
        menuX = Math.max(8, Math.min(px, popup.width - w - 8))
        menuY = Math.max(8, Math.min(py, popup.height - h - 8))
        shown = true
        popup.forceActiveFocus()
    }
    function close() {
        shown = false
    }
    function trigger(item) {
        shown = false
        if (item && item.act)
            item.act()
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            close()
        } else if (event.key === Qt.Key_Down || event.key === Qt.Key_Up) {
            const step = event.key === Qt.Key_Down ? 1 : -1
            let i = current
            for (let n = 0; n < items.length; ++n) {
                i = (i + step + items.length) % items.length
                if (!items[i].separator && items[i].enabled !== false)
                    break
            }
            current = i
        } else if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter) && current >= 0) {
            trigger(items[current])
        } else {
            return
        }
        event.accepted = true
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        onPressed: popup.close()
        onWheel: wheel => wheel.accepted = true
    }

    Repeater {
        model: look.mac || look.gnu ? 5 : 3
        Rectangle {
            required property int index
            readonly property real spread: (index + 1) * 2.5
            x: box.x - spread
            y: box.y - spread + 3 + index
            width: box.width + 2 * spread
            height: box.height + 2 * spread
            radius: box.radius + spread
            color: "transparent"
            border.width: 2.5
            border.color: Qt.rgba(0, 0, 0, (look.light ? 0.035 : 0.08) * (1 - index / 5))
        }
    }

    Rectangle {
        id: box
        x: popup.menuX
        y: popup.menuY
        width: Math.max(popup.minWidth, column.implicitWidth + 12)
        height: implicitHeight
        implicitWidth: column.implicitWidth + 12
        implicitHeight: column.implicitHeight + 10
        radius: look.mac ? 8 : look.win ? 8 : 10
        color: look.popup
        border.width: 1
        border.color: look.popupStroke

        MouseArea {
            anchors.fill: parent
        }

        Column {
            id: column
            x: 5
            y: 5
            width: box.width - 10
            Repeater {
                model: popup.items
                Item {
                    id: entry
                    required property var modelData
                    required property int index
                    readonly property bool separator: modelData.separator === true
                    readonly property bool usable: !separator && modelData.enabled !== false
                    readonly property bool lit: usable && (hit.containsMouse || popup.current === index)
                    width: column.width
                    implicitWidth: label.implicitWidth + 64
                    height: separator ? 9 : (look.win ? 34 : look.gnu ? 34 : 26)

                    Rectangle {
                        visible: entry.separator
                        anchors.verticalCenter: parent.verticalCenter
                        x: 8
                        width: parent.width - 16
                        height: 1
                        color: look.line
                    }
                    Rectangle {
                        visible: !entry.separator
                        anchors.fill: parent
                        radius: look.mac ? 5 : 4
                        color: entry.lit ? (look.mac ? look.accent : look.hover) : "transparent"
                    }
                    Rectangle {
                        visible: look.win && entry.lit
                        x: 2
                        width: 3
                        height: 16
                        radius: 1.5
                        anchors.verticalCenter: parent.verticalCenter
                        color: look.accent
                    }
                    Glyph {
                        visible: !entry.separator && (entry.modelData.checked === true || (entry.modelData.icon || "") !== "")
                        name: entry.modelData.checked === true ? "check" : (entry.modelData.icon || "")
                        width: 15
                        height: 15
                        x: 9
                        anchors.verticalCenter: parent.verticalCenter
                        tint: entry.lit && look.mac ? "#ffffff" : entry.modelData.destructive ? look.bad : look.text
                        opacity: entry.usable ? 1 : 0.4
                    }
                    Text {
                        id: label
                        visible: !entry.separator
                        x: 32
                        width: parent.width - 40
                        anchors.verticalCenter: parent.verticalCenter
                        text: entry.modelData.text || ""
                        color: entry.lit && look.mac ? "#ffffff" : entry.modelData.destructive ? look.bad : look.text
                        opacity: entry.usable ? 1 : 0.4
                        font.family: look.sans
                        font.pixelSize: look.uiSize
                        elide: Text.ElideRight
                    }
                    MouseArea {
                        id: hit
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: entry.usable
                        onClicked: popup.trigger(entry.modelData)
                    }
                }
            }
        }
    }
}
