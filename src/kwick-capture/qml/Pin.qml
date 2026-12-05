import QtQuick
import KwickCapture

Item {
    id: root
    property int key: 0
    property string source
    property string path
    property real imageWidth: 400
    property real imageHeight: 300
    property int margin: 18
    property real zoom: 1
    property real fade: 1
    property bool menuOpen: false

    Palette { id: pal }

    focus: true
    Component.onCompleted: forceActiveFocus()

    function fit() {
        const w = Math.round(imageWidth * zoom) + 2 * margin
        const h = Math.round(imageHeight * zoom) + 2 * margin
        Capture.pinResize(root.Window.window, menuOpen ? Math.max(w, 240) : w, menuOpen ? Math.max(h, 340) : h)
    }
    onMenuOpenChanged: {
        fit()
        syncMask()
    }
    function syncMask() {
        const rects = [Qt.rect(card.x - 12, card.y - 12, card.width + 24, card.height + 24)]
        if (menuOpen)
            rects.push(Qt.rect(pinMenu.x - 6, pinMenu.y - 6, pinMenu.width + 12, pinMenu.height + 12))
        Capture.setMask(root.Window.window, rects)
    }
    onWidthChanged: syncMask()
    onHeightChanged: syncMask()

    function resizeTo(z) {
        zoom = Math.max(0.2, Math.min(4, z))
        fit()
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            if (menuOpen)
                menuOpen = false
            else
                Capture.closeWindow(root.Window.window)
        } else if (event.matches(StandardKey.Copy)) {
            Capture.pinCopy(root.key)
        } else if (event.key === Qt.Key_Plus || event.key === Qt.Key_Equal) {
            resizeTo(zoom * 1.15)
        } else if (event.key === Qt.Key_Minus) {
            resizeTo(zoom / 1.15)
        } else if (event.key === Qt.Key_0) {
            resizeTo(1)
        } else {
            return
        }
        event.accepted = true
    }

    Item {
        id: card
        x: root.margin
        y: root.margin
        width: Math.round(root.imageWidth * root.zoom)
        height: Math.round(root.imageHeight * root.zoom)
        opacity: root.fade

        Repeater {
            model: pal.efficient ? 0 : 6
            Rectangle {
                required property int index
                readonly property real spread: (index + 1) * 2.5
                x: -spread
                y: -spread + 4 + index
                width: card.width + 2 * spread
                height: card.height + 2 * spread
                radius: 6 + spread
                color: "transparent"
                border.width: 2.5
                border.color: Qt.rgba(0, 0, 0, 0.1 * (1 - index / 6))
            }
        }

        Image {
            anchors.fill: parent
            source: root.source
            sourceSize: Qt.size(Math.min(pal.efficient ? 1200 : 2400, Math.max(1, root.imageWidth * 2)), Math.min(pal.efficient ? 1200 : 2400, Math.max(1, root.imageHeight * 2)))
            asynchronous: true
            smooth: true
            mipmap: !pal.efficient
            fillMode: Image.Stretch
        }

        Rectangle {
            anchors.fill: parent
            color: "transparent"
            radius: 2
            border.width: 1
            border.color: area.containsMouse || root.menuOpen ? pal.accent : Qt.rgba(1, 1, 1, 0.25)
        }
    }

    MouseArea {
        id: area
        property point last
        property bool moved: false
        anchors.fill: card
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        onPressed: mouse => {
            root.forceActiveFocus()
            if (mouse.button === Qt.RightButton) {
                root.menuOpen = !root.menuOpen
                return
            }
            root.menuOpen = false
            moved = false
            last = mapToGlobal(mouse.x, mouse.y)
            if (!Capture.layered)
                root.Window.window.startSystemMove()
        }
        onPositionChanged: mouse => {
            if (!pressed || !Capture.layered || !(mouse.buttons & Qt.LeftButton))
                return
            const now = mapToGlobal(mouse.x, mouse.y)
            const dx = Math.round(now.x - last.x)
            const dy = Math.round(now.y - last.y)
            if (dx !== 0 || dy !== 0) {
                moved = true
                Capture.pinMove(root.Window.window, dx, dy)
                last = Qt.point(last.x + dx, last.y + dy)
            }
        }
        onDoubleClicked: Capture.closeWindow(root.Window.window)
        onWheel: wheel => {
            if (wheel.modifiers & Qt.ControlModifier)
                root.fade = Math.max(0.2, Math.min(1, root.fade + (wheel.angleDelta.y > 0 ? 0.1 : -0.1)))
            else
                root.resizeTo(root.zoom * (wheel.angleDelta.y > 0 ? 1.1 : 1 / 1.1))
        }
    }

    Rectangle {
        visible: area.containsMouse || closeArea.containsMouse
        x: root.margin - 9
        y: root.margin - 9
        width: 22
        height: 22
        radius: 11
        color: pal.dark ? "#3a3a3c" : "#ffffff"
        border.width: 1
        border.color: pal.border
        Glyph {
            anchors.centerIn: parent
            name: "close"
            width: 10
            height: 10
            tint: pal.label
        }
        MouseArea {
            id: closeArea
            anchors.fill: parent
            anchors.margins: -4
            hoverEnabled: true
            onClicked: Capture.closeWindow(root.Window.window)
        }
    }

    Rectangle {
        visible: (area.containsMouse || closeArea.containsMouse) && Math.abs(root.zoom - 1) > 0.01
        anchors.right: card.right
        anchors.bottom: card.bottom
        anchors.margins: 6
        width: zoomText.implicitWidth + 14
        height: 22
        radius: 11
        color: Qt.rgba(0, 0, 0, 0.55)
        Text {
            id: zoomText
            anchors.centerIn: parent
            text: Math.round(root.zoom * 100) + "%"
            color: "#ffffff"
            font.family: pal.sans
            font.pixelSize: 11
            font.weight: Font.Medium
        }
    }

    PanelBox {
        id: pinMenu
        visible: root.menuOpen
        x: Math.min(root.width - width - 4, root.margin + 8)
        y: Math.min(root.height - height - 4, root.margin + 8)
        width: 196
        height: menuColumn.implicitHeight + 12
        radius: 9
        fill: pal.menu
        Column {
            id: menuColumn
            x: 6
            y: 6
            width: parent.width - 12
            MenuRow { text: "Copy"; onTriggered: { root.menuOpen = false; Capture.pinCopy(root.key) } }
            MenuRow { text: "Save As…"; onTriggered: { root.menuOpen = false; Capture.pinSave(root.key) } }
            MenuRow { text: "Open in Markup"; onTriggered: { root.menuOpen = false; Capture.pinMarkup(root.key) } }
            MenuRow { header: true; text: "Opacity" }
            MenuRow { text: "100%"; checked: root.fade > 0.95; onTriggered: { root.menuOpen = false; root.fade = 1 } }
            MenuRow { text: "75%"; checked: Math.abs(root.fade - 0.75) < 0.05; onTriggered: { root.menuOpen = false; root.fade = 0.75 } }
            MenuRow { text: "50%"; checked: Math.abs(root.fade - 0.5) < 0.05; onTriggered: { root.menuOpen = false; root.fade = 0.5 } }
            MenuRow { header: true; text: "Size" }
            MenuRow { text: "Actual Size"; checked: Math.abs(root.zoom - 1) < 0.01; onTriggered: { root.menuOpen = false; root.resizeTo(1) } }
            MenuRow { text: "Half Size"; checked: Math.abs(root.zoom - 0.5) < 0.01; onTriggered: { root.menuOpen = false; root.resizeTo(0.5) } }
            Rectangle { width: parent.width; height: 9; color: "transparent"; Rectangle { anchors.centerIn: parent; width: parent.width - 12; height: 1; color: pal.hairline } }
            MenuRow { text: "Close"; onTriggered: Capture.closeWindow(root.Window.window) }
        }
    }
}
