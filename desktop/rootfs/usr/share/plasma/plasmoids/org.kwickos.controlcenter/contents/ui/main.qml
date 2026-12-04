import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.plasma5support as P5Support
import org.kde.notificationmanager as NotificationManager
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    readonly property var net: netSource.item
    readonly property var bt: btSource.item
    readonly property var display: displaySource.item
    readonly property var sound: soundSource.item
    readonly property var media: playerSource.item
    readonly property var nearby: nearbySource.item
    readonly property var cell: cellSource.item
    property double now: Date.now()
    property string page: ""
    property bool rotationLocked: false
    readonly property string rotationCmd: "sh -c 'sed -n \"s/^rotation=//p\" \"${XDG_CONFIG_HOME:-$HOME/.config}/kwick/touch\" 2>/dev/null | tail -n 1'"
    readonly property bool focusOn: {
        const until = focusSettings.notificationsInhibitedUntil
        return (!isNaN(until.getTime()) && until.getTime() > now) || focusSettings.notificationsInhibitedByApplication
    }

    function run(cmd) {
        exec.connectSource(cmd)
    }

    function readRotation() {
        touchState.connectSource(rotationCmd)
    }

    function toggleRotation() {
        const next = !rotationLocked
        rotationLocked = next
        run("kwick-touch rotation " + (next ? "locked" : "auto"))
    }

    function takeScreenshot() {
        root.expanded = false
        run("sh -c 'sleep 0.25; kwick-capture || spectacle'")
    }

    function settings(module) {
        root.expanded = false
        run("kwick-settings " + module + " || kcmshell6 " + module)
    }

    function setFocus(on) {
        if (on) {
            const until = new Date()
            until.setFullYear(until.getFullYear() + 1)
            focusSettings.notificationsInhibitedUntil = until
        } else {
            focusSettings.notificationsInhibitedUntil = undefined
            focusSettings.revokeApplicationInhibitions()
        }
        focusSettings.save()
        now = Date.now()
    }

    function enableNight() {
        run("kwriteconfig6 --notify --file kwinrc --group NightColor --key Mode Constant; kwriteconfig6 --notify --file kwinrc --group NightColor --key Active true")
    }

    Plasmoid.icon: "kwick-controlcenter-symbolic"
    Plasmoid.title: "Quick Settings"
    toolTipMainText: "Quick Settings"
    toolTipSubText: ""
    onExpandedChanged: {
        now = Date.now()
        if (!root.expanded) {
            page = ""
        } else {
            readRotation()
            if (root.nearby)
                root.nearby.refresh()
            if (root.cell)
                root.cell.refresh()
        }
    }

    Component.onCompleted: readRotation()

    P5Support.DataSource {
        id: exec
        engine: "executable"
        onNewData: source => disconnectSource(source)
    }

    P5Support.DataSource {
        id: touchState
        engine: "executable"
        onNewData: (source, data) => {
            root.rotationLocked = ((data["stdout"] || "").trim() === "locked")
            disconnectSource(source)
        }
    }

    NotificationManager.Settings {
        id: focusSettings
    }

    Loader { id: netSource; source: "NetworkSource.qml" }
    Loader { id: btSource; source: "BluetoothSource.qml" }
    Loader { id: displaySource; source: "DisplaySource.qml" }
    Loader { id: soundSource; source: "SoundSource.qml" }
    Loader { id: playerSource; source: "PlayerSource.qml" }
    Loader { id: nearbySource; source: "NearbySource.qml"; onLoaded: item.watching = Qt.binding(() => root.expanded) }
    Loader { id: cellSource; source: "file:///usr/share/plasma/plasmoids/org.kwickos.quicksettings/contents/ui/CellularSource.qml"; onLoaded: item.watching = Qt.binding(() => root.expanded) }

    Connections {
        target: root.display
        function onEnableNight() {
            root.enableNight()
        }
    }

    compactRepresentation: MouseArea {
        id: compact
        readonly property bool showCell: !!root.cell && root.cell.available
        Layout.minimumWidth: Math.max(Touch.active ? 32 : 0, showCell ? compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2 : Kirigami.Units.iconSizes.smallMedium + Kirigami.Units.smallSpacing)
        Layout.preferredWidth: Layout.minimumWidth
        hoverEnabled: true
        onClicked: root.expanded = !root.expanded

        Row {
            id: compactRow
            anchors.centerIn: parent
            spacing: Touch.pick(6, 8)

            Row {
                visible: compact.showCell
                anchors.verticalCenter: parent.verticalCenter
                spacing: 3

                Row {
                    anchors.verticalCenter: parent.verticalCenter
                    height: 11
                    spacing: 1.5

                    Repeater {
                        model: 4
                        delegate: Rectangle {
                            required property int index
                            width: 2.5
                            height: 2.5 + index * 2.8
                            radius: 1
                            anchors.bottom: parent.bottom
                            color: Kirigami.Theme.textColor
                            opacity: root.cell && root.cell.enabled && index < root.cell.bars ? 1.0 : 0.28
                        }
                    }
                }

                PlasmaComponents3.Label {
                    visible: !!root.cell && root.cell.enabled && root.cell.tech !== ""
                    anchors.verticalCenter: parent.verticalCenter
                    text: root.cell ? root.cell.tech : ""
                    font.pixelSize: 10
                    font.weight: Font.DemiBold
                    textFormat: Text.PlainText
                }
            }

            Kirigami.Icon {
                anchors.verticalCenter: parent.verticalCenter
                width: Kirigami.Units.iconSizes.smallMedium
                height: width
                source: "kwick-controlcenter-symbolic"
                isMask: true
                color: Kirigami.Theme.textColor
            }
        }
    }

    fullRepresentation: Item {
        id: fullRoot
        readonly property bool narrow: Screen.width < 600 || width < 340
        readonly property real contentH: (root.page === "nearby" ? nearbyDetail : root.page ? detail : panel).implicitHeight
        Layout.minimumWidth: Math.min(Touch.active ? 360 : Kirigami.Units.gridUnit * 17, Math.max(280, Screen.width - 16))
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.minimumHeight: Math.min(contentH, Math.max(300, Screen.height - 72))
        Layout.preferredHeight: Layout.minimumHeight
        Layout.maximumHeight: Layout.minimumHeight

        BluetoothPage {
            id: detail
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            visible: root.page === "bluetooth"
            bt: root.bt
            onBack: root.page = ""
            onOpenSettings: {
                root.expanded = false
                root.run("kwick-bluetooth settings")
            }
        }

        NearbyPage {
            id: nearbyDetail
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            visible: root.page === "nearby"
            nearby: root.nearby
            onBack: root.page = ""
            onShare: {
                root.expanded = false
                root.run("kwick-nearby --choose")
            }
            onOpenSettings: {
                root.expanded = false
                root.run("sh -c 'KWICK_SETTINGS_PAGE=nearby exec kwick-settings'")
            }
        }

        Flickable {
            anchors.fill: parent
            visible: root.page === ""
            contentWidth: width
            contentHeight: panel.implicitHeight
            interactive: contentHeight > height
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            ColumnLayout {
                id: panel
                width: parent.width
                spacing: Touch.pick(8, 10)

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                Tile {
                    Layout.preferredWidth: 1
                    Layout.fillHeight: true

                    ToggleRow {
                        visible: !!root.net && root.net.wifiAvailable
                        icon: "network-wireless-symbolic"
                        title: "Wi-Fi"
                        on: !!root.net && root.net.wifiOn
                        subtitle: !root.net ? "" : root.net.wifiName || (root.net.wifiOn ? "On" : "Off")
                        onClicked: root.net.setWifi(!root.net.wifiOn)
                    }
                    ToggleRow {
                        visible: !!root.cell && root.cell.available
                        icon: "network-mobile-100-symbolic"
                        title: "Cellular"
                        on: !!root.cell && root.cell.enabled
                        subtitle: root.cell ? root.cell.subtitle : ""
                        onClicked: root.cell.toggle()
                    }
                    ToggleRow {
                        visible: !!root.bt
                        icon: "bluetooth-active-symbolic"
                        title: "Bluetooth"
                        hasDetails: true
                        on: !!root.bt && root.bt.on
                        subtitle: !root.bt ? "" : !root.bt.available ? "Not Available" : !root.bt.on ? "Off" : root.bt.connected > 0 ? root.bt.connected + " Connected" : "On"
                        onClicked: if (root.bt.available) root.bt.setOn(!root.bt.on)
                        onDetails: root.page = "bluetooth"
                    }
                    ToggleRow {
                        visible: !!root.nearby && root.nearby.available
                        icon: "kwick-nearby-symbolic"
                        title: "Send Nearby"
                        hasDetails: true
                        on: !!root.nearby && root.nearby.on
                        subtitle: root.nearby ? root.nearby.subtitle : ""
                        onClicked: root.nearby.toggle()
                        onDetails: root.page = "nearby"
                    }
                    ToggleRow {
                        icon: "network-wired-symbolic"
                        title: "Network"
                        on: !!root.net && root.net.wiredName !== ""
                        subtitle: !root.net ? "" : root.net.wiredName !== "" ? "Connected" : "Not Connected"
                        onClicked: root.settings("kcm_networkmanagement")
                    }
                }

                ColumnLayout {
                    Layout.preferredWidth: 1
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: 8

                    Tile {
                        Layout.fillHeight: true
                        ToggleRow {
                            icon: "night-light-symbolic"
                            title: "Focus"
                            on: root.focusOn
                            subtitle: root.focusOn ? "Do Not Disturb" : ""
                            onClicked: root.setFocus(!root.focusOn)
                        }
                    }

                    Tile {
                        Layout.fillHeight: true
                        visible: !!root.display && root.display.nightAvailable
                        ToggleRow {
                            icon: "redshift-status-day-symbolic"
                            title: "Night Light"
                            on: !!root.display && root.display.nightOn
                            onClicked: root.display.toggleNight()
                        }
                    }
                }
            }

            SliderTile {
                visible: !!root.display && root.display.available
                title: "Display"
                icon: "brightness-high-symbolic"
                value: root.display ? root.display.value : 0
                onMoved: v => root.display.setValue(Math.max(0.05, v))
            }

            SliderTile {
                title: "Sound"
                icon: root.sound ? root.sound.icon : "audio-volume-muted-symbolic"
                value: root.sound && !root.sound.muted ? root.sound.value : 0
                barActive: !!root.sound && root.sound.available
                onMoved: v => root.sound.setValue(v)
                onIconClicked: root.sound.toggleMute()
            }

            Tile {
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    Rectangle {
                        implicitWidth: 40
                        implicitHeight: 40
                        radius: 8
                        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.1)
                        clip: true

                        Image {
                            anchors.fill: parent
                            visible: status === Image.Ready
                            source: root.media && root.media.active ? root.media.art : ""
                            fillMode: Image.PreserveAspectCrop
                            sourceSize.width: 80
                            sourceSize.height: 80
                        }

                        Kirigami.Icon {
                            anchors.centerIn: parent
                            width: 22
                            height: 22
                            visible: !(root.media && root.media.active && root.media.art)
                            source: root.media && root.media.active && root.media.appIcon ? root.media.appIcon : "media-playback-start-symbolic"
                            opacity: root.media && root.media.active ? 1 : 0.45
                        }
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 0

                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            text: root.media && root.media.active ? (root.media.track || root.media.identity) : "Not Playing"
                            font.weight: Font.DemiBold
                            opacity: root.media && root.media.active ? 1 : 0.55
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                        PlasmaComponents3.Label {
                            Layout.fillWidth: true
                            visible: text !== ""
                            text: root.media && root.media.active ? root.media.artist : ""
                            font: Kirigami.Theme.smallFont
                            opacity: 0.6
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                        }
                    }

                    Repeater {
                        model: [
                            { icon: root.media && root.media.playing ? "media-playback-pause-symbolic" : "media-playback-start-symbolic", act: "toggle" },
                            { icon: "media-skip-forward-symbolic", act: "next" }
                        ]
                        delegate: MouseArea {
                            required property var modelData
                            implicitWidth: Touch.hit(24)
                            implicitHeight: Touch.hit(24)
                            enabled: !!root.media && root.media.active
                            opacity: enabled ? 1 : 0.35
                            cursorShape: Qt.PointingHandCursor
                            onClicked: root.media[modelData.act]()

                            Kirigami.Icon {
                                anchors.centerIn: parent
                                width: 18
                                height: 18
                                source: parent.modelData.icon
                            }
                        }
                    }
                }
            }

            GridLayout {
                visible: Touch.tablet
                Layout.fillWidth: true
                columns: fullRoot.narrow ? 2 : 4
                columnSpacing: 8
                rowSpacing: 8

                Repeater {
                    model: ["rotation", "screenshot", "keyboard", "tablet"]

                    delegate: Rectangle {
                        id: actionTile
                        required property string modelData
                        readonly property bool on: modelData === "rotation" ? root.rotationLocked : modelData === "tablet" ? Touch.tablet : false
                        readonly property string iconName: modelData === "rotation"
                            ? (root.rotationLocked ? "rotation-locked-symbolic" : "rotation-allowed-symbolic")
                            : modelData === "screenshot" ? "transform-crop-symbolic"
                            : modelData === "keyboard" ? "input-keyboard-virtual-show-symbolic"
                            : "view-fullscreen-symbolic"
                        readonly property string fallbackName: modelData === "rotation"
                            ? (root.rotationLocked ? "object-locked-symbolic" : "object-rotate-right-symbolic")
                            : modelData === "screenshot" ? "view-preview-symbolic"
                            : modelData === "keyboard" ? "input-keyboard-virtual-hide-symbolic"
                            : "window-maximize-symbolic"
                        readonly property string labelText: modelData === "rotation"
                            ? (root.rotationLocked ? (fullRoot.narrow ? "Rotation Lock" : "Locked") : (fullRoot.narrow ? "Auto-Rotate" : "Rotate"))
                            : modelData === "screenshot" ? (fullRoot.narrow ? "Screenshot" : "Capture")
                            : modelData === "keyboard" ? "Keyboard"
                            : (fullRoot.narrow ? "Tablet Mode" : "Tablet")

                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        Layout.minimumHeight: Touch.hit(fullRoot.narrow ? 50 : 56)
                        Layout.preferredHeight: Touch.hit(fullRoot.narrow ? 50 : 56)
                        radius: Touch.pick(14, 16)
                        scale: tileArea.pressed ? 0.96 : 1.0
                        color: on ? Kirigami.Theme.focusColor
                            : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, tileArea.pressed ? 0.16 : 0.08)
                        border.width: on ? 0 : 1
                        border.color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.06)

                        Behavior on color { ColorAnimation { duration: Kirigami.Units.shortDuration } }
                        Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                        RowLayout {
                            visible: fullRoot.narrow
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 10
                            spacing: 8

                            Kirigami.Icon {
                                Layout.preferredWidth: 20
                                Layout.preferredHeight: 20
                                source: actionTile.iconName
                                fallback: actionTile.fallbackName
                                isMask: actionTile.on || actionTile.modelData === "rotation" || actionTile.modelData === "tablet"
                                color: actionTile.on ? "#ffffff" : Kirigami.Theme.textColor
                            }

                            PlasmaComponents3.Label {
                                Layout.fillWidth: true
                                text: actionTile.labelText
                                font.family: Kirigami.Theme.smallFont.family
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                font.weight: actionTile.on ? Font.DemiBold : Font.Medium
                                color: actionTile.on ? "#ffffff" : Kirigami.Theme.textColor
                                opacity: actionTile.on ? 1 : 0.9
                                textFormat: Text.PlainText
                                maximumLineCount: 1
                                elide: Text.ElideRight
                            }
                        }

                        ColumnLayout {
                            visible: !fullRoot.narrow
                            anchors.fill: parent
                            anchors.leftMargin: 4
                            anchors.rightMargin: 4
                            anchors.topMargin: 6
                            anchors.bottomMargin: 6
                            spacing: 3

                            Kirigami.Icon {
                                Layout.alignment: Qt.AlignHCenter
                                Layout.preferredWidth: 20
                                Layout.preferredHeight: 20
                                source: actionTile.iconName
                                fallback: actionTile.fallbackName
                                isMask: actionTile.on || actionTile.modelData === "rotation" || actionTile.modelData === "tablet"
                                color: actionTile.on ? "#ffffff" : Kirigami.Theme.textColor
                            }

                            PlasmaComponents3.Label {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                text: actionTile.labelText
                                font.family: Kirigami.Theme.smallFont.family
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                font.weight: actionTile.on ? Font.DemiBold : Font.Medium
                                color: actionTile.on ? "#ffffff" : Kirigami.Theme.textColor
                                opacity: actionTile.on ? 1 : 0.85
                                textFormat: Text.PlainText
                                maximumLineCount: 1
                                elide: Text.ElideRight
                            }
                        }

                        MouseArea {
                            id: tileArea
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (actionTile.modelData === "rotation") {
                                    root.toggleRotation()
                                } else if (actionTile.modelData === "screenshot") {
                                    root.takeScreenshot()
                                } else if (actionTile.modelData === "keyboard") {
                                    root.expanded = false
                                    root.run("kwick-touch keyboard toggle")
                                } else {
                                    root.expanded = false
                                    root.run("kwick-touch tablet off")
                                }
                            }
                        }
                    }
                }
            }
        }
        }
    }
}
