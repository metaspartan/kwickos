import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic

Popup {
    id: panel
    property string title
    property string subtitle
    property string glyph: ""
    property color glyphColor: Theme.info
    property var tabs: []
    property string tab: tabs.length ? tabs[0].id : ""
    property int panelWidth: 560
    property bool busy: false
    default property alias content: body.data
    property alias buttons: right.data
    property alias leading: left.data

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(panelWidth, (parent ? parent.width : panelWidth) - 40)
    height: Math.min(frame.implicitHeight, (parent ? parent.height : 720) - 40)
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape
    Overlay.modal: Rectangle { color: Qt.rgba(Theme.bg.r, Theme.bg.g, Theme.bg.b, 0.6) }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 140 } NumberAnimation { property: "scale"; from: 0.96; to: 1; duration: 160; easing.type: Easing.OutCubic } }
    exit: Transition { NumberAnimation { property: "opacity"; to: 0; duration: 110 } }
    background: Rectangle {
        radius: 14
        color: Theme.cardHi
        border.width: 1
        border.color: Theme.lineStrong
    }

    contentItem: ColumnLayout {
        id: frame
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.topMargin: 18
            Layout.bottomMargin: panel.tabs.length > 1 ? 12 : 16
            spacing: 12
            Tile {
                visible: panel.glyph !== ""
                Layout.preferredWidth: 38
                Layout.preferredHeight: 38
                glyph: panel.glyph || "wifi"
                color: panel.glyphColor
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text { Layout.fillWidth: true; text: panel.title; color: Theme.text; font.family: Theme.sans; font.pixelSize: 15; font.weight: Font.DemiBold; elide: Text.ElideRight }
                Text { Layout.fillWidth: true; visible: panel.subtitle !== ""; text: panel.subtitle; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
            }
            Spinner { visible: panel.busy; Layout.preferredWidth: 16; Layout.preferredHeight: 16 }
        }

        Seg {
            visible: panel.tabs.length > 1
            Layout.alignment: Qt.AlignHCenter
            Layout.maximumWidth: panel.width - 32
            Layout.bottomMargin: 14
            options: panel.tabs
            current: panel.tab
            onPicked: id => panel.tab = id
        }

        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }

        Flickable {
            id: flick
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: body.implicitHeight + 36
            contentWidth: width
            contentHeight: body.implicitHeight + 36
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: flick.contentHeight > flick.height + 1 ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }
            ColumnLayout {
                id: body
                x: 22
                y: 18
                width: flick.width - 44
                spacing: 10
            }
        }

        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 20
            Layout.rightMargin: 20
            Layout.topMargin: 14
            Layout.bottomMargin: 16
            spacing: 8
            RowLayout { id: left; spacing: 8 }
            Item { Layout.fillWidth: true }
            RowLayout { id: right; spacing: 8 }
        }
    }
}
