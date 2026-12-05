import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami
import org.kde.plasma.private.batterymonitor
import org.kde.plasma.private.battery
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    readonly property bool has: battery.hasInternalBatteries
    readonly property int percent: Math.round(battery.percent)
    readonly property bool charging: battery.pluggedIn && battery.state === BatteryControlModel.Charging
    readonly property bool plugged: battery.pluggedIn
    readonly property bool full: battery.pluggedIn && battery.state === BatteryControlModel.FullyCharged
    readonly property int limit: battery.chargeStopThreshold > 0 && battery.chargeStopThreshold < 100 ? battery.chargeStopThreshold : 100
    readonly property bool onHold: battery.pluggedIn && !charging && !full && limit < 100 && percent >= limit - 5
    readonly property bool lowPower: profiles.activeProfile === "power-saver"
    readonly property bool showPercentage: !(Plasmoid.configuration.showPercentage === false || Plasmoid.configuration.showPercentage === "false") && (Screen.width >= 480 || Touch.tablet)
    property string lastProfile: "balanced"

    function duration(ms) {
        var m = Math.round(ms / 60000)
        return Math.floor(m / 60) + ":" + ("0" + (m % 60)).slice(-2)
    }

    readonly property string detail: {
        if (!has)
            return ""
        if (full)
            return "Fully Charged"
        if (onHold)
            return "Charging On Hold"
        if (charging)
            return battery.smoothedRemainingMsec > 0 ? duration(battery.smoothedRemainingMsec) + " until full" : "Charging"
        if (plugged)
            return "Not Charging"
        return battery.smoothedRemainingMsec > 0 ? duration(battery.smoothedRemainingMsec) + " remaining" : "Calculating…"
    }

    function run(cmd) {
        exec.connectSource(cmd)
    }

    function setLowPower(on) {
        if (on) {
            if (profiles.activeProfile !== "power-saver" && profiles.activeProfile !== "")
                root.lastProfile = profiles.activeProfile
            profiles.setProfile("power-saver")
        } else {
            profiles.setProfile(root.lastProfile === "power-saver" ? "balanced" : root.lastProfile)
        }
    }

    Plasmoid.title: "Battery"
    Plasmoid.icon: "battery"
    Plasmoid.status: has ? PlasmaCore.Types.ActiveStatus : PlasmaCore.Types.HiddenStatus
    toolTipMainText: has ? "Battery " + percent + "%" : "No Battery"
    toolTipSubText: detail
    preferredRepresentation: compactRepresentation

    BatteryControlModel {
        id: battery
    }

    PowerProfilesControl {
        id: profiles
        isSilent: true
    }

    P5Support.DataSource {
        id: exec
        engine: "executable"
        onNewData: source => disconnectSource(source)
    }

    compactRepresentation: MouseArea {
        id: compact
        readonly property bool mobileBar: Touch.tablet && Screen.width > 0 && Screen.width < 600
        readonly property real w: root.has ? Math.max(mobileBar ? 44 : Touch.hit(0), Math.ceil(row.implicitWidth + (mobileBar ? 6 : Kirigami.Units.smallSpacing * (Screen.width < 480 ? 2 : 3)))) : 0
        Layout.minimumWidth: w
        Layout.preferredWidth: w
        Layout.maximumWidth: w
        Layout.fillHeight: true
        visible: root.has
        hoverEnabled: true
        onClicked: root.expanded = !root.expanded

        Rectangle {
            anchors.fill: parent
            anchors.topMargin: 2
            anchors.bottomMargin: 2
            radius: 5
            color: Kirigami.Theme.textColor
            opacity: root.expanded ? 0.16 : compact.containsMouse ? 0.08 : 0
        }

        Row {
            id: row
            anchors.centerIn: parent
            spacing: compact.mobileBar ? 5 : 6

            PlasmaComponents3.Label {
                anchors.verticalCenter: parent.verticalCenter
                visible: root.showPercentage
                text: root.percent + "%"
                font.weight: compact.mobileBar ? Font.DemiBold : Font.Medium
                textFormat: Text.PlainText
            }

            BatteryGlyph {
                anchors.verticalCenter: parent.verticalCenter
                height: Math.round(Math.min(compact.height * 0.52, compact.mobileBar ? 12 : 14))
                percent: root.percent
                charging: root.charging
                plugged: root.plugged && !root.charging
                lowPower: root.lowPower
                ink: Kirigami.Theme.textColor
            }
        }
    }

    fullRepresentation: ColumnLayout {
        id: menu
        Layout.minimumWidth: Math.min(Kirigami.Units.gridUnit * 15, Math.max(220, Screen.width - 16))
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        spacing: 0

        readonly property color ink: Kirigami.Theme.textColor

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            Layout.topMargin: 8
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: "Battery"
                font.weight: Font.Bold
                textFormat: Text.PlainText
            }
            PlasmaComponents3.Label {
                text: root.percent + "%"
                opacity: 0.6
                textFormat: Text.PlainText
            }
        }

        PlasmaComponents3.Label {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            Layout.topMargin: 2
            text: "Power Source: " + (root.plugged ? "Power Adapter" : "Battery")
            opacity: 0.6
            font: Kirigami.Theme.smallFont
            textFormat: Text.PlainText
        }

        PlasmaComponents3.Label {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            text: root.onHold ? "Charge limited to " + root.limit + "% to protect the battery" : root.detail
            opacity: 0.6
            font: Kirigami.Theme.smallFont
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            Layout.topMargin: 8
            Layout.bottomMargin: 4
            height: 1
            color: Qt.rgba(menu.ink.r, menu.ink.g, menu.ink.b, 0.12)
        }

        MouseArea {
            id: lpm
            Layout.fillWidth: true
            Layout.leftMargin: 4
            Layout.rightMargin: 4
            implicitHeight: Touch.hit(28)
            hoverEnabled: true
            visible: profiles.profiles.indexOf("power-saver") >= 0
            onClicked: root.setLowPower(!root.lowPower)

            Rectangle {
                anchors.fill: parent
                radius: 5
                color: lpm.containsMouse ? Qt.rgba(menu.ink.r, menu.ink.g, menu.ink.b, 0.1) : "transparent"
            }
            PlasmaComponents3.Label {
                anchors.left: parent.left
                anchors.leftMargin: 8
                anchors.right: lpmSwitch.left
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                text: "Low Power Mode"
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }
            Rectangle {
                id: lpmSwitch
                anchors.right: parent.right
                anchors.rightMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                width: Touch.pick(30, 42)
                height: Touch.pick(18, 26)
                radius: height / 2
                color: root.lowPower ? "#ffcc00" : Qt.rgba(menu.ink.r, menu.ink.g, menu.ink.b, 0.2)
                Behavior on color { ColorAnimation { duration: Kirigami.Units.shortDuration } }
                Rectangle {
                    width: parent.height - 4
                    height: width
                    radius: width / 2
                    y: 2
                    x: root.lowPower ? parent.width - width - 2 : 2
                    color: "white"
                    Behavior on x { NumberAnimation { duration: Kirigami.Units.shortDuration } }
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            Layout.topMargin: 4
            Layout.bottomMargin: 4
            height: 1
            color: Qt.rgba(menu.ink.r, menu.ink.g, menu.ink.b, 0.12)
        }

        MouseArea {
            id: open
            Layout.fillWidth: true
            Layout.leftMargin: 4
            Layout.rightMargin: 4
            Layout.bottomMargin: 6
            implicitHeight: Touch.hit(28)
            hoverEnabled: true
            onClicked: {
                root.expanded = false
                root.run("kwick-settings battery")
            }
            Rectangle {
                anchors.fill: parent
                radius: 5
                color: open.containsMouse ? Kirigami.Theme.highlightColor : "transparent"
            }
            PlasmaComponents3.Label {
                anchors.left: parent.left
                anchors.leftMargin: 8
                anchors.verticalCenter: parent.verticalCenter
                text: "Battery Settings…"
                color: open.containsMouse ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                textFormat: Text.PlainText
            }
        }
    }
}
