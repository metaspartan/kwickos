import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Window
import org.kde.plasma.plasmoid
import org.kde.notificationmanager as NotificationManager
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

FocusScope {
    id: panel

    required property var nc
    required property var history
    property bool collapsed: false
    property int focusMinutes: Plasmoid.configuration.focusMinutes
    readonly property int sidePad: panel.width < 340 ? 12 : 16
    readonly property int animMs: nc ? nc.shadeAnimMs : 170
    readonly property bool reduceMotion: nc ? nc.reduceMotion : false
    readonly property bool slideFromTop: (nc && nc.fromTop) || Touch.active
    readonly property int maxHeight: Math.max(340, Screen.height - 84)

    function resetClosed() {
        openAnim.stop()
        snapAnim.stop()
        closeAnim.stop()
        sheet.closing = false
        sheet.dragY = 0
        sheet.slideY = 0
        sheet.enterOpacity = 1
    }

    function reset() {
        calendar.month = new Date(nc.now.getFullYear(), nc.now.getMonth(), 1)
        closeAnim.stop()
        snapAnim.stop()
        openAnim.stop()
        sheet.closing = false
        sheet.dragY = 0
        if (animMs <= 0) {
            sheet.slideY = 0
            sheet.enterOpacity = 1
        } else {
            sheet.slideY = slideFromTop ? -28 : 18
            sheet.enterOpacity = 0
            openAnim.restart()
        }
        forceActiveFocus()
    }

    function dismissSheet() {
        if (sheet.closing)
            return
        openAnim.stop()
        snapAnim.stop()
        if (animMs <= 0) {
            resetClosed()
            nc.close()
            return
        }
        sheet.closing = true
        closeAnim.restart()
    }

    width: Math.min(366, Math.max(280, Screen.width - 24))
    height: Math.min(column.implicitHeight + grabHandle.height, maxHeight)
    clip: true
    Keys.onEscapePressed: panel.nc.close()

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
                duration: panel.animMs
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: sheet
                property: "enterOpacity"
                to: 1
                duration: panel.animMs
                easing.type: Easing.OutCubic
            }
        }

        NumberAnimation {
            id: snapAnim
            target: sheet
            property: "dragY"
            to: 0
            duration: panel.reduceMotion ? 0 : (panel.nc && panel.nc.efficient ? 110 : 150)
            easing.type: Easing.OutCubic
        }

        ParallelAnimation {
            id: closeAnim
            NumberAnimation {
                target: sheet
                property: "dragY"
                to: -Math.min(120, Math.max(72, sheet.height * 0.25))
                duration: panel.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(panel.animMs * 0.72)))
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: sheet
                property: "enterOpacity"
                to: 0
                duration: panel.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(panel.animMs * 0.72)))
                easing.type: Easing.OutCubic
            }
            onFinished: {
                sheet.closing = false
                sheet.dragY = 0
                sheet.slideY = 0
                sheet.enterOpacity = 1
                panel.nc.close()
            }
        }

        Flickable {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.bottom: grabHandle.top
            contentWidth: width
            contentHeight: column.implicitHeight
            interactive: contentHeight > height
            clip: true
            boundsBehavior: Flickable.StopAtBounds

            ColumnLayout {
                id: column
                width: parent.width
                spacing: 0

                Item {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Touch.hit(52)

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: panel.sidePad + 2
                        anchors.rightMargin: panel.sidePad - 4
                        spacing: 8

                        FluentText {
                            Layout.alignment: Qt.AlignVCenter
                            text: "Notifications"
                            font.pixelSize: 15
                            font.weight: Font.Bold
                            elide: Text.ElideRight
                        }

                        Rectangle {
                            visible: panel.history.count > 0
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredWidth: Math.max(22, countBadge.implicitWidth + 12)
                            Layout.preferredHeight: 20
                            radius: 10
                            color: "#0A84FF"

                            FluentText {
                                id: countBadge
                                anchors.centerIn: parent
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: String(panel.history.count)
                                font.pixelSize: 11
                                font.weight: Font.Bold
                                color: "#ffffff"
                            }
                        }

                        Item {
                            Layout.fillWidth: true
                        }

                        MouseArea {
                            id: clear
                            visible: panel.history.count > 0
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredWidth: Math.max(Touch.hit(44), clearLabel.implicitWidth + Touch.pick(20, 26))
                            Layout.preferredHeight: Touch.hit(34)
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: panel.nc.clearAll()

                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                height: 30
                                radius: 15
                                color: clear.pressed ? Fluent.subtlePressed
                                    : clear.containsMouse ? Fluent.subtleHover
                                    : (Fluent.dark ? Qt.rgba(1, 1, 1, 0.08) : Qt.rgba(0, 0, 0, 0.05))
                            }

                            FluentText {
                                id: clearLabel
                                anchors.centerIn: parent
                                text: "Clear All"
                                font.pixelSize: Fluent.caption
                                font.weight: Font.Medium
                            }
                        }

                        IconButton {
                            Layout.alignment: Qt.AlignVCenter
                            icon: panel.nc.quiet ? "notifications-disabled-symbolic" : "notifications-symbolic"
                            checked: panel.nc.quiet
                            onClicked: panel.nc.setQuiet(panel.nc.quiet ? 0 : 60 * 24 * 365)
                        }
                    }
                }

                Flickable {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(list.implicitHeight, Math.max(160, Math.round(Screen.height * 0.42)), 360)
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    contentWidth: width
                    contentHeight: list.implicitHeight
                    clip: true
                    visible: panel.history.count > 0
                    boundsBehavior: Flickable.StopAtBounds
                    QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

                    Column {
                        id: list
                        width: parent.width
                        spacing: 10

                        Repeater {
                            model: panel.history

                            delegate: Toast {
                                required property int index
                                required property var model
                                width: list.width
                                appName: model.applicationName || ""
                                appIcon: model.applicationIconName || ""
                                summary: model.summary || ""
                                body: model.body || ""
                                image: model.image || model.iconName || ""
                                time: model.updated || model.created || panel.nc.now
                                now: panel.nc.now
                                groupCount: model.groupChildrenCount || 0
                                animMs: panel.animMs
                                onActivated: panel.history.invokeDefaultAction(panel.history.index(index, 0))
                                onDismissed: panel.history.close(panel.history.index(index, 0))
                            }
                        }
                    }
                }

                FluentText {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 64
                    visible: panel.history.count === 0
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    text: panel.nc.quiet ? "Do Not Disturb is on" : "No new notifications"
                    level: 1
                }

                Item {
                    Layout.preferredHeight: 10
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Fluent.divider
                }

                Item {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Touch.hit(48)

                    FluentText {
                        x: panel.sidePad + 4
                        width: Math.max(0, collapseBtn.x - x - 8)
                        anchors.verticalCenter: parent.verticalCenter
                        text: Qt.formatDate(panel.nc.now, "dddd, MMMM d")
                        strong: true
                        elide: Text.ElideRight
                    }

                    IconButton {
                        id: collapseBtn
                        anchors.right: parent.right
                        anchors.rightMargin: panel.sidePad - 4
                        anchors.verticalCenter: parent.verticalCenter
                        icon: panel.collapsed ? "arrow-up" : "arrow-down"
                        iconSize: 12
                        onClicked: panel.collapsed = !panel.collapsed
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 1
                    color: Fluent.divider
                    visible: !panel.collapsed
                }

                MonthGrid {
                    id: calendar
                    Layout.fillWidth: true
                    visible: !panel.collapsed
                    today: panel.nc.now
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Touch.hit(60)
                    color: Fluent.footer

                    Rectangle {
                        width: parent.width
                        height: 1
                        color: Fluent.divider
                    }

                    Row {
                        x: panel.sidePad
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: panel.width < 340 ? 2 : 4
                        visible: !panel.nc.quiet

                        IconButton {
                            icon: "list-remove-symbolic"
                            enabled: panel.focusMinutes > 5
                            onClicked: Plasmoid.configuration.focusMinutes = panel.focusMinutes - (panel.focusMinutes > 30 ? 15 : 5)
                        }

                        FluentText {
                            width: panel.width < 340 ? 52 : 64
                            height: Touch.hit(32)
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            text: panel.focusMinutes + " mins"
                        }

                        IconButton {
                            icon: "list-add-symbolic"
                            enabled: panel.focusMinutes < 240
                            onClicked: Plasmoid.configuration.focusMinutes = panel.focusMinutes + (panel.focusMinutes >= 30 ? 15 : 5)
                        }
                    }

                    FluentText {
                        x: panel.sidePad + 4
                        width: Math.max(0, start.x - x - 8)
                        anchors.verticalCenter: parent.verticalCenter
                        visible: panel.nc.quiet
                        text: "Focus session in progress"
                        elide: Text.ElideRight
                    }

                    MouseArea {
                        id: start
                        anchors.right: parent.right
                        anchors.rightMargin: panel.sidePad
                        anchors.verticalCenter: parent.verticalCenter
                        width: Math.max(Touch.hit(44), startRow.implicitWidth + Touch.pick(24, 20))
                        height: Touch.hit(34)
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: panel.nc.setQuiet(panel.nc.quiet ? 0 : panel.focusMinutes)

                        Rectangle {
                            anchors.fill: parent
                            radius: Fluent.radius
                            color: start.pressed ? Fluent.controlPressed : start.containsMouse ? Fluent.controlHover : Fluent.control
                            border.width: 1
                            border.color: Fluent.controlStroke
                        }

                        Row {
                            id: startRow
                            anchors.centerIn: parent
                            spacing: 8

                            Kirigami.Icon {
                                width: 16
                                height: 16
                                anchors.verticalCenter: parent.verticalCenter
                                source: panel.nc.quiet ? "media-playback-stop-symbolic" : "media-playback-start-symbolic"
                                isMask: true
                                color: Fluent.text
                            }

                            FluentText {
                                text: panel.nc.quiet ? "End session" : "Focus"
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }
                    }
                }
            }
        }

        Rectangle {
            id: grabHandle
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: Touch.hit(24)
            color: Fluent.footer
            radius: Fluent.overlayRadius - 1

            Rectangle {
                width: parent.width
                height: parent.radius
                color: parent.color
            }

            Rectangle {
                anchors.centerIn: parent
                width: handleDrag.active ? 48 : 38
                height: 4
                radius: 2
                color: Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, handleDrag.active ? 0.65 : 0.34)

                Behavior on width {
                    enabled: panel.animMs > 0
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
                            panel.dismissSheet()
                        } else if (panel.animMs <= 0) {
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
                onTapped: panel.dismissSheet()
            }
        }
    }
}
