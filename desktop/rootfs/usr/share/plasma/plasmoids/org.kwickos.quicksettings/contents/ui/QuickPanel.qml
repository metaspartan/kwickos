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
    readonly property int sidePad: panel.width < 340 ? 12 : twoCol ? 14 : 22
    readonly property int colGap: panel.width < 340 ? 8 : 10
    readonly property int animMs: qs ? qs.shadeAnimMs : 170
    readonly property bool slideFromTop: (qs && qs.fromTop) || Touch.active
    readonly property int maxMainHeight: Math.max(320, Screen.height - 84)

    function playOpen() {
        snapAnim.stop()
        openAnim.stop()
        sheet.dragY = 0
        if (animMs <= 0) {
            sheet.slideY = 0
            sheet.enterOpacity = 1
        } else {
            sheet.slideY = slideFromTop ? -28 : 18
            sheet.enterOpacity = 0
            openAnim.restart()
        }
        forceActiveFocus()
    }

    width: Math.min(366, Math.max(280, Screen.width - 24))
    height: page === "" ? Math.min(maxMainHeight, main.implicitHeight + grabHandle.height) : Math.min(440 + grabHandle.height, Math.max(300, Screen.height - 88))
    clip: true
    Keys.onEscapePressed: page !== "" ? page = "" : qs.close()

    Item {
        id: sheet
        property real slideY: 0
        property real dragY: 0
        property real enterOpacity: 1
        width: parent.width
        height: parent.height
        y: slideY + dragY
        opacity: enterOpacity * Math.max(0.25, 1 + dragY / Math.max(120, height * 0.45))

        ParallelAnimation {
            id: openAnim
            NumberAnimation {
                target: sheet
                property: "slideY"
                to: 0
                duration: panel.animMs
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: sheet
                property: "enterOpacity"
                to: 1
                duration: panel.animMs
                easing.type: Easing.OutCubic
            }
        }

        NumberAnimation {
            id: snapAnim
            target: sheet
            property: "dragY"
            to: 0
            duration: panel.qs && panel.qs.reduceMotion ? 0 : (panel.qs && panel.qs.efficient ? 110 : 150)
            easing.type: Easing.OutCubic
        }

        Flickable {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: grabHandle.top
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
                        icon: on ? "network-bluetooth-symbolic" : "network-bluetooth-inactive-symbolic"
                        fallbackIcon: on ? "bluetooth-active-symbolic" : "bluetooth-disabled-symbolic"
                        available: !!panel.qs.bt && panel.qs.bt.available
                        on: available && panel.qs.bt.on
                        split: true
                        onToggled: panel.qs.bt.setOn(!on)
                        onExpand: panel.page = "bluetooth"
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        visible: !!panel.qs.cell && panel.qs.cell.available
                        label: panel.qs.cell && panel.qs.cell.carrier ? panel.qs.cell.carrier : "Cellular"
                        icon: panel.qs.cell && panel.qs.cell.enabled ? "network-mobile-100-symbolic" : "network-mobile-0-symbolic"
                        fallbackIcon: "network-wireless-signal-good-symbolic"
                        on: !!panel.qs.cell && panel.qs.cell.enabled
                        onToggled: panel.qs.cell.toggle()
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
                        label: "Do Not Disturb"
                        icon: "notifications-disabled-symbolic"
                        fallbackIcon: "night-light-symbolic"
                        on: panel.qs.focusOn
                        onToggled: panel.qs.setFocus(!on)
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        label: "Dark Mode"
                        icon: panel.qs.darkMode ? "weather-clear-night-symbolic" : "weather-clear-symbolic"
                        fallbackIcon: "contrast-symbolic"
                        on: panel.qs.darkMode
                        onToggled: panel.qs.toggleDarkMode()
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        label: "Night Light"
                        icon: "redshift-status-day-symbolic"
                        fallbackIcon: "weather-clear-symbolic"
                        on: !!panel.qs.display && panel.qs.display.nightOn
                        onToggled: panel.qs.toggleNight()
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        label: "Airplane Mode"
                        icon: "network-flightmode-on-symbolic"
                        on: panel.qs.airplane
                        onToggled: panel.qs.setAirplane(!on)
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        label: "Energy Saver"
                        icon: "battery-profile-power-saver-symbolic"
                        on: panel.qs.saver
                        onToggled: panel.qs.setSaver(!on)
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        visible: Touch.tablet || Touch.active
                        label: panel.qs.rotationLocked ? "Rotation Lock" : "Auto-Rotate"
                        icon: panel.qs.rotationLocked ? "rotation-locked-symbolic" : "rotation-allowed-symbolic"
                        fallbackIcon: panel.qs.rotationLocked ? "object-locked-symbolic" : "object-unlocked-symbolic"
                        on: panel.qs.rotationLocked
                        onToggled: panel.qs.toggleRotation()
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        visible: Touch.tablet || Touch.active
                        label: "Keyboard"
                        icon: "input-keyboard-virtual-show-symbolic"
                        fallbackIcon: "input-keyboard-virtual-hide-symbolic"
                        on: false
                        onToggled: panel.qs.open("kwick-touch keyboard toggle")
                    }

                    QuickTile {
                        pillMode: panel.twoCol
                        visible: Touch.tablet || Touch.active
                        label: "Tablet Mode"
                        icon: "view-fullscreen-symbolic"
                        fallbackIcon: "window-maximize-symbolic"
                        on: Touch.tablet
                        onToggled: panel.qs.open("kwick-touch tablet " + (Touch.tablet ? "off" : "on"))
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
                    Layout.topMargin: 12
                    Layout.preferredHeight: Touch.hit(48)
                    color: Fluent.footer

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
                            visible: Touch.tablet || Touch.active
                            icon: "transform-crop-symbolic"
                            onClicked: panel.qs.takeScreenshot()
                        }

                        IconButton {
                            icon: "configure-symbolic"
                            onClicked: panel.qs.open("kwick-settings")
                        }
                    }
                }
            }
        }

        Loader {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: grabHandle.top
            active: panel.page !== ""
            source: panel.page === "" ? "" : panel.page.charAt(0).toUpperCase() + panel.page.slice(1) + "Page.qml"
            onLoaded: {
                item.qs = panel.qs
                item.back.connect(() => panel.page = "")
            }
        }

        Rectangle {
            id: grabHandle
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: Touch.hit(24)
            color: Fluent.footer
            radius: Fluent.overlayRadius - 1

            Rectangle {
                width: parent.width
                height: parent.radius
                color: parent.color
            }

            Rectangle {
                anchors.centerIn: parent
                width: handleDrag.active ? 48 : 38
                height: 4
                radius: 2
                color: Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, handleDrag.active ? 0.65 : 0.32)

                Behavior on width {
                    enabled: panel.animMs > 0
                    NumberAnimation { duration: 110; easing.type: Easing.OutCubic }
                }
            }

            DragHandler {
                id: handleDrag
                target: null
                xAxis.enabled: false
                yAxis.enabled: true
                onActiveChanged: {
                    if (active) {
                        openAnim.stop()
                        snapAnim.stop()
                    } else {
                        if (sheet.dragY < -44) {
                            panel.qs.close()
                        } else if (panel.animMs <= 0) {
                            sheet.dragY = 0
                        } else {
                            snapAnim.restart()
                        }
                    }
                }
                onActiveTranslationChanged: {
                    if (active)
                        sheet.dragY = Math.min(0, activeTranslation.y)
                }
            }

            TapHandler {
                onTapped: panel.qs.close()
            }
        }
    }
}
