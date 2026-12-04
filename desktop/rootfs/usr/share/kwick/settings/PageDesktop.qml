import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    SectionTitle { text: "DESKTOP SESSION" }
    Card {
        Repeater {
            model: [
                { id: "kde", name: "KDE Plasma", sub: "The default KwickOS desktop with KWin effects, Wayland and X11" },
                { id: "gnome", name: "GNOME", sub: "GNOME Shell with dock, blur, wobbly windows and a 3D cube" },
                { id: "hyprland", name: "Hyprland", sub: "Animated tiling Wayland compositor with waybar, fuzzel and Search" },
                { id: "sway", name: "Sway", sub: "Lightweight i3-style tiling with waybar, fuzzel and Search" }
            ]
            delegate: Item {
                id: sr
                required property var modelData
                required property int index
                readonly property string state: Sys.sessions[modelData.id] || ""
                readonly property bool installed: state.indexOf("installed") === 0
                readonly property bool isDefault: state.indexOf("default") >= 0
                readonly property bool stacked: width > 0 && width < 480
                Layout.fillWidth: true
                implicitHeight: Math.max(Touch.hit(68), srGrid.implicitHeight + 24)
                GridLayout {
                    id: srGrid
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 14
                    anchors.rightMargin: 16
                    columns: sr.stacked ? 1 : 2
                    columnSpacing: 14
                    rowSpacing: 10
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 14
                        Rectangle {
                            Layout.preferredWidth: 40
                            Layout.preferredHeight: 40
                            Layout.alignment: Qt.AlignTop
                            radius: 10
                            color: ["#1d99f3", "#4a86cf", "#e0a63a", "#68a35d"][sr.index]
                            Image { anchors.centerIn: parent; width: 24; height: 24; source: "icons/desktop.svg"; sourceSize.width: 48; sourceSize.height: 48 }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 2
                            Text { Layout.fillWidth: true; text: sr.modelData.name; color: Theme.text; font.family: Theme.sans; font.pixelSize: 14; font.weight: Font.DemiBold }
                            Text { Layout.fillWidth: true; text: sr.modelData.sub; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
                        }
                    }
                    RowLayout {
                        Layout.alignment: sr.stacked ? Qt.AlignLeft : (Qt.AlignRight | Qt.AlignVCenter)
                        Layout.leftMargin: sr.stacked ? 54 : 0
                        spacing: 8
                        Rectangle {
                            visible: sr.isDefault
                            implicitWidth: dl.implicitWidth + 18
                            implicitHeight: 22
                            radius: 11
                            color: Theme.goodBg
                            Text { id: dl; anchors.centerIn: parent; text: "Default"; color: Theme.good; font.family: Theme.sans; font.pixelSize: 12; font.weight: Font.Medium }
                        }
                        Btn { visible: !sr.installed && Object.keys(Sys.sessions).length > 0; text: "Install"; onClicked: Sys.terminal("kwick-desktop install " + sr.modelData.id) }
                        Btn { visible: sr.installed && !sr.isDefault; text: "Make default"; primary: true; onClicked: Sys.setDefaultSession(sr.modelData.id) }
                    }
                }
                Rectangle {
                    visible: sr.index < 3
                    height: 1
                    color: Theme.line
                    anchors.left: parent.left
                    anchors.leftMargin: 14
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                }
            }
        }
    }
    Text {
        Layout.leftMargin: 4
        Layout.fillWidth: true
        text: "Log out to switch to the new default session."
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
    }

    SectionTitle { text: "LOGIN SHELL" }
    Card {
        Cell {
            last: true
            title: "Terminal shell"
            subtitle: "zsh is the default. Shells and prompt presets for every shell, and desktop shells such as Quickshell on Hyprland, are under Shells."
            Seg {
                options: [{ id: "zsh", label: "zsh" }, { id: "bash", label: "bash" }, { id: "fish", label: "fish" }]
                current: Sys.loginShell
                onPicked: (id) => { Sys.loginShell = id; Sys.setLoginShell(id) }
            }
        }
    }
}
