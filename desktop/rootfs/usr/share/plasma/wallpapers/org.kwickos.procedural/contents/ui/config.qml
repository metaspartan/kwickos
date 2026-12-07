import QtQuick
import QtQuick.Window
import QtCore
import QtQuick.Controls as QQC2
import QtQuick.Effects
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "Catalogue.js" as Catalogue

Kirigami.FormLayout {
    id: root

    property var configDialog
    property var wallpaperConfiguration
    property var parentLayout
    property alias formLayout: root

    property string cfg_Wallpaper
    property string cfg_WallpaperDefault
    property real cfg_Speed
    property real cfg_SpeedDefault
    property real cfg_Intensity
    property real cfg_IntensityDefault
    property bool cfg_Animate
    property bool cfg_AnimateDefault
    property bool cfg_Interactive
    property bool cfg_InteractiveDefault
    property bool cfg_FollowTimeOfDay
    property bool cfg_FollowTimeOfDayDefault
    property int cfg_Fps
    property int cfg_FpsDefault
    property real cfg_Scale
    property real cfg_ScaleDefault
    property bool cfg_PauseCovered
    property bool cfg_PauseCoveredDefault
    property bool cfg_PauseOnBattery
    property bool cfg_PauseOnBatteryDefault
    property bool cfg_PauseIdle
    property bool cfg_PauseIdleDefault
    property int cfg_IdleMinutes
    property int cfg_IdleMinutesDefault
    property bool cfg_LockScreen
    property bool cfg_LockScreenDefault

    readonly property bool dark: (0.299 * Kirigami.Theme.backgroundColor.r + 0.587 * Kirigami.Theme.backgroundColor.g + 0.114 * Kirigami.Theme.backgroundColor.b) < 0.5
    readonly property bool efficient: performance.efficient === true || performance.efficient === "true"
    readonly property bool software: performance.render === "software"
    readonly property bool staticFallback: root.software || root.efficient
    readonly property var selected: Catalogue.find(cfg_Wallpaper)
    property real previewClock: 20

    Settings {
        id: performance
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/performance"
        property var efficient: false
        property var render: ""
    }

    onCfg_WallpaperChanged: previewClock = selected ? selected.time : 20

    function along(range, pos) {
        if (!range)
            return pos
        var p = Math.max(0, Math.min(1, pos))
        if (p <= 0.5)
            return range.min + (range["default"] - range.min) * p * 2
        return range["default"] + (range.max - range["default"]) * (p - 0.5) * 2
    }

    twinFormLayouts: parentLayout ? parentLayout : []

    Item {
        Kirigami.FormData.label: "Wallpaper:"
        Kirigami.FormData.labelAlignment: Qt.AlignTop
        implicitWidth: grid.cellWidth * 3 + Kirigami.Units.smallSpacing
        implicitHeight: Math.min(grid.contentHeight, grid.cellHeight * 3) + Kirigami.Units.smallSpacing

        GridView {
            id: grid

            anchors.fill: parent
            clip: true
            cellWidth: Kirigami.Units.gridUnit * 10
            cellHeight: Math.round(cellWidth * 9 / 16) + Kirigami.Units.gridUnit * 2.6
            model: Catalogue.entries
            boundsBehavior: Flickable.StopAtBounds
            currentIndex: {
                for (var i = 0; i < Catalogue.entries.length; i++) {
                    if (Catalogue.entries[i].id === root.cfg_Wallpaper)
                        return i
                }
                return 0
            }
            QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

            delegate: Item {
                id: tile

                required property var modelData
                required property int index
                readonly property bool current: GridView.isCurrentItem

                width: grid.cellWidth
                height: grid.cellHeight

                Rectangle {
                    id: frame

                    x: Kirigami.Units.smallSpacing
                    y: Kirigami.Units.smallSpacing
                    width: parent.width - Kirigami.Units.smallSpacing * 2
                    height: Math.round(width * 9 / 16)
                    radius: Kirigami.Units.cornerRadius
                    color: "transparent"
                    border.width: tile.current ? 2 : 1
                    border.color: tile.current ? Kirigami.Theme.highlightColor : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.15)
                    z: 2
                }

                Item {
                    anchors.fill: frame
                    anchors.margins: tile.current ? 2 : 1
                    clip: true
                    layer.enabled: true
                    layer.smooth: true
                    layer.effect: MultiEffect { maskEnabled: true; maskSource: thumbMask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }

                    Rectangle { id: thumbMask; width: parent.width; height: parent.height; radius: Math.max(0, frame.radius - 1); visible: false; layer.enabled: true }

                    Image {
                        anchors.fill: parent
                        visible: !tile.current
                        asynchronous: true
                        fillMode: Image.PreserveAspectCrop
                        sourceSize: Qt.size(width * 2, height * 2)
                        source: Qt.resolvedUrl(root.dark ? tile.modelData.thumbDark : tile.modelData.thumbLight)
                    }

                    Loader {
                        anchors.fill: parent
                        active: tile.current
                        sourceComponent: Scene {
                            entry: tile.modelData
                            time: root.previewClock
                            intensity: root.along(tile.modelData.intensity, root.cfg_Intensity)
                            dark: root.dark ? 1 : 0
                            accent: Kirigami.Theme.highlightColor
                            mouse: hoverArea.containsMouse && root.cfg_Interactive ? Qt.point(hoverArea.mouseX / width, hoverArea.mouseY / height) : Qt.point(0.5, 0.5)
                            staticFallback: root.software || root.efficient
                            renderScale: 1
                        }
                    }
                }

                QQC2.Label {
                    anchors.top: frame.bottom
                    anchors.topMargin: Kirigami.Units.smallSpacing
                    anchors.left: frame.left
                    anchors.right: frame.right
                    text: tile.modelData.name
                    elide: Text.ElideRight
                    font.weight: tile.current ? Font.DemiBold : Font.Normal
                }

                QQC2.Label {
                    anchors.top: frame.bottom
                    anchors.topMargin: Kirigami.Units.smallSpacing + Kirigami.Units.gridUnit
                    anchors.left: frame.left
                    anchors.right: frame.right
                    text: tile.modelData.builtin ? "KwickOS" : "Community · " + tile.modelData.author
                    elide: Text.ElideRight
                    opacity: 0.6
                    font: Kirigami.Theme.smallFont
                }

                MouseArea {
                    id: hoverArea

                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.cfg_Wallpaper = tile.modelData.id
                }

                QQC2.ToolTip.visible: hoverArea.containsMouse && tile.modelData.description !== ""
                QQC2.ToolTip.delay: Kirigami.Units.toolTipDelay
                QQC2.ToolTip.text: tile.modelData.description + "\n" + tile.modelData.author + ", " + tile.modelData.license
            }
        }
    }

    Timer {
        interval: 33
        repeat: true
        running: !root.staticFallback && root.cfg_Animate && root.visible && (!root.Window.window || root.Window.window.active)
        onTriggered: root.previewClock += 0.033 * root.along(root.selected ? root.selected.speed : null, root.cfg_Speed)
    }

    QQC2.Slider {
        Kirigami.FormData.label: "Speed:"
        Layout.preferredWidth: Kirigami.Units.gridUnit * 14
        from: 0
        to: 1
        value: root.cfg_Speed
        enabled: root.cfg_Animate
        onMoved: root.cfg_Speed = value
    }

    QQC2.Slider {
        Kirigami.FormData.label: "Intensity:"
        Layout.preferredWidth: Kirigami.Units.gridUnit * 14
        from: 0
        to: 1
        value: root.cfg_Intensity
        onMoved: root.cfg_Intensity = value
    }

    QQC2.CheckBox {
        Kirigami.FormData.label: "Motion:"
        text: "Animate slowly"
        checked: root.cfg_Animate
        onToggled: root.cfg_Animate = checked
    }

    QQC2.CheckBox {
        text: "Follow the pointer"
        checked: root.cfg_Interactive
        onToggled: root.cfg_Interactive = checked
    }

    QQC2.CheckBox {
        text: "Follow the time of day"
        checked: root.cfg_FollowTimeOfDay
        onToggled: root.cfg_FollowTimeOfDay = checked
    }

    QQC2.ComboBox {
        id: fps

        Kirigami.FormData.label: "Frame rate:"
        implicitContentWidthPolicy: QQC2.ComboBox.WidestText
        textRole: "text"
        valueRole: "value"
        model: [
            { "text": "15 fps", "value": 15 },
            { "text": "30 fps", "value": 30 },
            { "text": "60 fps", "value": 60 }
        ]
        enabled: root.cfg_Animate
        Component.onCompleted: currentIndex = Math.max(0, indexOfValue(root.cfg_Fps))
        onActivated: root.cfg_Fps = currentValue
    }

    QQC2.ComboBox {
        id: quality

        Kirigami.FormData.label: "Quality:"
        implicitContentWidthPolicy: QQC2.ComboBox.WidestText
        textRole: "text"
        valueRole: "value"
        model: [
            { "text": "Quarter resolution", "value": 0.25 },
            { "text": "Half resolution", "value": 0.5 },
            { "text": "Three-quarter resolution", "value": 0.75 },
            { "text": "Full resolution", "value": 1.0 }
        ]
        Component.onCompleted: {
            var best = 1
            for (var i = 0; i < model.length; i++) {
                if (Math.abs(model[i].value - root.cfg_Scale) < Math.abs(model[best].value - root.cfg_Scale))
                    best = i
            }
            currentIndex = best
        }
        onActivated: root.cfg_Scale = currentValue
    }

    QQC2.CheckBox {
        Kirigami.FormData.label: "Hold still:"
        text: "When a maximized or full screen window covers it"
        checked: root.cfg_PauseCovered
        onToggled: root.cfg_PauseCovered = checked
    }

    QQC2.CheckBox {
        text: "On battery power (otherwise it runs at up to 20 fps)"
        checked: root.cfg_PauseOnBattery
        onToggled: root.cfg_PauseOnBattery = checked
    }

    QQC2.CheckBox {
        text: "When idle for " + root.cfg_IdleMinutes + " minutes or locked"
        checked: root.cfg_PauseIdle
        onToggled: root.cfg_PauseIdle = checked
    }

    QQC2.CheckBox {
        Kirigami.FormData.label: "Lock screen:"
        text: "Use a still image of this wallpaper"
        checked: root.cfg_LockScreen
        onToggled: root.cfg_LockScreen = checked
    }

    QQC2.Label {
        Layout.preferredWidth: Kirigami.Units.gridUnit * 22
        visible: root.selected !== null
        wrapMode: Text.WordWrap
        opacity: 0.7
        text: root.selected ? root.selected.name + " by " + root.selected.author + ", " + root.selected.license + (root.selected.url ? ". " + root.selected.url : "") : ""
    }
}
