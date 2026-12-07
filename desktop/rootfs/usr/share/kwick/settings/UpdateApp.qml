import QtQuick
import QtCore
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ApplicationWindow {
    id: win
    visible: false
    width: 900
    height: 780
    minimumWidth: 320
    minimumHeight: 420
    title: "Updates"
    color: Theme.bg

    readonly property int availW: Screen.desktopAvailableWidth
    readonly property int availH: Screen.desktopAvailableHeight
    readonly property bool mobileFrame: Touch.tablet
    readonly property string screenKey: availW + "x" + availH
    property bool sized: false
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (!visible)
            return
        if (mobileFrame)
            showMaximized()
        else
            showNormal()
    }

    Settings {
        id: winMem
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/software-update.conf"
        category: "window"
    }

    function fitWindow() {
        var aw = availW, ah = availH
        if (aw <= 0 || ah <= 0)
            return false
        var w = Number(winMem.value(screenKey + "/width", 0))
        var h = Number(winMem.value(screenKey + "/height", 0))
        var m = String(winMem.value(screenKey + "/maximized", "false")) === "true"
        if (w >= minimumWidth && h >= minimumHeight && w <= aw && h <= ah) {
            width = w
            height = h
            return m
        }
        var dw = width, dh = height
        width = Math.max(minimumWidth, Math.min(dw, aw - 40))
        height = Math.max(minimumHeight, Math.min(dh, ah - 40))
        return m || dw > aw * 0.9 || dh > ah * 0.9
    }

    function rememberSize() {
        if (visibility === Window.Maximized || visibility === Window.FullScreen) {
            winMem.setValue(screenKey + "/maximized", true)
            return
        }
        if (visibility !== Window.Windowed)
            return
        winMem.setValue(screenKey + "/maximized", false)
        winMem.setValue(screenKey + "/width", width)
        winMem.setValue(screenKey + "/height", height)
    }

    Timer { id: memTimer; interval: 400; onTriggered: win.rememberSize() }
    onWidthChanged: if (sized) memTimer.restart()
    onHeightChanged: if (sized) memTimer.restart()
    onVisibilityChanged: if (sized) memTimer.restart()

    Component.onCompleted: {
        Qt.application.domain = "softwareupdate.kwickos.org"
        var maxed = fitWindow()
        if (maxed || Touch.tablet)
            showMaximized()
        else
            visible = true
        sized = true
        Sys.refresh()
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: win.width < 600 ? 16 : 36
            Layout.rightMargin: win.width < 600 ? 16 : 36
            Layout.topMargin: win.width < 600 ? 16 : 24
            Layout.bottomMargin: 14
            spacing: 14
            Image {
                Layout.preferredWidth: 44
                Layout.preferredHeight: 44
                source: "/usr/share/icons/hicolor/scalable/apps/kwick-software-update.svg"
                sourceSize.width: 88
                sourceSize.height: 88
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0
                Text { Layout.fillWidth: true; text: "Updates"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 24; font.weight: Font.DemiBold }
                Text { Layout.fillWidth: true; text: "KwickOS, apps and kernels"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
            }
            Rectangle {
                implicitWidth: storeRow.implicitWidth + 24
                implicitHeight: Touch.hit(30)
                radius: 8
                color: storeArea.pressed ? Theme.controlPressed : storeArea.containsMouse ? Theme.controlHover : Theme.control
                border.width: Theme.light ? 1 : 0
                border.color: Theme.lineStrong
                RowLayout {
                    id: storeRow
                    anchors.centerIn: parent
                    spacing: 6
                    Text { text: "Software…"; color: Theme.controlText; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.Medium }
                }
                MouseArea { id: storeArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: Sys.run("setsid kwick-store updates >/dev/null 2>&1 &") }
            }
        }

        Flickable {
            id: flick
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: width
            contentHeight: loader.implicitHeight + 40
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { }

            Loader {
                id: loader
                x: win.width < 600 ? 16 : 36
                width: flick.width - (win.width < 600 ? 32 : 72)
                source: "PageUpdate.qml"
            }
        }
    }
}
