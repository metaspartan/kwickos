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
    title: "Phone"
    color: Look.window
    font.family: Look.sansFont

    readonly property bool wide: width >= 820
    readonly property bool compact: width < 420
    readonly property int kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    readonly property int homeInset: Touch.homeInset

    property string currentTab: "keypad"
    property string dialNumber: ""
    property var cellular: ({ available: false, enabled: false, modems: [] })
    readonly property var modem: (cellular.modems && cellular.modems.length > 0) ? cellular.modems[0] : null
    property var recentsList: []
    property var threadsList: []
    property var contactsList: []
    property string selectedThreadNumber: ""
    property string draftMessageText: ""
    property string contactQuery: ""
    property bool addingContact: false
    property string newContactName: ""
    property string newContactNumber: ""
    property string statusToast: ""
    property bool statusToastBad: false
    property bool explicitSize: false

    readonly property int totalUnread: {
        let sum = 0
        for (let i = 0; i < threadsList.length; i++)
            sum += Number(threadsList[i].unread || 0)
        return sum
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

    readonly property var filteredContacts: {
        const q = contactQuery.trim().toLowerCase()
        if (q === "")
            return contactsList
        return contactsList.filter(function (c) {
            return String(c.name || "").toLowerCase().indexOf(q) >= 0
                || String(c.number || "").toLowerCase().indexOf(q) >= 0
                || String(c.formatted || "").toLowerCase().indexOf(q) >= 0
        })
    }

    readonly property var dialKeys: [
        { digit: "1", letters: "" },
        { digit: "2", letters: "ABC" },
        { digit: "3", letters: "DEF" },
        { digit: "4", letters: "GHI" },
        { digit: "5", letters: "JKL" },
        { digit: "6", letters: "MNO" },
        { digit: "7", letters: "PQRS" },
        { digit: "8", letters: "TUV" },
        { digit: "9", letters: "WXYZ" },
        { digit: "*", letters: "" },
        { digit: "0", letters: "+" },
        { digit: "#", letters: "" }
    ]

    readonly property var navItems: [
        { id: "keypad", label: "Keypad", icon: "keypad" },
        { id: "recents", label: "Recents", icon: "recents" },
        { id: "messages", label: "Messages", icon: "messages" },
        { id: "contacts", label: "Contacts", icon: "contacts" }
    ]

    readonly property var avatarColors: [
        "#257cff", "#26c95c", "#ff9f0a", "#af52de", "#ff375f", "#30b0c7", "#5856d6"
    ]

    CellularBridge {
        id: cell
    }

    Timer {
        id: toastTimer
        interval: 3200
        onTriggered: win.statusToast = ""
    }

    Timer {
        id: dialConnectTimer
        interval: 900
        onTriggered: {
            if (callOverlay.active && callOverlay.callState === "dialing")
                callOverlay.callState = "active"
        }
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
            return Math.floor(diffSec / 60) + "m ago"
        if (diffSec < 86400)
            return Math.floor(diffSec / 3600) + "h ago"
        if (diffSec < 172800)
            return "Yesterday"
        const days = Math.floor(diffSec / 86400)
        if (days < 7)
            return days + "d ago"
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

    function formatDuration(sec) {
        const n = Number(sec || 0)
        if (n <= 0)
            return ""
        const m = Math.floor(n / 60)
        const s = n % 60
        if (m === 0)
            return s + "s"
        return m + "m " + s + "s"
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
        cell.run(["recents"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.recents))
                win.recentsList = data.recents
        })
        cell.run(["messages"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.threads)) {
                win.threadsList = data.threads
                if (win.wide && win.selectedThreadNumber === "" && data.threads.length > 0)
                    win.selectedThreadNumber = data.threads[0].number
            }
        })
        cell.run(["calls"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.calls) && data.calls.length > 0) {
                const c = data.calls[0]
                if (!callOverlay.active) {
                    callOverlay.callId = String(c.id || "")
                    callOverlay.callerNumber = String(c.formatted || c.number || "")
                    callOverlay.callerName = String(c.name || win.findContactName(c.number) || "")
                    callOverlay.callState = String(c.state || "active")
                    callOverlay.elapsedSeconds = Number(c.duration || 0)
                    callOverlay.active = true
                }
            }
        })
    }

    function placeCall(number, displayName) {
        const clean = String(number || "").trim()
        if (clean === "") {
            showToast("Enter a phone number first", true)
            return
        }
        const resolvedName = String(displayName || findContactName(clean) || "")
        callOverlay.callId = ""
        callOverlay.callerName = resolvedName
        callOverlay.callerNumber = formatNumber(clean) || clean
        callOverlay.callState = "dialing"
        callOverlay.elapsedSeconds = 0
        callOverlay.muted = false
        callOverlay.speakerOn = false
        callOverlay.onHold = false
        callOverlay.showKeypad = false
        callOverlay.dtmfLog = ""
        callOverlay.active = true
        dialConnectTimer.restart()

        cell.run(["call", "dial", clean], function (data, code) {
            if (code === 0 && data) {
                callOverlay.callId = String(data.id || "")
                win.refreshRecents()
            } else {
                win.showToast("Offline demo call (no modem detected)", false)
            }
        })
    }

    function endActiveCall() {
        dialConnectTimer.stop()
        const cid = callOverlay.callId
        callOverlay.active = false
        callOverlay.showKeypad = false
        callOverlay.dtmfLog = ""
        const args = cid !== "" ? ["hangup", cid] : ["hangup"]
        cell.run(args, function () {
            win.refreshRecents()
        })
    }

    function answerActiveCall() {
        const cid = callOverlay.callId
        callOverlay.callState = "active"
        if (cid !== "")
            cell.run(["answer", cid], null)
    }

    function sendDtmf(digit) {
        if (callOverlay.callId !== "")
            cell.run(["dtmf", callOverlay.callId, digit], null)
    }

    function refreshRecents() {
        cell.run(["recents"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.recents))
                win.recentsList = data.recents
        })
    }

    function refreshMessages() {
        cell.run(["messages"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.threads))
                win.threadsList = data.threads
        })
    }

    function refreshContacts() {
        cell.run(["contacts"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.contacts))
                win.contactsList = data.contacts
        })
    }

    function openThread(number) {
        const clean = String(number || "").trim()
        if (clean === "")
            return
        selectedThreadNumber = clean
        currentTab = "messages"
        cell.run(["messages-read", clean], function () {
            win.refreshMessages()
        })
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

    function saveNewContact() {
        const n = newContactName.trim()
        const num = newContactNumber.trim()
        if (n === "" || num === "") {
            showToast("Enter both a name and a phone number", true)
            return
        }
        cell.run(["contact-save", n, num], function (data, code) {
            if (code === 0) {
                win.newContactName = ""
                win.newContactNumber = ""
                win.addingContact = false
                win.refreshContacts()
                win.refreshRecents()
                win.refreshMessages()
                win.showToast("Contact saved", false)
            } else {
                win.showToast("Invalid phone number", true)
            }
        })
    }

    function deleteContact(cid) {
        cell.run(["contact-delete", cid], function () {
            win.refreshContacts()
        })
    }

    function deleteRecent(rid) {
        cell.run(["recents-delete", rid], function () {
            win.refreshRecents()
        })
    }

    function clearRecents() {
        cell.run(["recents-clear"], function () {
            win.refreshRecents()
        })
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
        if (p.startsWith("tel:")) {
            dialNumber = decodeURIComponent(p.slice(4)).trim()
            currentTab = "keypad"
            return
        }
        if (p.startsWith("call:")) {
            const num = decodeURIComponent(p.slice(5)).trim()
            dialNumber = num
            placeCall(num, "")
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
            else
                currentTab = "messages"
            return
        }
        if (p.startsWith("tab:")) {
            const t = p.slice(4).toLowerCase()
            if (t === "keypad" || t === "recents" || t === "messages" || t === "contacts")
                currentTab = t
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
                anchors.rightMargin: 16
                spacing: 10

                Text {
                    text: {
                        if (win.currentTab === "keypad") return "Phone"
                        if (win.currentTab === "recents") return "Recents"
                        if (win.currentTab === "messages") return "Messages"
                        return "Contacts"
                    }
                    font.family: Look.sansFont
                    font.pixelSize: 21
                    font.weight: Font.Bold
                    color: Look.text
                }

                Item { Layout.fillWidth: true }

                Rectangle {
                    visible: win.currentTab === "recents" && win.recentsList.length > 0
                    Layout.preferredWidth: clearLbl.implicitWidth + 20
                    Layout.preferredHeight: 32
                    radius: 16
                    color: clearArea.pressed ? Look.pressed : Look.hover

                    Text {
                        id: clearLbl
                        anchors.centerIn: parent
                        text: "Clear"
                        font.family: Look.sansFont
                        font.pixelSize: 13
                        font.weight: Font.Medium
                        color: Look.accent
                    }

                    MouseArea {
                        id: clearArea
                        anchors.fill: parent
                        onClicked: win.clearRecents()
                    }
                }

                Rectangle {
                    visible: win.currentTab === "contacts"
                    Layout.preferredWidth: 34
                    Layout.preferredHeight: 34
                    radius: 17
                    color: addBtnArea.pressed ? Look.pressed : Look.accentSoft

                    Glyph {
                        anchors.centerIn: parent
                        name: win.addingContact ? "close" : "plus"
                        size: 18
                        stroke: 2.2
                        color: Look.accent
                    }

                    MouseArea {
                        id: addBtnArea
                        anchors.fill: parent
                        onClicked: win.addingContact = !win.addingContact
                    }
                }

                Rectangle {
                    Layout.preferredWidth: statusPillRow.implicitWidth + 18
                    Layout.preferredHeight: 30
                    radius: 15
                    color: win.modem ? Look.accentSoft : Look.field
                    border.width: 1
                    border.color: win.modem ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.25) : Look.fieldStroke

                    RowLayout {
                        id: statusPillRow
                        anchors.centerIn: parent
                        spacing: 6

                        Row {
                            visible: !!win.modem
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
                            name: "sim"
                            size: 14
                            stroke: 1.8
                            color: Look.sub
                        }

                        Text {
                            text: {
                                if (!win.modem)
                                    return "No SIM / Modem"
                                const carrier = String(win.modem.carrier || "Cellular")
                                return carrier
                            }
                            font.family: Look.sansFont
                            font.pixelSize: 12
                            font.weight: Font.Medium
                            color: win.modem ? Look.text : Look.sub
                        }

                        Rectangle {
                            visible: !!win.modem && String(win.modem.tech || "") !== ""
                            Layout.preferredWidth: techTxt.implicitWidth + 10
                            Layout.preferredHeight: 18
                            radius: 9
                            color: Look.accent

                            Text {
                                id: techTxt
                                anchors.centerIn: parent
                                text: win.modem ? String(win.modem.tech || "") : ""
                                font.family: Look.sansFont
                                font.pixelSize: 10
                                font.weight: Font.Bold
                                color: "#ffffff"
                            }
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
                visible: win.currentTab === "keypad"
                spacing: 0

                Item {
                    Layout.fillWidth: true
                    Layout.fillHeight: true

                    ColumnLayout {
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 28, 360)
                        height: Math.min(parent.height - 16, 660)
                        spacing: win.compact ? 10 : 14

                        Item { Layout.fillHeight: true; Layout.maximumHeight: 16 }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 4

                                Item { Layout.preferredWidth: 36; Layout.preferredHeight: 40 }

                                Text {
                                    Layout.fillWidth: true
                                    horizontalAlignment: Text.AlignHCenter
                                    text: win.dialNumber !== "" ? win.formatNumber(win.dialNumber) : "Enter Number"
                                    font.family: Look.sansFont
                                    font.pixelSize: 30
                                    minimumPixelSize: 18
                                    fontSizeMode: Text.HorizontalFit
                                    font.weight: win.dialNumber !== "" ? Font.Medium : Font.Normal
                                    color: win.dialNumber !== "" ? Look.text : Look.faint
                                    elide: Text.ElideLeft
                                }

                                Rectangle {
                                    Layout.preferredWidth: 36
                                    Layout.preferredHeight: 40
                                    radius: 18
                                    color: bkspArea.pressed ? Look.pressed : "transparent"
                                    opacity: win.dialNumber !== "" ? 1.0 : 0.0
                                    enabled: win.dialNumber !== ""

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "backspace"
                                        size: 22
                                        stroke: 1.9
                                        color: Look.sub
                                    }

                                    MouseArea {
                                        id: bkspArea
                                        anchors.fill: parent
                                        onClicked: win.dialNumber = win.dialNumber.slice(0, -1)
                                        onPressAndHold: win.dialNumber = ""
                                    }
                                }
                            }

                            Text {
                                Layout.fillWidth: true
                                horizontalAlignment: Text.AlignHCenter
                                readonly property string matchName: win.findContactName(win.dialNumber)
                                text: matchName !== "" ? matchName : (win.dialNumber !== "" ? "Add to Contacts" : "")
                                font.family: Look.sansFont
                                font.pixelSize: 14
                                font.weight: Font.Medium
                                color: Look.accent
                                opacity: win.dialNumber !== "" ? 1.0 : 0.0

                                MouseArea {
                                    anchors.fill: parent
                                    enabled: win.dialNumber !== "" && parent.matchName === ""
                                    onClicked: {
                                        win.newContactNumber = win.dialNumber
                                        win.newContactName = ""
                                        win.addingContact = true
                                        win.currentTab = "contacts"
                                    }
                                }
                            }
                        }

                        Item { Layout.fillHeight: true; Layout.maximumHeight: 14 }

                        GridLayout {
                            Layout.alignment: Qt.AlignHCenter
                            columns: 3
                            columnSpacing: win.compact ? 18 : 24
                            rowSpacing: win.compact ? 12 : 16

                            Repeater {
                                model: win.dialKeys
                                delegate: Rectangle {
                                    id: keyBtn
                                    required property var modelData
                                    readonly property int keySize: win.compact ? 70 : 76
                                    Layout.preferredWidth: keySize
                                    Layout.preferredHeight: keySize
                                    radius: keySize / 2
                                    color: keyArea.pressed ? Look.dialKeyPressed : (keyArea.containsMouse ? Look.dialKeyHover : Look.dialKey)
                                    border.width: 1
                                    border.color: Look.dialKeyStroke
                                    scale: keyArea.pressed ? 0.92 : 1.0
                                    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                    ColumnLayout {
                                        anchors.centerIn: parent
                                        spacing: 0

                                        Text {
                                            Layout.alignment: Qt.AlignHCenter
                                            text: keyBtn.modelData.digit
                                            font.family: Look.sansFont
                                            font.pixelSize: keyBtn.modelData.digit === "*" || keyBtn.modelData.digit === "#" ? 26 : 30
                                            font.weight: Font.Medium
                                            color: Look.text
                                        }

                                        Text {
                                            Layout.alignment: Qt.AlignHCenter
                                            visible: keyBtn.modelData.letters !== ""
                                            text: keyBtn.modelData.letters
                                            font.family: Look.sansFont
                                            font.pixelSize: 10
                                            font.weight: Font.DemiBold
                                            font.letterSpacing: 1.2
                                            color: Look.sub
                                        }
                                    }

                                    MouseArea {
                                        id: keyArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        onClicked: {
                                            if (win.dialNumber.length < 24)
                                                win.dialNumber += keyBtn.modelData.digit
                                        }
                                        onPressAndHold: {
                                            if (keyBtn.modelData.digit === "0" && win.dialNumber.length < 24)
                                                win.dialNumber += "+"
                                        }
                                    }
                                }
                            }
                        }

                        Item { Layout.fillHeight: true; Layout.maximumHeight: 16 }

                        RowLayout {
                            Layout.alignment: Qt.AlignHCenter
                            spacing: 24

                            Rectangle {
                                Layout.preferredWidth: 48
                                Layout.preferredHeight: 48
                                radius: 24
                                color: smsQuickArea.pressed ? Look.pressed : Look.accentSoft
                                opacity: win.dialNumber !== "" ? 1.0 : 0.0
                                enabled: win.dialNumber !== ""

                                Glyph {
                                    anchors.centerIn: parent
                                    name: "messages"
                                    size: 20
                                    stroke: 2.0
                                    color: Look.accent
                                }

                                MouseArea {
                                    id: smsQuickArea
                                    anchors.fill: parent
                                    onClicked: win.openThread(win.dialNumber)
                                }
                            }

                            Rectangle {
                                Layout.preferredWidth: 74
                                Layout.preferredHeight: 74
                                radius: 37
                                color: callBtnArea.pressed ? Look.callGreenPressed : Look.callGreen
                                scale: callBtnArea.pressed ? 0.92 : 1.0
                                Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                Glyph {
                                    anchors.centerIn: parent
                                    name: "handset"
                                    size: 32
                                    filled: true
                                    color: "#ffffff"
                                }

                                MouseArea {
                                    id: callBtnArea
                                    anchors.fill: parent
                                    onClicked: {
                                        if (win.dialNumber !== "")
                                            win.placeCall(win.dialNumber, "")
                                        else if (win.recentsList.length > 0)
                                            win.dialNumber = String(win.recentsList[0].number || "")
                                    }
                                }
                            }

                            Item { Layout.preferredWidth: 48; Layout.preferredHeight: 48 }
                        }

                        Item { Layout.fillHeight: true; Layout.maximumHeight: 12 }
                    }
                }

                Rectangle {
                    visible: win.wide
                    Layout.preferredWidth: 1
                    Layout.fillHeight: true
                    color: Look.line
                }

                Item {
                    visible: win.wide
                    Layout.preferredWidth: Math.min(480, win.width * 0.44)
                    Layout.fillHeight: true

                    ColumnLayout {
                        anchors.fill: parent
                        anchors.margins: 24
                        spacing: 14

                        Text {
                            text: "Recent Calls"
                            font.family: Look.sansFont
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            color: Look.sub
                        }

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            radius: Look.cardRadius
                            color: Look.card
                            border.width: 1
                            border.color: Look.cardStroke
                            clip: true

                            ListView {
                                anchors.fill: parent
                                anchors.margins: 8
                                model: win.recentsList.slice(0, 6)
                                spacing: 4
                                clip: true

                                delegate: Rectangle {
                                    id: sideRecent
                                    required property var modelData
                                    width: ListView.view.width
                                    height: 58
                                    radius: 12
                                    color: sideRecArea.pressed ? Look.pressed : (sideRecArea.containsMouse ? Look.hover : "transparent")

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 12
                                        anchors.rightMargin: 12
                                        spacing: 12

                                        Rectangle {
                                            Layout.preferredWidth: 38
                                            Layout.preferredHeight: 38
                                            radius: 19
                                            color: win.avatarTint(sideRecent.modelData.name || sideRecent.modelData.number)

                                            Text {
                                                anchors.centerIn: parent
                                                text: win.avatarInitials(sideRecent.modelData.name, sideRecent.modelData.number)
                                                font.family: Look.sansFont
                                                font.pixelSize: 13
                                                font.weight: Font.DemiBold
                                                color: "#ffffff"
                                            }
                                        }

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 2

                                            Text {
                                                Layout.fillWidth: true
                                                text: sideRecent.modelData.name || sideRecent.modelData.formatted || sideRecent.modelData.number
                                                font.family: Look.sansFont
                                                font.pixelSize: 14
                                                font.weight: Font.DemiBold
                                                color: sideRecent.modelData.direction === "missed" ? Look.missedRed : Look.text
                                                elide: Text.ElideRight
                                            }

                                            Text {
                                                text: (sideRecent.modelData.direction === "missed" ? "Missed" : sideRecent.modelData.direction === "incoming" ? "Incoming" : "Outgoing")
                                                    + " · " + win.relativeTime(sideRecent.modelData.timestamp)
                                                font.family: Look.sansFont
                                                font.pixelSize: 12
                                                color: Look.sub
                                            }
                                        }

                                        Glyph {
                                            name: "handset"
                                            size: 18
                                            stroke: 1.9
                                            color: Look.callGreen
                                        }
                                    }

                                    MouseArea {
                                        id: sideRecArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        onClicked: win.placeCall(sideRecent.modelData.number, sideRecent.modelData.name)
                                    }
                                }
                            }

                            Text {
                                anchors.centerIn: parent
                                visible: win.recentsList.length === 0
                                text: "No recent calls yet"
                                font.family: Look.sansFont
                                font.pixelSize: 14
                                color: Look.faint
                            }
                        }

                        Text {
                            text: "Quick Contacts"
                            font.family: Look.sansFont
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            color: Look.sub
                        }

                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredHeight: 196
                            radius: Look.cardRadius
                            color: Look.card
                            border.width: 1
                            border.color: Look.cardStroke
                            clip: true

                            ListView {
                                anchors.fill: parent
                                anchors.margins: 8
                                model: win.contactsList.slice(0, 4)
                                spacing: 4
                                clip: true

                                delegate: Rectangle {
                                    id: sideContact
                                    required property var modelData
                                    width: ListView.view.width
                                    height: 44
                                    radius: 10
                                    color: sideConArea.pressed ? Look.pressed : (sideConArea.containsMouse ? Look.hover : "transparent")

                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 10
                                        anchors.rightMargin: 10
                                        spacing: 10

                                        Text {
                                            Layout.fillWidth: true
                                            text: sideContact.modelData.name
                                            font.family: Look.sansFont
                                            font.pixelSize: 14
                                            font.weight: Font.Medium
                                            color: Look.text
                                            elide: Text.ElideRight
                                        }

                                        Text {
                                            text: sideContact.modelData.formatted || sideContact.modelData.number
                                            font.family: Look.monoFont
                                            font.pixelSize: 12
                                            color: Look.sub
                                        }
                                    }

                                    MouseArea {
                                        id: sideConArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        onClicked: win.dialNumber = String(sideContact.modelData.number || "")
                                    }
                                }
                            }

                            Text {
                                anchors.centerIn: parent
                                visible: win.contactsList.length === 0
                                text: "No saved contacts"
                                font.family: Look.sansFont
                                font.pixelSize: 14
                                color: Look.faint
                            }
                        }
                    }
                }
            }

            Item {
                anchors.fill: parent
                visible: win.currentTab === "recents"

                ListView {
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: Math.min(parent.width - 28, 720)
                    topMargin: 14
                    bottomMargin: 14
                    spacing: 8
                    clip: true
                    model: win.recentsList

                    delegate: Rectangle {
                        id: recCard
                        required property var modelData
                        width: ListView.view.width
                        height: 68
                        radius: Look.cardRadius
                        color: recArea.pressed ? Look.pressed : Look.card
                        border.width: 1
                        border.color: Look.cardStroke

                        MouseArea {
                            id: recArea
                            anchors.fill: parent
                            onClicked: win.placeCall(recCard.modelData.number, recCard.modelData.name)
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 12
                            spacing: 12

                            Rectangle {
                                Layout.preferredWidth: 42
                                Layout.preferredHeight: 42
                                radius: 21
                                color: recCard.modelData.direction === "missed"
                                    ? Qt.rgba(1, 0.27, 0.23, 0.16)
                                    : Look.accentSoft

                                Glyph {
                                    anchors.centerIn: parent
                                    name: recCard.modelData.direction === "missed" ? "missed" : (recCard.modelData.direction === "incoming" ? "incoming" : "outgoing")
                                    size: 19
                                    stroke: 2.0
                                    color: recCard.modelData.direction === "missed" ? Look.missedRed : (recCard.modelData.direction === "incoming" ? Look.good : Look.accent)
                                }
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 2

                                Text {
                                    Layout.fillWidth: true
                                    text: recCard.modelData.name || recCard.modelData.formatted || recCard.modelData.number
                                    font.family: Look.sansFont
                                    font.pixelSize: 15
                                    font.weight: Font.DemiBold
                                    color: recCard.modelData.direction === "missed" ? Look.missedRed : Look.text
                                    elide: Text.ElideRight
                                }

                                Text {
                                    Layout.fillWidth: true
                                    readonly property string dirLabel: recCard.modelData.direction === "missed" ? "Missed" : (recCard.modelData.direction === "incoming" ? "Incoming" : "Outgoing")
                                    readonly property string durLabel: win.formatDuration(recCard.modelData.duration)
                                    text: dirLabel + (durLabel !== "" ? " · " + durLabel : "") + (recCard.modelData.name ? " · " + (recCard.modelData.formatted || recCard.modelData.number) : "")
                                    font.family: Look.sansFont
                                    font.pixelSize: 12
                                    color: Look.sub
                                    elide: Text.ElideRight
                                }
                            }

                            Text {
                                text: win.relativeTime(recCard.modelData.timestamp)
                                font.family: Look.sansFont
                                font.pixelSize: 12
                                color: Look.faint
                            }

                            Rectangle {
                                Layout.preferredWidth: 38
                                Layout.preferredHeight: 38
                                radius: 19
                                color: recSmsArea.pressed ? Look.pressed : Look.hover

                                Glyph {
                                    anchors.centerIn: parent
                                    name: "messages"
                                    size: 18
                                    stroke: 1.9
                                    color: Look.accent
                                }

                                MouseArea {
                                    id: recSmsArea
                                    anchors.fill: parent
                                    onClicked: win.openThread(recCard.modelData.number)
                                }
                            }

                            Rectangle {
                                Layout.preferredWidth: 36
                                Layout.preferredHeight: 36
                                radius: 18
                                color: recDelArea.pressed ? Look.pressed : "transparent"

                                Glyph {
                                    anchors.centerIn: parent
                                    name: "trash"
                                    size: 17
                                    stroke: 1.8
                                    color: Look.faint
                                }

                                MouseArea {
                                    id: recDelArea
                                    anchors.fill: parent
                                    onClicked: win.deleteRecent(recCard.modelData.id)
                                }
                            }
                        }
                    }
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    visible: win.recentsList.length === 0
                    spacing: 10

                    Glyph {
                        Layout.alignment: Qt.AlignHCenter
                        name: "recents"
                        size: 40
                        stroke: 1.5
                        color: Look.faint
                    }

                    Text {
                        Layout.alignment: Qt.AlignHCenter
                        text: "No Recent Calls"
                        font.family: Look.sansFont
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                        color: Look.text
                    }

                    Text {
                        Layout.alignment: Qt.AlignHCenter
                        text: "Calls you place or receive will appear here."
                        font.family: Look.sansFont
                        font.pixelSize: 13
                        color: Look.sub
                    }
                }
            }

            RowLayout {
                anchors.fill: parent
                visible: win.currentTab === "messages"
                spacing: 0

                Item {
                    visible: win.wide || win.selectedThreadNumber === ""
                    Layout.preferredWidth: win.wide ? Math.min(360, win.width * 0.34) : win.width
                    Layout.fillWidth: !win.wide
                    Layout.fillHeight: true

                    ListView {
                        anchors.fill: parent
                        anchors.margins: 12
                        spacing: 8
                        clip: true
                        model: win.threadsList

                        delegate: Rectangle {
                            id: threadCard
                            required property var modelData
                            readonly property bool isSelected: win.wide && win.numberKey(win.selectedThreadNumber) === win.numberKey(modelData.number)
                            width: ListView.view.width
                            height: 74
                            radius: Look.cardRadius
                            color: isSelected ? Look.accentSoft : (thArea.pressed ? Look.pressed : Look.card)
                            border.width: 1
                            border.color: isSelected ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.35) : Look.cardStroke

                            MouseArea {
                                id: thArea
                                anchors.fill: parent
                                onClicked: win.openThread(threadCard.modelData.number)
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 12
                                spacing: 12

                                Item {
                                    Layout.preferredWidth: 46
                                    Layout.preferredHeight: 46

                                    Rectangle {
                                        anchors.fill: parent
                                        radius: 23
                                        color: win.avatarTint(threadCard.modelData.name || threadCard.modelData.number)

                                        Text {
                                            anchors.centerIn: parent
                                            text: win.avatarInitials(threadCard.modelData.name, threadCard.modelData.number)
                                            font.family: Look.sansFont
                                            font.pixelSize: 15
                                            font.weight: Font.DemiBold
                                            color: "#ffffff"
                                        }
                                    }

                                    Rectangle {
                                        visible: Number(threadCard.modelData.unread || 0) > 0
                                        anchors.right: parent.right
                                        anchors.top: parent.top
                                        width: 12
                                        height: 12
                                        radius: 6
                                        color: Look.accent
                                        border.width: 2
                                        border.color: Look.card
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 3

                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: 8

                                        Text {
                                            Layout.fillWidth: true
                                            text: threadCard.modelData.name || threadCard.modelData.formatted || threadCard.modelData.number
                                            font.family: Look.sansFont
                                            font.pixelSize: 15
                                            font.weight: Number(threadCard.modelData.unread || 0) > 0 ? Font.Bold : Font.DemiBold
                                            color: Look.text
                                            elide: Text.ElideRight
                                        }

                                        Text {
                                            text: win.relativeTime(threadCard.modelData.lastTime)
                                            font.family: Look.sansFont
                                            font.pixelSize: 12
                                            color: Number(threadCard.modelData.unread || 0) > 0 ? Look.accent : Look.faint
                                        }
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: String(threadCard.modelData.lastText || "")
                                        font.family: Look.sansFont
                                        font.pixelSize: 13
                                        font.weight: Number(threadCard.modelData.unread || 0) > 0 ? Font.Medium : Font.Normal
                                        color: Number(threadCard.modelData.unread || 0) > 0 ? Look.text : Look.sub
                                        elide: Text.ElideRight
                                    }
                                }
                            }
                        }
                    }

                    ColumnLayout {
                        anchors.centerIn: parent
                        visible: win.threadsList.length === 0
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
                            text: "No Messages"
                            font.family: Look.sansFont
                            font.pixelSize: 17
                            font.weight: Font.DemiBold
                            color: Look.text
                        }

                        Text {
                            Layout.alignment: Qt.AlignHCenter
                            text: "Start a conversation from Contacts or Keypad."
                            font.family: Look.sansFont
                            font.pixelSize: 13
                            color: Look.sub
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
                            Layout.preferredHeight: 58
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
                                anchors.leftMargin: 10
                                anchors.rightMargin: 14
                                spacing: 10

                                Rectangle {
                                    visible: !win.wide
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
                                    Layout.preferredWidth: 36
                                    Layout.preferredHeight: 36
                                    radius: 18
                                    color: win.selectedThread ? win.avatarTint(win.selectedThread.name || win.selectedThread.number) : Look.accent

                                    Text {
                                        anchors.centerIn: parent
                                        text: win.selectedThread ? win.avatarInitials(win.selectedThread.name, win.selectedThread.number) : ""
                                        font.family: Look.sansFont
                                        font.pixelSize: 13
                                        font.weight: Font.DemiBold
                                        color: "#ffffff"
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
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
                                    Layout.preferredWidth: 40
                                    Layout.preferredHeight: 40
                                    radius: 20
                                    color: convoCallArea.pressed ? Look.callGreenPressed : Qt.rgba(0.15, 0.79, 0.36, 0.16)

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "handset"
                                        size: 19
                                        filled: true
                                        color: Look.callGreen
                                    }

                                    MouseArea {
                                        id: convoCallArea
                                        anchors.fill: parent
                                        onClicked: if (win.selectedThread) win.placeCall(win.selectedThread.number, win.selectedThread.name)
                                    }
                                }
                            }
                        }

                        ListView {
                            id: msgList
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            topMargin: 14
                            bottomMargin: 14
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
                            Layout.preferredHeight: 64
                            color: Look.surface

                            Rectangle {
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                height: 1
                                color: Look.line
                            }

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 14
                                anchors.rightMargin: 14
                                spacing: 10

                                Rectangle {
                                    Layout.fillWidth: true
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
                                    Layout.preferredWidth: 42
                                    Layout.preferredHeight: 42
                                    radius: 21
                                    readonly property bool canSend: win.draftMessageText.trim() !== ""
                                    color: canSend ? (sendArea.pressed ? Look.accent : Look.bubbleOut) : Look.field
                                    scale: sendArea.pressed && canSend ? 0.92 : 1.0
                                    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "send"
                                        size: 19
                                        stroke: 2.2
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

                    Text {
                        anchors.centerIn: parent
                        visible: !win.selectedThread && win.wide
                        text: "Select a conversation to view messages"
                        font.family: Look.sansFont
                        font.pixelSize: 15
                        color: Look.faint
                    }

                    SwipeBack {
                        id: convoSwipe
                        visible: !win.wide && win.selectedThreadNumber !== ""
                        span: convoPane.width
                        onTriggered: win.selectedThreadNumber = ""
                    }
                }
            }

            Item {
                anchors.fill: parent
                visible: win.currentTab === "contacts"

                ColumnLayout {
                    anchors.top: parent.top
                    anchors.bottom: parent.bottom
                    anchors.horizontalCenter: parent.horizontalCenter
                    width: Math.min(parent.width - 28, 720)
                    anchors.topMargin: 14
                    anchors.bottomMargin: 12
                    spacing: 12

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 44
                        radius: 22
                        color: Look.field
                        border.width: 1
                        border.color: searchInput.activeFocus ? Look.accent : Look.fieldStroke

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            spacing: 8

                            Glyph {
                                name: "search"
                                size: 17
                                stroke: 2.0
                                color: Look.faint
                            }

                            TextInput {
                                id: searchInput
                                Layout.fillWidth: true
                                Layout.fillHeight: true
                                verticalAlignment: TextInput.AlignVCenter
                                text: win.contactQuery
                                onTextEdited: win.contactQuery = text
                                color: Look.text
                                font.family: Look.sansFont
                                font.pixelSize: 14
                                clip: true

                                Text {
                                    anchors.fill: parent
                                    verticalAlignment: TextInput.AlignVCenter
                                    visible: searchInput.text === ""
                                    text: "Search contacts"
                                    font.family: Look.sansFont
                                    font.pixelSize: 14
                                    color: Look.faint
                                }
                            }

                            Rectangle {
                                visible: win.contactQuery !== ""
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
                                    onClicked: win.contactQuery = ""
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: win.addingContact
                        Layout.fillWidth: true
                        Layout.preferredHeight: addCol.implicitHeight + 28
                        radius: Look.cardRadius
                        color: Look.card
                        border.width: 1
                        border.color: Look.accent

                        ColumnLayout {
                            id: addCol
                            anchors.fill: parent
                            anchors.margins: 14
                            spacing: 10

                            Text {
                                text: "New Contact"
                                font.family: Look.sansFont
                                font.pixelSize: 15
                                font.weight: Font.DemiBold
                                color: Look.text
                            }

                            Rectangle {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 42
                                radius: 10
                                color: Look.field
                                border.width: 1
                                border.color: Look.fieldStroke

                                TextInput {
                                    id: addNameInput
                                    anchors.fill: parent
                                    anchors.leftMargin: 12
                                    anchors.rightMargin: 12
                                    verticalAlignment: TextInput.AlignVCenter
                                    text: win.newContactName
                                    onTextEdited: win.newContactName = text
                                    color: Look.text
                                    font.family: Look.sansFont
                                    font.pixelSize: 14
                                    clip: true

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: TextInput.AlignVCenter
                                        visible: addNameInput.text === ""
                                        text: "Full name"
                                        font.family: Look.sansFont
                                        font.pixelSize: 14
                                        color: Look.faint
                                    }
                                }
                            }

                            Rectangle {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 42
                                radius: 10
                                color: Look.field
                                border.width: 1
                                border.color: Look.fieldStroke

                                TextInput {
                                    id: addNumInput
                                    anchors.fill: parent
                                    anchors.leftMargin: 12
                                    anchors.rightMargin: 12
                                    verticalAlignment: TextInput.AlignVCenter
                                    text: win.newContactNumber
                                    onTextEdited: win.newContactNumber = text
                                    color: Look.text
                                    font.family: Look.monoFont
                                    font.pixelSize: 14
                                    clip: true
                                    Keys.onReturnPressed: win.saveNewContact()

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: TextInput.AlignVCenter
                                        visible: addNumInput.text === ""
                                        text: "Phone number (e.g. +1 555 019 2834)"
                                        font.family: Look.sansFont
                                        font.pixelSize: 14
                                        color: Look.faint
                                    }
                                }
                            }

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10

                                Item { Layout.fillWidth: true }

                                Rectangle {
                                    Layout.preferredWidth: 82
                                    Layout.preferredHeight: 36
                                    radius: 18
                                    color: cancelAddArea.pressed ? Look.pressed : Look.field

                                    Text {
                                        anchors.centerIn: parent
                                        text: "Cancel"
                                        font.family: Look.sansFont
                                        font.pixelSize: 13
                                        font.weight: Font.Medium
                                        color: Look.text
                                    }

                                    MouseArea {
                                        id: cancelAddArea
                                        anchors.fill: parent
                                        onClicked: win.addingContact = false
                                    }
                                }

                                Rectangle {
                                    Layout.preferredWidth: 82
                                    Layout.preferredHeight: 36
                                    radius: 18
                                    color: saveAddArea.pressed ? Look.callGreenPressed : Look.accent

                                    Text {
                                        anchors.centerIn: parent
                                        text: "Save"
                                        font.family: Look.sansFont
                                        font.pixelSize: 13
                                        font.weight: Font.DemiBold
                                        color: "#ffffff"
                                    }

                                    MouseArea {
                                        id: saveAddArea
                                        anchors.fill: parent
                                        onClicked: win.saveNewContact()
                                    }
                                }
                            }
                        }
                    }

                    ListView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        spacing: 8
                        clip: true
                        model: win.filteredContacts

                        delegate: Rectangle {
                            id: conCard
                            required property var modelData
                            width: ListView.view.width
                            height: 66
                            radius: Look.cardRadius
                            color: Look.card
                            border.width: 1
                            border.color: Look.cardStroke

                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 14
                                anchors.rightMargin: 12
                                spacing: 12

                                Rectangle {
                                    Layout.preferredWidth: 42
                                    Layout.preferredHeight: 42
                                    radius: 21
                                    color: win.avatarTint(conCard.modelData.name)

                                    Text {
                                        anchors.centerIn: parent
                                        text: win.avatarInitials(conCard.modelData.name, conCard.modelData.number)
                                        font.family: Look.sansFont
                                        font.pixelSize: 14
                                        font.weight: Font.DemiBold
                                        color: "#ffffff"
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 2

                                    Text {
                                        Layout.fillWidth: true
                                        text: String(conCard.modelData.name || "")
                                        font.family: Look.sansFont
                                        font.pixelSize: 15
                                        font.weight: Font.DemiBold
                                        color: Look.text
                                        elide: Text.ElideRight
                                    }

                                    Text {
                                        Layout.fillWidth: true
                                        text: String(conCard.modelData.formatted || conCard.modelData.number || "")
                                        font.family: Look.monoFont
                                        font.pixelSize: 12
                                        color: Look.sub
                                        elide: Text.ElideRight
                                    }
                                }

                                Rectangle {
                                    Layout.preferredWidth: 40
                                    Layout.preferredHeight: 40
                                    radius: 20
                                    color: conCallArea.pressed ? Look.callGreenPressed : Qt.rgba(0.15, 0.79, 0.36, 0.15)

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "handset"
                                        size: 18
                                        filled: true
                                        color: Look.callGreen
                                    }

                                    MouseArea {
                                        id: conCallArea
                                        anchors.fill: parent
                                        onClicked: win.placeCall(conCard.modelData.number, conCard.modelData.name)
                                    }
                                }

                                Rectangle {
                                    Layout.preferredWidth: 40
                                    Layout.preferredHeight: 40
                                    radius: 20
                                    color: conSmsArea.pressed ? Look.pressed : Look.accentSoft

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "messages"
                                        size: 18
                                        stroke: 1.9
                                        color: Look.accent
                                    }

                                    MouseArea {
                                        id: conSmsArea
                                        anchors.fill: parent
                                        onClicked: win.openThread(conCard.modelData.number)
                                    }
                                }

                                Rectangle {
                                    Layout.preferredWidth: 34
                                    Layout.preferredHeight: 34
                                    radius: 17
                                    color: conDelArea.pressed ? Look.pressed : "transparent"

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: "trash"
                                        size: 16
                                        stroke: 1.8
                                        color: Look.faint
                                    }

                                    MouseArea {
                                        id: conDelArea
                                        anchors.fill: parent
                                        onClicked: win.deleteContact(conCard.modelData.id)
                                    }
                                }
                            }
                        }
                    }
                }

                ColumnLayout {
                    anchors.centerIn: parent
                    visible: win.filteredContacts.length === 0 && !win.addingContact
                    spacing: 10

                    Glyph {
                        Layout.alignment: Qt.AlignHCenter
                        name: "contacts"
                        size: 40
                        stroke: 1.5
                        color: Look.faint
                    }

                    Text {
                        Layout.alignment: Qt.AlignHCenter
                        text: win.contactQuery !== "" ? "No Matching Contacts" : "No Contacts"
                        font.family: Look.sansFont
                        font.pixelSize: 17
                        font.weight: Font.DemiBold
                        color: Look.text
                    }

                    Text {
                        Layout.alignment: Qt.AlignHCenter
                        text: "Tap + to add someone to your contact book."
                        font.family: Look.sansFont
                        font.pixelSize: 13
                        color: Look.sub
                    }
                }
            }

            Rectangle {
                visible: win.statusToast !== ""
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: 16
                implicitWidth: toastLbl.implicitWidth + 28
                height: 36
                radius: 18
                color: win.statusToastBad ? Look.endRed : Look.surfaceAlt
                border.width: 1
                border.color: win.statusToastBad ? "transparent" : Look.cardStroke
                z: 20

                Text {
                    id: toastLbl
                    anchors.centerIn: parent
                    text: win.statusToast
                    font.family: Look.sansFont
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    color: win.statusToastBad ? "#ffffff" : Look.text
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 66 + win.homeInset
            color: Look.navBar
            z: 5

            Rectangle {
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                height: 1
                color: Look.navStroke
            }

            RowLayout {
                anchors.top: parent.top
                anchors.horizontalCenter: parent.horizontalCenter
                width: Math.min(parent.width, 520)
                height: 66
                spacing: 4

                Repeater {
                    model: win.navItems
                    delegate: Item {
                        id: navBtn
                        required property var modelData
                        readonly property bool active: win.currentTab === modelData.id
                        Layout.fillWidth: true
                        Layout.fillHeight: true

                        Rectangle {
                            anchors.centerIn: parent
                            width: Math.min(parent.width - 10, 108)
                            height: 50
                            radius: 16
                            color: navBtn.active ? Look.accentSoft : (navArea.pressed ? Look.pressed : "transparent")
                            scale: navArea.pressed ? 0.95 : 1.0
                            Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                            ColumnLayout {
                                anchors.centerIn: parent
                                spacing: 3

                                Item {
                                    Layout.alignment: Qt.AlignHCenter
                                    Layout.preferredWidth: 24
                                    Layout.preferredHeight: 22

                                    Glyph {
                                        anchors.centerIn: parent
                                        name: navBtn.modelData.icon
                                        size: 20
                                        stroke: navBtn.active ? 2.1 : 1.8
                                        color: navBtn.active ? Look.accent : Look.sub
                                    }

                                    Rectangle {
                                        visible: navBtn.modelData.id === "messages" && win.totalUnread > 0
                                        anchors.right: parent.right
                                        anchors.top: parent.top
                                        anchors.rightMargin: -4
                                        anchors.topMargin: -2
                                        width: 9
                                        height: 9
                                        radius: 4.5
                                        color: Look.accent
                                    }
                                }

                                Text {
                                    Layout.alignment: Qt.AlignHCenter
                                    text: navBtn.modelData.label
                                    font.family: Look.sansFont
                                    font.pixelSize: 11
                                    font.weight: navBtn.active ? Font.DemiBold : Font.Medium
                                    color: navBtn.active ? Look.accent : Look.sub
                                }
                            }

                            MouseArea {
                                id: navArea
                                anchors.fill: parent
                                onClicked: {
                                    win.currentTab = navBtn.modelData.id
                                    if (navBtn.modelData.id === "recents")
                                        win.refreshRecents()
                                    else if (navBtn.modelData.id === "messages")
                                        win.refreshMessages()
                                    else if (navBtn.modelData.id === "contacts")
                                        win.refreshContacts()
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    ActiveCallOverlay {
        id: callOverlay
        anchors.fill: parent
        onHangupRequested: win.endActiveCall()
        onAnswerRequested: win.answerActiveCall()
        onDtmfPressed: function (digit) { win.sendDtmf(digit) }
    }
}
