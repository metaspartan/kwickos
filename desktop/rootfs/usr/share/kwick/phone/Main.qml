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
    readonly property bool mobileFrame: !explicitSize && (Touch.tablet || Screen.desktopAvailableWidth <= 680)
    readonly property int kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    readonly property int homeInset: Touch.homeInset
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (visible && mobileFrame)
            showMaximized()
    }

    property string currentTab: "keypad"
    property string dialNumber: ""
    property var cellular: ({ available: false, enabled: false, modems: [] })
    readonly property var modem: (cellular.modems && cellular.modems.length > 0) ? cellular.modems[0] : null
    readonly property bool hasTech: !!modem && String(modem.tech || "") !== ""
    property var recentsList: []
    property var contactsList: []
    property string contactQuery: ""
    property bool addingContact: false
    property string newContactName: ""
    property string newContactNumber: ""
    property string statusToast: ""
    property bool statusToastBad: false
    property bool explicitSize: false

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
        { digit: "1", sub: "", sym: false },
        { digit: "2", sub: "ABC", sym: false },
        { digit: "3", sub: "DEF", sym: false },
        { digit: "4", sub: "GHI", sym: false },
        { digit: "5", sub: "JKL", sym: false },
        { digit: "6", sub: "MNO", sym: false },
        { digit: "7", sub: "PQRS", sym: false },
        { digit: "8", sub: "TUV", sym: false },
        { digit: "9", sub: "WXYZ", sym: false },
        { digit: "*", sub: "", sym: true },
        { digit: "0", sub: "+", sym: false },
        { digit: "#", sub: "", sym: true }
    ]

    readonly property var navItems: [
        { id: "keypad", label: "Keypad", icon: "keypad" },
        { id: "recents", label: "Recents", icon: "recents" },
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

    function openMessages(number) {
        const clean = String(number || "").trim()
        const args = clean !== "" ? ["sms:" + clean] : []
        if (!cell.launch("kwick-messages", args))
            showToast("Could not open Messages", true)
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

    function refreshContacts() {
        cell.run(["contacts"], function (data, code) {
            if (code === 0 && data && Array.isArray(data.contacts))
                win.contactsList = data.contacts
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
            openMessages(decodeURIComponent(p.slice(4)).trim())
            return
        }
        if (p.startsWith("tab:")) {
            const t = p.slice(4).toLowerCase()
            if (t === "keypad" || t === "recents" || t === "contacts")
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
        if (mobileFrame)
            showMaximized()
        else
            visible = true
        refreshAll()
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
                    Layout.alignment: Qt.AlignVCenter
                    text: {
                        if (win.currentTab === "keypad") return "Phone"
                        if (win.currentTab === "recents") return "Recents"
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
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: clearLbl.implicitWidth + 20
                    Layout.preferredHeight: 32
                    radius: 16
                    color: clearArea.pressed ? Look.pressed : Look.hover

                    Text {
                        id: clearLbl
                        anchors.fill: parent
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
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
                    Layout.alignment: Qt.AlignVCenter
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
                            text: {
                                if (!win.modem)
                                    return "No SIM / Modem"
                                return String(win.modem.carrier || "Cellular")
                            }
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
                        width: Math.min(parent.width - 32, 360)
                        height: Math.min(parent.height - 16, 660)
                        spacing: win.compact ? 10 : 14

                        Item { Layout.fillHeight: true; Layout.maximumHeight: 18 }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 6

                            Text {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 40
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
                                text: win.dialNumber !== "" ? win.formatNumber(win.dialNumber) : "Enter Number"
                                font.family: Look.sansFont
                                font.pixelSize: 31
                                minimumPixelSize: 18
                                fontSizeMode: Text.HorizontalFit
                                font.weight: win.dialNumber !== "" ? Font.Medium : Font.Normal
                                color: win.dialNumber !== "" ? Look.text : Look.faint
                                elide: Text.ElideLeft
                            }

                            Text {
                                Layout.fillWidth: true
                                Layout.preferredHeight: 20
                                horizontalAlignment: Text.AlignHCenter
                                verticalAlignment: Text.AlignVCenter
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
                                    readonly property int keySize: win.compact ? 72 : 76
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
                                        spacing: 1

                                        Text {
                                            Layout.alignment: Qt.AlignHCenter
                                            text: keyBtn.modelData.digit
                                            font.family: Look.sansFont
                                            font.pixelSize: keyBtn.modelData.sym ? 28 : 30
                                            font.weight: Font.Medium
                                            lineHeight: 0.95
                                            topPadding: keyBtn.modelData.digit === "*" ? 6 : 0
                                            color: Look.text
                                        }

                                        Text {
                                            Layout.alignment: Qt.AlignHCenter
                                            Layout.preferredHeight: 12
                                            visible: !keyBtn.modelData.sym
                                            text: keyBtn.modelData.sub
                                            horizontalAlignment: Text.AlignHCenter
                                            verticalAlignment: Text.AlignVCenter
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
                            spacing: win.compact ? 24 : 30

                            Rectangle {
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: 48
                                Layout.preferredHeight: 48
                                radius: 24
                                color: smsQuickArea.pressed ? Look.pressed : (smsQuickArea.containsMouse ? Look.dialKeyHover : Look.accentSoft)
                                border.width: 1
                                border.color: Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.22)
                                opacity: win.dialNumber !== "" ? 1.0 : 0.0
                                enabled: win.dialNumber !== ""
                                scale: smsQuickArea.pressed ? 0.92 : 1.0
                                Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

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
                                    hoverEnabled: true
                                    onClicked: win.openMessages(win.dialNumber)
                                }
                            }

                            Rectangle {
                                Layout.alignment: Qt.AlignVCenter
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

                            Rectangle {
                                Layout.alignment: Qt.AlignVCenter
                                Layout.preferredWidth: 48
                                Layout.preferredHeight: 48
                                radius: 24
                                color: bkspArea.pressed ? Look.dialKeyPressed : (bkspArea.containsMouse ? Look.dialKeyHover : Look.dialKey)
                                border.width: 1
                                border.color: Look.dialKeyStroke
                                opacity: win.dialNumber !== "" ? 1.0 : 0.0
                                enabled: win.dialNumber !== ""
                                scale: bkspArea.pressed ? 0.92 : 1.0
                                Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                                Glyph {
                                    anchors.centerIn: parent
                                    name: "backspace"
                                    size: 21
                                    stroke: 1.9
                                    color: Look.sub
                                }

                                MouseArea {
                                    id: bkspArea
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    onClicked: win.dialNumber = win.dialNumber.slice(0, -1)
                                    onPressAndHold: win.dialNumber = ""
                                }
                            }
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
                                                anchors.fill: parent
                                                horizontalAlignment: Text.AlignHCenter
                                                verticalAlignment: Text.AlignVCenter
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
                                    : (recCard.modelData.direction === "incoming" ? Look.goodSoft : Look.accentSoft)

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
                                    onClicked: win.openMessages(recCard.modelData.number)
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
                                selectionColor: Look.accentFill
                                font.family: Look.sansFont
                                font.pixelSize: 14
                                clip: true

                                Text {
                                    anchors.fill: parent
                                    verticalAlignment: Text.AlignVCenter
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
                                    selectionColor: Look.accentFill
                                    font.family: Look.sansFont
                                    font.pixelSize: 14
                                    clip: true

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: Text.AlignVCenter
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
                                    selectionColor: Look.accentFill
                                    font.family: Look.monoFont
                                    font.pixelSize: 14
                                    clip: true
                                    Keys.onReturnPressed: win.saveNewContact()

                                    Text {
                                        anchors.fill: parent
                                        verticalAlignment: Text.AlignVCenter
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
                                        anchors.fill: parent
                                        horizontalAlignment: Text.AlignHCenter
                                        verticalAlignment: Text.AlignVCenter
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
                                    color: saveAddArea.pressed ? Qt.darker(Look.accentFill, 1.15) : Look.accentFill

                                    Text {
                                        anchors.fill: parent
                                        horizontalAlignment: Text.AlignHCenter
                                        verticalAlignment: Text.AlignVCenter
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
                                        anchors.fill: parent
                                        horizontalAlignment: Text.AlignHCenter
                                        verticalAlignment: Text.AlignVCenter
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
                                        onClicked: win.openMessages(conCard.modelData.number)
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
                width: Math.min(parent.width, 440)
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
                            width: Math.min(parent.width - 12, 118)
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
