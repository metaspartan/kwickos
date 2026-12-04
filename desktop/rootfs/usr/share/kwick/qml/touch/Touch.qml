pragma Singleton
import QtQuick
import QtCore
import Qt.labs.folderlistmodel
import org.kde.kirigami as Kirigami

QtObject {
    id: touch

    readonly property url dir: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick"
    property string mode: "auto"
    property string size: "standard"
    property bool hold: true
    property bool tabletNow: false
    readonly property bool tablet: Kirigami.Settings.tabletMode || tabletNow
    readonly property bool active: mode === "on" || (mode === "auto" && tablet)
    readonly property int target: active ? (size === "large" ? 52 : 44) : 0
    readonly property int row: active ? target : 0
    readonly property int gap: active ? (size === "large" ? 12 : 8) : 0
    readonly property real knob: active ? (size === "large" ? 1.5 : 1.35) : 1
    readonly property int homeInset: tablet ? 20 : 0
    readonly property bool keyboardVisible: Qt.inputMethod ? Qt.inputMethod.visible : false
    readonly property real keyboardHeight: keyboardVisible ? Qt.inputMethod.keyboardRectangle.height : 0

    function hit(n) {
        return active ? Math.max(n, target) : n
    }

    function pick(normal, touched) {
        return active ? touched : normal
    }

    function grow(n, extra) {
        return active ? n + extra : n
    }

    function navMs(efficient, reduce) {
        return reduce ? 0 : efficient ? 130 : 180
    }

    function keyboardInset(dpr, maxHeight) {
        if (!keyboardVisible)
            return 0
        var scale = dpr > 0 ? dpr : 1
        var raw = Math.round(keyboardHeight / scale)
        var cap = maxHeight > 0 ? Math.round(maxHeight * 0.55) : raw
        return Math.max(0, Math.min(cap, raw))
    }

    function read() {
        store.sync()
        var m = String(store.value("targets", "auto"))
        touch.mode = m === "on" || m === "off" ? m : "auto"
        touch.size = String(store.value("size", "standard")) === "large" ? "large" : "standard"
        touch.hold = String(store.value("hold", "on")) !== "off"
        touch.tabletNow = String(store.value("tabletnow", "no")) === "yes"
    }

    readonly property Settings store: Settings {
        location: touch.dir + "/touch"
    }

    readonly property FolderListModel watch: FolderListModel {
        folder: touch.dir
        nameFilters: ["touch"]
        showDirs: false
        showHidden: true
        onDataChanged: touch.read()
        onRowsInserted: touch.read()
        onRowsRemoved: touch.read()
        onModelReset: touch.read()
    }

    readonly property Timer missing: Timer {
        interval: 15000
        repeat: true
        running: touch.watch.count === 0 && Qt.application.state === Qt.ApplicationActive
        onTriggered: {
            touch.watch.folder = ""
            touch.watch.folder = touch.dir
            touch.read()
        }
    }

    onTabletChanged: read()
    Component.onCompleted: read()
}
