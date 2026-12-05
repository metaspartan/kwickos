import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.extras as PlasmaExtras
import org.kde.plasma.plasma5support as P5Support
import org.kde.plasma.private.sessions as Sessions
import org.kde.coreaddons as KCoreAddons
import org.kde.ksvg as KSvg
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    property bool menuOpen: false
    property Item button: null
    readonly property string userName: user.fullName || user.loginName
    readonly property bool mobileBar: Touch.tablet && Screen.width > 0 && Screen.width < 600
    property date now: new Date()
    readonly property string mobileTime: Qt.formatTime(now, "h:mm")

    onMobileBarChanged: {
        if (mobileBar)
            now = new Date()
    }

    function run(cmd) {
        exec.connectSource(cmd)
    }

    function openMenu() {
        menu.visualParent = button
        menu.openRelative()
    }

    preferredRepresentation: fullRepresentation
    Plasmoid.icon: "kwickos-menubar"
    Plasmoid.title: "KwickOS"
    toolTipMainText: ""
    toolTipSubText: ""

    Plasmoid.onActivated: openMenu()

    P5Support.DataSource {
        id: exec
        engine: "executable"
        onNewData: source => disconnectSource(source)
    }

    P5Support.DataSource {
        id: clockSource
        engine: "time"
        connectedSources: root.mobileBar ? ["Local"] : []
        interval: 60000
        intervalAlignment: P5Support.Types.AlignToMinute
        onNewData: root.now = new Date()
    }

    Sessions.SessionManagement {
        id: session
    }

    KCoreAddons.KUser {
        id: user
    }

    PlasmaExtras.Menu {
        id: menu
        placement: PlasmaExtras.Menu.BottomPosedLeftAlignedPopup
        onStatusChanged: root.menuOpen = status !== PlasmaExtras.Menu.Closed

        PlasmaExtras.MenuItem {
            text: "About This Computer"
            onClicked: root.run("kwick-settings about")
        }
        PlasmaExtras.MenuItem { separator: true }
        PlasmaExtras.MenuItem {
            text: "System Settings…"
            onClicked: root.run("kwick-settings")
        }
        PlasmaExtras.MenuItem {
            text: "Software…"
            onClicked: root.run("kwick-store || plasma-discover")
        }
        PlasmaExtras.MenuItem {
            text: "Updates…"
            onClicked: root.run("kwick-software-update || kwick-settings software-update")
        }
        PlasmaExtras.MenuItem { separator: true }
        PlasmaExtras.MenuItem {
            text: "Force Exit…\tMeta+Alt+Esc"
            onClicked: root.run("kwick-force-quit")
        }
        PlasmaExtras.MenuItem { separator: true }
        PlasmaExtras.MenuItem {
            text: "Sleep"
            visible: session.canSuspend
            onClicked: session.suspend()
        }
        PlasmaExtras.MenuItem {
            text: "Restart…"
            visible: session.canReboot
            onClicked: session.requestReboot()
        }
        PlasmaExtras.MenuItem {
            text: "Shut Down…"
            visible: session.canShutdown
            onClicked: session.requestShutdown()
        }
        PlasmaExtras.MenuItem { separator: true }
        PlasmaExtras.MenuItem {
            text: "Lock Screen\tMeta+L"
            visible: session.canLock
            onClicked: session.lock()
        }
        PlasmaExtras.MenuItem {
            text: "Log Out " + root.userName + "…\tCtrl+Alt+Del"
            visible: session.canLogout
            onClicked: session.requestLogout()
        }
    }

    fullRepresentation: MouseArea {
        id: compact

        property bool held: false

        Layout.minimumWidth: root.mobileBar
            ? Math.max(Touch.hit(44), timeLabel.implicitWidth + 12)
            : Touch.hit(icon.width + frame.margins.left + frame.margins.right)
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.fillHeight: true
        Component.onCompleted: root.button = compact
        onPressed: {
            held = false
            if (!root.mobileBar) {
                root.menuOpen ? menu.close() : root.openMenu()
            }
        }
        onPressAndHold: {
            if (root.mobileBar) {
                held = true
                root.openMenu()
            }
        }
        onClicked: {
            if (root.mobileBar && !held) {
                if (root.menuOpen)
                    menu.close()
                else
                    root.run("kwick-touch do notifications")
            }
        }

        KSvg.FrameSvgItem {
            id: frame
            anchors.fill: parent
            visible: !root.mobileBar || root.menuOpen
            imagePath: "widgets/menubaritem"
            prefix: root.menuOpen ? "pressed" : "normal"
        }

        Kirigami.Icon {
            id: icon
            anchors.centerIn: parent
            visible: !root.mobileBar
            width: Kirigami.Units.iconSizes.smallMedium
            height: width
            source: "kwickos-menubar"
            isMask: true
            color: Kirigami.Theme.textColor
        }

        PlasmaComponents3.Label {
            id: timeLabel
            anchors.centerIn: parent
            visible: root.mobileBar
            text: root.mobileTime
            font.pixelSize: 14
            font.weight: Font.Bold
            color: Kirigami.Theme.textColor
            textFormat: Text.PlainText
        }
    }
}
