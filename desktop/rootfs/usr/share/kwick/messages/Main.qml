pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ApplicationWindow {
    id: win
    visible: false
    width: 410
    height: 840
    minimumWidth: 340
    minimumHeight: 560
    title: "Messages"
    color: Look.window
    font.family: Look.sansFont

    readonly property bool wide: width > 680
    readonly property bool mobileFrame: !explicitSize && (Touch.tablet || Screen.desktopAvailableWidth <= 680)
    readonly property int kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    readonly property int homeInset: Touch.homeInset
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (visible && mobileFrame)
            showMaximized()
    }

    property var cellular: ({ available: false, enabled: false, modems: [] })
    readonly property var modem: (cellular.modems && cellular.modems.length > 0) ? cellular.modems[0] : null
    readonly property bool hasTech: !!modem && String(modem.tech || "") !== ""
    property var threadsList: []
    property var contactsList: []
    property string selectedThreadNumber: ""
    property string threadQuery: ""
    property string draftMessageText: ""
    property bool composeOpen: false
    property string composeInput: ""
    property string statusToast: ""
    property bool statusToastBad: false
    property bool explicitSize: false
    property bool autoSelectFirst: false

    readonly property var filteredThreads: {
        const q = threadQuery.trim().toLowerCase()
        if (q === "")
            return threadsList
        return threadsList.filter(function (t) {
            if (String(t.name || "").toLowerCase().indexOf(q) >= 0)
                return true
            if (String(t.number || "").toLowerCase().indexOf(q) >= 0)
                return true
            if (String(t.formatted || "").toLowerCase().indexOf(q) >= 0)
                return true
            if (String(t.lastText || "").toLowerCase().indexOf(q) >= 0)
                return true
            const msgs = Array.isArray(t.messages) ? t.messages : []
            for (let i = 0; i < msgs.length; i++) {
                if (String(msgs[i].text || "").toLowerCase().indexOf(q) >= 0)
                    return true
            }
            return false
        })
    }

    readonly property var filteredComposeContacts: {
        const q = composeInput.trim().toLowerCase()
        if (q === "")
            return contactsList
        return contactsList.filter(function (c) {
            return String(c.name || "").toLowerCase().indexOf(q) >= 0
                || String(c.number || "").toLowerCase().indexOf(q) >= 0
                || String(c.formatted || "").toLowerCase().indexOf(q) >= 0
        })
    }

    readonly property var selectedThread: {
        if (selectedThreadNumber === "")
            return null
        const target = numberKey(selectedThreadNumber)
        for (let i = 0; i < threadsList.length; i++) {
            if (numberKey(threadsList[i].number) === target)
                return threadsList[i]
        }
        return {
            number: selectedThreadNumber,
            formatted: formatNumber(selectedThreadNumber),
            name: findContactName(selectedThreadNumber),
            lastText: "",
            lastTime: "",
            unread: 0,
            messages: []
        }
    }

    readonly property var avatarColors: [
        "#0A84FF", "#30D158", "#FF9F0A", "#AF52DE", "#FF375F", "#30B0C7", "#5856D6"
    ]

    CellularBridge {
        id: cell
    }

    Timer {
        id: toastTimer
        interval: 3200
        onTriggered: win.statusToast = ""
    }

    function showToast(msg, bad) {
        statusToast = msg
        statusToastBad = !!bad
        toastTimer.restart()
    }

    function numberKey(raw) {
        const d = String(raw || "").replace(/\D/g, "")
        if (d.length >= 10)
            return d.slice(-10)
        return d || String(raw || "").trim().toLowerCase()
    }

    function formatNumber(raw) {
        const s = String(raw || "").trim()
        if (s === "")
            return ""
        const d = s.replace(/\D/g, "")
        if (d.length === 11 && d[0] === "1")
            return "+1 (" + d.slice(1, 4) + ") " + d.slice(4, 7) + "-" + d.slice(7, 11)
        if (d.length === 10)
            return "(" + d.slice(0, 3) + ") " + d.slice(3, 6) + "-" + d.slice(6, 10)
        if (d.length === 7)
            return d.slice(0, 3) + "-" + d.slice(3, 7)
        return s
    }

    function findContactName(num) {
        const k = numberKey(num)
        if (k === "")
            return ""
        for (let i = 0; i < contactsList.length; i++) {
            if (numberKey(contactsList[i].number) === k)
                return String(contactsList[i].name || "")
        }
        return ""
    }

    function avatarInitials(name, num) {
        const parts = String(name || "").trim().split(/\s+/).filter(function (p) { return p.length > 0 })
        if (parts.length >= 2)
            return (parts[0][0] + parts[1][0]).toUpperCase()
        if (parts.length === 1 && /[A-Za-z]/.test(parts[0][0]))
            return parts[0].slice(0, 2).toUpperCase()
        const digits = String(num || "").replace(/\D/g, "")
        return digits.length >= 2 ? digits.slice(-2) : "#"
    }

    function avatarTint(seed) {
        const s = String(seed || "")
        let h = 0
        for (let i = 0; i < s.length; i++)
            h = (h * 31 + s.charCodeAt(i)) & 0x7fffffff
        return avatarColors[h % avatarColors.length]
    }

    function relativeTime(iso) {
        const s = String(iso || "").trim()
        if (s === "")
            return ""
        const dt = new Date(s)
        if (isNaN(dt.getTime()))
            return s.slice(0, 16)
        const diffSec = Math.max(0, Math.floor((Date.now() - dt.getTime()) / 1000))
        if (diffSec < 60)
            return "Just now"
        if (diffSec < 3600)
            return Math.floor(diffSec / 60) + "m"
        if (diffSec < 86400)
            return Math.floor(diffSec / 3600) + "h"
        if (diffSec < 172800)
            return "Yesterday"
        const days = Math.floor(diffSec / 86400)
        if (days < 7)
            return days + "d"
        return (dt.getMonth() + 1) + "/" + dt.getDate()
    }

    function shortClock(iso) {
        const s = String(iso || "").trim()
        if (s === "")
            return ""
        const dt = new Date(s)
        if (isNaN(dt.getTime()))
            return ""
        let h = dt.getHours()
        const m = dt.getMinutes()
        const ap = h >= 12 ? "PM" : "AM"
        h = h % 12
        if (h === 0)
            h = 12
        return h + ":" + (m < 10 ? "0" : "") + m + " " + ap
    }

    function refreshAll() {
        cell.run(["status"], function (data, code) {
            if (code === 0 && data && typeof data === "object")
                win.cellular = data
        })
        cell.run(["contacts"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.contacts))
                win.contactsList = data.contacts
        })
        cell.run(["messages"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.threads)) {
                win.threadsList = data.threads
                if ((win.wide || win.autoSelectFirst) && win.selectedThreadNumber === "" && data.threads.length > 0)
                    win.selectedThreadNumber = data.threads[0].number
            }
        })
    }

    function refreshMessages() {
        cell.run(["messages"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.threads))
                win.threadsList = data.threads
        })
    }

    function openThread(number) {
        const clean = String(number || "").trim()
        if (clean === "")
            return
        selectedThreadNumber = clean
        composeOpen = false
        composeInput = ""
        cell.run(["messages-read", clean], function () {
            win.refreshMessages()
        })
    }

    function startComposeNumber() {
        const raw = composeInput.trim()
        if (raw === "")
            return
        const digits = raw.replace(/\D/g, "")
        if (digits.length >= 3) {
            openThread(raw)
            return
        }
        if (filteredComposeContacts.length > 0) {
            openThread(filteredComposeContacts[0].number)
            return
        }
        showToast("Enter a valid phone number or pick a contact", true)
    }

    function sendMessage(number, text) {
        const cleanNum = String(number || "").trim()
        const cleanText = String(text || "").trim()
        if (cleanNum === "" || cleanText === "")
            return
        draftMessageText = ""
        cell.run(["sms", "send", cleanNum, cleanText], function (data, code) {
            if (code === 0) {
                win.refreshMessages()
            } else {
                win.showToast("Could not send SMS (no modem)", true)
            }
        })
    }

    function callNumber(number) {
        const clean = String(number || "").trim()
        if (clean === "")
            return
        if (!cell.launch("kwick-phone", ["tel:" + clean]))
            showToast("Could not open Phone", true)
    }

    function handlePage(page) {
        const p = String(page || "").trim()
        if (p === "")
            return
        if (p.startsWith("size:")) {
            const m = /^size:(\d+)x(\d+)$/.exec(p)
            if (m) {
                explicitSize = true
                width = Math.max(minimumWidth, Number(m[1]))
                height = Math.max(minimumHeight, Number(m[2]))
            }
            return
        }
        if (p === "compose") {
            composeOpen = true
            return
        }
        if (p === "thread:first") {
            autoSelectFirst = true
            if (threadsList.length > 0)
                selectedThreadNumber = threadsList[0].number
            return
        }
        if (p.startsWith("sms:")) {
            const raw = p.slice(4)
            const qIdx = raw.indexOf("?")
            const num = decodeURIComponent(qIdx >= 0 ? raw.slice(0, qIdx) : raw).trim()
            if (qIdx >= 0) {
                const bodyMatch = /(?:^|&)body=([^&]*)/.exec(raw.slice(qIdx + 1))
                if (bodyMatch)
                    draftMessageText = decodeURIComponent(bodyMatch[1].replace(/\+/g, " "))
            }
            if (num !== "")
                openThread(num)
            return
        }
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onActivated(page) {
            if (page !== "")
                win.handlePage(page)
            Platform.activate(win)
        }
    }

    Component.onCompleted: {
        const args = Qt.application.arguments
        for (let i = 0; i < args.length - 1; i++) {
            if (args[i] === "--page" && args[i + 1] !== "")
                handlePage(args[i + 1])
        }
        if (!explicitSize) {
            const aw = Screen.desktopAvailableWidth
            const ah = Screen.desktopAvailableHeight
            if (Touch.tablet && aw > 0 && ah > 0) {
                width = aw
                height = ah
            } else if (aw > 0 && ah > 0) {
                width = Math.max(minimumWidth, Math.min(width, aw))
                height = Math.max(minimumHeight, Math.min(height, ah))
            }
        }
        if (mobileFrame)
            showMaximized()
        else
            visible = true
        refreshAll()
    }

    onWideChanged: {
        if (wide && selectedThreadNumber === "" && threadsList.length > 0)
            selectedThreadNumber = threadsList[0].number
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.bottomMargin: win.kbInset
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 58
            color: Look.surface
            z: 2

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                height: 1
                color: Look.line
            }

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 14
                spacing: 10

                Text {
                    Layout.alignment: Qt.AlignVCenter
                    text: "Messages"
                    font.family: Look.sansFont
                    font.pixelSize: 21
                    font.weight: Font.Bold
                    color: Look.text
                }

                Item { Layout.fillWidth: true }

                Rectangle {
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: statusPillRow.implicitWidth + (win.hasTech ? 15 : 20)
                    Layout.preferredHeight: 30
                    radius: 15
                    color: Look.field
                    border.width: 1
                    border.color: Look.fieldStroke

                    RowLayout {
                        id: statusPillRow
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: parent.left
                        anchors.leftMargin: 10
                        spacing: 6

                        Row {
                            visible: !!win.modem
                            Layout.preferredHeight: 14
                            spacing: 2
                            Layout.alignment: Qt.AlignVCenter

                            Repeater {
                                model: 4
                                delegate: Rectangle {
                                    required property int index
                                    width: 3
                                    height: 5 + index * 3
                                    radius: 1.5
                                    anchors.bottom: parent.bottom
                                    color: (win.modem && index < Number(win.modem.bars || 0)) ? Look.good : Look.faint
                                }
                            }
                        }

                        Glyph {
                            visible: !win.modem
                            Layout.alignment: Qt.AlignVCenter
                            name: "sim"
                            size: 14
                            stroke: 1.8
                            color: Look.sub
                        }

                        Text {
                            Layout.alignment: Qt.AlignVCenter
                            verticalAlignment: Text.AlignVCenter
                            text: win.modem ? String(win.modem.carrier || "Cellular") : "No SIM / Modem"
                            font.family: Look.sansFont
                            font.pixelSize: 12
                            font.weight: Font.Medium
                            color: win.modem ? Look.text : Look.sub
                        }

                        Rectangle {
                            visible: win.hasTech
                            Layout.alignment: Qt.AlignVCenter
                            Layout.preferredWidth: Math.max(28, techTxt.implicitWidth + 14)
                            Layout.preferredHeight: 20
                            radius: 10
                            color: Look.chipBg

                            Text {
                                id: techTxt
                                anchors.fill: parent
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: win.modem ? String(win.modem.tech || "") : ""
                                font.family: Look.sansFont
                                font.pixelSize: 11
                                font.weight: Font.Bold
                                lineHeight: 1.0
                                color: Look.text
                            }
                        }
                    }
                }

                Rectangle {
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 34
                    radius: 17
                    color: composeBtnArea.pressed ? Qt.darker(Look.accentFill, 1.15) : Look.accentFill
                    scale: composeBtnArea.pressed ? 0.92 : 1.0
                    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                    Glyph {
                        anchors.centerIn: parent
                        name: "plus"
                        size: 18
                        stroke: 2.3
                        color: "#ffffff"
                    }

                    MouseArea {
                        id: composeBtnArea
                        anchors.fill: parent
                        onClicked: {
                            win.composeInput = ""
                            win.composeOpen = true
                        }
                    }
                }
            }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true

            RowLayout {
                anchors.fill: parent
                spacing: 0

                Item {
                    visible: win.wide || win.selectedThreadNumber === ""
                    Layout.preferredWidth: win.wide ? Math.min(380, Math.max(300, win.width * 0.34)) : win.width
                    Layout.fillWidth: !win.wide
                    Layout.fillHeight: true

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        anchors.topMargin: 12
                        anchors.bottomMargin: win.kbInset === 0 ? win.homeInset : 0
                        spacing: 10

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredHeight: 42
                            radius: 21
                            color: Look.field
                            border.width: 1
                            border.color: searchInput.activeFocus ? Look.accent : Look.fieldStroke

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 14
                                anchors.rightMargin: 12
                                spacing: 8

                                Glyph {
                                    Layout.alignment: Qt.AlignVCenter
                                    name: "search"
                                    size: 16
                                    stroke: 2.0
                                    color: Look.faint
                                }

                                TextInput {
                                    id: searchInput
                                    Layout.fillWidth: true
                                    Layout.fillHeight: true
                                    verticalAlignment: TextInput.AlignVCenter
                                    text: win.threadQuery
                                    onTextEdited: win.threadQuery = text
                                    color: Look.text
                                    selectionColor: Look.accent
                                    font.family: Look.sansFont
                                    font.pixelSize: 14
                                    clip: true

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: Text.AlignVCenter
                                        visible: searchInput.text === ""
                                        text: "Search messages"
                                        font.family: Look.sansFont
                                        font.pixelSize: 14
                                        color: Look.faint
                                    }
                                }

                                Rectangle {
                                    visible: win.threadQuery !== ""
                                    Layout.alignment: Qt.AlignVCenter
                                    Layout.preferredWidth: 24
                                    Layout.preferredHeight: 24
                                    radius: 12
                                    color: Look.hover

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "close"
                                        size: 13
                                        stroke: 2.0
                                        color: Look.sub
                                    }

                                    MouseArea {
                                        anchors.fill: parent
                                        onClicked: win.threadQuery = ""
                                    }
                                }
                            }
                        }

                        Item {
                            Layout.fillWidth: true
                            Layout.fillHeight: true

                            ListView {
                                anchors.fill: parent
                                bottomMargin: 12
                                spacing: 8
                                clip: true
                                model: win.filteredThreads

                                delegate: Rectangle {
                                    id: threadCard
                                    required property var modelData
                                    readonly property bool isUnread: Number(modelData.unread || 0) > 0
                                    readonly property bool isSelected: win.wide && win.numberKey(win.selectedThreadNumber) === win.numberKey(modelData.number)
                                    width: ListView.view.width
                                    height: 76
                                    radius: Look.cardRadius
                                    color: isSelected ? Look.accentSoft : (thArea.pressed ? Look.pressed : Look.card)
                                    border.width: 1
                                    border.color: isSelected ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.38) : Look.cardStroke

                                    MouseArea {
                                        id: thArea
                                        anchors.fill: parent
                                        onClicked: win.openThread(threadCard.modelData.number)
                                    }

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 12
                                        anchors.rightMargin: 12
                                        spacing: 10

                                        Rectangle {
                                            Layout.alignment: Qt.AlignVCenter
                                            Layout.preferredWidth: 9
                                            Layout.preferredHeight: 9
                                            radius: 4.5
                                            color: Look.accent
                                            opacity: threadCard.isUnread ? 1.0 : 0.0
                                        }

                                        Rectangle {
                                            Layout.alignment: Qt.AlignVCenter
                                            Layout.preferredWidth: 44
                                            Layout.preferredHeight: 44
                                            radius: 22
                                            color: win.avatarTint(threadCard.modelData.name || threadCard.modelData.number)

                                            Text {
                                                anchors.fill: parent
                                                horizontalAlignment: Text.AlignHCenter
                                                verticalAlignment: Text.AlignVCenter
                                                text: win.avatarInitials(threadCard.modelData.name, threadCard.modelData.number)
                                                font.family: Look.sansFont
                                                font.pixelSize: 15
                                                font.weight: Font.DemiBold
                                                color: "#ffffff"
                                            }
                                        }

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            Layout.alignment: Qt.AlignVCenter
                                            spacing: 3

                                            RowLayout {
                                                Layout.fillWidth: true
                                                spacing: 6

                                                Text {
                                                    Layout.fillWidth: true
                                                    text: threadCard.modelData.name || threadCard.modelData.formatted || threadCard.modelData.number
                                                    font.family: Look.sansFont
                                                    font.pixelSize: 15
                                                    font.weight: threadCard.isUnread ? Font.Bold : Font.DemiBold
                                                    color: Look.text
                                                    elide: Text.ElideRight
                                                }

                                                Text {
                                                    Layout.alignment: Qt.AlignVCenter
                                                    text: win.relativeTime(threadCard.modelData.lastTime)
                                                    font.family: Look.sansFont
                                                    font.pixelSize: 12
                                                    font.weight: threadCard.isUnread ? Font.DemiBold : Font.Normal
                                                    color: threadCard.isUnread ? Look.accent : Look.faint
                                                }

                                                Glyph {
                                                    Layout.alignment: Qt.AlignVCenter
                                                    name: "chevron"
                                                    size: 14
                                                    stroke: 2.0
                                                    color: Look.faint
                                                }
                                            }

                                            Text {
                                                Layout.fillWidth: true
                                                text: String(threadCard.modelData.lastText || "")
                                                font.family: Look.sansFont
                                                font.pixelSize: 13
                                                font.weight: threadCard.isUnread ? Font.Medium : Font.Normal
                                                color: threadCard.isUnread ? Look.text : Look.sub
                                                maximumLineCount: 1
                                                elide: Text.ElideRight
                                            }
                                        }
                                    }
                                }
                            }

                            ColumnLayout {
                                anchors.centerIn: parent
                                visible: win.filteredThreads.length === 0
                                spacing: 10

                                Glyph {
                                    Layout.alignment: Qt.AlignHCenter
                                    name: "messages"
                                    size: 40
                                    stroke: 1.5
                                    color: Look.faint
                                }

                                Text {
                                    Layout.alignment: Qt.AlignHCenter
                                    text: win.threadQuery !== "" ? "No Matching Messages" : "No Messages"
                                    font.family: Look.sansFont
                                    font.pixelSize: 17
                                    font.weight: Font.DemiBold
                                    color: Look.text
                                }

                                Text {
                                    Layout.alignment: Qt.AlignHCenter
                                    text: win.threadQuery !== "" ? "Try another name, number, or keyword." : "Tap + to start a new SMS conversation."
                                    font.family: Look.sansFont
                                    font.pixelSize: 13
                                    color: Look.sub
                                }
                            }
                        }
                    }
                }

                Rectangle {
                    visible: win.wide
                    Layout.preferredWidth: 1
                    Layout.fillHeight: true
                    color: Look.line
                }

                Item {
                    id: convoPane
                    visible: win.wide || win.selectedThreadNumber !== ""
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    transform: Translate { x: convoSwipe.offset }

                    ColumnLayout {
                        anchors.fill: parent
                        visible: !!win.selectedThread
                        spacing: 0

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredHeight: 60
                            color: Look.surfaceAlt

                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.bottom: parent.bottom
                                height: 1
                                color: Look.line
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: win.wide ? 16 : 8
                                anchors.rightMargin: 14
                                spacing: 10

                                Rectangle {
                                    visible: !win.wide
                                    Layout.alignment: Qt.AlignVCenter
                                    Layout.preferredWidth: 40
                                    Layout.preferredHeight: 40
                                    radius: 20
                                    color: backArea.pressed ? Look.pressed : "transparent"

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "back"
                                        size: 22
                                        stroke: 2.2
                                        color: Look.accent
                                    }

                                    MouseArea {
                                        id: backArea
                                        anchors.fill: parent
                                        onClicked: win.selectedThreadNumber = ""
                                    }
                                }

                                Rectangle {
                                    Layout.alignment: Qt.AlignVCenter
                                    Layout.preferredWidth: 38
                                    Layout.preferredHeight: 38
                                    radius: 19
                                    color: win.selectedThread ? win.avatarTint(win.selectedThread.name || win.selectedThread.number) : Look.accent

                                    Text {
                                        anchors.fill: parent
                                        horizontalAlignment: Text.AlignHCenter
                                        verticalAlignment: Text.AlignVCenter
                                        text: win.selectedThread ? win.avatarInitials(win.selectedThread.name, win.selectedThread.number) : ""
                                        font.family: Look.sansFont
                                        font.pixelSize: 14
                                        font.weight: Font.DemiBold
                                        color: "#ffffff"
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    Layout.alignment: Qt.AlignVCenter
                                    spacing: 1

                                    Text {
                                        Layout.fillWidth: true
                                        text: win.selectedThread ? (win.selectedThread.name || win.selectedThread.formatted || win.selectedThread.number) : ""
                                        font.family: Look.sansFont
                                        font.pixelSize: 15
                                        font.weight: Font.DemiBold
                                        color: Look.text
                                        elide: Text.ElideRight
                                    }

                                    Text {
                                        visible: !!win.selectedThread && String(win.selectedThread.name || "") !== ""
                                        text: win.selectedThread ? (win.selectedThread.formatted || win.selectedThread.number) : ""
                                        font.family: Look.sansFont
                                        font.pixelSize: 12
                                        color: Look.sub
                                    }
                                }

                                Rectangle {
                                    Layout.alignment: Qt.AlignVCenter
                                    Layout.preferredWidth: 38
                                    Layout.preferredHeight: 38
                                    radius: 19
                                    color: convoCallArea.pressed ? Look.callGreenPressed : Qt.rgba(0.15, 0.79, 0.36, 0.16)
                                    scale: convoCallArea.pressed ? 0.92 : 1.0
                                    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "handset"
                                        size: 18
                                        filled: true
                                        color: Look.callGreen
                                    }

                                    MouseArea {
                                        id: convoCallArea
                                        anchors.fill: parent
                                        onClicked: if (win.selectedThread) win.callNumber(win.selectedThread.number)
                                    }
                                }
                            }
                        }

                        ListView {
                            id: msgList
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            topMargin: 16
                            bottomMargin: 16
                            leftMargin: 16
                            rightMargin: 16
                            spacing: 10
                            clip: true
                            model: win.selectedThread ? win.selectedThread.messages : []
                            onCountChanged: Qt.callLater(function () { msgList.positionViewAtEnd() })

                            delegate: Item {
                                id: msgRow
                                required property var modelData
                                readonly property bool outgoing: modelData.direction === "outgoing"
                                width: ListView.view.width - 32
                                height: bubbleCol.implicitHeight

                                Column {
                                    id: bubbleCol
                                    anchors.right: msgRow.outgoing ? parent.right : undefined
                                    anchors.left: msgRow.outgoing ? undefined : parent.left
                                    spacing: 4

                                    Rectangle {
                                        width: Math.min(msgRow.width * 0.78, Math.max(54, msgTxt.implicitWidth + 28))
                                        height: msgTxt.implicitHeight + 20
                                        radius: 18
                                        color: msgRow.outgoing ? Look.bubbleOut : Look.bubbleIn

                                        Text {
                                            id: msgTxt
                                            anchors.fill: parent
                                            anchors.leftMargin: 14
                                            anchors.rightMargin: 14
                                            anchors.topMargin: 10
                                            anchors.bottomMargin: 10
                                            text: String(msgRow.modelData.text || "")
                                            wrapMode: Text.Wrap
                                            font.family: Look.sansFont
                                            font.pixelSize: 14
                                            color: msgRow.outgoing ? Look.bubbleOutText : Look.bubbleInText
                                        }
                                    }

                                    Text {
                                        anchors.right: msgRow.outgoing ? parent.right : undefined
                                        anchors.left: msgRow.outgoing ? undefined : parent.left
                                        leftPadding: 6
                                        rightPadding: 6
                                        text: win.shortClock(msgRow.modelData.timestamp) || win.relativeTime(msgRow.modelData.timestamp)
                                        font.family: Look.sansFont
                                        font.pixelSize: 11
                                        color: Look.faint
                                    }
                                }
                            }
                        }

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredHeight: 64 + (win.kbInset === 0 ? win.homeInset : 0)
                            color: Look.surface

                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                height: 1
                                color: Look.line
                            }

                            RowLayout {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                anchors.leftMargin: 14
                                anchors.rightMargin: 14
                                height: 64
                                spacing: 10

                                Rectangle {
                                    Layout.fillWidth: true
                                    Layout.alignment: Qt.AlignVCenter
                                    Layout.preferredHeight: 42
                                    radius: 21
                                    color: Look.field
                                    border.width: 1
                                    border.color: smsInput.activeFocus ? Look.accent : Look.fieldStroke

                                    TextInput {
                                        id: smsInput
                                        anchors.fill: parent
                                        anchors.leftMargin: 16
                                        anchors.rightMargin: 16
                                        verticalAlignment: TextInput.AlignVCenter
                                        text: win.draftMessageText
                                        onTextEdited: win.draftMessageText = text
                                        color: Look.text
                                        selectionColor: Look.accent
                                        font.family: Look.sansFont
                                        font.pixelSize: 14
                                        clip: true
                                        Keys.onReturnPressed: {
                                            if (win.selectedThread)
                                                win.sendMessage(win.selectedThread.number, smsInput.text)
                                        }

                                        Text {
                                            anchors.fill: parent
                                            verticalAlignment: Text.AlignVCenter
                                            visible: smsInput.text === ""
                                            text: "Text Message (SMS)"
                                            font.family: Look.sansFont
                                            font.pixelSize: 14
                                            color: Look.faint
                                        }
                                    }
                                }

                                Rectangle {
                                    Layout.alignment: Qt.AlignVCenter
                                    Layout.preferredWidth: 40
                                    Layout.preferredHeight: 40
                                    radius: 20
                                    readonly property bool canSend: win.draftMessageText.trim() !== ""
                                    color: canSend ? (sendArea.pressed ? Qt.darker(Look.accentFill, 1.15) : Look.accentFill) : Look.field
                                    scale: sendArea.pressed && canSend ? 0.92 : 1.0
                                    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "send"
                                        size: 19
                                        stroke: 2.3
                                        color: parent.canSend ? "#ffffff" : Look.faint
                                    }

                                    MouseArea {
                                        id: sendArea
                                        anchors.fill: parent
                                        enabled: parent.canSend
                                        onClicked: if (win.selectedThread) win.sendMessage(win.selectedThread.number, win.draftMessageText)
                                    }
                                }
                            }
                        }
                    }

                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: !win.selectedThread && win.wide
                        spacing: 10

                        Glyph {
                            Layout.alignment: Qt.AlignHCenter
                            name: "messages"
                            size: 42
                            stroke: 1.5
                            color: Look.faint
                        }

                        Text {
                            Layout.alignment: Qt.AlignHCenter
                            text: "Select a conversation"
                            font.family: Look.sansFont
                            font.pixelSize: 16
                            font.weight: Font.DemiBold
                            color: Look.text
                        }

                        Text {
                            Layout.alignment: Qt.AlignHCenter
                            text: "Or tap + to send a new SMS message."
                            font.family: Look.sansFont
                            font.pixelSize: 13
                            color: Look.sub
                        }
                    }

                    SwipeBack {
                        id: convoSwipe
                        visible: !win.wide && win.selectedThreadNumber !== ""
                        span: convoPane.width
                        onTriggered: win.selectedThreadNumber = ""
                    }
                }
            }

            Rectangle {
                visible: win.statusToast !== ""
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 20 + win.homeInset
                implicitWidth: toastLbl.implicitWidth + 28
                height: 36
                radius: 18
                color: win.statusToastBad ? Look.endRed : Look.surfaceAlt
                border.width: 1
                border.color: win.statusToastBad ? "transparent" : Look.cardStroke
                z: 20

                Text {
                    id: toastLbl
                    anchors.fill: parent
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    text: win.statusToast
                    font.family: Look.sansFont
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    color: win.statusToastBad ? "#ffffff" : Look.text
                }
            }
        }
    }

    Rectangle {
        visible: win.composeOpen
        anchors.fill: parent
        color: Look.scrim
        z: 40

        MouseArea {
            anchors.fill: parent
            onClicked: win.composeOpen = false
        }

        Rectangle {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: -win.kbInset / 2
            width: Math.min(parent.width - 28, 440)
            height: Math.min(parent.height - 64 - win.kbInset, 480)
            radius: 20
            color: Look.surface
            border.width: 1
            border.color: Look.cardStroke
            clip: true

            MouseArea {
                anchors.fill: parent
            }

            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 16
                spacing: 12

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 10

                    Text {
                        Layout.fillWidth: true
                        text: "New Message"
                        font.family: Look.sansFont
                        font.pixelSize: 18
                        font.weight: Font.Bold
                        color: Look.text
                    }

                    Rectangle {
                        Layout.preferredWidth: 32
                        Layout.preferredHeight: 32
                        radius: 16
                        color: closeComposeArea.pressed ? Look.pressed : Look.field

                        Glyph {
                            anchors.centerIn: parent
                            name: "close"
                            size: 16
                            stroke: 2.0
                            color: Look.sub
                        }

                        MouseArea {
                            id: closeComposeArea
                            anchors.fill: parent
                            onClicked: win.composeOpen = false
                        }
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 42
                        radius: 21
                        color: Look.field
                        border.width: 1
                        border.color: composeToInput.activeFocus ? Look.accent : Look.fieldStroke

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 12
                            spacing: 6

                            Text {
                                Layout.alignment: Qt.AlignVCenter
                                text: "To:"
                                font.family: Look.sansFont
                                font.pixelSize: 13
                                font.weight: Font.DemiBold
                                color: Look.sub
                            }

                            TextInput {
                                id: composeToInput
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                verticalAlignment: TextInput.AlignVCenter
                                text: win.composeInput
                                onTextEdited: win.composeInput = text
                                color: Look.text
                                selectionColor: Look.accent
                                font.family: Look.sansFont
                                font.pixelSize: 14
                                clip: true
                                Keys.onReturnPressed: win.startComposeNumber()

                                Text {
                                    anchors.fill: parent
                                    verticalAlignment: Text.AlignVCenter
                                    visible: composeToInput.text === ""
                                    text: "Name or phone number"
                                    font.family: Look.sansFont
                                    font.pixelSize: 14
                                    color: Look.faint
                                }
                            }
                        }
                    }

                    Rectangle {
                        Layout.preferredWidth: 42
                        Layout.preferredHeight: 42
                        radius: 21
                        readonly property bool ready: win.composeInput.trim() !== ""
                        color: ready ? (goComposeArea.pressed ? Qt.darker(Look.accentFill, 1.15) : Look.accentFill) : Look.field

                        Glyph {
                            anchors.centerIn: parent
                            name: "chevron"
                            size: 18
                            stroke: 2.3
                            color: parent.ready ? "#ffffff" : Look.faint
                        }

                        MouseArea {
                            id: goComposeArea
                            anchors.fill: parent
                            enabled: parent.ready
                            onClicked: win.startComposeNumber()
                        }
                    }
                }

                Text {
                    visible: win.filteredComposeContacts.length > 0
                    text: "Contacts"
                    font.family: Look.sansFont
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                    color: Look.sub
                }

                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    spacing: 6
                    clip: true
                    model: win.filteredComposeContacts

                    delegate: Rectangle {
                        id: pickCon
                        required property var modelData
                        width: ListView.view.width
                        height: 58
                        radius: 14
                        color: pickArea.pressed ? Look.pressed : (pickArea.containsMouse ? Look.hover : Look.card)
                        border.width: 1
                        border.color: Look.cardStroke

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            spacing: 12

                            Rectangle {
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: 38
                                Layout.preferredHeight: 38
                                radius: 19
                                color: win.avatarTint(pickCon.modelData.name)

                                Text {
                                    anchors.fill: parent
                                    horizontalAlignment: Text.AlignHCenter
                                    verticalAlignment: Text.AlignVCenter
                                    text: win.avatarInitials(pickCon.modelData.name, pickCon.modelData.number)
                                    font.family: Look.sansFont
                                    font.pixelSize: 13
                                    font.weight: Font.DemiBold
                                    color: "#ffffff"
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                Layout.alignment: Qt.AlignVCenter
                                spacing: 2

                                Text {
                                    Layout.fillWidth: true
                                    text: String(pickCon.modelData.name || "")
                                    font.family: Look.sansFont
                                    font.pixelSize: 14
                                    font.weight: Font.DemiBold
                                    color: Look.text
                                    elide: Text.ElideRight
                                }

                                Text {
                                    Layout.fillWidth: true
                                    text: String(pickCon.modelData.formatted || pickCon.modelData.number || "")
                                    font.family: Look.monoFont
                                    font.pixelSize: 12
                                    color: Look.sub
                                    elide: Text.ElideRight
                                }
                            }
                        }

                        MouseArea {
                            id: pickArea
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: win.openThread(pickCon.modelData.number)
                        }
                    }
                }

                Text {
                    visible: win.filteredComposeContacts.length === 0
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: win.composeInput.trim() !== ""
                        ? "Press Enter to message " + win.composeInput.trim()
                        : "Type any phone number above to start a thread."
                    font.family: Look.sansFont
                    font.pixelSize: 13
                    color: Look.sub
                    wrapMode: Text.WordWrap
                }
            }
        }
    }
}
