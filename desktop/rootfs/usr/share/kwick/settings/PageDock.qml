import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    Rectangle {
        visible: !Sys.dockAvailable
        Layout.fillWidth: true
        implicitHeight: nrow.implicitHeight + 28
        radius: 12
        color: Theme.warnBg
        border.width: 1
        border.color: "#55ff9f0a"
        RowLayout {
            id: nrow
            anchors.fill: parent
            anchors.margins: 14
            spacing: 12
            Rectangle { width: 8; height: 8; radius: 4; color: Theme.warn }
            Text {
                Layout.fillWidth: true
                text: "The kwick-dock tool is not installed yet. Changes here are shown but not applied."
                color: Theme.warnText
                font.family: Theme.sans
                font.pixelSize: 13
                wrapMode: Text.WordWrap
            }
        }
    }

    SectionTitle { text: "POSITION ON SCREEN" }
    RowLayout {
        Layout.fillWidth: true
        spacing: page.width < 460 ? 8 : 14
        Repeater {
            model: [{ id: "left", name: "Left" }, { id: "bottom", name: "Bottom" }, { id: "right", name: "Right" }]
            delegate: Rectangle {
                id: pos
                required property var modelData
                readonly property bool on: Sys.dockPosition === modelData.id
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                implicitHeight: page.width < 460 ? 116 : 150
                radius: 14
                color: Theme.card
                border.width: on ? 2 : 1
                border.color: on ? Theme.accent : Theme.line
                ColumnLayout {
                    anchors.fill: parent
                    anchors.margins: page.width < 460 ? 8 : 12
                    spacing: page.width < 460 ? 6 : 8
                    Rectangle {
                        id: scr
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        radius: 8
                        clip: true
                        layer.enabled: true
                        layer.smooth: true
                        layer.effect: MultiEffect { maskEnabled: true; maskSource: roundMask8; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                        Rectangle { id: roundMask8; width: parent.width; height: parent.height; radius: parent.radius; visible: false; layer.enabled: true }
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop { position: 0; color: "#1a1440" }
                            GradientStop { position: 0.55; color: "#2b1d6b" }
                            GradientStop { position: 1; color: "#0f6b78" }
                        }
                        Rectangle {
                            x: parent.width * 0.26
                            y: parent.height * 0.18
                            width: parent.width * 0.46
                            height: parent.height * 0.46
                            radius: 4
                            color: "#323232"
                            border.width: 1
                            border.color: "#26ffffff"
                        }
                        Rectangle {
                            readonly property bool vert: pos.modelData.id !== "bottom"
                            width: vert ? 12 : parent.width * 0.5
                            height: vert ? parent.height * 0.6 : 12
                            radius: 6
                            color: "#66ffffff"
                            border.width: 1
                            border.color: "#40ffffff"
                            x: pos.modelData.id === "left" ? 5 : pos.modelData.id === "right" ? parent.width - width - 5 : (parent.width - width) / 2
                            y: vert ? (parent.height - height) / 2 : parent.height - height - 5
                            Grid {
                                anchors.centerIn: parent
                                columns: parent.vert ? 1 : 5
                                spacing: 3
                                Repeater { model: 5; Rectangle { width: 5; height: 5; radius: 1.5; color: "#d0ffffff" } }
                            }
                        }
                    }
                    Text { Layout.alignment: Qt.AlignHCenter; text: pos.modelData.name; color: pos.on ? Theme.text : Theme.sub; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.Medium }
                }
                MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Sys.setDockPosition(pos.modelData.id) }
            }
        }
    }

    SectionTitle { text: "DOCK" }
    Card {
        Cell {
            title: "Icon size"
            subtitle: Sys.dockSize + " px"
            Sld {
                Layout.fillWidth: page.width < 460
                implicitWidth: page.width < 460 ? Math.max(160, page.width - 64) : 240
                from: 32
                to: 96
                step: 4
                value: Sys.dockSize
                onValueChanged: if (pressed) Sys.dockSize = value
                onReleased: (v) => Sys.setDockSize(v)
            }
        }
        Cell {
            title: "Magnification"
            subtitle: "Icons grow a little under the pointer"
            Toggle { checked: Sys.dockMagnify; onToggled: (v) => Sys.setDockMagnify(v) }
        }
        Cell {
            title: "Automatically hide the dock"
            subtitle: "The dock slides away until you move the pointer to its edge"
            last: !Sys.dockFloatingSupported
            Toggle { checked: Sys.dockAutohide; onToggled: (v) => Sys.setDockAutohide(v) }
        }
        Cell {
            visible: Sys.dockFloatingSupported
            title: "Floating dock"
            subtitle: "Keeps a gap between the dock and the screen edge"
            last: true
            Toggle { checked: Sys.dockFloating; onToggled: (v) => Sys.setDockFloating(v) }
        }
    }

    SectionTitle { visible: Sys.layout !== "windows"; text: "APPS" }
    Card {
        visible: Sys.layout !== "windows"
        Component.onCompleted: Sys.refreshAppsStyle()
        Cell {
            title: "Open Apps as"
            subtitle: "A glass window with the menu bar and dock still in reach, or full screen"
            last: true
            Seg {
                options: [{ id: "window", label: "Window" }, { id: "fullscreen", label: "Full Screen" }]
                current: Sys.appsStyle
                onPicked: id => Sys.setAppsStyle(id)
            }
        }
    }

    SectionTitle { text: "PINNED APPS" }
    Card {
        Repeater {
            model: Sys.pinned
            delegate: Item {
                id: prow
                required property string modelData
                required property int index
                readonly property var info: Sys.appInfo(modelData)
                readonly property bool stacked: width > 0 && width < 460
                Layout.fillWidth: true
                implicitHeight: Math.max(Touch.hit(52), prowGrid.implicitHeight + 16)
                GridLayout {
                    id: prowGrid
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 14
                    anchors.rightMargin: 12
                    anchors.verticalCenter: parent.verticalCenter
                    columns: prow.stacked ? 1 : 2
                    columnSpacing: 12
                    rowSpacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        AppIcon { name: prow.info.name; icon: prow.info.icon }
                        Text { Layout.fillWidth: true; text: prow.info.name; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; elide: Text.ElideRight }
                    }
                    RowLayout {
                        Layout.alignment: prow.stacked ? Qt.AlignRight : (Qt.AlignRight | Qt.AlignVCenter)
                        spacing: 8
                        Btn { chevron: "up"; implicitWidth: Touch.hit(30); enabled: prow.index > 0; onClicked: Sys.movePinned(prow.index, -1) }
                        Btn { chevron: "down"; implicitWidth: Touch.hit(30); enabled: prow.index < Sys.pinned.length - 1; onClicked: Sys.movePinned(prow.index, 1) }
                        Btn { text: "Remove"; danger: true; onClicked: Sys.unpin(prow.modelData) }
                    }
                }
                Rectangle {
                    height: 1
                    color: Theme.line
                    anchors.left: parent.left
                    anchors.leftMargin: 14
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                }
            }
        }
        Cell {
            visible: Sys.pinned.length === 0
            title: "No pinned apps"
            subtitle: "Add apps to keep them in the dock"
        }
        Cell {
            last: true
            title: "Add an app"
            subtitle: "Pick from the installed applications"
            Btn { text: "Add…"; primary: true; onClicked: picker.open() }
        }
    }

    RowLayout {
        visible: Sys.hotSupported
        Layout.fillWidth: true
        Layout.topMargin: 4
        Item { Layout.fillWidth: true }
        Btn { text: "Hot Corners…"; onClicked: { Sys.refreshHot(); hotSheet.open() } }
    }

    Sheet {
        id: hotSheet
        readonly property bool stacked: width < 580
        title: "Hot Corners"
        icon: ""
        cancelText: ""
        confirmText: "Done"
        compact: true
        width: Math.min(660, (parent ? parent.width : 700) - 32)
        RowLayout {
            visible: !hotSheet.stacked
            Layout.alignment: Qt.AlignHCenter
            Layout.topMargin: 8
            Layout.bottomMargin: 4
            spacing: 14
            ColumnLayout {
                Layout.fillHeight: true
                spacing: 0
                HotPick { corner: "top-left" }
                Item { Layout.fillHeight: true }
                HotPick { corner: "bottom-left" }
            }
            Rectangle {
                id: hotScreen
                implicitWidth: Math.max(140, Math.min(224, hotSheet.width - 432))
                implicitHeight: Math.round(implicitWidth * 144 / 224)
                radius: 10
                color: Theme.light ? "#2a2a2a" : "#101010"
                border.width: 1
                border.color: Theme.lineStrong
                Rectangle {
                    id: hotWall
                    anchors.fill: parent
                    anchors.margins: 5
                    radius: 6
                    clip: true
                    layer.enabled: true
                    layer.smooth: true
                    layer.effect: MultiEffect { maskEnabled: true; maskSource: roundMask9; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                    Rectangle { id: roundMask9; width: parent.width; height: parent.height; radius: parent.radius; visible: false; layer.enabled: true }
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: "#1a1440" }
                        GradientStop { position: 0.55; color: "#2b1d6b" }
                        GradientStop { position: 1; color: "#0f6b78" }
                    }
                    Rectangle {
                        visible: Sys.layout === "macos"
                        width: parent.width
                        height: 7
                        color: "#40ffffff"
                    }
                    Rectangle {
                        x: parent.width * 0.24
                        y: parent.height * 0.22
                        width: parent.width * 0.48
                        height: parent.height * 0.5
                        radius: 4
                        color: "#323232"
                        border.width: 1
                        border.color: "#26ffffff"
                    }
                    Repeater {
                        model: ["top-left", "top-right", "bottom-left", "bottom-right"]
                        delegate: Rectangle {
                            required property string modelData
                            readonly property bool atRight: modelData.indexOf("right") >= 0
                            readonly property bool atBottom: modelData.indexOf("bottom") === 0
                            readonly property bool active: (Sys.hotCorners[modelData] || "none") !== "none"
                            width: 28
                            height: 28
                            radius: 14
                            x: atRight ? parent.width - 14 : -14
                            y: atBottom ? parent.height - 14 : -14
                            color: Theme.accent
                            opacity: active ? 0.9 : 0
                            Behavior on opacity { NumberAnimation { duration: 150 } }
                        }
                    }
                }
            }
            ColumnLayout {
                Layout.fillHeight: true
                spacing: 0
                HotPick { corner: "top-right" }
                Item { Layout.fillHeight: true }
                HotPick { corner: "bottom-right" }
            }
        }
        GridLayout {
            visible: hotSheet.stacked
            Layout.fillWidth: true
            Layout.topMargin: 8
            Layout.bottomMargin: 4
            columns: hotSheet.width < 360 ? 1 : 2
            columnSpacing: 10
            rowSpacing: 10
            Repeater {
                model: [
                    { id: "top-left", label: "Top Left" },
                    { id: "top-right", label: "Top Right" },
                    { id: "bottom-left", label: "Bottom Left" },
                    { id: "bottom-right", label: "Bottom Right" }
                ]
                delegate: ColumnLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 4
                    Text { text: modelData.label; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11; font.weight: Font.DemiBold }
                    HotPick { corner: parent.modelData.id; Layout.fillWidth: true; implicitWidth: 120 }
                }
            }
        }
    }

    component HotPick: Pick {
        id: hp
        property string corner
        readonly property var ids: Sys.hotValues[corner] || ["none"]
        readonly property string now: Sys.hotCorners[corner] || "none"
        implicitWidth: 180
        menuWidth: 220
        enabled: ids.length > 1
        opacity: enabled ? 1 : 0.5
        current: now
        options: {
            var order = ["mission-control", "app-windows", "all-windows", "desktop", "launcher", "spotlight", "lock", "none"]
            var out = []
            order.forEach(function (a) {
                if (hp.ids.indexOf(a) >= 0)
                    out.push({ id: a, label: Sys.hotLabel(a) })
            })
            if (hp.ids.indexOf(hp.now) < 0)
                out.push({ id: hp.now, label: Sys.hotLabel(hp.now) })
            return out
        }
        onPicked: (id) => { if (id !== hp.now && id !== "other") Sys.setHotCorner(hp.corner, id) }
    }

    Popup {
        id: picker
        parent: Overlay.overlay
        anchors.centerIn: parent
        modal: true
        width: Math.min(460, (parent ? parent.width : 460) - 32)
        height: Math.min(520, parent ? parent.height - 40 : 520)
        padding: 0
        onOpened: { search.text = ""; search.forceActiveFocus() }
        background: Rectangle { radius: 14; color: Theme.popup; border.width: 1; border.color: Theme.lineStrong }
        Overlay.modal: Rectangle { color: "#99000000" }
        contentItem: ColumnLayout {
            spacing: 0
            Text { Layout.margins: 18; Layout.bottomMargin: 8; text: "Add to Dock"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 16; font.weight: Font.DemiBold }
            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 14
                Layout.rightMargin: 14
                implicitHeight: Touch.hit(32)
                radius: 8
                color: Theme.field
                TextInput {
                    id: search
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 10
                    verticalAlignment: TextInput.AlignVCenter
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                    selectionColor: Theme.textSelection
                    selectedTextColor: Theme.text
                    clip: true
                    Text { visible: !search.text.length; anchors.verticalCenter: parent.verticalCenter; width: parent.width; elide: Text.ElideRight; text: "Search apps"; color: Theme.sub; font: search.font }
                }
            }
            ListView {
                id: appList
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.topMargin: 8
                clip: true
                model: Sys.apps.filter(function (a) { return Sys.pinned.indexOf(a.id) < 0 && a.name.toLowerCase().indexOf(search.text.toLowerCase()) >= 0 })
                ScrollBar.vertical: ScrollBar { }
                delegate: Item {
                    id: arow
                    required property var modelData
                    width: appList.width
                    height: Touch.hit(48)
                    Rectangle { anchors.fill: parent; anchors.leftMargin: 8; anchors.rightMargin: 8; radius: 8; color: ma.containsMouse ? Theme.hover : "transparent" }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 18
                        anchors.rightMargin: 18
                        spacing: 12
                        AppIcon { name: arow.modelData.name; icon: arow.modelData.icon }
                        Text { Layout.fillWidth: true; text: arow.modelData.name; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; elide: Text.ElideRight }
                    }
                    MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: { Sys.pin(arow.modelData.id); picker.close() } }
                }
            }
            RowLayout {
                Layout.margins: 14
                Item { Layout.fillWidth: true }
                Btn { text: "Cancel"; onClicked: picker.close() }
            }
        }
    }
}
