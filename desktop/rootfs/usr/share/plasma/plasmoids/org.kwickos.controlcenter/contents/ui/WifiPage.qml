import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import QtCore
import org.kde.plasma.components as PlasmaComponents3
import org.kde.plasma.networkmanagement as PlasmaNM
import org.kde.plasma.plasma5support as P5Support
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/menu"
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page

    property var net: null
    property string joinSsid: ""
    property string joinSecurity: "psk"
    property string joinError: ""
    property bool busy: false
    readonly property url vaultUrl: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/kwick-cc-wifi-secret"

    signal back()
    signal openSettings()

    spacing: 0
    onVisibleChanged: {
        if (visible && !!page.net && page.net.wifiOn)
            handler.requestScan()
        else if (!visible)
            clearPrompt()
    }

    function quote(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'"
    }

    function clearPrompt() {
        joinSsid = ""
        joinSecurity = "psk"
        joinError = ""
        passField.text = ""
        passField.echoMode = TextInput.Password
        if (!busy)
            forgetSecret()
    }

    function scrollToTop() {
        var p = page.parent
        while (p) {
            if (typeof p.contentY === "number") {
                p.contentY = 0
                return
            }
            p = p.parent
        }
    }

    function openPrompt(ssid, sec, err) {
        joinSsid = ssid
        joinSecurity = sec || "auto"
        joinError = err || ""
        passField.text = ""
        passField.echoMode = TextInput.Password
        scrollToTop()
        passField.forceActiveFocus()
    }

    function stash(secret) {
        var e = encodeURIComponent(secret)
        var h = ""
        for (var i = 0; i < e.length; i++) {
            if (e.charAt(i) === "%") {
                h += e.substr(i + 1, 2).toLowerCase()
                i += 2
            } else {
                h += ("0" + e.charCodeAt(i).toString(16)).slice(-2)
            }
        }
        vault.setValue("nonce", String(Date.now()))
        vault.setValue("secret", h)
        vault.sync()
        return decodeURIComponent(String(page.vaultUrl).replace(/^file:\/\//, ""))
    }

    function forgetSecret() {
        vault.setValue("secret", "")
        vault.sync()
    }

    function securityKind(sec) {
        if (sec === PlasmaNM.Enums.NoneSecurity)
            return "open"
        if (sec === PlasmaNM.Enums.StaticWep)
            return "wep"
        if (sec === PlasmaNM.Enums.SAE)
            return "auto"
        if (sec === PlasmaNM.Enums.OWE)
            return "owe"
        if (sec === PlasmaNM.Enums.DynamicWep || sec === PlasmaNM.Enums.WPAEap || sec === PlasmaNM.Enums.WPA2Eap || sec === PlasmaNM.Enums.Wpa3SuiteB192)
            return "eap"
        return "psk"
    }

    function runNet(cmd, keepPromptOnError, ssid, sec) {
        busy = true
        joinError = ""
        netExec.keepPrompt = !!keepPromptOnError
        netExec.targetSsid = ssid || ""
        netExec.targetSecurity = sec || "auto"
        netExec.seq += 1
        netExec.connectSource(cmd + " #" + netExec.seq)
    }

    function submitJoin() {
        if (busy || joinSsid === "")
            return
        var pw = passField.text
        if (joinSecurity === "wep") {
            if ([5, 10, 13, 26].indexOf(pw.length) < 0) {
                joinError = "Enter a valid WEP key (5, 10, 13, or 26 characters)"
                return
            }
        } else if (joinSecurity === "psk") {
            if ((pw.length < 8 || pw.length > 63) && !/^[0-9A-Fa-f]{64}$/.test(pw)) {
                joinError = "Password must be 8 to 63 characters, or 64 hex digits"
                return
            }
        } else if (pw.length === 0) {
            joinError = "Enter a Wi-Fi password"
            return
        }
        var sf = stash(pw)
        var secArg = (joinSecurity !== "" && joinSecurity !== "auto") ? (" --security " + joinSecurity) : ""
        runNet("kwick-network join --ssid " + quote(joinSsid) + secArg + " --secret-file " + quote(sf) + " 2>&1", true, joinSsid, joinSecurity)
    }

    Settings {
        id: vault
        location: page.vaultUrl
    }

    P5Support.DataSource {
        id: netExec
        property bool keepPrompt: false
        property int seq: 0
        property string targetSsid: ""
        property string targetSecurity: "auto"
        engine: "executable"
        onNewData: (source, data) => {
            disconnectSource(source)
            page.busy = false
            page.forgetSecret()
            var code = data["exit code"] || 0
            var out = ((data["stdout"] || "") + "\n" + (data["stderr"] || "")).trim()
            if (code === 0) {
                page.clearPrompt()
            } else {
                var lines = out.split("\n").map(l => l.trim()).filter(l => l.length > 0)
                var msg = lines.length > 0 ? lines[lines.length - 1].replace(/^kwick-network:\s*/, "") : "Could not connect to network"
                var low = out.toLowerCase()
                var needsSecret = low.indexOf("password is incorrect") >= 0 || low.indexOf("secrets") >= 0 || low.indexOf("wrong password") >= 0 || low.indexOf("refused the login") >= 0
                if (netExec.keepPrompt) {
                    page.joinError = msg
                    passField.forceActiveFocus()
                } else if (needsSecret && netExec.targetSsid !== "") {
                    page.openPrompt(netExec.targetSsid, netExec.targetSecurity, msg)
                } else {
                    page.joinError = msg
                }
            }
        }
    }

    PlasmaNM.Handler {
        id: handler
    }

    PlasmaNM.AppletProxyModel {
        id: networks
        sourceModel: PlasmaNM.NetworkModel {}
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 4
        Layout.rightMargin: 10
        Layout.bottomMargin: 4
        spacing: 6

        MouseArea {
            implicitWidth: Touch.hit(32)
            implicitHeight: Touch.hit(32)
            cursorShape: Qt.PointingHandCursor
            onClicked: page.back()

            Kirigami.Icon {
                anchors.centerIn: parent
                width: 16
                height: 16
                source: "go-previous-symbolic"
            }
        }

        PlasmaComponents3.Label {
            Layout.fillWidth: true
            text: "Wi-Fi"
            font.weight: Font.Bold
            maximumLineCount: 1
            elide: Text.ElideRight
        }

        MacSwitch {
            visible: !!page.net && page.net.wifiAvailable
            checked: !!page.net && page.net.wifiOn
            onToggled: on => {
                page.clearPrompt()
                page.net.setWifi(on)
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        Layout.bottomMargin: 5
        implicitHeight: 1
        color: Kirigami.Theme.textColor
        opacity: 0.12
    }

    Rectangle {
        visible: !!page.net && page.net.wifiOn && page.joinSsid === "" && page.joinError !== ""
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        Layout.bottomMargin: 6
        implicitHeight: errBannerLabel.implicitHeight + 14
        radius: 8
        color: Qt.rgba(Kirigami.Theme.negativeTextColor.r, Kirigami.Theme.negativeTextColor.g, Kirigami.Theme.negativeTextColor.b, 0.14)

        PlasmaComponents3.Label {
            id: errBannerLabel
            anchors.fill: parent
            anchors.margins: 7
            text: page.joinError
            color: Kirigami.Theme.negativeTextColor
            font: Kirigami.Theme.smallFont
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
        }
    }

    Rectangle {
        visible: !!page.net && page.net.wifiOn && page.joinSsid !== ""
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        Layout.bottomMargin: 6
        implicitHeight: promptCol.implicitHeight + 16
        radius: 10
        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.08)

        ColumnLayout {
            id: promptCol
            anchors.fill: parent
            anchors.margins: 8
            spacing: 6

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: "Connect to " + page.joinSsid
                font.weight: Font.DemiBold
                textFormat: Text.PlainText
                elide: Text.ElideRight
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 4

                QQC2.TextField {
                    id: passField
                    Layout.fillWidth: true
                    placeholderText: "Wi-Fi password"
                    echoMode: TextInput.Password
                    enabled: !page.busy
                    onAccepted: page.submitJoin()
                }

                QQC2.ToolButton {
                    text: passField.echoMode === TextInput.Password ? "Show" : "Hide"
                    enabled: !page.busy
                    onClicked: passField.echoMode = passField.echoMode === TextInput.Password ? TextInput.Normal : TextInput.Password
                }
            }

            PlasmaComponents3.Label {
                visible: page.joinError !== ""
                Layout.fillWidth: true
                text: page.joinError
                color: Kirigami.Theme.negativeTextColor
                font: Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                Item { Layout.fillWidth: true }

                QQC2.Button {
                    text: "Cancel"
                    enabled: !page.busy
                    onClicked: page.clearPrompt()
                }

                QQC2.Button {
                    text: page.busy ? "Connecting…" : "Connect"
                    highlighted: true
                    enabled: !page.busy && passField.text.length > 0
                    onClicked: page.submitJoin()
                }
            }
        }
    }

    PlasmaComponents3.Label {
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.topMargin: 2
        Layout.bottomMargin: 4
        visible: !!page.net && page.net.wifiAvailable && page.net.wifiOn
        text: "Networks"
        font: Kirigami.Theme.smallFont
        opacity: 0.55
    }

    Flickable {
        Layout.fillWidth: true
        Layout.preferredHeight: Math.min(netList.implicitHeight, 260)
        visible: !!page.net && page.net.wifiAvailable && page.net.wifiOn && netList.implicitHeight > 0
        contentWidth: width
        contentHeight: netList.implicitHeight
        interactive: contentHeight > height
        clip: true
        boundsBehavior: Flickable.StopAtBounds

        Column {
            id: netList
            width: parent.width
            spacing: 0

            Repeater {
                model: page.net && page.net.wifiOn ? networks : null
                delegate: MouseArea {
                    id: row

                    required property var model
                    readonly property bool connected: model.ConnectionState === PlasmaNM.Enums.Activated
                    readonly property bool secured: model.SecurityType > PlasmaNM.Enums.NoneSecurity
                    readonly property int sig: Math.round((model.Signal || 0) / 20) * 20

                    visible: model.Type === PlasmaNM.Enums.Wireless
                    width: netList.width
                    height: visible ? Touch.hit(Math.round(Kirigami.Units.gridUnit * 2.1)) : 0
                    hoverEnabled: true
                    onClicked: {
                        if (page.busy)
                            return
                        if (connected) {
                            page.clearPrompt()
                            handler.deactivateConnection(model.ConnectionPath, model.DevicePath)
                        } else if (model.Uuid) {
                            page.clearPrompt()
                            page.runNet("kwick-network up " + page.quote(model.Uuid) + " 2>&1", false, model.Name, page.securityKind(model.SecurityType))
                        } else {
                            var kind = page.securityKind(model.SecurityType)
                            if (kind === "open" || kind === "owe") {
                                page.clearPrompt()
                                page.runNet("kwick-network join --ssid " + page.quote(model.Name) + " --security " + kind + " 2>&1", false, model.Name, kind)
                            } else if (kind === "eap") {
                                page.clearPrompt()
                                page.openSettings()
                            } else {
                                page.openPrompt(model.Name, kind, "")
                            }
                        }
                    }

                    Rectangle {
                        anchors.fill: parent
                        radius: 6
                        color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.08)
                        visible: row.containsMouse
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 6
                        anchors.rightMargin: 10
                        spacing: 9

                        Glyph {
                            size: 26
                            on: row.connected
                            icon: "network-wireless-connected-" + (row.sig || "00") + "-symbolic"
                            fallback: "network-wireless-symbolic"
                            onClicked: row.clicked(null)
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            PlasmaComponents3.Label {
                                Layout.fillWidth: true
                                text: row.model.Name
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                            }
                            PlasmaComponents3.Label {
                                Layout.fillWidth: true
                                text: row.connected ? (row.secured ? "Connected · Secured" : "Connected")
                                    : row.model.ConnectionState === PlasmaNM.Enums.Activating ? "Connecting…"
                                    : row.secured ? "Secured" : "Open"
                                font: Kirigami.Theme.smallFont
                                opacity: 0.6
                                textFormat: Text.PlainText
                            }
                        }
                    }
                }
            }
        }
    }

    PlasmaComponents3.Label {
        Layout.fillWidth: true
        Layout.margins: 10
        visible: !page.net || !page.net.wifiAvailable || !page.net.wifiOn || netList.implicitHeight === 0
        text: !page.net || !page.net.wifiAvailable ? "No Wi-Fi Adapter" : !page.net.wifiOn ? "Wi-Fi Is Off" : "No Networks Found"
        opacity: 0.55
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        Layout.topMargin: 5
        Layout.bottomMargin: 5
        implicitHeight: 1
        color: Kirigami.Theme.textColor
        opacity: 0.12
    }

    MenuRow {
        text: "Wi-Fi Settings…"
        onClicked: page.openSettings()
    }
}
