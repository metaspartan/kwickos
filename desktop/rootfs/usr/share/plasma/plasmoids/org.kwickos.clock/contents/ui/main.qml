import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtQuick.Window
import QtCore
import Qt.labs.folderlistmodel
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.plasma.plasma5support as P5Support
import org.kde.plasma.components as PlasmaComponents3
import org.kde.notificationmanager as NotificationManager
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

PlasmoidItem {
    id: root

    property date now: new Date()
    property bool efficient: false
    property bool reduceMotion: false
    property int shadeSeq: 0
    property int openSeq: 0
    readonly property url kwickDir: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick"
    readonly property int shadeAnimMs: reduceMotion ? 0 : (efficient ? 120 : 170)
    readonly property bool use24h: Plasmoid.configuration.use24h === true || Plasmoid.configuration.use24h === "true"
    readonly property bool showDate: !(Plasmoid.configuration.showDate === false || Plasmoid.configuration.showDate === "false") && Screen.width >= 600
    readonly property string text: (showDate ? Qt.formatDate(now, "ddd MMM d") + "  " : "")
                                   + Qt.formatTime(now, use24h ? "H:mm" : "h:mm AP")
    readonly property bool quiet: {
        const until = focusSettings.notificationsInhibitedUntil
        return (!isNaN(until.getTime()) && until.getTime() > now.getTime()) || focusSettings.notificationsInhibitedByApplication
    }

    function setQuiet(minutes) {
        if (minutes > 0) {
            focusSettings.notificationsInhibitedUntil = new Date(Date.now() + minutes * 60000)
        } else {
            focusSettings.notificationsInhibitedUntil = undefined
            focusSettings.revokeApplicationInhibitions()
        }
        focusSettings.save()
        now = new Date()
    }

    function clearAllNotifications() {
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
        if (active !== "notifications" && root.expanded)
            root.expanded = false
    }

    toolTipMainText: Qt.formatDate(now, "dddd, MMMM d, yyyy")
    toolTipSubText: history.unreadNotificationsCount > 0 ? history.unreadNotificationsCount + " new notifications" : ""

    onExpandedChanged: {
        now = new Date()
        if (root.expanded) {
            readMotionPrefs()
            openSeq += 1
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

    NotificationManager.Settings {
        id: focusSettings
    }

    NotificationManager.Notifications {
        id: history
        showExpired: true
        showDismissed: true
        showJobs: false
        sortMode: NotificationManager.Notifications.SortByDate
        groupMode: NotificationManager.Notifications.GroupApplications
        urgencies: NotificationManager.Notifications.CriticalUrgency | NotificationManager.Notifications.NormalUrgency
    }

    compactRepresentation: MouseArea {
        Layout.minimumWidth: Math.max(compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2, Touch.hit(36))
        Layout.preferredWidth: Layout.minimumWidth
        Layout.maximumWidth: Layout.minimumWidth
        Layout.fillHeight: true
        onClicked: root.expanded = !root.expanded

        Row {
            id: compactRow
            anchors.centerIn: parent
            spacing: 6

            PlasmaComponents3.Label {
                id: label
                anchors.verticalCenter: parent.verticalCenter
                text: root.text
                font.weight: Font.Medium
                textFormat: Text.PlainText
            }

            Rectangle {
                visible: history.unreadNotificationsCount > 0 && !root.quiet
                anchors.verticalCenter: parent.verticalCenter
                width: 6
                height: 6
                radius: 3
                color: Kirigami.Theme.focusColor
            }
        }
    }

    fullRepresentation: Item {
        id: cal

        property date month: new Date(root.now.getFullYear(), root.now.getMonth(), 1)
        property bool calendarCollapsed: false
        readonly property date first: new Date(month.getFullYear(), month.getMonth(), 1 - month.getDay())
        readonly property int popupWidth: Math.min(Touch.pick(320, 366), Math.max(280, Screen.width - 24))
        readonly property int cell: Math.floor((popupWidth - 28) / 7)
        readonly property int gridX: Math.floor((popupWidth - cell * 7) / 2)
        readonly property int maxHeight: Math.max(340, Screen.height - 84)
        readonly property color ink: Kirigami.Theme.textColor
        readonly property color accent: Kirigami.Theme.focusColor

        function shift(n) {
            month = new Date(month.getFullYear(), month.getMonth() + n, 1)
        }

        function ago(t) {
            if (!t)
                return ""
            const m = Math.floor((root.now - t) / 60000)
            if (m < 1)
                return "Now"
            if (m < 60)
                return m + "m"
            if (m < 1440)
                return Qt.formatTime(t, root.use24h ? "H:mm" : "h:mm AP")
            return Qt.formatDate(t, "MMM d")
        }

        function playOpen() {
            cal.month = new Date(root.now.getFullYear(), root.now.getMonth(), 1)
            snapAnim.stop()
            openAnim.stop()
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

        clip: true
        Layout.minimumWidth: popupWidth
        Layout.preferredWidth: popupWidth
        Layout.maximumWidth: popupWidth
        Layout.minimumHeight: Math.min(contentCol.implicitHeight, maxHeight)
        Layout.preferredHeight: Layout.minimumHeight
        Layout.maximumHeight: Layout.minimumHeight

        Connections {
            target: root
            function onOpenSeqChanged() {
                if (root.expanded)
                    cal.playOpen()
            }
        }

        Component.onCompleted: {
            if (root.expanded)
                cal.playOpen()
        }

        Item {
            id: sheet
            property real slideY: 0
            property real dragY: 0
            property real enterOpacity: 1
            width: parent.width
            height: parent.height
            y: slideY + dragY
            opacity: enterOpacity * Math.max(0.25, 1 + dragY / Math.max(120, height * 0.45))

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

            Flickable {
                id: outerFlick
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.bottom: grabHandle.top
                contentWidth: width
                contentHeight: mainBody.implicitHeight
                interactive: contentHeight > height
                clip: true
                boundsBehavior: Flickable.StopAtBounds

                ColumnLayout {
                    id: mainBody
                    width: parent.width
                    spacing: 0

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Touch.hit(44)

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 10
                            spacing: 6

                            PlasmaComponents3.Label {
                                text: "Notifications"
                                font.weight: Font.Bold
                                font.pixelSize: 15
                                textFormat: Text.PlainText
                            }

                            Rectangle {
                                visible: history.count > 0
                                implicitWidth: Math.max(20, countLbl.implicitWidth + 10)
                                implicitHeight: 20
                                radius: 10
                                color: Qt.rgba(cal.accent.r, cal.accent.g, cal.accent.b, 0.2)

                                PlasmaComponents3.Label {
                                    id: countLbl
                                    anchors.centerIn: parent
                                    text: String(history.count)
                                    font.pixelSize: 11
                                    font.weight: Font.DemiBold
                                    color: cal.accent
                                    textFormat: Text.PlainText
                                }
                            }

                            Item {
                                Layout.fillWidth: true
                            }

                            MouseArea {
                                id: clearBtn
                                visible: history.count > 0
                                implicitWidth: Math.max(Touch.hit(44), clearTxt.implicitWidth + 20)
                                implicitHeight: Touch.hit(32)
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.clearAllNotifications()

                                Rectangle {
                                    anchors.fill: parent
                                    radius: height / 2
                                    color: clearBtn.pressed ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.18)
                                        : clearBtn.containsMouse ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.11)
                                        : Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.06)
                                }

                                PlasmaComponents3.Label {
                                    id: clearTxt
                                    anchors.centerIn: parent
                                    text: "Clear All"
                                    font.pixelSize: 12
                                    font.weight: Font.Medium
                                    textFormat: Text.PlainText
                                }
                            }

                            MouseArea {
                                id: dndBtn
                                implicitWidth: Touch.hit(32)
                                implicitHeight: Touch.hit(32)
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: root.setQuiet(root.quiet ? 0 : 60 * 24 * 365)

                                Rectangle {
                                    anchors.fill: parent
                                    radius: height / 2
                                    color: root.quiet ? cal.accent
                                        : dndBtn.pressed ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.18)
                                        : dndBtn.containsMouse ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.1)
                                        : "transparent"
                                }

                                Kirigami.Icon {
                                    anchors.centerIn: parent
                                    width: 16
                                    height: 16
                                    source: root.quiet ? "notifications-disabled-symbolic" : "notifications-symbolic"
                                    isMask: true
                                    color: root.quiet ? "#ffffff" : cal.ink
                                }
                            }
                        }
                    }

                    Flickable {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.min(notifList.implicitHeight, Math.max(150, Math.round(Screen.height * 0.34)), 280)
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.bottomMargin: 10
                        contentWidth: width
                        contentHeight: notifList.implicitHeight
                        clip: true
                        visible: history.count > 0
                        boundsBehavior: Flickable.StopAtBounds
                        QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

                        Column {
                            id: notifList
                            width: parent.width
                            spacing: 8

                            Repeater {
                                model: history

                                delegate: MouseArea {
                                    id: card
                                    required property int index
                                    required property var model
                                    readonly property int groupMore: model.groupChildrenCount || 0
                                    property bool swiped: false
                                    property bool dismissing: false

                                    width: notifList.width
                                    height: Math.max(Touch.hit(52), cardBody.implicitHeight + 22)
                                    hoverEnabled: true
                                    drag.target: card
                                    drag.axis: Drag.XAxis
                                    preventStealing: Math.abs(card.x) > 8
                                    opacity: dismissing ? 0 : Math.max(0.15, 1 - Math.abs(x) / Math.max(1, width * 0.72))
                                    onPressed: swiped = false
                                    onPositionChanged: {
                                        if (Math.abs(card.x) > 6)
                                            swiped = true
                                    }
                                    onClicked: {
                                        if (!swiped && !dismissing)
                                            history.invokeDefaultAction(history.index(index, 0))
                                    }
                                    onReleased: {
                                        if (Math.abs(card.x) > card.width * 0.3) {
                                            card.dismissing = true
                                            card.x = card.x > 0 ? card.width : -card.width
                                            cardDismissTimer.start()
                                        } else {
                                            card.x = 0
                                        }
                                    }
                                    onCanceled: {
                                        if (!dismissing)
                                            card.x = 0
                                    }

                                    Timer {
                                        id: cardDismissTimer
                                        interval: root.shadeAnimMs > 0 ? Math.min(150, root.shadeAnimMs) : 1
                                        onTriggered: history.close(history.index(card.index, 0))
                                    }

                                    Behavior on x {
                                        enabled: !card.drag.active && !root.reduceMotion
                                        NumberAnimation { duration: root.efficient ? 110 : 150; easing.type: Easing.OutCubic }
                                    }

                                    Behavior on opacity {
                                        enabled: !card.drag.active && !root.reduceMotion
                                        NumberAnimation { duration: root.efficient ? 110 : 150; easing.type: Easing.OutCubic }
                                    }

                                    Rectangle {
                                        anchors.fill: parent
                                        radius: Touch.pick(12, 14)
                                        color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, card.containsMouse ? 0.11 : 0.07)
                                        border.width: 1
                                        border.color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.08)
                                    }

                                    Column {
                                        id: cardBody
                                        x: 12
                                        y: 10
                                        width: parent.width - 24
                                        spacing: 4

                                        Row {
                                            width: parent.width
                                            spacing: 6

                                            Kirigami.Icon {
                                                width: 15
                                                height: 15
                                                anchors.verticalCenter: parent.verticalCenter
                                                source: card.model.applicationIconName || "preferences-desktop-notification"
                                            }

                                            PlasmaComponents3.Label {
                                                width: Math.max(0, parent.width - 15 - 6 - (groupBadge.visible ? groupBadge.width + 6 : 0) - Math.max(timeLbl.implicitWidth, cardClose.visible ? cardClose.width : 0) - 8)
                                                anchors.verticalCenter: parent.verticalCenter
                                                text: card.model.applicationName || "Notification"
                                                font.pixelSize: 11
                                                opacity: 0.72
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                            }

                                            Rectangle {
                                                id: groupBadge
                                                visible: card.groupMore > 0
                                                anchors.verticalCenter: parent.verticalCenter
                                                width: groupTxt.implicitWidth + 10
                                                height: 16
                                                radius: 8
                                                color: Qt.rgba(cal.accent.r, cal.accent.g, cal.accent.b, 0.2)

                                                PlasmaComponents3.Label {
                                                    id: groupTxt
                                                    anchors.centerIn: parent
                                                    text: "+" + card.groupMore
                                                    font.pixelSize: 10
                                                    font.weight: Font.DemiBold
                                                    color: cal.accent
                                                    textFormat: Text.PlainText
                                                }
                                            }

                                            PlasmaComponents3.Label {
                                                id: timeLbl
                                                anchors.verticalCenter: parent.verticalCenter
                                                text: cal.ago(card.model.updated || card.model.created)
                                                font.pixelSize: 11
                                                opacity: 0.55
                                                visible: !card.containsMouse && !Touch.active
                                                textFormat: Text.PlainText
                                            }
                                        }

                                        PlasmaComponents3.Label {
                                            width: parent.width - (cardClose.visible ? Touch.pick(22, 34) : 0)
                                            text: card.model.summary || ""
                                            font.pixelSize: 13
                                            font.weight: Font.DemiBold
                                            textFormat: Text.PlainText
                                            elide: Text.ElideRight
                                            visible: text !== ""
                                        }

                                        PlasmaComponents3.Label {
                                            width: parent.width
                                            text: (card.model.body || "").replace(/<[^>]*>/g, "")
                                            font.pixelSize: 12
                                            opacity: 0.78
                                            wrapMode: Text.Wrap
                                            maximumLineCount: 2
                                            elide: Text.ElideRight
                                            textFormat: Text.PlainText
                                            visible: text !== ""
                                        }
                                    }

                                    MouseArea {
                                        id: cardClose
                                        z: 2
                                        anchors.right: parent.right
                                        anchors.rightMargin: 2
                                        y: 2
                                        width: Touch.hit(28)
                                        height: Touch.hit(28)
                                        hoverEnabled: true
                                        visible: card.containsMouse || Touch.active
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: history.close(history.index(card.index, 0))

                                        Rectangle {
                                            anchors.centerIn: parent
                                            width: Touch.pick(24, 30)
                                            height: width
                                            radius: width / 2
                                            color: cardClose.pressed ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.2)
                                                : cardClose.containsMouse ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.12)
                                                : "transparent"
                                        }

                                        Kirigami.Icon {
                                            anchors.centerIn: parent
                                            width: Touch.pick(12, 14)
                                            height: width
                                            source: "window-close-symbolic"
                                            isMask: true
                                            color: cal.ink
                                            opacity: 0.72
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 48
                        visible: history.count === 0

                        PlasmaComponents3.Label {
                            anchors.centerIn: parent
                            text: root.quiet ? "Do Not Disturb is on" : "No Notifications"
                            font.pixelSize: 13
                            opacity: 0.55
                            textFormat: Text.PlainText
                        }
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.leftMargin: 12
                        Layout.rightMargin: 12
                        Layout.preferredHeight: 1
                        color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.1)
                    }

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: Touch.hit(44)

                        WheelHandler {
                            onWheel: event => cal.shift(event.angleDelta.y > 0 ? -1 : 1)
                        }

                        MouseArea {
                            anchors.left: parent.left
                            anchors.right: navRow.left
                            anchors.top: parent.top
                            anchors.bottom: parent.bottom
                            cursorShape: Qt.PointingHandCursor
                            onClicked: cal.calendarCollapsed = !cal.calendarCollapsed

                            PlasmaComponents3.Label {
                                x: 14
                                width: Math.max(0, parent.width - 20)
                                anchors.verticalCenter: parent.verticalCenter
                                text: Qt.formatDate(cal.month, "MMMM") + " <font color=\"" + Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.55) + "\">" + Qt.formatDate(cal.month, "yyyy") + "</font>"
                                textFormat: Text.StyledText
                                font.weight: Font.Bold
                                font.pixelSize: 14
                                elide: Text.ElideRight
                            }
                        }

                        Row {
                            id: navRow
                            anchors.right: parent.right
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 0

                            Repeater {
                                model: [
                                    { glyph: "go-previous-symbolic", step: -1 },
                                    { glyph: "", step: 0 },
                                    { glyph: "go-next-symbolic", step: 1 }
                                ]
                                delegate: MouseArea {
                                    id: nav
                                    required property var modelData
                                    width: modelData.step === 0 ? Touch.pick(16, 36) : Touch.hit(28)
                                    height: Touch.hit(28)
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: modelData.step === 0 ? cal.month = new Date(root.now.getFullYear(), root.now.getMonth(), 1) : cal.shift(modelData.step)

                                    Rectangle {
                                        anchors.fill: parent
                                        radius: 8
                                        visible: nav.modelData.step !== 0
                                        color: nav.pressed ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.16) : nav.containsMouse ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.08) : "transparent"
                                    }

                                    Kirigami.Icon {
                                        visible: nav.modelData.step !== 0
                                        anchors.centerIn: parent
                                        width: 14
                                        height: 14
                                        source: nav.modelData.glyph
                                        color: cal.ink
                                        isMask: true
                                    }

                                    Rectangle {
                                        visible: nav.modelData.step === 0
                                        anchors.centerIn: parent
                                        width: 6
                                        height: 6
                                        radius: 3
                                        color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.55)
                                    }
                                }
                            }
                        }
                    }

                    Item {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 20 + cal.cell * 6 + 6
                        visible: !cal.calendarCollapsed

                        WheelHandler {
                            onWheel: event => cal.shift(event.angleDelta.y > 0 ? -1 : 1)
                        }

                        Row {
                            x: cal.gridX
                            y: 0
                            Repeater {
                                model: 7
                                delegate: PlasmaComponents3.Label {
                                    required property int index
                                    width: cal.cell
                                    height: 20
                                    horizontalAlignment: Text.AlignHCenter
                                    verticalAlignment: Text.AlignVCenter
                                    text: Qt.locale().dayName(index, Locale.NarrowFormat)
                                    opacity: 0.55
                                    font.pixelSize: 11
                                    font.weight: Font.DemiBold
                                    textFormat: Text.PlainText
                                }
                            }
                        }

                        Grid {
                            x: cal.gridX
                            y: 22
                            columns: 7
                            Repeater {
                                model: 42
                                delegate: Item {
                                    id: day
                                    required property int index
                                    readonly property date date: new Date(cal.first.getFullYear(), cal.first.getMonth(), cal.first.getDate() + index)
                                    readonly property bool inMonth: date.getMonth() === cal.month.getMonth()
                                    readonly property bool isToday: date.toDateString() === root.now.toDateString()
                                    width: cal.cell
                                    height: cal.cell

                                    Rectangle {
                                        anchors.centerIn: parent
                                        width: Touch.pick(26, Math.min(34, cal.cell - 6))
                                        height: width
                                        radius: width / 2
                                        color: cal.accent
                                        visible: day.isToday
                                    }

                                    PlasmaComponents3.Label {
                                        anchors.centerIn: parent
                                        text: day.date.getDate()
                                        color: day.isToday ? "#ffffff" : cal.ink
                                        opacity: day.isToday || day.inMonth ? 1 : 0.3
                                        font.pixelSize: 13
                                        font.weight: day.isToday ? Font.Bold : Font.Normal
                                        textFormat: Text.PlainText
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
                    color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, handleDrag.active ? 0.65 : 0.32)

                    Behavior on width {
                        enabled: !root.reduceMotion
                        NumberAnimation { duration: 110; easing.type: Easing.OutCubic }
                    }
                }

                DragHandler {
                    id: handleDrag
                    target: null
                    xAxis.enabled: false
                    yAxis.enabled: true
                    onActiveChanged: {
                        if (active) {
                            openAnim.stop()
                            snapAnim.stop()
                        } else {
                            if (sheet.dragY < -44) {
                                root.expanded = false
                            } else if (root.reduceMotion) {
                                sheet.dragY = 0
                            } else {
                                snapAnim.restart()
                            }
                        }
                    }
                    onActiveTranslationChanged: {
                        if (active)
                            sheet.dragY = Math.min(0, activeTranslation.y)
                    }
                }

                TapHandler {
                    onTapped: root.expanded = false
                }
            }

            Item {
                id: contentCol
                visible: false
                implicitHeight: mainBody.implicitHeight + grabHandle.height
            }
        }
    }
}
