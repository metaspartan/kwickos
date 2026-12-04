import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

FocusScope {
    id: panel

    required property var qs
    required property var battery
    property string page: ""
    readonly property bool hasBattery: battery.hasInternalBatteries
    readonly property bool narrow: Screen.width < 600 || panel.width < 348
    readonly property bool twoCol: narrow || Touch.active
    readonly property int sidePad: panel.width < 340 ? 12 : twoCol ? 16 : 24
    readonly property int colGap: panel.width < 340 ? 8 : 10
    readonly property int maxMainHeight: Math.max(300, Screen.height - 88)

    width: Math.min(Touch.active ? 372 : 360, Math.max(280, Screen.width - 16))
    height: page === "" ? Math.min(maxMainHeight, main.implicitHeight) : Math.min(440, Math.max(280, Screen.height - 96))
    Keys.onEscapePressed: page !== "" ? page = "" : qs.close()

    Flickable {
        anchors.fill: parent
        visible: panel.page === ""
        contentWidth: width
        contentHeight: main.implicitHeight
        interactive: contentHeight > height
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        ColumnLayout {
            id: main
            width: parent.width
            spacing: 0

            MediaCard {
                Layout.fillWidth: true
                media: panel.qs.media
                visible: !!panel.qs.media && panel.qs.media.active
            }

            GridLayout {
                Layout.fillWidth: true
                Layout.leftMargin: panel.sidePad
                Layout.rightMargin: panel.sidePad
                Layout.topMargin: panel.sidePad
                columns: panel.twoCol ? 2 : 3
                columnSpacing: panel.colGap
                rowSpacing: Touch.pick(8, 10)

                QuickTile {
                    pillMode: panel.twoCol
                    label: panel.qs.net && panel.qs.net.wifiName ? panel.qs.net.wifiName : "Wi-Fi"
                    icon: panel.qs.net && panel.qs.net.wifiOn ? "network-wireless-connected-100-symbolic" : "network-wireless-disconnected-symbolic"
                    available: !!panel.qs.net && panel.qs.net.wifiAvailable
                    on: available && panel.qs.net.wifiOn
                    split: true
                    onToggled: panel.qs.net.setWifi(!on)
                    onExpand: panel.page = "wifi"
                }

                QuickTile {
                    pillMode: panel.twoCol
                    label: "Bluetooth"
                    icon: on ? "bluetooth-active-symbolic" : "bluetooth-disabled-symbolic"
                    available: !!panel.qs.bt && panel.qs.bt.available
                    on: available && panel.qs.bt.on
                    split: true
                    onToggled: panel.qs.bt.setOn(!on)
                    onExpand: panel.page = "bluetooth"
                }

                QuickTile {
                    pillMode: panel.twoCol
                    label: "VPN"
                    icon: "network-vpn-symbolic"
                    on: panel.qs.vpnUp.length > 0
                    split: true
                    onToggled: panel.qs.toggleVpn()
                    onExpand: panel.page = "vpn"
                }

                QuickTile {
                    pillMode: panel.twoCol
                    visible: !!panel.qs.cell && panel.qs.cell.available
                    label: panel.qs.cell && panel.qs.cell.carrier ? panel.qs.cell.carrier : "Mobile data"
                    icon: panel.qs.cell && panel.qs.cell.enabled ? "network-mobile-100-symbolic" : "network-mobile-0-symbolic"
                    fallbackIcon: "network-wireless-signal-good-symbolic"
                    on: !!panel.qs.cell && panel.qs.cell.enabled
                    onToggled: panel.qs.cell.toggle()
                }

                QuickTile {
                    pillMode: panel.twoCol
                    label: "Airplane mode"
                    icon: "network-flightmode-on-symbolic"
                    on: panel.qs.airplane
                    onToggled: panel.qs.setAirplane(!on)
                }

                QuickTile {
                    pillMode: panel.twoCol
                    label: "Energy saver"
                    icon: "battery-profile-power-saver-symbolic"
                    on: panel.qs.saver
                    onToggled: panel.qs.setSaver(!on)
                }

                QuickTile {
                    pillMode: panel.twoCol
                    label: "Night light"
                    icon: "night-light-symbolic"
                    on: !!panel.qs.display && panel.qs.display.nightOn
                    onToggled: panel.qs.toggleNight()
                }

                QuickTile {
                    pillMode: panel.twoCol
                    visible: Touch.tablet
                    label: panel.qs.rotationLocked ? "Rotation locked" : "Auto-rotate"
                    icon: panel.qs.rotationLocked ? "rotation-locked-symbolic" : "rotation-allowed-symbolic"
                    fallbackIcon: panel.qs.rotationLocked ? "object-locked-symbolic" : "object-unlocked-symbolic"
                    on: panel.qs.rotationLocked
                    onToggled: panel.qs.toggleRotation()
                }

                QuickTile {
                    pillMode: panel.twoCol
                    visible: Touch.tablet
                    label: "Screenshot"
                    icon: "transform-crop-symbolic"
                    fallbackIcon: "view-preview-symbolic"
                    on: false
                    onToggled: panel.qs.takeScreenshot()
                }

                QuickTile {
                    pillMode: panel.twoCol
                    visible: Touch.tablet
                    label: "Keyboard"
                    icon: "input-keyboard-virtual-show-symbolic"
                    fallbackIcon: "input-keyboard-virtual-hide-symbolic"
                    on: false
                    onToggled: panel.qs.open("kwick-touch keyboard toggle")
                }

                QuickTile {
                    pillMode: panel.twoCol
                    visible: Touch.tablet
                    label: "Tablet mode"
                    icon: "view-fullscreen-symbolic"
                    fallbackIcon: "window-maximize-symbolic"
                    on: Touch.tablet
                    onToggled: panel.qs.open("kwick-touch tablet off")
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: panel.sidePad
                Layout.rightMargin: panel.sidePad
                Layout.topMargin: Touch.pick(12, 14)
                Layout.preferredHeight: Touch.active ? Touch.hit(44) : 40
                spacing: 8
                visible: !!panel.qs.display && panel.qs.display.available

                Item {
                    visible: !Touch.active
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32

                    Kirigami.Icon {
                        anchors.centerIn: parent
                        width: 16
                        height: 16
                        source: "brightness-high-symbolic"
                        isMask: true
                        color: Fluent.text
                    }
                }

                FluentSlider {
                    visible: !Touch.active
                    Layout.fillWidth: true
                    value: panel.qs.display ? panel.qs.display.value : 0
                    onMoved: v => panel.qs.display.setValue(Math.max(0.05, v))
                }

                Item {
                    visible: !Touch.active
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                }

                PillSlider {
                    visible: Touch.active
                    Layout.fillWidth: true
                    Layout.preferredHeight: Touch.hit(44)
                    icon: "brightness-high-symbolic"
                    value: panel.qs.display ? panel.qs.display.value : 0
                    onMoved: v => panel.qs.display.setValue(Math.max(0.05, v))
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: panel.sidePad
                Layout.rightMargin: panel.sidePad
                Layout.topMargin: Touch.pick(4, 10)
                Layout.preferredHeight: Touch.active ? Touch.hit(44) : 40
                spacing: 8
                visible: !!panel.qs.sound && panel.qs.sound.available

                IconButton {
                    visible: !Touch.active
                    icon: panel.qs.sound ? panel.qs.sound.icon : ""
                    onClicked: panel.qs.sound.toggleMute()
                }

                FluentSlider {
                    visible: !Touch.active
                    Layout.fillWidth: true
                    value: panel.qs.sound && !panel.qs.sound.muted ? panel.qs.sound.value : 0
                    onMoved: v => panel.qs.sound.setValue(v)
                }

                PillSlider {
                    visible: Touch.active
                    Layout.fillWidth: true
                    Layout.preferredHeight: Touch.hit(44)
                    icon: panel.qs.sound ? panel.qs.sound.icon : "audio-volume-muted-symbolic"
                    iconAction: true
                    value: panel.qs.sound && !panel.qs.sound.muted ? panel.qs.sound.value : 0
                    onMoved: v => panel.qs.sound.setValue(v)
                    onIconClicked: panel.qs.sound.toggleMute()
                }

                IconButton {
                    icon: "arrow-right"
                    iconSize: 12
                    onClicked: panel.page = "sound"
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.topMargin: 14
                Layout.preferredHeight: Touch.hit(48)
                color: Fluent.footer
                radius: Fluent.overlayRadius - 1

                Rectangle {
                    width: parent.width
                    height: parent.radius
                    color: parent.color
                }

                Rectangle {
                    width: parent.width
                    height: 1
                    color: Fluent.divider
                }

                Row {
                    x: panel.sidePad
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 8
                    visible: panel.hasBattery

                    Kirigami.Icon {
                        width: 16
                        height: 16
                        source: "battery-" + ("00" + Math.round(panel.battery.percent / 10) * 10).slice(-3) + (panel.battery.pluggedIn ? "-charging" : "") + "-symbolic"
                        isMask: true
                        color: Fluent.text
                    }

                    FluentText {
                        text: panel.battery.percent + "%"
                        font.pixelSize: Fluent.caption
                    }
                }

                Row {
                    anchors.right: parent.right
                    anchors.rightMargin: Math.max(12, panel.sidePad - 4)
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 4

                    IconButton {
                        icon: "configure-symbolic"
                        onClicked: panel.qs.open("kwick-settings")
                    }
                }
            }
        }
    }

    Loader {
        anchors.fill: parent
        active: panel.page !== ""
        source: panel.page === "" ? "" : panel.page.charAt(0).toUpperCase() + panel.page.slice(1) + "Page.qml"
        onLoaded: {
            item.qs = panel.qs
            item.back.connect(() => panel.page = "")
        }
    }
}
