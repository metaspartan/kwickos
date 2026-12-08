import QtQuick
import QtQuick.Window
import QtCore
import Qt.labs.folderlistmodel
import org.kde.kirigami as Kirigami
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.plasma.plasmoid
import org.kde.plasma.private.battery
import org.kde.plasma.workspace.dbus as DBus
import org.kde.taskmanager as TaskManager
import "Catalogue.js" as Catalogue

WallpaperItem {
    id: root

    readonly property var cfg: root.configuration
    readonly property var entry: Catalogue.find(cfg.Wallpaper)
    readonly property bool darkTheme: luma(Kirigami.Theme.backgroundColor) < 0.5
    property real daylight: 1
    property real dusk: 0
    readonly property real darkness: darkTheme ? 1 : (cfg.FollowTimeOfDay ? (1 - daylight) * 0.85 : 0)
    readonly property color accentNow: cfg.FollowTimeOfDay && dusk > 0.01 ? Qt.tint(Kirigami.Theme.highlightColor, Qt.rgba(1, 0.6, 0.3, 0.3 * dusk)) : Kirigami.Theme.highlightColor
    property bool userPaused: false
    property bool covered: false
    property bool locked: false
    property bool idle: false
    readonly property bool onBattery: battery.hasInternalBatteries && !battery.pluggedIn
    readonly property bool efficient: performance.efficient === true || performance.efficient === "true"
    readonly property bool software: performance.render === "software"
    readonly property bool shown: root.visible && (!root.Window.window || root.Window.window.visibility !== Window.Hidden)
    readonly property bool resting: locked || (cfg.PauseCovered && covered) || (cfg.PauseIdle && idle)
    readonly property bool animating: !efficient && !software && cfg.Animate && !userPaused && !resting && !(cfg.PauseOnBattery && onBattery) && shown
    readonly property bool interactive: !efficient && !software && cfg.Interactive && !resting && shown
    property bool easing: false
    property real clock: entry ? entry.time : 20
    property double lastTick: 0
    property point target: Qt.point(0.5, 0.5)
    property point pointer: Qt.point(0.5, 0.5)
    property real idleLast: -1
    property double idleAt: 0
    property real idleUnit: 0
    readonly property rect screenRect: Qt.rect(Screen.virtualX, Screen.virtualY, Screen.width, Screen.height)

    function luma(c) {
        return 0.299 * c.r + 0.587 * c.g + 0.114 * c.b
    }

    function along(range, pos) {
        if (!range)
            return pos
        var p = Math.max(0, Math.min(1, pos))
        if (p <= 0.5)
            return range.min + (range["default"] - range.min) * p * 2
        return range["default"] + (range.max - range["default"]) * (p - 0.5) * 2
    }

    function updateDay() {
        var d = new Date()
        var h = d.getHours() + d.getMinutes() / 60
        var rise = Math.max(0, Math.min(1, (h - 6) / 2))
        var set = Math.max(0, Math.min(1, (20 - h) / 2))
        root.daylight = Math.min(rise, set)
        root.dusk = Math.max(Math.exp(-Math.pow(h - 7, 2) / 1.5), Math.exp(-Math.pow(h - 19, 2) / 1.5))
    }

    function scanCovered() {
        var hit = false
        for (var i = 0; i < tasks.count && !hit; i++) {
            var idx = tasks.makeModelIndex(i)
            if (tasks.data(idx, TaskManager.AbstractTasksModel.IsMinimized) === true)
                continue
            hit = tasks.data(idx, TaskManager.AbstractTasksModel.IsFullScreen) === true || tasks.data(idx, TaskManager.AbstractTasksModel.IsMaximized) === true
        }
        root.covered = hit
    }

    function call(member, done) {
        var reply = DBus.SessionBus.asyncCall({
            "service": "org.freedesktop.ScreenSaver",
            "path": "/ScreenSaver",
            "iface": "org.freedesktop.ScreenSaver",
            "member": member,
            "arguments": []
        })
        if (!reply)
            return
        reply.finished.connect(function () {
            if (!reply.isError)
                done(reply.value)
        })
    }

    function noteIdle(value) {
        var v = Number(value)
        var now = Date.now()
        if (isNaN(v))
            return
        if (root.idleUnit === 0 && root.idleLast >= 0 && v > root.idleLast) {
            var rate = (v - root.idleLast) / Math.max(1, (now - root.idleAt) / 1000)
            if (rate > 0.5)
                root.idleUnit = rate > 100 ? 0.001 : 1
        }
        root.idleLast = v
        root.idleAt = now
        root.idle = root.idleUnit > 0 && v * root.idleUnit >= Math.max(1, cfg.IdleMinutes) * 60
    }

    function pollSession() {
        performance.sync()
        if (root.efficient || root.software || !cfg.Animate || root.userPaused) {
            root.locked = false
            root.idle = false
            return
        }
        call("GetActive", function (v) {
            root.locked = v === true
        })
        if (cfg.PauseIdle)
            call("GetSessionIdleTime", root.noteIdle)
        else
            root.idle = false
    }

    function applyLockScreen() {
        if (!cfg.LockScreen || !root.entry || !/^[a-z][a-z0-9-]+$/.test(root.entry.id))
            return
        var url = "file://" + root.entry.fallback
        runner.connectSource("kwriteconfig6 --file kscreenlockerrc --group Greeter --key WallpaperPlugin org.kde.image && kwriteconfig6 --file kscreenlockerrc --group Greeter --group Wallpaper --group org.kde.image --group General --key Image " + url)
    }

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false

    contextualActions: [
        PlasmaCore.Action {
            text: root.userPaused ? "Resume Animation" : "Pause Animation"
            icon.name: root.userPaused ? "media-playback-start" : "media-playback-pause"
            visible: root.cfg.Animate
            onTriggered: root.userPaused = !root.userPaused
        }
    ]

    onTargetChanged: if (root.interactive) root.easing = true
    onInteractiveChanged: {
        if (!root.interactive)
            root.target = Qt.point(0.5, 0.5)
    }
    Component.onCompleted: {
        updateDay()
        pollSession()
    }

    Scene {
        anchors.fill: parent
        entry: root.entry
        time: root.clock
        intensity: root.along(root.entry ? root.entry.intensity : null, root.cfg.Intensity)
        dark: root.darkness
        accent: root.accentNow
        mouse: root.pointer
        staticFallback: root.software || root.efficient
        renderScale: root.animating || root.easing || root.efficient ? Math.max(0.25, Math.min(1, root.cfg.Scale)) : 1
    }

    HoverHandler {
        id: hover

        enabled: root.interactive
        blocking: false
        onPointChanged: {
            if (root.width > 0 && root.height > 0)
                root.target = Qt.point(point.position.x / root.width, point.position.y / root.height)
            root.idle = false
        }
        onHoveredChanged: {
            if (!hovered)
                root.target = Qt.point(0.5, 0.5)
        }
    }

    Timer {
        interval: Math.round(1000 / Math.max(15, Math.min(root.onBattery ? 20 : 60, root.cfg.Fps)))
        repeat: true
        running: root.animating || (root.easing && root.interactive)
        onRunningChanged: root.lastTick = Date.now()
        onTriggered: {
            var now = Date.now()
            var dt = Math.min(0.25, Math.max(0, (now - root.lastTick) / 1000))
            root.lastTick = now
            if (root.animating)
                root.clock += dt * root.along(root.entry ? root.entry.speed : null, root.cfg.Speed)
            var k = 1 - Math.exp(-dt * 2.5)
            var dx = root.target.x - root.pointer.x
            var dy = root.target.y - root.pointer.y
            root.pointer = Qt.point(root.pointer.x + dx * k, root.pointer.y + dy * k)
            if (Math.abs(dx) + Math.abs(dy) < 0.002) {
                root.pointer = root.target
                root.easing = false
            }
        }
    }

    Timer {
        interval: 60000
        repeat: true
        running: root.cfg.FollowTimeOfDay && root.shown
        onRunningChanged: if (running) root.updateDay()
        onTriggered: root.updateDay()
    }

    Timer {
        interval: root.locked || root.idle ? 5000 : 15000
        repeat: true
        running: root.shown && !root.efficient && !root.software && root.cfg.Animate && !root.userPaused
        onTriggered: root.pollSession()
    }

    FolderListModel {
        id: perfWatch

        folder: "file://" + StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick"
        nameFilters: ["performance"]
        showDirs: false
        onCountChanged: perfSync.restart()
        onRowsInserted: perfSync.restart()
        onRowsRemoved: perfSync.restart()
    }

    Timer {
        id: perfSync

        interval: 250
        onTriggered: root.pollSession()
    }

    Settings {
        id: performance

        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/performance"
        property var efficient: false
        property var render: ""
    }

    Timer {
        id: coverScan

        interval: 250
        onTriggered: root.scanCovered()
    }

    Connections {
        target: root.configuration
        function onValueChanged(key, value) {
            if (key === "Wallpaper" || key === "LockScreen")
                root.applyLockScreen()
            if (key === "Wallpaper" && root.entry)
                root.clock = root.entry.time
        }
    }

    BatteryControlModel {
        id: battery
    }

    TaskManager.VirtualDesktopInfo {
        id: desktops
    }

    TaskManager.ActivityInfo {
        id: activities
    }

    TaskManager.TasksModel {
        id: tasks

        sortMode: TaskManager.TasksModel.SortDisabled
        groupMode: TaskManager.TasksModel.GroupDisabled
        virtualDesktop: desktops.currentDesktop
        activity: activities.currentActivity
        screenGeometry: root.screenRect
        filterByVirtualDesktop: true
        filterByActivity: true
        filterByScreen: true
        filterMinimized: true
        onCountChanged: if (root.cfg.PauseCovered && root.cfg.Animate && !root.efficient && !root.software) coverScan.restart()
        onDataChanged: if (root.cfg.PauseCovered && root.cfg.Animate && !root.efficient && !root.software) coverScan.restart()
        onRowsInserted: if (root.cfg.PauseCovered && root.cfg.Animate && !root.efficient && !root.software) coverScan.restart()
        onRowsRemoved: if (root.cfg.PauseCovered && root.cfg.Animate && !root.efficient && !root.software) coverScan.restart()
        onModelReset: if (root.cfg.PauseCovered && root.cfg.Animate && !root.efficient && !root.software) coverScan.restart()
    }

    P5Support.DataSource {
        id: runner

        engine: "executable"
        onNewData: source => disconnectSource(source)
    }
}
