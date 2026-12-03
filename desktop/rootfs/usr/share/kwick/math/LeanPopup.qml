import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic

Popup {
    id: pop
    property var app: null
    property bool confirming: false
    readonly property var lean: app ? app.lean : ({})
    width: 340
    padding: 16
    margins: 8
    onOpened: {
        confirming = false
        if (app)
            app.leanStatus()
    }

    background: Rectangle {
        radius: Look.radius
        color: Look.popup
        border.width: 1
        border.color: Look.cardStroke
    }

    contentItem: Flickable {
        implicitWidth: leanCol.implicitWidth
        implicitHeight: leanCol.implicitHeight
        contentWidth: width
        contentHeight: leanCol.implicitHeight
        interactive: contentHeight > height + 1
        boundsBehavior: Flickable.StopAtBounds
        clip: interactive
        ScrollBar.vertical: ScrollBar {
            policy: ScrollBar.AsNeeded
        }

        ColumnLayout {
            id: leanCol
            width: parent.width
            spacing: 10

            RowLayout {
                spacing: 8
                Glyph {
                    name: "lean"
                    size: 20
                    color: Look.accentText
                }
                Text {
                    text: "Lean 4"
                    color: Look.text
                    font.family: Look.sans
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                }
            }

            Text {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 13
                text: pop.app && pop.app.install ? (pop.app.install.stage || "Installing") + " · " + Math.round((pop.app.install.progress || 0) * 100) + "%"
                    : pop.lean.installed ? (pop.lean.version || "Installed") + (pop.lean.size ? "\n" + pop.app.sizeText(pop.lean.size) + " in " + pop.lean.elanHome : pop.lean.managed ? "" : "\nUsing " + pop.lean.lean)
                    : "Not installed. Installing downloads about " + (pop.lean.downloadMB || 230) + " MB with elan and uses about " + ((pop.lean.diskMB || 1500) / 1000).toFixed(1) + " GB in ~/.elan."
            }

            Item {
                visible: !!(pop.app && pop.app.install)
                Layout.fillWidth: true
                Layout.preferredHeight: 6
                Rectangle {
                    anchors.fill: parent
                    radius: 3
                    color: Look.hover
                }
                Rectangle {
                    height: parent.height
                    width: Math.max(height, parent.width * (pop.app && pop.app.install ? pop.app.install.progress || 0 : 0))
                    radius: 3
                    color: Look.accent
                }
            }

            Text {
                visible: !!(pop.app && pop.app.installError)
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: pop.app ? pop.app.installError : ""
                color: Look.bad
                font.family: Look.sans
                font.pixelSize: 12
            }

            RowLayout {
                Layout.alignment: Qt.AlignRight
                spacing: 8
                Btn {
                    visible: !!(pop.app && pop.app.install)
                    text: "Cancel"
                    onClicked: pop.app.cancelInstall()
                }
                Btn {
                    visible: !(pop.app && pop.app.install) && !pop.lean.installed
                    primary: true
                    glyph: "download"
                    text: "Install Lean"
                    onClicked: pop.app.installLean()
                }
                Btn {
                    visible: !(pop.app && pop.app.install) && !!pop.lean.installed && !!pop.lean.managed && !pop.confirming
                    danger: true
                    text: "Remove Lean…"
                    onClicked: pop.confirming = true
                }
                Btn {
                    visible: pop.confirming
                    text: "Keep"
                    onClicked: pop.confirming = false
                }
                Btn {
                    visible: pop.confirming
                    primary: true
                    danger: true
                    text: "Remove" + (pop.lean.size ? " " + pop.app.sizeText(pop.lean.size) : "")
                    onClicked: {
                        pop.confirming = false
                        pop.app.removeLean()
                    }
                }
            }

            Text {
                visible: pop.confirming
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: "This deletes " + (pop.lean.elanHome || "~/.elan") + " and every Lean toolchain in it. Your sheets stay."
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 12
            }
        }
    }
}
