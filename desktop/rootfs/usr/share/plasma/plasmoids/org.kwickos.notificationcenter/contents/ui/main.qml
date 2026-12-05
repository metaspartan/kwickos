import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import QtCore
import Qt.labs.folderlistmodel
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.notificationmanager as NotificationManager
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    property date now: new Date()
    property bool efficient: false
    property bool reduceMotion: false
    property int shadeSeq: 0
    property int openSeq: 0
    readonly property url kwickDir: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick"
    readonly property bool fromTop: Plasmoid.location === PlasmaCore.Types.TopEdge
    readonly property int shadeAnimMs: reduceMotion ? 0 : (efficient ? 120 : 170)
    readonly property bool use24h: Plasmoid.configuration.use24h
    readonly property bool quiet: {
        const until = settings.notificationsInhibitedUntil
        return (!isNaN(until.getTime()) && until.getTime() > now.getTime()) || settings.notificationsInhibitedByApplication
    }

    function close() {
        flyout.visible = false
    }

    function setQuiet(minutes) {
        if (minutes > 0) {
            settings.notificationsInhibitedUntil = new Date(Date.now() + minutes * 60000)
        } else {
            settings.notificationsInhibitedUntil = undefined
            settings.revokeApplicationInhibitions()
        }
        settings.save()
        now = new Date()
    }

    function clearAll() {
        history.clear(NotificationManager.Notifications.ClearExpired)
        for (let i = history.count - 1; i >= 0; --i) {
            history.close(history.index(i, 0))
        }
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
        if (active !== "notifications" && flyout.visible)
            flyout.visible = false
    }

    preferredRepresentation: compactRepresentation
    fullRepresentation: Item {}
    Plasmoid.icon: "preferences-system-time"
    Plasmoid.title: "Clock and Notifications"
    toolTipMainText: flyout.visible ? "" : Qt.formatDate(now, "dddd, MMMM d, yyyy")
    toolTipSubText: history.unreadNotificationsCount > 0 ? history.unreadNotificationsCount + " new notifications" : ""

    onExpandedChanged: {
        if (root.expanded) {
            root.expanded = false
            flyout.toggle()
        }
    }

    Component.onCompleted: {
        readMotionPrefs()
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
        engine: "time"
        connectedSources: ["Local"]
        interval: 60000
        intervalAlignment: P5Support.Types.AlignToMinute
        onNewData: root.now = new Date()
    }

    P5Support.DataSource {
        id: exec
        engine: "executable"
        onNewData: source => disconnectSource(source)
    }

    NotificationManager.Settings {
        id: settings
    }

    NotificationManager.Notifications {
        id: history
        showExpired: true
        showDismissed: true
        showJobs: false
        sortMode: NotificationManager.Notifications.SortByDate
        groupMode: NotificationManager.Notifications.GroupApplicationsFlat
        urgencies: NotificationManager.Notifications.CriticalUrgency | NotificationManager.Notifications.NormalUrgency
    }

    compactRepresentation: RowLayout {
        spacing: 0
        Layout.minimumWidth: implicitWidth
        Layout.maximumWidth: implicitWidth
        Layout.fillHeight: true
        Component.onCompleted: flyout.anchorItem = this

        TaskbarButton {
            open: flyout.visible
            onClicked: flyout.toggle()

            Row {
                visible: root.fromTop
                spacing: 6

                FluentText {
                    anchors.verticalCenter: parent.verticalCenter
                    text: (Screen.width >= 600 ? Qt.formatDate(root.now, "ddd MMM d") + "  " : "")
                        + Qt.formatTime(root.now, root.use24h ? "H:mm" : "h:mm AP")
                    font.pixelSize: Fluent.caption
                    font.weight: Font.Medium
                }

                Kirigami.Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 15
                    height: 15
                    source: root.quiet ? "notifications-disabled-symbolic" : history.unreadNotificationsCount > 0 ? "notification-active-symbolic" : "notifications-symbolic"
                    isMask: true
                    color: history.unreadNotificationsCount > 0 && !root.quiet ? Fluent.accent : Fluent.text
                }
            }

            Column {
                visible: !root.fromTop
                Layout.rightMargin: 8

                FluentText {
                    anchors.right: parent.right
                    text: Qt.formatTime(root.now, root.use24h ? "H:mm" : "h:mm AP")
                    font.pixelSize: Fluent.caption
                }

                FluentText {
                    anchors.right: parent.right
                    text: Qt.formatDate(root.now, "M/d/yyyy")
                    font.pixelSize: Fluent.caption
                }
            }

            Kirigami.Icon {
                visible: !root.fromTop
                Layout.preferredWidth: 16
                Layout.preferredHeight: 16
                source: root.quiet ? "notifications-disabled-symbolic" : history.unreadNotificationsCount > 0 ? "notification-active-symbolic" : "notifications-symbolic"
                isMask: true
                color: Fluent.text
            }
        }

        MouseArea {
            id: peek
            visible: !root.fromTop
            Layout.fillHeight: true
            Layout.preferredWidth: Touch.pick(12, 24)
            hoverEnabled: true
            onClicked: exec.connectSource("qdbus6 org.kde.kglobalaccel /component/kwin org.kde.kglobalaccel.Component.invokeShortcut 'Show Desktop'")

            Rectangle {
                anchors.left: parent.left
                anchors.leftMargin: 5
                anchors.verticalCenter: parent.verticalCenter
                width: 1
                height: 16
                color: Fluent.text3
                visible: peek.containsMouse || Touch.active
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
                : Math.round(s.virtualX + (s.width - width) / 2)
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
                root.readMotionPrefs()
                root.now = new Date()
                root.openSeq += 1
                center.reset()
                if (root.fromTop)
                    Qt.callLater(placeTop)
            } else {
                center.resetClosed()
            }
        }
        mainItem: CenterPanel {
            id: center
            nc: root
            history: history
        }
    }
}
