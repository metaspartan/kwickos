import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import QtCore
import org.kde.plasma.networkmanagement as PlasmaNM
import org.kde.plasma.plasma5support as P5Support
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

SubPage {
    id: page

    property string joinSsid: ""
    property string joinSecurity: "psk"
    property string joinError: ""
    property bool busy: false
    readonly property url vaultUrl: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/kwick-qs-wifi-secret"

    title: "Wi-Fi"
    switchable: true
    on: !!qs && !!qs.net && qs.net.wifiOn
    link: "More Wi-Fi settings"
    empty: on ? "No networks found" : "Wi-Fi is turned off"
    onToggled: value => {
        clearPrompt()
        if (qs && qs.net)
            qs.net.setWifi(value)
    }
    onLinkClicked: if (qs) qs.open("kwick-settings network")
    onVisibleChanged: {
        if (visible && on)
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
        var p = promptCard.parent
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

    Rectangle {
        visible: page.on && page.joinSsid === "" && page.joinError !== ""
        width: parent.width - 24
        x: 12
        height: visible ? errBannerText.implicitHeight + 16 : 0
        radius: 10
        color: Qt.rgba(1, 0.36, 0.36, 0.16)
        border.width: 1
        border.color: "#ff5c5c"

        FluentText {
            id: errBannerText
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.margins: 8
            text: page.joinError
            color: "#ff5c5c"
            wrapMode: Text.Wrap
        }
    }

    Rectangle {
        id: promptCard
        visible: page.on && page.joinSsid !== ""
        width: parent.width - 24
        x: 12
        height: visible ? promptCol.implicitHeight + 20 : 0
        radius: 12
        color: Fluent.card
        border.width: 1
        border.color: Fluent.divider

        ColumnLayout {
            id: promptCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 10
            spacing: 8

            FluentText {
                Layout.fillWidth: true
                text: "Connect to " + page.joinSsid
                font.weight: Font.DemiBold
                maximumLineCount: 1
                elide: Text.ElideRight
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 6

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

            FluentText {
                visible: page.joinError !== ""
                Layout.fillWidth: true
                text: page.joinError
                color: "#ff5c5c"
                wrapMode: Text.Wrap
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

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

    Repeater {
        model: page.on ? networks : null

        delegate: PageRow {
            required property var model
            readonly property bool connected: model.ConnectionState === PlasmaNM.Enums.Activated
            readonly property bool secured: model.SecurityType > PlasmaNM.Enums.NoneSecurity
            visible: model.Type === PlasmaNM.Enums.Wireless
            height: visible ? Touch.hit(52) : 0
            icon: "network-wireless-connected-" + (Math.round(model.Signal / 20) * 20 || "00") + "-symbolic"
            label: model.Name
            detail: connected ? (secured ? "Connected, secured" : "Connected")
                  : model.ConnectionState === PlasmaNM.Enums.Activating ? "Connecting…"
                  : secured ? "Secured" : "Open"
            active: connected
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
                        if (qs)
                            qs.open("kwick-settings network")
                    } else {
                        page.openPrompt(model.Name, kind, "")
                    }
                }
            }
        }
    }
}
