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
    property string loadedPage: ""
    readonly property bool hasBattery: battery.hasInternalBatteries
    readonly property bool narrow: Screen.width < 600 || panel.width < 348
    readonly property bool twoCol: narrow || Touch.active
    readonly property bool reduceMotion: qs ? qs.reduceMotion : false
    readonly property int sidePad: panel.width < 340 ? 12 : twoCol ? 14 : 20
    readonly property int colGap: panel.width < 340 ? 8 : 10
    readonly property int animMs: qs ? qs.shadeAnimMs : 170
    readonly property int pageMs: reduceMotion ? 0 : 150
    readonly property bool slideFromTop: (qs && qs.fromTop) || Touch.active
    readonly property int maxMainHeight: Math.max(320, Screen.height - 84)

    function openPage(name) {
        if (name !== "")
            loadedPage = name
        page = name
    }

    function resetClosed() {
        openAnim.stop()
        snapAnim.stop()
        closeAnim.stop()
        sheet.closing = false
        sheet.dragY = 0
        sheet.slideY = 0
        sheet.enterOpacity = 1
        page = ""
        loadedPage = ""
    }

    function playOpen() {
        closeAnim.stop()
        snapAnim.stop()
        openAnim.stop()
        sheet.closing = false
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

    function dismissSheet() {
        if (sheet.closing)
            return
        openAnim.stop()
        snapAnim.stop()
        if (animMs <= 0) {
            resetClosed()
            qs.close()
            return
        }
        sheet.closing = true
        closeAnim.restart()
    }

    onPageChanged: {
        if (page !== "")
            loadedPage = page
        else if (pageMs <= 0)
            loadedPage = ""
    }

    width: Math.min(366, Math.max(280, Screen.width - 24))
    height: page === "" ? Math.min(maxMainHeight, main.implicitHeight + grabHandle.height) : Math.min(440 + grabHandle.height, Math.max(300, Screen.height - 88))
    clip: true
    Keys.onEscapePressed: page !== "" ? openPage("") : qs.close()

    Item {
        id: sheet
        property real slideY: 0
        property real dragY: 0
        property real enterOpacity: 1
        property bool closing: false
        width: parent.width
        height: parent.height
        y: slideY + dragY
        opacity: enterOpacity * Math.max(0.25, Math.min(1.0, 1 + Math.min(0, dragY) / Math.max(120, height * 0.45)))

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
            duration: panel.reduceMotion ? 0 : (panel.qs && panel.qs.efficient ? 110 : 150)
            easing.type: Easing.OutCubic
        }

        ParallelAnimation {
            id: closeAnim
            NumberAnimation {
                target: sheet
                property: "dragY"
                to: -Math.min(120, Math.max(72, sheet.height * 0.25))
                duration: panel.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(panel.animMs * 0.72)))
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: sheet
                property: "enterOpacity"
                to: 0
                duration: panel.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(panel.animMs * 0.72)))
                easing.type: Easing.OutCubic
            }
            onFinished: {
                sheet.closing = false
                sheet.dragY = 0
                sheet.slideY = 0
                sheet.enterOpacity = 1
                panel.qs.close()
            }
        }

        Item {
            id: stage
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: grabHandle.top
            clip: true

            Flickable {
                id: mainFlick
                width: parent.width
                height: parent.height
                x: panel.page === "" ? 0 : -18
                opacity: panel.page === "" ? 1 : 0
                visible: opacity > 0.01
                enabled: panel.page === ""
                contentWidth: width
                contentHeight: main.implicitHeight
                interactive: contentHeight > height
                clip: true
                boundsBehavior: Flickable.StopAtBounds

                Behavior on x {
                    enabled: panel.pageMs > 0
                    NumberAnimation { duration: panel.pageMs; easing.type: Easing.OutCubic }
                }

                Behavior on opacity {
                    enabled: panel.pageMs > 0
                    NumberAnimation { duration: panel.pageMs; easing.type: Easing.OutCubic }
                }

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
                        columns: 2
                        columnSpacing: panel.colGap
                        rowSpacing: Touch.pick(8, 10)

                        QuickTile {
                            pillMode: panel.twoCol
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            label: panel.qs.net && panel.qs.net.wifiName ? panel.qs.net.wifiName : "Wi-Fi"
                            icon: panel.qs.net && panel.qs.net.wifiOn ? "network-wireless-connected-100-symbolic" : "network-wireless-disconnected-symbolic"
                            available: !!panel.qs.net && panel.qs.net.wifiAvailable
                            on: available && panel.qs.net.wifiOn
                            split: true
                            onToggled: panel.qs.net.setWifi(!on)
                            onExpand: panel.openPage("wifi")
                        }

                        QuickTile {
                            pillMode: panel.twoCol
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            label: "Bluetooth"
                            icon: on ? "network-bluetooth-symbolic" : "network-bluetooth-inactive-symbolic"
                            fallbackIcon: "network-bluetooth-symbolic"
                            available: !!panel.qs.bt && panel.qs.bt.available
                            on: available && panel.qs.bt.on
                            split: true
                            onToggled: panel.qs.bt.setOn(!on)
                            onExpand: panel.openPage("bluetooth")
                        }

                        QuickTile {
                            pillMode: panel.twoCol
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            visible: !!panel.qs.cell && panel.qs.cell.available
                            label: panel.qs.cell && panel.qs.cell.carrier ? panel.qs.cell.carrier : "Cellular"
                            icon: panel.qs.cell && panel.qs.cell.enabled ? "network-mobile-100-symbolic" : "network-mobile-0-symbolic"
                            fallbackIcon: "network-wireless-connected-100-symbolic"
                            on: !!panel.qs.cell && panel.qs.cell.enabled
                            split: true
                            onToggled: panel.qs.cell.toggle()
                            onExpand: panel.openPage("cellular")
                        }

                        QuickTile {
                            pillMode: panel.twoCol
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            label: "VPN"
                            icon: "network-vpn-symbolic"
                            on: panel.qs.vpnUp.length > 0
                            split: true
                            onToggled: panel.qs.toggleVpn()
                            onExpand: panel.openPage("vpn")
                        }
                    }

                    GridLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: panel.sidePad
                        Layout.rightMargin: panel.sidePad
                        Layout.topMargin: Touch.pick(10, 12)
                        columns: panel.twoCol ? 4 : 3
                        columnSpacing: panel.colGap
                        rowSpacing: Touch.pick(8, 10)

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#5E5CE6"
                            label: "Do Not Disturb"
                            icon: "notifications-disabled-symbolic"
                            fallbackIcon: "notifications-symbolic"
                            on: panel.qs.focusOn
                            onToggled: panel.qs.setFocus(!on)
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            label: "Dark Mode"
                            icon: panel.qs.darkMode ? "weather-clear-night-symbolic" : "weather-clear-symbolic"
                            fallbackIcon: "contrast-symbolic"
                            on: panel.qs.darkMode
                            onToggled: panel.qs.toggleDarkMode()
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#FF9F0A"
                            label: "Night Light"
                            icon: "redshift-status-day-symbolic"
                            fallbackIcon: "weather-clear-symbolic"
                            on: !!panel.qs.display && panel.qs.display.nightOn
                            onToggled: panel.qs.toggleNight()
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#FF9F0A"
                            label: "Airplane Mode"
                            icon: "network-flightmode-on-symbolic"
                            on: panel.qs.airplane
                            onToggled: panel.qs.setAirplane(!on)
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#30D158"
                            label: "Energy Saver"
                            icon: "battery-profile-powersave-symbolic"
                            fallbackIcon: "battery-good-charging-symbolic"
                            on: panel.qs.saver
                            onToggled: panel.qs.setSaver(!on)
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            visible: Touch.tablet || Touch.active
                            label: panel.qs.rotationLocked ? "Rotation Lock" : "Auto-Rotate"
                            icon: panel.qs.rotationLocked ? "rotation-locked-symbolic" : "rotation-allowed-symbolic"
                            fallbackIcon: panel.qs.rotationLocked ? "object-locked-symbolic" : "object-unlocked-symbolic"
                            on: panel.qs.rotationLocked
                            onToggled: panel.qs.toggleRotation()
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            visible: Touch.tablet || Touch.active
                            label: "Keyboard"
                            icon: "input-keyboard-virtual-show-symbolic"
                            fallbackIcon: "input-keyboard-symbolic"
                            on: false
                            onToggled: panel.qs.open("kwick-touch keyboard toggle")
                        }

                        QuickTile {
                            iconOnly: panel.twoCol
                            pillMode: false
                            reduceMotion: panel.reduceMotion
                            activeColor: "#0A84FF"
                            visible: Touch.tablet || Touch.active
                            label: "Tablet Mode"
                            icon: "tablet-symbolic"
                            fallbackIcon: "view-fullscreen-symbolic"
                            on: Touch.tablet
                            onToggled: panel.qs.open("kwick-touch tablet " + (Touch.tablet ? "off" : "on"))
                        }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: panel.sidePad
                        Layout.rightMargin: panel.sidePad
                        Layout.topMargin: Touch.pick(12, 14)
                        Layout.preferredHeight: Touch.active ? Touch.hit(46) : 40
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
                            Layout.preferredHeight: Touch.hit(46)
                            reduceMotion: panel.reduceMotion
                            fillColor: "#0A84FF"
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
                        Layout.preferredHeight: Touch.active ? Touch.hit(46) : 40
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
                            Layout.preferredHeight: Touch.hit(46)
                            reduceMotion: panel.reduceMotion
                            fillColor: "#0A84FF"
                            icon: panel.qs.sound ? panel.qs.sound.icon : "audio-volume-muted-symbolic"
                            iconAction: true
                            value: panel.qs.sound && !panel.qs.sound.muted ? panel.qs.sound.value : 0
                            onMoved: v => panel.qs.sound.setValue(v)
                            onIconClicked: panel.qs.sound.toggleMute()
                        }

                        IconButton {
                            icon: "arrow-right"
                            iconSize: 12
                            onClicked: panel.openPage("sound")
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.topMargin: 14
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
                                font.weight: Font.Medium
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

            Item {
                id: subContainer
                width: parent.width
                height: parent.height
                x: panel.page !== "" ? 0 : 28
                opacity: panel.page !== "" ? 1 : 0
                visible: opacity > 0.01
                enabled: panel.page !== ""
                onOpacityChanged: {
                    if (opacity <= 0.01 && panel.page === "")
                        panel.loadedPage = ""
                }

                Behavior on x {
                    enabled: panel.pageMs > 0
                    NumberAnimation { duration: panel.pageMs; easing.type: Easing.OutCubic }
                }

                Behavior on opacity {
                    enabled: panel.pageMs > 0
                    NumberAnimation { duration: panel.pageMs; easing.type: Easing.OutCubic }
                }

                Loader {
                    anchors.fill: parent
                    active: panel.loadedPage !== ""
                    source: panel.loadedPage === "" ? "" : panel.loadedPage.charAt(0).toUpperCase() + panel.loadedPage.slice(1) + "Page.qml"
                    onLoaded: {
                        item.qs = panel.qs
                        item.back.connect(() => panel.openPage(""))
                    }
                }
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
                color: Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, handleDrag.active ? 0.65 : 0.34)

                Behavior on width {
                    enabled: panel.animMs > 0
                    NumberAnimation { duration: 110; easing.type: Easing.OutCubic }
                }
            }

            DragHandler {
                id: handleDrag
                property real lastY: 0
                property double lastT: 0
                property real velocityY: 0
                target: null
                xAxis.enabled: false
                yAxis.enabled: true
                onActiveChanged: {
                    if (active) {
                        openAnim.stop()
                        snapAnim.stop()
                        closeAnim.stop()
                        sheet.closing = false
                        lastY = 0
                        lastT = Date.now()
                        velocityY = 0
                    } else {
                        if (Date.now() - lastT > 80)
                            velocityY = 0
                        if (sheet.dragY < -44 || (sheet.dragY < -18 && velocityY < -360)) {
                            panel.dismissSheet()
                        } else if (panel.animMs <= 0) {
                            sheet.dragY = 0
                        } else {
                            snapAnim.restart()
                        }
                    }
                }
                onActiveTranslationChanged: {
                    if (!active)
                        return
                    const now = Date.now()
                    const dt = Math.max(1, now - lastT)
                    const rawY = activeTranslation.y
                    const instantV = (rawY - lastY) * 1000 / dt
                    velocityY = dt > 80 ? instantV : velocityY * 0.4 + instantV * 0.6
                    lastY = rawY
                    lastT = now
                    sheet.dragY = rawY < 0 ? rawY : Math.min(16, rawY * 0.16)
                }
            }

            TapHandler {
                onTapped: panel.dismissSheet()
            }
        }
    }
}
