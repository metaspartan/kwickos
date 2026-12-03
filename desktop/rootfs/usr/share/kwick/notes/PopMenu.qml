import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

Popup {
    id: m
    property var items: []
    property var subItems: []
    property int current: -1
    property real subY: 0
    property real minWidth: 200
    readonly property int rowH: Touch.hit(Look.mac ? 24 : 32)
    readonly property color highlight: Look.mac ? Look.systemAccent : Look.hover
    readonly property color highlightText: Look.mac ? "#ffffff" : Look.text

    parent: Overlay.overlay
    height: Math.min(implicitHeight, Overlay.overlay ? Overlay.overlay.height - 12 : implicitHeight)
    padding: Look.mac ? 5 : 4
    modal: false
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 90 } }
    exit: Transition { NumberAnimation { property: "opacity"; to: 0; duration: 80 } }

    function show(item, px, py) {
        const p = item.mapToItem(null, px, py)
        const w = Math.max(m.minWidth, col.implicitWidth + m.leftPadding + m.rightPadding)
        const ow = Overlay.overlay ? Overlay.overlay.width : 10000
        const oh = Overlay.overlay ? Overlay.overlay.height : 10000
        const h = Math.min(col.implicitHeight + m.topPadding + m.bottomPadding, oh - 12)
        m.x = Math.max(6, Math.min(p.x, ow - w - 6))
        m.y = Math.max(6, p.y + h > oh - 6 ? p.y - h : p.y)
        m.current = -1
        m.subItems = []
        m.open()
    }

    function activate(i) {
        const it = m.items[i]
        if (!it || it.separator || it.header || it.enabled === false)
            return
        if (it.sub) {
            m.subItems = it.sub
            m.current = i
            return
        }
        m.close()
        if (it.act)
            it.act()
    }

    onClosed: subItems = []

    background: Rectangle {
        radius: Look.mac ? 8 : Look.win ? 8 : 12
        color: Look.popup
        border.width: 1
        border.color: Look.popupStroke
        Rectangle {
            z: -1
            anchors.fill: parent
            anchors.topMargin: 3
            anchors.margins: -1
            radius: parent.radius + 1
            color: Qt.rgba(0, 0, 0, Look.light ? 0.06 : 0.25)
        }
    }

    component Row_: Rectangle {
        id: r
        property var it
        property int idx
        property bool sub: false
        readonly property bool hot: hov.containsMouse || (!sub && m.current === idx && m.subItems.length > 0 && !!it.sub)
        readonly property bool off: it.enabled === false
        Layout.fillWidth: true
        implicitHeight: it.separator ? (Look.mac ? 11 : 9) : it.header ? m.rowH - 2 : m.rowH
        implicitWidth: rl.implicitWidth + 24
        radius: Look.mac ? 5 : Look.win ? 4 : 6
        color: !it.separator && !it.header && !off && hot ? m.highlight : "transparent"
        Rectangle {
            visible: !!r.it.separator
            anchors.verticalCenter: parent.verticalCenter
            x: Look.mac ? 8 : 0
            width: parent.width - x * 2
            height: 1
            color: Look.light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.12)
        }
        RowLayout {
            id: rl
            visible: !r.it.separator
            anchors.fill: parent
            anchors.leftMargin: Look.mac ? 8 : 10
            anchors.rightMargin: Look.mac ? 8 : 10
            spacing: 8
            Item {
                visible: r.it.checked !== undefined
                implicitWidth: 14
                implicitHeight: 14
                Glyph { anchors.centerIn: parent; visible: r.it.checked === true; name: "check"; size: 13; stroke: 2.2; color: r.hot && Look.mac ? m.highlightText : Look.text }
            }
            Glyph {
                visible: !!r.it.glyph
                name: r.it.glyph || ""
                size: 16
                stroke: 1.6
                color: r.off ? Look.faint : r.hot && Look.mac ? m.highlightText : r.it.danger ? Look.bad : Look.glyph
            }
            Text {
                Layout.fillWidth: true
                text: r.it.header || r.it.text || ""
                color: r.it.header ? Look.sub : r.off ? Look.faint : r.hot && Look.mac ? m.highlightText : r.it.danger ? Look.bad : Look.text
                font.family: Look.sans
                font.pixelSize: r.it.header ? 11 : Look.mac ? 13 : 14
                font.weight: r.it.header ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
            }
            Text {
                visible: !!r.it.shortcut
                text: r.it.shortcut || ""
                color: r.hot && Look.mac ? Qt.rgba(1, 1, 1, 0.8) : Look.faint
                font.family: Look.sans
                font.pixelSize: Look.mac ? 13 : 12
            }
            Glyph {
                visible: !!r.it.sub
                name: "right"
                size: 11
                stroke: 2
                color: r.hot && Look.mac ? m.highlightText : Look.sub
            }
        }
        MouseArea {
            id: hov
            anchors.fill: parent
            hoverEnabled: true
            enabled: !r.it.separator && !r.it.header
            onEntered: {
                if (r.sub)
                    return
                m.current = r.idx
                if (r.it.sub && !r.off) {
                    m.subY = r.y
                    m.subItems = r.it.sub
                } else {
                    m.subItems = []
                }
            }
            onClicked: {
                if (r.off)
                    return
                if (r.sub) {
                    m.close()
                    if (r.it.act)
                        r.it.act()
                    return
                }
                if (r.it.sub) {
                    m.subY = r.y
                    m.subItems = r.it.sub
                    return
                }
                m.activate(r.idx)
            }
        }
    }

    contentItem: Flickable {
        id: flick
        implicitWidth: col.implicitWidth
        implicitHeight: col.implicitHeight
        contentWidth: width
        contentHeight: col.implicitHeight
        interactive: contentHeight > height + 1
        clip: interactive
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar { policy: flick.interactive ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }
        Keys.onUpPressed: {
            let i = m.current
            do { i = (i - 1 + m.items.length) % m.items.length } while ((m.items[i].separator || m.items[i].header || m.items[i].enabled === false) && i !== m.current)
            m.current = i
        }
        Keys.onDownPressed: {
            let i = m.current
            do { i = (i + 1) % m.items.length } while ((m.items[i].separator || m.items[i].header || m.items[i].enabled === false) && i !== m.current)
            m.current = i
        }
        Keys.onReturnPressed: m.activate(m.current)
        Keys.onEnterPressed: m.activate(m.current)
        ColumnLayout {
            id: col
            width: flick.width
            spacing: 0
            Repeater {
                model: m.items
                delegate: Row_ {
                    required property var modelData
                    required property int index
                    it: modelData
                    idx: index
                    color: !modelData.separator && !modelData.header && modelData.enabled !== false && (hot || m.current === index) ? m.highlight : "transparent"
                }
            }
        }
    }

    Popup {
        id: sub
        visible: m.opened && m.subItems.length > 0
        x: m.width - 4
        y: m.subY - 4 - flick.contentY
        padding: m.padding
        closePolicy: Popup.NoAutoClose
        background: Rectangle { radius: Look.mac ? 8 : Look.win ? 8 : 12; color: Look.popup; border.width: 1; border.color: Look.popupStroke }
        contentItem: ColumnLayout {
            spacing: 0
            Repeater {
                model: m.subItems
                delegate: Row_ {
                    required property var modelData
                    required property int index
                    it: modelData
                    idx: index
                    sub: true
                    Layout.minimumWidth: 180
                }
            }
        }
    }
}
