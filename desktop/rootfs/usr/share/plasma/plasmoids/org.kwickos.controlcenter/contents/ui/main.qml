import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Window
import QtCore
import Qt.labs.folderlistmodel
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
    readonly property url kwickDir: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick"
    property double now: Date.now()
    property string page: ""
    property bool rotationLocked: false
    property bool efficient: false
    property bool reduceMotion: false
    property int shadeSeq: 0
    property int openSeq: 0
    readonly property int shadeAnimMs: reduceMotion ? 0 : (efficient ? 120 : 170)
    readonly property bool darkMode: Kirigami.Theme.backgroundColor.hslLightness < 0.5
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

    function readMotionPrefs() {
        perfStore.sync()
        a11yStore.sync()
        root.efficient = String(perfStore.value("efficient", "false")) === "true"
        root.reduceMotion = String(a11yStore.value("motion", "")) === "reduced"
    }

    function checkShadeState() {
        shadeStore.sync()
        const seq = parseInt(String(shadeStore.value("seq", "0")), 10) || 0
        if (seq === root.shadeSeq)
            return
        root.shadeSeq = seq
        const active = String(shadeStore.value("active", ""))
        if (active !== "quicksettings" && root.expanded)
            root.expanded = false
    }

    function toggleRotation() {
        const next = !rotationLocked
        rotationLocked = next
        run("kwick-touch rotation " + (next ? "locked" : "auto"))
    }

    function toggleDarkMode() {
        run("kwick-layout appearance " + (root.darkMode ? "light" : "dark"))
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
            readMotionPrefs()
            readRotation()
            openSeq += 1
            if (root.nearby)
                root.nearby.refresh()
            if (root.cell)
                root.cell.refresh()
        }
    }

    Component.onCompleted: {
        readMotionPrefs()
        readRotation()
        shadeStore.sync()
        root.shadeSeq = parseInt(String(shadeStore.value("seq", "0")), 10) || 0
    }

    Settings {
        id: perfStore
        location: root.kwickDir + "/performance"
    }

    Settings {
        id: a11yStore
        location: root.kwickDir + "/a11y"
    }

    Settings {
        id: shadeStore
        location: root.kwickDir + "/shade"
    }

    FolderListModel {
        folder: root.kwickDir
        nameFilters: ["shade", "performance", "a11y"]
        showDirs: false
        showHidden: true
        onDataChanged: {
            root.readMotionPrefs()
            root.checkShadeState()
        }
        onRowsInserted: {
            root.readMotionPrefs()
            root.checkShadeState()
        }
        onModelReset: {
            root.readMotionPrefs()
            root.checkShadeState()
        }
    }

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
        readonly property bool mobileBar: Touch.tablet && Screen.width > 0 && Screen.width < 600
        readonly property bool showCell: !!root.cell && root.cell.available
        readonly property bool showNet: mobileBar && !!root.net && (root.net.wifiName !== "" || root.net.wiredName !== "")
        readonly property real pad: mobileBar ? 4 : Kirigami.Units.smallSpacing * 2
        Layout.minimumWidth: Math.max(Touch.active ? (mobileBar ? 36 : 32) : 0, (showCell || showNet) ? Math.ceil(compactRow.implicitWidth + pad * 2) : Kirigami.Units.iconSizes.smallMedium + Kirigami.Units.smallSpacing)
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.fillHeight: true
        hoverEnabled: true
        onClicked: root.expanded = !root.expanded

        Row {
            id: compactRow
            anchors.centerIn: parent
            spacing: compact.mobileBar ? 6 : Touch.pick(6, 8)

            Row {
                visible: compact.showCell
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Row {
                    anchors.verticalCenter: parent.verticalCenter
                    height: 12
                    spacing: 2

                    Repeater {
                        model: 4
                        delegate: Rectangle {
                            required property int index
                            width: 3
                            height: 3 + index * 3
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
                    verticalAlignment: Text.AlignVCenter
                    text: root.cell ? root.cell.tech : ""
                    font.pixelSize: compact.mobileBar ? 11 : 10
                    font.weight: Font.DemiBold
                    color: Kirigami.Theme.textColor
                    textFormat: Text.PlainText
                }
            }

            Kirigami.Icon {
                visible: compact.showNet
                anchors.verticalCenter: parent.verticalCenter
                width: 15
                height: 15
                source: root.net && root.net.wifiName !== "" ? "network-wireless-connected-100-symbolic" : "network-wired-activated-symbolic"
                fallback: root.net && root.net.wifiName !== "" ? "network-wireless-symbolic" : "network-wired-symbolic"
                isMask: true
                color: Kirigami.Theme.textColor
            }

            Kirigami.Icon {
                anchors.verticalCenter: parent.verticalCenter
                width: compact.mobileBar ? 15 : Kirigami.Units.iconSizes.smallMedium
                height: width
                source: "kwick-controlcenter-symbolic"
                fallback: "configure-symbolic"
                isMask: true
                color: Kirigami.Theme.textColor
            }
        }
    }

    fullRepresentation: Item {
        id: fullRoot
        readonly property bool narrow: Screen.width < 600 || width < 340
        readonly property int pageMs: root.reduceMotion ? 0 : 150
        readonly property real contentH: (root.page === "wifi" ? wifiDetail : root.page === "cellular" ? cellDetail : root.page === "nearby" ? nearbyDetail : root.page ? detail : panel).implicitHeight + grabHandle.height

        function resetClosed() {
            openAnim.stop()
            snapAnim.stop()
            closeAnim.stop()
            sheet.closing = false
            sheet.dragY = 0
            sheet.slideY = 0
            sheet.enterOpacity = 1
        }

        function playOpen() {
            closeAnim.stop()
            snapAnim.stop()
            openAnim.stop()
            sheet.closing = false
            sheet.dragY = 0
            if (root.shadeAnimMs <= 0) {
                sheet.slideY = 0
                sheet.enterOpacity = 1
                return
            }
            sheet.slideY = -28
            sheet.enterOpacity = 0
            openAnim.restart()
        }

        function dismissSheet() {
            if (sheet.closing)
                return
            openAnim.stop()
            snapAnim.stop()
            if (root.shadeAnimMs <= 0) {
                resetClosed()
                root.expanded = false
                return
            }
            sheet.closing = true
            closeAnim.restart()
        }

        clip: true
        Layout.minimumWidth: Math.min(Touch.active ? 366 : Kirigami.Units.gridUnit * 17, Math.max(280, Screen.width - 24))
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.minimumHeight: Math.min(contentH, Math.max(320, Screen.height - 84))
        Layout.preferredHeight: Layout.minimumHeight
        Layout.maximumHeight: Layout.minimumHeight

        Connections {
            target: root
            function onOpenSeqChanged() {
                if (root.expanded)
                    fullRoot.playOpen()
            }
            function onExpandedChanged() {
                if (!root.expanded)
                    fullRoot.resetClosed()
            }
        }

        Component.onCompleted: {
            if (root.expanded)
                fullRoot.playOpen()
        }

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
                    duration: root.shadeAnimMs
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: sheet
                    property: "enterOpacity"
                    to: 1
                    duration: root.shadeAnimMs
                    easing.type: Easing.OutCubic
                }
            }

            NumberAnimation {
                id: snapAnim
                target: sheet
                property: "dragY"
                to: 0
                duration: root.reduceMotion ? 0 : (root.efficient ? 110 : 150)
                easing.type: Easing.OutCubic
            }

            ParallelAnimation {
                id: closeAnim
                NumberAnimation {
                    target: sheet
                    property: "dragY"
                    to: -Math.min(120, Math.max(72, sheet.height * 0.25))
                    duration: root.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(root.shadeAnimMs * 0.72)))
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: sheet
                    property: "enterOpacity"
                    to: 0
                    duration: root.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(root.shadeAnimMs * 0.72)))
                    easing.type: Easing.OutCubic
                }
                onFinished: {
                    sheet.closing = false
                    sheet.dragY = 0
                    sheet.slideY = 0
                    sheet.enterOpacity = 1
                    root.expanded = false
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
                    id: wifiScroll
                    width: parent.width
                    height: parent.height
                    x: root.page === "wifi" ? 0 : 28
                    opacity: root.page === "wifi" ? 1 : 0
                    visible: opacity > 0.01
                    enabled: root.page === "wifi"
                    contentWidth: width
                    contentHeight: wifiDetail.implicitHeight
                    interactive: contentHeight > height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds

                    Behavior on x {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    Behavior on opacity {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    WifiPage {
                        id: wifiDetail
                        width: parent.width
                        net: root.net
                        onBack: root.page = ""
                        onOpenSettings: {
                            root.expanded = false
                            root.run("kwick-settings network")
                        }
                    }
                }

                Flickable {
                    id: btScroll
                    width: parent.width
                    height: parent.height
                    x: root.page === "bluetooth" ? 0 : 28
                    opacity: root.page === "bluetooth" ? 1 : 0
                    visible: opacity > 0.01
                    enabled: root.page === "bluetooth"
                    contentWidth: width
                    contentHeight: detail.implicitHeight
                    interactive: contentHeight > height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds

                    Behavior on x {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    Behavior on opacity {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    BluetoothPage {
                        id: detail
                        width: parent.width
                        bt: root.bt
                        onBack: root.page = ""
                        onOpenSettings: {
                            root.expanded = false
                            root.run("kwick-bluetooth settings")
                        }
                    }
                }

                Flickable {
                    id: nearbyScroll
                    width: parent.width
                    height: parent.height
                    x: root.page === "nearby" ? 0 : 28
                    opacity: root.page === "nearby" ? 1 : 0
                    visible: opacity > 0.01
                    enabled: root.page === "nearby"
                    contentWidth: width
                    contentHeight: nearbyDetail.implicitHeight
                    interactive: contentHeight > height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds

                    Behavior on x {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    Behavior on opacity {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    NearbyPage {
                        id: nearbyDetail
                        width: parent.width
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
                }

                Flickable {
                    id: cellScroll
                    width: parent.width
                    height: parent.height
                    x: root.page === "cellular" ? 0 : 28
                    opacity: root.page === "cellular" ? 1 : 0
                    visible: opacity > 0.01
                    enabled: root.page === "cellular"
                    contentWidth: width
                    contentHeight: cellDetail.implicitHeight
                    interactive: contentHeight > height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds

                    Behavior on x {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    Behavior on opacity {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    CellularPage {
                        id: cellDetail
                        width: parent.width
                        cell: root.cell
                        reduceMotion: root.reduceMotion
                        onBack: root.page = ""
                        onOpenPhone: {
                            root.expanded = false
                            root.run("kwick-phone")
                        }
                        onOpenSettings: {
                            root.expanded = false
                            root.run("kwick-settings network")
                        }
                    }
                }

                Flickable {
                    width: parent.width
                    height: parent.height
                    x: root.page === "" ? 0 : -18
                    opacity: root.page === "" ? 1 : 0
                    visible: opacity > 0.01
                    enabled: root.page === ""
                    contentWidth: width
                    contentHeight: panel.implicitHeight
                    interactive: contentHeight > height
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds

                    Behavior on x {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

                    Behavior on opacity {
                        enabled: fullRoot.pageMs > 0
                        NumberAnimation { duration: fullRoot.pageMs; easing.type: Easing.OutCubic }
                    }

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
                                hasDetails: true
                                on: !!root.net && root.net.wifiOn
                                subtitle: !root.net ? "" : root.net.wifiName || (root.net.wifiOn ? "On" : "Off")
                                onClicked: root.net.setWifi(!root.net.wifiOn)
                                onDetails: root.page = "wifi"
                            }
                            ToggleRow {
                                visible: !!root.cell && root.cell.available
                                icon: "network-mobile-100-symbolic"
                                title: "Cellular"
                                hasDetails: true
                                on: !!root.cell && root.cell.enabled
                                subtitle: root.cell ? root.cell.subtitle : ""
                                onClicked: root.cell.toggle()
                                onDetails: root.page = "cellular"
                            }
                            ToggleRow {
                                visible: !!root.bt
                                icon: "network-bluetooth-symbolic"
                                fallback: "bluetooth-active-symbolic"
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
                                onClicked: {
                                    root.expanded = false
                                    root.run("kwick-settings network")
                                }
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
                                    icon: "notifications-disabled-symbolic"
                                    fallback: "night-light-symbolic"
                                    title: "Do Not Disturb"
                                    on: root.focusOn
                                    subtitle: root.focusOn ? "On" : "Off"
                                    onClicked: root.setFocus(!root.focusOn)
                                }
                            }

                            Tile {
                                Layout.fillHeight: true
                                ToggleRow {
                                    icon: root.darkMode ? "weather-clear-night-symbolic" : "weather-clear-symbolic"
                                    fallback: "contrast-symbolic"
                                    title: "Dark Mode"
                                    on: root.darkMode
                                    subtitle: root.darkMode ? "On" : "Off"
                                    onClicked: root.toggleDarkMode()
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
                        visible: Touch.tablet || Touch.active
                        Layout.fillWidth: true
                        columns: 4
                        columnSpacing: 10
                        rowSpacing: 10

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
                                    : "tablet-symbolic"
                                readonly property string fallbackName: modelData === "rotation"
                                    ? (root.rotationLocked ? "object-locked-symbolic" : "object-unlocked-symbolic")
                                    : modelData === "screenshot" ? "view-preview-symbolic"
                                    : modelData === "keyboard" ? "input-keyboard-symbolic"
                                    : "view-fullscreen-symbolic"
                                readonly property string labelText: modelData === "rotation"
                                    ? (root.rotationLocked ? "Rotation Lock" : "Auto-Rotate")
                                    : modelData === "screenshot" ? "Screenshot"
                                    : modelData === "keyboard" ? "Keyboard"
                                    : "Tablet Mode"

                                Layout.fillWidth: true
                                Layout.preferredWidth: 1
                                Layout.minimumHeight: Touch.hit(54)
                                Layout.preferredHeight: Touch.hit(54)
                                radius: 18
                                scale: tileArea.pressed ? 0.92 : 1.0
                                color: on ? (tileArea.pressed ? Qt.darker("#0A84FF", 1.14) : "#0A84FF")
                                    : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, tileArea.pressed ? 0.16 : 0.085)
                                border.width: on ? 0 : 1
                                border.color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.09)
                                Accessible.role: Accessible.Button
                                Accessible.name: actionTile.labelText
                                Accessible.checked: actionTile.on
                                QQC2.ToolTip.visible: tileArea.containsMouse
                                QQC2.ToolTip.delay: 450
                                QQC2.ToolTip.text: actionTile.labelText

                                Behavior on color {
                                    enabled: !root.reduceMotion
                                    ColorAnimation { duration: 130; easing.type: Easing.OutCubic }
                                }
                                Behavior on scale {
                                    enabled: !root.reduceMotion
                                    NumberAnimation { duration: 90; easing.type: Easing.OutCubic }
                                }

                                Kirigami.Icon {
                                    anchors.centerIn: parent
                                    width: 22
                                    height: 22
                                    source: actionTile.iconName
                                    fallback: actionTile.fallbackName
                                    isMask: true
                                    color: actionTile.on ? "#ffffff" : Kirigami.Theme.textColor
                                }

                                MouseArea {
                                    id: tileArea
                                    anchors.fill: parent
                                    hoverEnabled: true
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
                                            root.run("kwick-touch tablet " + (Touch.tablet ? "off" : "on"))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            }

            Item {
                id: grabHandle
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: Touch.hit(24)

                Rectangle {
                    anchors.centerIn: parent
                    width: handleDrag.active ? 48 : 38
                    height: 4
                    radius: 2
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, handleDrag.active ? 0.65 : 0.34)

                    Behavior on width {
                        enabled: !root.reduceMotion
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
                                fullRoot.dismissSheet()
                            } else if (root.reduceMotion) {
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
                    onTapped: fullRoot.dismissSheet()
                }
            }
        }
    }
}
