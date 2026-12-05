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
    readonly property bool mobileBar: Touch.tablet && Screen.width > 0 && Screen.width < 600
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
        groupMode: NotificationManager.Notifications.GroupApplicationsFlat
        urgencies: NotificationManager.Notifications.CriticalUrgency | NotificationManager.Notifications.NormalUrgency
    }

    compactRepresentation: MouseArea {
        readonly property real w: root.mobileBar ? (history.unreadNotificationsCount > 0 && !root.quiet ? 14 : 1) : Math.max(compactRow.implicitWidth + Kirigami.Units.smallSpacing * 2, Touch.hit(36))
        Layout.minimumWidth: w
        Layout.preferredWidth: w
        Layout.maximumWidth: w
        Layout.fillHeight: true
        onClicked: root.expanded = !root.expanded

        Row {
            id: compactRow
            anchors.centerIn: parent
            spacing: 6

            PlasmaComponents3.Label {
                id: label
                visible: !root.mobileBar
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
        readonly property color accent: "#0A84FF"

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

        function resetClosed() {
            openAnim.stop()
            snapAnim.stop()
            closeAnim.stop()
            sheet.closing = false
            sheet.dragY = 0
            sheet.slideY = 0
            sheet.enterOpacity = 1
        }

        function playOpen() {
            cal.month = new Date(root.now.getFullYear(), root.now.getMonth(), 1)
            closeAnim.stop()
            snapAnim.stop()
            openAnim.stop()
            sheet.closing = false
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

        function dismissSheet() {
            if (sheet.closing)
                return
            openAnim.stop()
            snapAnim.stop()
            if (root.shadeAnimMs <= 0) {
                resetClosed()
                root.expanded = false
                return
            }
            sheet.closing = true
            closeAnim.restart()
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
            function onExpandedChanged() {
                if (!root.expanded)
                    cal.resetClosed()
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

            ParallelAnimation {
                id: closeAnim
                NumberAnimation {
                    target: sheet
                    property: "dragY"
                    to: -Math.min(120, Math.max(72, sheet.height * 0.25))
                    duration: root.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(root.shadeAnimMs * 0.72)))
                    easing.type: Easing.OutCubic
                }
                NumberAnimation {
                    target: sheet
                    property: "enterOpacity"
                    to: 0
                    duration: root.reduceMotion ? 1 : Math.max(75, Math.min(135, Math.round(root.shadeAnimMs * 0.72)))
                    easing.type: Easing.OutCubic
                }
                onFinished: {
                    sheet.closing = false
                    sheet.dragY = 0
                    sheet.slideY = 0
                    sheet.enterOpacity = 1
                    root.expanded = false
                }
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
                                Layout.alignment: Qt.AlignVCenter
                                text: "Notifications"
                                font.weight: Font.Bold
                                font.pixelSize: 15
                                textFormat: Text.PlainText
                            }

                            Rectangle {
                                visible: history.count > 0
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: Math.max(22, countLbl.implicitWidth + 12)
                                Layout.preferredHeight: 20
                                radius: 10
                                color: cal.accent

                                PlasmaComponents3.Label {
                                    id: countLbl
                                    anchors.centerIn: parent
                                    horizontalAlignment: Text.AlignHCenter
                                    verticalAlignment: Text.AlignVCenter
                                    text: String(history.count)
                                    font.pixelSize: 11
                                    font.weight: Font.Bold
                                    color: "#ffffff"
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
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    height: 30
                                    radius: 15
                                    color: clearBtn.pressed ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.18)
                                        : clearBtn.containsMouse ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.11)
                                        : Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.08)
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
                            spacing: 10

                            Repeater {
                                model: history

                                delegate: Item {
                                    id: cardWrap
                                    required property int index
                                    required property var model
                                    readonly property int groupMore: model.groupChildrenCount || 0
                                    property bool dismissing: false

                                    function triggerDismiss(dir) {
                                        if (dismissing)
                                            return
                                        dismissing = true
                                        card.x = (dir < 0 ? -1 : 1) * Math.max(width, 200)
                                        cardDismissTimer.start()
                                    }

                                    width: notifList.width
                                    implicitHeight: Math.max(Touch.hit(54), cardBody.implicitHeight + 28)
                                    height: dismissing ? 0 : implicitHeight
                                    clip: true

                                    Behavior on height {
                                        enabled: !root.reduceMotion
                                        NumberAnimation { duration: root.efficient ? 110 : 150; easing.type: Easing.OutCubic }
                                    }

                                    Timer {
                                        id: cardDismissTimer
                                        interval: root.shadeAnimMs > 0 ? Math.min(150, root.shadeAnimMs) : 1
                                        onTriggered: history.close(history.index(cardWrap.index, 0))
                                    }

                                    MouseArea {
                                        id: cardArea
                                        property real startX: 0
                                        property real startY: 0
                                        property real lastX: 0
                                        property double lastT: 0
                                        property real velocityX: 0
                                        property string axis: ""
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        preventStealing: axis === "x"
                                        cursorShape: Qt.PointingHandCursor
                                        onPressed: mouse => {
                                            if (cardWrap.dismissing)
                                                return
                                            startX = mouse.x
                                            startY = mouse.y
                                            lastX = mouse.x
                                            lastT = Date.now()
                                            velocityX = 0
                                            axis = ""
                                        }
                                        onPositionChanged: mouse => {
                                            if (!pressed || cardWrap.dismissing)
                                                return
                                            const dx = mouse.x - startX
                                            const dy = mouse.y - startY
                                            if (axis === "") {
                                                if (Math.abs(dx) > 8 && Math.abs(dx) > Math.abs(dy) * 1.2) {
                                                    axis = "x"
                                                } else if (Math.abs(dy) > 8 && Math.abs(dy) >= Math.abs(dx)) {
                                                    axis = "y"
                                                    return
                                                } else {
                                                    return
                                                }
                                            }
                                            if (axis !== "x")
                                                return
                                            const t = Date.now()
                                            const dt = Math.max(1, t - lastT)
                                            const iv = (mouse.x - lastX) * 1000 / dt
                                            velocityX = dt > 80 ? iv : velocityX * 0.4 + iv * 0.6
                                            lastX = mouse.x
                                            lastT = t
                                            card.x = dx
                                        }
                                        onReleased: {
                                            if (cardWrap.dismissing)
                                                return
                                            if (axis === "x") {
                                                if (Date.now() - lastT > 80)
                                                    velocityX = 0
                                                if (Math.abs(card.x) > card.width * 0.3 || (Math.abs(card.x) > 28 && Math.abs(velocityX) > 480 && card.x * velocityX > 0)) {
                                                    cardWrap.triggerDismiss(card.x >= 0 ? 1 : -1)
                                                } else {
                                                    card.x = 0
                                                }
                                            } else if (axis === "") {
                                                history.invokeDefaultAction(history.index(cardWrap.index, 0))
                                            }
                                            axis = ""
                                        }
                                        onCanceled: {
                                            axis = ""
                                            if (!cardWrap.dismissing)
                                                card.x = 0
                                        }
                                    }

                                    Item {
                                        id: card
                                        width: cardWrap.width
                                        height: cardWrap.implicitHeight
                                        opacity: cardWrap.dismissing ? 0 : Math.max(0.15, 1 - Math.abs(x) / Math.max(1, width * 0.72))

                                        Behavior on x {
                                            enabled: cardArea.axis !== "x" && !root.reduceMotion
                                            NumberAnimation { duration: root.efficient ? 110 : 150; easing.type: Easing.OutCubic }
                                        }

                                        Behavior on opacity {
                                            enabled: cardArea.axis !== "x" && !root.reduceMotion
                                            NumberAnimation { duration: root.efficient ? 110 : 150; easing.type: Easing.OutCubic }
                                        }

                                        Rectangle {
                                            anchors.fill: parent
                                            radius: 16
                                            color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, cardArea.containsMouse || cardClose.containsMouse ? 0.11 : 0.07)
                                            border.width: 1
                                            border.color: Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.09)
                                        }

                                        ColumnLayout {
                                            id: cardBody
                                            anchors.left: parent.left
                                            anchors.right: parent.right
                                            anchors.top: parent.top
                                            anchors.margins: 14
                                            spacing: 5

                                            RowLayout {
                                                Layout.fillWidth: true
                                                spacing: 8

                                                Kirigami.Icon {
                                                    Layout.preferredWidth: 18
                                                    Layout.preferredHeight: 18
                                                    Layout.alignment: Qt.AlignVCenter
                                                    source: cardWrap.model.applicationIconName || "preferences-desktop-notification"
                                                }

                                                PlasmaComponents3.Label {
                                                    Layout.alignment: Qt.AlignVCenter
                                                    Layout.maximumWidth: Math.max(56, cardBody.width - 140)
                                                    text: cardWrap.model.applicationName || "Notification"
                                                    font.pixelSize: 12
                                                    font.weight: Font.Medium
                                                    opacity: 0.75
                                                    textFormat: Text.PlainText
                                                    maximumLineCount: 1
                                                    elide: Text.ElideRight
                                                }

                                                Rectangle {
                                                    id: groupBadge
                                                    visible: cardWrap.groupMore > 0
                                                    Layout.alignment: Qt.AlignVCenter
                                                    Layout.preferredWidth: Math.max(24, groupTxt.implicitWidth + 12)
                                                    Layout.preferredHeight: 18
                                                    radius: 9
                                                    color: cal.accent

                                                    PlasmaComponents3.Label {
                                                        id: groupTxt
                                                        anchors.centerIn: parent
                                                        horizontalAlignment: Text.AlignHCenter
                                                        verticalAlignment: Text.AlignVCenter
                                                        text: "+" + cardWrap.groupMore
                                                        font.pixelSize: 10
                                                        font.weight: Font.Bold
                                                        color: "#ffffff"
                                                        textFormat: Text.PlainText
                                                    }
                                                }

                                                Item {
                                                    Layout.fillWidth: true
                                                }

                                                PlasmaComponents3.Label {
                                                    id: timeLbl
                                                    Layout.alignment: Qt.AlignVCenter
                                                    text: cal.ago(cardWrap.model.updated || cardWrap.model.created)
                                                    font.pixelSize: 11
                                                    opacity: 0.58
                                                    visible: text !== ""
                                                    textFormat: Text.PlainText
                                                }

                                                MouseArea {
                                                    id: cardClose
                                                    Layout.alignment: Qt.AlignVCenter
                                                    Layout.preferredWidth: 28
                                                    Layout.preferredHeight: 28
                                                    hoverEnabled: true
                                                    visible: cardArea.containsMouse || cardClose.containsMouse || Touch.active
                                                    cursorShape: Qt.PointingHandCursor
                                                    onClicked: cardWrap.triggerDismiss(1)

                                                    Rectangle {
                                                        anchors.fill: parent
                                                        radius: 14
                                                        color: cardClose.pressed ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.2)
                                                            : cardClose.containsMouse ? Qt.rgba(cal.ink.r, cal.ink.g, cal.ink.b, 0.12)
                                                            : "transparent"
                                                    }

                                                    Kirigami.Icon {
                                                        anchors.centerIn: parent
                                                        width: 12
                                                        height: 12
                                                        source: "window-close-symbolic"
                                                        isMask: true
                                                        color: cal.ink
                                                        opacity: 0.75
                                                    }
                                                }
                                            }

                                            PlasmaComponents3.Label {
                                                Layout.fillWidth: true
                                                text: cardWrap.model.summary || ""
                                                font.pixelSize: 14
                                                font.weight: Font.Bold
                                                textFormat: Text.PlainText
                                                maximumLineCount: 1
                                                elide: Text.ElideRight
                                                visible: text !== ""
                                            }

                                            PlasmaComponents3.Label {
                                                Layout.fillWidth: true
                                                text: (cardWrap.model.body || "").replace(/<[^>]*>/g, "")
                                                font.pixelSize: 13
                                                opacity: 0.8
                                                wrapMode: Text.Wrap
                                                maximumLineCount: 3
                                                elide: Text.ElideRight
                                                textFormat: Text.PlainText
                                                visible: text !== ""
                                            }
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
                                cal.dismissSheet()
                            } else if (root.reduceMotion) {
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
                    onTapped: cal.dismissSheet()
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
