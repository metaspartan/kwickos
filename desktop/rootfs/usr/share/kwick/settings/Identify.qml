import QtQuick
import QtQml
import QtQuick.Window
import org.kde.layershell as LayerShell

QtObject {
    id: root

    property bool shown: false
    readonly property var labels: {
        try {
            return JSON.parse(Qt.application.arguments[Qt.application.arguments.length - 1])
        } catch (e) {
            return {}
        }
    }

    property Instantiator windows: Instantiator {
        model: Qt.application.screens
        delegate: Window {
            id: w
            required property var modelData
            readonly property var info: root.labels[modelData.name] || ({ title: modelData.name, sub: "" })
            screen: modelData
            width: modelData.width
            height: modelData.height
            color: "transparent"
            title: "Identify Displays"
            visible: false
            Component.onCompleted: visible = true
            onFrameSwapped: {
                if (!root.shown) {
                    root.shown = true
                    root.done.start()
                }
            }

            LayerShell.Window.scope: "kwick-identify"
            LayerShell.Window.layer: LayerShell.Window.LayerOverlay
            LayerShell.Window.anchors: LayerShell.Window.AnchorTop | LayerShell.Window.AnchorBottom | LayerShell.Window.AnchorLeft | LayerShell.Window.AnchorRight
            LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
            LayerShell.Window.exclusionZone: -1

            MouseArea {
                anchors.fill: parent
                onClicked: Qt.quit()
            }

            Rectangle {
                id: card
                readonly property real k: Math.max(0.7, Math.min(1.4, Math.min(w.width / 1440, w.height / 900)))
                anchors.horizontalCenter: parent.horizontalCenter
                y: Math.round(parent.height * 0.14)
                width: Math.min(parent.width - 48, col.implicitWidth + 80 * k)
                height: col.implicitHeight + 48 * k
                radius: 24 * k
                color: "#e61c1c1e"
                border.width: 1
                border.color: "#38ffffff"
                opacity: 0
                scale: 0.94
                Component.onCompleted: { opacity = 1; scale = 1 }
                Behavior on opacity { NumberAnimation { duration: 200 } }
                Behavior on scale { NumberAnimation { duration: 240; easing.type: Easing.OutCubic } }

                Column {
                    id: col
                    anchors.centerIn: parent
                    spacing: 8 * card.k
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        text: w.info.title
                        color: "#ffffff"
                        font.family: "Inter"
                        font.pixelSize: Math.round(40 * card.k)
                        font.weight: Font.DemiBold
                    }
                    Text {
                        anchors.horizontalCenter: parent.horizontalCenter
                        visible: text !== ""
                        text: w.info.sub || ""
                        color: "#b8ffffff"
                        font.family: "Inter"
                        font.pixelSize: Math.round(19 * card.k)
                    }
                }
            }
        }
    }

    property Timer done: Timer {
        interval: 3500
        onTriggered: {
            for (var i = 0; i < root.windows.count; i++)
                root.windows.objectAt(i).visible = false
            Qt.quit()
        }
    }
}
