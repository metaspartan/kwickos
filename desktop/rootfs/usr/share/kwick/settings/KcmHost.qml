import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

Item {
    id: host
    property string kcmId: ""
    property QtObject module: null
    property bool quick: false
    property var info: ({})
    property bool failed: false
    readonly property int buttons: module ? module.buttons : 0
    readonly property bool showBar: module !== null && (buttons & 6) !== 0

    onKcmIdChanged: Qt.callLater(host.reload)
    Component.onCompleted: Qt.callLater(host.reload)
    Component.onDestruction: {
        row.clear()
        if (typeof Platform !== "undefined")
            Platform.unloadKcm()
    }

    function reload() {
        row.clear()
        module = null
        failed = false
        if (typeof Platform === "undefined")
            return
        if (kcmId === "") {
            Platform.unloadKcm()
            return
        }
        info = Platform.kcmInfo(kcmId)
        quick = Platform.isQuickKcm(kcmId)
        if (!quick) {
            Platform.unloadKcm()
            Platform.openKcmWindow(kcmId)
            return
        }
        const m = Platform.loadKcm(kcmId)
        if (!m || !m.mainUi) {
            failed = true
            return
        }
        module = m
        row.push(m.mainUi)
    }

    Connections {
        target: host.module
        function onPagePushed(page) { row.push(page) }
        function onPageRemoved() { if (row.depth > 1) row.pop() }
    }

    Kirigami.PageRow {
        id: row
        visible: host.quick && !host.failed
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.bottom: bar.visible ? bar.top : parent.bottom
        anchors.leftMargin: 20
        anchors.rightMargin: 20
        clip: true
        globalToolBar.style: depth > 1 ? Kirigami.ApplicationHeaderStyle.ToolBar : Kirigami.ApplicationHeaderStyle.None
        defaultColumnWidth: host.module && host.module.columnWidth > 0 ? host.module.columnWidth : Kirigami.Units.gridUnit * 15
        onCurrentIndexChanged: if (host.module && host.module.currentIndex !== currentIndex) host.module.currentIndex = currentIndex
    }

    Rectangle {
        id: bar
        visible: host.showBar && row.visible
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: Touch.hit(30) + 24
        color: "transparent"
        Rectangle { anchors.left: parent.left; anchors.right: parent.right; anchors.top: parent.top; height: 1; color: Theme.line }
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 36
            anchors.rightMargin: 36
            spacing: 8
            Btn {
                visible: (host.buttons & 2) !== 0
                text: "Defaults"
                enabled: host.module !== null && !host.module.representsDefaults
                onClicked: Platform.kcmDefaults()
            }
            Item { Layout.fillWidth: true }
            Btn {
                visible: (host.buttons & 4) !== 0
                text: "Reset"
                enabled: host.module !== null && host.module.needsSave
                onClicked: Platform.kcmLoad()
            }
            Btn {
                visible: (host.buttons & 4) !== 0
                text: "Apply"
                primary: true
                enabled: host.module !== null && host.module.needsSave
                onClicked: Platform.kcmSave()
            }
        }
    }

    ColumnLayout {
        visible: !host.quick || host.failed
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.leftMargin: 36
        anchors.rightMargin: 36
        spacing: 14
        Card {
            ColumnLayout {
                Layout.fillWidth: true
                Layout.margins: 16
                spacing: 6
                Text {
                    Layout.fillWidth: true
                    text: host.failed ? "This page couldn’t be loaded." : (host.info.description || "")
                    visible: text !== ""
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                    wrapMode: Text.WordWrap
                }
                Text {
                    Layout.fillWidth: true
                    text: host.failed ? "You can still open it in its own window." : "These settings open in their own window."
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
                Btn {
                    Layout.topMargin: 6
                    text: "Open " + (host.info.name || "Settings") + "…"
                    onClicked: Platform.openKcmWindow(host.kcmId)
                }
            }
        }
    }
}
