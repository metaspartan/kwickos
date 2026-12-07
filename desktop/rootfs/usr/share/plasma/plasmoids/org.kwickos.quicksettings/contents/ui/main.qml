import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import QtCore
import Qt.labs.folderlistmodel
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.plasma.networkmanagement as PlasmaNM
import org.kde.plasma.private.batterymonitor
import org.kde.plasma.private.battery
import org.kde.notificationmanager as NotificationManager
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    readonly property string cc: "file:///usr/share/plasma/plasmoids/org.kwickos.controlcenter/contents/ui/"
    readonly property string vpnDir: "file:///usr/share/plasma/plasmoids/org.kwickos.vpn/contents/ui/"
    readonly property url kwickDir: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick"
    readonly property bool fromTop: Plasmoid.location === PlasmaCore.Types.TopEdge
    readonly property var net: make(cc + "NetworkSource.qml")
    readonly property var bt: make(cc + "BluetoothSource.qml")
    readonly property var display: make(cc + "DisplaySource.qml")
    readonly property var sound: make(cc + "SoundSource.qml")
    readonly property var media: make(cc + "PlayerSource.qml")
    readonly property var vpn: make(vpnDir + "NmBackend.qml")
    readonly property var vpnExec: make(vpnDir + "Exec.qml")
    readonly property alias cell: cellSource
    readonly property var vpnProfiles: vpn ? vpn.profiles : []
    readonly property var vpnUp: vpnProfiles.filter(p => p.state === "connected" || p.state === "connecting")
    readonly property bool airplane: PlasmaNM.Configuration.airplaneModeEnabled
    readonly property bool saver: profiles.activeProfile === "power-saver"
    readonly property bool darkMode: Fluent.dark
    property double now: Date.now()
    property bool rotationLocked: false
    property bool efficient: false
    property bool reduceMotion: false
    property int shadeSeq: 0
    property int openSeq: 0
    readonly property int shadeAnimMs: reduceMotion ? 0 : (efficient ? 120 : 170)
    readonly property bool focusOn: {
        const until = focusSettings.notificationsInhibitedUntil
        return (!isNaN(until.getTime()) && until.getTime() > now) || focusSettings.notificationsInhibitedByApplication
    }
    readonly property string rotationCmd: "sh -c 'sed -n \"s/^rotation=//p\" \"${XDG_CONFIG_HOME:-$HOME/.config}/kwick/touch\" 2>/dev/null | tail -n 1'"
    readonly property string netIcon: airplane ? "network-flightmode-on"
        : net && net.wifiName ? "network-wireless-connected-100"
        : net && net.wiredName ? "network-wired-activated"
        : "network-offline"

    function make(url) {
        const c = Qt.createComponent(url)
        if (c.status !== Component.Ready) {
            console.warn("quicksettings:", c.errorString())
            return null
        }
        return c.createObject(root)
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
        if (active !== "quicksettings" && flyout.visible)
            flyout.visible = false
    }

    function toggleRotation() {
        const next = !rotationLocked
        rotationLocked = next
        run("kwick-touch rotation " + (next ? "locked" : "auto"))
    }

    function toggleDarkMode() {
        run("kwick-layout appearance " + (root.darkMode ? "light" : "dark"))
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

    function takeScreenshot() {
        close()
        run("sh -c 'sleep 0.25; kwick-capture || spectacle'")
    }

    function close() {
        flyout.visible = false
    }

    function open(cmd) {
        close()
        run(cmd)
    }

    function setSaver(on) {
        profiles.setProfile(on ? "power-saver" : profiles.configuredProfile || "balanced")
    }

    function setVpn(id, on) {
        if (vpnExec)
            vpnExec.run("kwick-vpn " + (on ? "up " : "down ") + vpnExec.quote(id) + " 2>&1")
    }

    function toggleVpn() {
        if (vpnUp.length > 0)
            vpnUp.forEach(p => setVpn(p.id, false))
        else if (vpnProfiles.length > 0)
            setVpn(vpnProfiles[0].id, true)
        else
            panel.page = "vpn"
    }

    function setAirplane(on) {
        handler.enableAirplaneMode(on)
        PlasmaNM.Configuration.airplaneModeEnabled = on
        if (bt)
            bt.setOn(!on)
    }

    function toggleNight() {
        if (!display)
            return
        if (display.nightAvailable)
            display.toggleNight()
        else
            enableNight()
    }

    function enableNight() {
        run("kwriteconfig6 --file kwinrc --group NightColor --key Active true")
        run("kwriteconfig6 --file kwinrc --group NightColor --key Mode Constant")
        reconfigure.start()
    }

    preferredRepresentation: compactRepresentation
    fullRepresentation: Item {}
    Plasmoid.icon: "systemsettings-quick-settings"
    Plasmoid.title: "Quick Settings"
    toolTipMainText: flyout.visible ? "" : net && net.wifiName ? net.wifiName : net && net.wiredName ? "Ethernet" : cellSource.available && cellSource.enabled ? (cellSource.carrier || "Mobile Data") : "Not connected"
    toolTipSubText: sound && sound.available ? "Volume " + Math.round(sound.value * 100) + "%" : ""

    onExpandedChanged: {
        if (root.expanded) {
            root.expanded = false
            flyout.toggle()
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

    NotificationManager.Settings {
        id: focusSettings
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

    PlasmaNM.Handler {
        id: handler
    }

    PowerProfilesControl {
        id: profiles
    }

    BatteryControlModel {
        id: battery
    }

    CellularSource {
        id: cellSource
        watching: flyout.visible
    }

    Timer {
        id: reconfigure
        interval: 300
        onTriggered: root.run("qdbus6 org.kde.KWin /KWin reconfigure")
    }

    Connections {
        target: root.display
        function onEnableNight() {
            root.enableNight()
        }
    }

    compactRepresentation: TaskbarButton {
        open: flyout.visible
        onClicked: flyout.toggle()
        onWheel: wheel => {
            if (root.sound)
                root.sound.setValue(root.sound.value + (wheel.angleDelta.y > 0 ? 0.02 : -0.02))
        }
        Component.onCompleted: flyout.anchorItem = this

        Row {
            spacing: 8

            Row {
                visible: cellSource.available
                anchors.verticalCenter: parent.verticalCenter
                spacing: 4

                Row {
                    anchors.verticalCenter: parent.verticalCenter
                    height: 12
                    spacing: 1.5

                    Repeater {
                        model: 4
                        delegate: Rectangle {
                            required property int index
                            width: 2.5
                            height: 3 + index * 3
                            radius: 1
                            anchors.bottom: parent.bottom
                            color: Fluent.text
                            opacity: cellSource.enabled && index < cellSource.bars ? 1.0 : 0.28
                        }
                    }
                }

                FluentText {
                    visible: cellSource.enabled && cellSource.tech !== ""
                    anchors.verticalCenter: parent.verticalCenter
                    text: cellSource.tech
                    font.pixelSize: 10
                    font.weight: Font.DemiBold
                }
            }

            Repeater {
                model: [root.vpnUp.length > 0 ? "network-vpn" : root.netIcon,
                        root.sound ? root.sound.icon.replace("-symbolic", "") : "audio-volume-high",
                        battery.hasInternalBatteries ? "battery-" + ("00" + Math.round(battery.percent / 10) * 10).slice(-3) + (battery.pluggedIn ? "-charging" : "") : ""]

                delegate: Kirigami.Icon {
                    required property string modelData
                    visible: modelData !== ""
                    width: 16
                    height: 16
                    source: modelData + "-symbolic"
                    isMask: true
                    color: Fluent.text
                }
            }
        }
    }

    Flyout {
        id: flyout

        function placeTop() {
            if (!root.fromTop)
                return
            const p = anchorItem ? anchorItem.Window.window : null
            if (!p)
                return
            const s = anchorItem.Screen
            const wantX = s.width < 600
                ? Math.round(s.virtualX + (s.width - width) / 2)
                : s.virtualX + s.width - width - 12
            const wantY = s.virtualY + p.height + 8
            if (Math.abs(x - wantX) > 1)
                x = wantX
            if (Math.abs(y - wantY) > 1)
                y = wantY
        }

        onWidthChanged: if (root.fromTop) Qt.callLater(placeTop)
        onHeightChanged: if (root.fromTop) Qt.callLater(placeTop)
        onYChanged: if (root.fromTop && visible) Qt.callLater(placeTop)
        onVisibleChanged: {
            if (visible) {
                panel.openPage("")
                root.now = Date.now()
                root.readMotionPrefs()
                root.readRotation()
                cellSource.refresh()
                root.openSeq += 1
                panel.playOpen()
                if (root.fromTop)
                    Qt.callLater(placeTop)
            } else {
                panel.resetClosed()
            }
        }
        mainItem: QuickPanel {
            id: panel
            qs: root
            battery: battery
        }
    }
}
