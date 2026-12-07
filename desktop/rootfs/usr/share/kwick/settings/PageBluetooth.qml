import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    property bool loaded: false
    property bool loading: false
    property bool again: false
    property var busy: ({})
    property var errors: ({})
    property string note: ""
    property double watchStarted: 0
    property var pairing: null
    property string scanSrc: ""
    readonly property string tag: "kwickset" + Math.floor(Math.random() * 1e9)

    readonly property bool mac: Sys.layout === "macos"
    readonly property bool windows: Sys.layout === "windows"
    readonly property bool powered: st.powered === true
    readonly property var devices: st.devices || []
    readonly property var nearby: st.nearby || []
    readonly property color idleTile: Theme.light ? "#a1a1a6" : "#5a5a60"
    readonly property var glyphs: ({ headphones: "headphones", speaker: "speaker", keyboard: "keyboard", mouse: "mouse", tablet: "tablet", gamepad: "gamepad", phone: "phone", computer: "computer", display: "display", camera: "camera", printer: "printer", network: "globe", watch: "watch", bluetooth: "bluetooth" })

    function quote(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'"
    }

    function lastLine(out) {
        var lines = String(out).split("\n").filter(function (l) { return l.trim() !== "" })
        return lines.length ? lines[lines.length - 1].replace(/^kwick-bluetooth: /, "") : ""
    }

    function patch(map, key, value) {
        var next = Object.assign({}, map)
        if (value === undefined)
            delete next[key]
        else
            next[key] = value
        return next
    }

    function load() {
        if (page.loading) {
            page.again = true
            return
        }
        page.loading = true
        ex.run("kwick-bluetooth state 2>/dev/null", function (out) {
            page.loading = false
            try {
                page.st = JSON.parse(out)
            } catch (e) {
                page.st = { service: false, available: false, reason: "Bluetooth tools are not installed", devices: [], nearby: [] }
            }
            page.loaded = true
            if (!nameField.input.activeFocus)
                nameField.text = page.st.name || ""
            page.syncScan()
            if (page.again) {
                page.again = false
                page.load()
            }
        })
    }

    function arm() {
        page.watchStarted = Date.now()
        ex.run("kwick-bluetooth watch --timeout 120 2>/dev/null", function (out, code) {
            page.load()
            if (code !== 0 && Date.now() - page.watchStarted < 2000)
                rearm.start()
            else
                page.arm()
        })
    }

    function syncScan() {
        var want = page.powered && Qt.application.state === Qt.ApplicationActive
        if (want && page.scanSrc === "") {
            page.scanSrc = ex.run("kwick-bluetooth scan --seconds 120 --tag " + page.tag + " >/dev/null 2>&1", function () {
                page.scanSrc = ""
                rescan.start()
            })
        } else if (!want && page.scanSrc !== "") {
            ex.stop(page.scanSrc)
            page.scanSrc = ""
            Sys.run("pkill -f 'scan --seconds 120 --tag " + page.tag + "'")
        }
    }

    function act(addr, state, cmd) {
        page.busy = page.patch(page.busy, addr, state)
        page.errors = page.patch(page.errors, addr, undefined)
        ex.run(cmd + " 2>&1", function (out, code) {
            page.busy = page.patch(page.busy, addr, undefined)
            if (code !== 0)
                page.errors = page.patch(page.errors, addr, page.lastLine(out) || "Something went wrong")
            page.load()
        })
    }

    function setPower(on) {
        var s = Object.assign({}, page.st)
        s.powered = on
        page.st = s
        page.act("adapter", on ? "on" : "off", "kwick-bluetooth power " + (on ? "on" : "off"))
    }

    function setDiscoverable(on) {
        var s = Object.assign({}, page.st)
        s.discoverable = on
        page.st = s
        page.act("adapter", "discoverable", "kwick-bluetooth discoverable " + (on ? "on" : "off"))
    }

    function pair(d) {
        page.pairing = { address: d.address, name: d.name, kind: d.kind, since: Math.floor(Date.now() / 1000) - 1 }
        page.busy = page.patch(page.busy, d.address, "pairing")
        page.errors = page.patch(page.errors, d.address, undefined)
        ex.run("kwick-bluetooth pair " + d.address + " 2>&1", function (out, code) {
            page.busy = page.patch(page.busy, d.address, undefined)
            if (code !== 0)
                page.errors = page.patch(page.errors, d.address, page.pairError(out))
            if (page.pairing && page.pairing.address === d.address)
                page.pairing = null
            pairPanel.close()
            page.load()
        })
        promptLater.restart()
    }

    function nextPrompt() {
        var p = page.pairing
        if (!p)
            return
        ex.run("kwick-bluetooth prompt " + p.address + " --timeout 100 --since " + p.since + " 2>/dev/null", function (out) {
            if (!page.pairing || page.pairing.address !== p.address)
                return
            var m = null
            try { m = JSON.parse(out.trim()) } catch (e) { m = null }
            if (!m || m.done)
                return
            if (m.type === "none") {
                page.nextPrompt()
                return
            }
            if (m.type === "cancelled") {
                pairPanel.close()
                page.nextPrompt()
                return
            }
            pairPanel.show(m)
            if (!m.needs)
                page.nextPrompt()
        })
    }

    function reply(value) {
        var p = page.pairing
        if (!p)
            return
        ex.run("kwick-bluetooth reply " + p.address + " " + value + " 2>&1", function () {
            if (value !== "no" && value !== "cancel")
                page.nextPrompt()
        })
    }

    function cancelPair() {
        var p = page.pairing
        if (!p)
            return
        ex.run("kwick-bluetooth cancel " + p.address + " 2>&1")
    }

    function pairError(out) {
        var l = page.lastLine(out)
        try {
            var m = JSON.parse(l)
            return m.error || "Pairing failed"
        } catch (e) {
            return l || "Pairing failed"
        }
    }

    function batteryText(d) {
        return d.battery >= 0 ? d.battery + "%" : ""
    }

    function devSub(d) {
        var b = page.busy[d.address]
        if (b === "connecting") return "Connecting…"
        if (b === "disconnecting") return "Disconnecting…"
        if (b === "removing") return "Removing…"
        if (b === "pairing") return "Pairing…"
        var e = page.errors[d.address]
        if (e) return e
        return d.connected ? "Connected" : "Not Connected"
    }

    Exec { id: ex }

    Component.onCompleted: {
        load()
        arm()
    }

    Component.onDestruction: {
        if (page.scanSrc !== "")
            Sys.run("pkill -f 'scan --seconds 120 --tag " + page.tag + "'")
        if (page.pairing)
            Sys.run("kwick-bluetooth cancel " + page.pairing.address)
    }

    Connections {
        target: Qt.application
        function onStateChanged() { page.syncScan() }
    }

    Timer { id: rearm; interval: 15000; onTriggered: page.arm() }
    Timer { id: rescan; interval: 1500; onTriggered: page.syncScan() }
    Timer { id: promptLater; interval: 300; onTriggered: page.nextPrompt() }

    component BatteryGlyph: Item {
        id: bg
        property int level: 0
        implicitWidth: 22
        implicitHeight: 11
        Rectangle {
            width: 19
            height: 11
            radius: 3
            color: "transparent"
            border.width: 1
            border.color: Theme.sub
            Rectangle {
                x: 2
                y: 2
                height: parent.height - 4
                width: Math.max(1.5, (parent.width - 4) * Math.max(0, Math.min(100, bg.level)) / 100)
                radius: 1.5
                color: bg.level <= 15 ? Theme.bad : Theme.text
            }
        }
        Rectangle { x: 20; y: 3.5; width: 2; height: 4; radius: 1; color: Theme.sub }
    }

    component DeviceRow: Item {
        id: dr
        property var dev: ({})
        property bool paired: true
        property bool last: false
        readonly property string state: page.busy[dev.address] || ""
        readonly property string error: page.errors[dev.address] || ""
        readonly property bool stacked: width > 0 && width < 500 && slot.implicitWidth > width * 0.36
        Layout.fillWidth: true
        implicitHeight: Math.max(Touch.hit(stacked ? 78 : 52) + Touch.gap, drGrid.implicitHeight + 20)
        GridLayout {
            id: drGrid
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 14
            anchors.rightMargin: 16
            anchors.verticalCenter: parent.verticalCenter
            columns: dr.stacked ? 1 : 2
            columnSpacing: 12
            rowSpacing: 8
            RowLayout {
                Layout.fillWidth: true
                spacing: 14
                Tile {
                    id: tile
                    Layout.preferredWidth: 32
                    Layout.preferredHeight: 32
                    Layout.alignment: Qt.AlignVCenter
                    round: true
                    glyph: page.glyphs[dr.dev.kind] || "bluetooth"
                    glyphScale: 0.66
                    color: dr.dev.connected ? "#0a84ff" : page.idleTile
                    SequentialAnimation on opacity {
                        running: dr.visible && dr.state !== "" && Qt.application.state === Qt.ApplicationActive
                        loops: Animation.Infinite
                        alwaysRunToEnd: true
                        NumberAnimation { to: 0.45; duration: 600; easing.type: Easing.InOutSine }
                        NumberAnimation { to: 1; duration: 600; easing.type: Easing.InOutSine }
                    }
                }
                ColumnLayout {
                    id: texts
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    spacing: 2
                    Text { Layout.fillWidth: true; text: dr.dev.name; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; elide: Text.ElideRight }
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Text {
                            Layout.fillWidth: !battery.visible
                            text: dr.paired ? page.devSub(dr.dev) : dr.error !== "" ? dr.error : dr.state === "pairing" ? "Pairing…" : dr.dev.kind_label
                            color: dr.error !== "" ? Theme.bad : Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 12
                            elide: Text.ElideRight
                            wrapMode: dr.error !== "" ? Text.WordWrap : Text.NoWrap
                        }
                        RowLayout {
                            id: battery
                            visible: dr.paired && dr.dev.connected && dr.dev.battery >= 0 && dr.state === "" && dr.error === ""
                            spacing: 4
                            Text { text: "·"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                            BatteryGlyph { level: dr.dev.battery }
                            Text { text: page.batteryText(dr.dev); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                        }
                        Item { Layout.fillWidth: battery.visible }
                    }
                }
            }
            RowLayout {
                id: slot
                Layout.alignment: dr.stacked ? Qt.AlignLeft : (Qt.AlignRight | Qt.AlignVCenter)
                Layout.leftMargin: dr.stacked ? 46 : 0
                spacing: 8
                Spinner { visible: dr.state !== ""; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
                Btn {
                    visible: dr.paired
                    enabled: dr.state === "" && page.powered
                    text: dr.dev.connected ? "Disconnect" : "Connect"
                    onClicked: page.act(dr.dev.address, dr.dev.connected ? "disconnecting" : "connecting", "kwick-bluetooth " + (dr.dev.connected ? "disconnect " : "connect ") + dr.dev.address)
                }
                Btn {
                    visible: dr.paired
                    text: page.mac ? "Details…" : "Options…"
                    onClicked: details.openFor(dr.dev.address)
                }
                Btn {
                    visible: !dr.paired
                    enabled: dr.state === "" && page.pairing === null
                    text: page.windows ? "Pair" : "Connect"
                    primary: false
                    onClicked: page.pair(dr.dev)
                }
            }
        }
        Rectangle {
            visible: !dr.last
            height: 1
            color: Theme.line
            anchors.left: parent.left
            anchors.leftMargin: 60
            anchors.right: parent.right
            anchors.bottom: parent.bottom
        }
    }

    Card {
        visible: page.loaded && page.st.available !== true
        Item {
            Layout.fillWidth: true
            implicitHeight: emptyCol.implicitHeight + 56
            ColumnLayout {
                id: emptyCol
                anchors.centerIn: parent
                width: Math.min(parent.width - 48, 420)
                spacing: 6
                Image {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.bottomMargin: 6
                    source: "icons/obj-bluetooth.svg"
                    sourceSize.width: 112
                    sourceSize.height: 112
                    Layout.preferredWidth: 56
                    Layout.preferredHeight: 56
                    opacity: 0.6
                }
                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: page.st.service === false ? "Bluetooth Is Not Available" : "No Bluetooth Adapter"
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                }
                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: page.st.hard_blocked ? "Bluetooth is switched off by a hardware switch or airplane mode key." : page.st.service === false ? (page.st.reason || "The Bluetooth service is not running") + ". Plug in a Bluetooth adapter or start the bluetooth service, and this page updates by itself." : "This computer has no Bluetooth hardware. Plug in a USB Bluetooth adapter and it appears here."
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    lineHeight: 1.15
                }
            }
        }
    }

    Card {
        visible: page.st.available === true
        Item {
            Layout.fillWidth: true
            implicitHeight: Math.max(Touch.hit(56), head.implicitHeight + 22)
            Tile {
                id: btTile
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                width: 32
                height: 32
                glyph: "bluetooth"
                color: page.powered ? "#0a84ff" : page.idleTile
            }
            ColumnLayout {
                id: head
                anchors.left: btTile.right
                anchors.leftMargin: 14
                anchors.right: powerRow.left
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 2
                Text { text: "Bluetooth"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.DemiBold }
                Text {
                    Layout.fillWidth: true
                    text: page.errors.adapter ? page.errors.adapter : page.st.hard_blocked ? "Turned off by a hardware switch or airplane mode" : page.powered ? (page.st.discoverable ? "Discoverable as “" + page.st.name + "”" : "On · Not discoverable") : "Off"
                    color: page.errors.adapter ? Theme.bad : Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                }
            }
            RowLayout {
                id: powerRow
                anchors.right: parent.right
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                Spinner { visible: page.busy.adapter === "on" || page.busy.adapter === "off"; Layout.preferredWidth: 14; Layout.preferredHeight: 14 }
                Toggle {
                    checked: page.powered
                    enabled: !page.st.hard_blocked && page.busy.adapter === undefined
                    onToggled: v => page.setPower(v)
                }
            }
            Rectangle { visible: page.powered; height: 1; color: Theme.line; anchors.left: parent.left; anchors.leftMargin: 60; anchors.right: parent.right; anchors.bottom: parent.bottom }
        }
        Cell {
            visible: page.powered
            title: page.windows ? "Allow Bluetooth devices to find this PC" : "Discoverable"
            subtitle: "Nearby phones and computers can see this computer and ask to pair"
            Toggle {
                checked: page.st.discoverable === true
                enabled: page.busy.adapter === undefined
                onToggled: v => page.setDiscoverable(v)
            }
        }
        Cell {
            visible: page.powered
            title: "Name"
            subtitle: "How this computer appears to other devices"
            last: true
            Field {
                id: nameField
                Layout.fillWidth: page.width < 460
                Layout.preferredWidth: page.width < 460 ? Math.max(160, page.width - 64) : 220
                maximumLength: 64
                onAccepted: input.focus = false
                onEditingFinished: if (text.trim() !== "" && text.trim() !== page.st.name) page.act("adapter", "name", "kwick-bluetooth name " + page.quote(text.trim()))
            }
        }
    }

    SectionTitle { visible: page.st.available === true; text: "MY DEVICES" }
    Card {
        visible: page.st.available === true
        Text {
            visible: page.devices.length === 0
            Layout.fillWidth: true
            Layout.margins: 16
            text: "No devices yet. Put a device in pairing mode and it shows up under Nearby Devices."
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 13
            wrapMode: Text.WordWrap
        }
        Repeater {
            model: page.devices
            delegate: DeviceRow {
                required property var modelData
                required property int index
                dev: modelData
                last: index === page.devices.length - 1
            }
        }
    }

    RowLayout {
        visible: page.st.available === true && page.powered
        Layout.fillWidth: true
        Layout.topMargin: 6
        Layout.leftMargin: 4
        spacing: 8
        Text { text: "NEARBY DEVICES"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; font.weight: Font.DemiBold }
        Spinner { visible: page.st.discovering === true; Layout.preferredWidth: 12; Layout.preferredHeight: 12 }
    }
    Card {
        visible: page.st.available === true && page.powered
        Text {
            visible: page.nearby.length === 0
            Layout.fillWidth: true
            Layout.margins: 16
            text: page.st.discovering ? "Looking for devices… Make sure the device is on and in pairing mode." : "No devices found nearby"
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 13
            wrapMode: Text.WordWrap
        }
        Repeater {
            model: page.nearby
            delegate: DeviceRow {
                required property var modelData
                required property int index
                dev: modelData
                paired: false
                last: index === page.nearby.length - 1
            }
        }
    }

    SectionTitle { text: "FILE TRANSFER" }
    Card {
        Item {
            Layout.fillWidth: true
            implicitHeight: Math.max(Touch.hit(52) + Touch.gap, sn.implicitHeight + 20)
            Rectangle { anchors.fill: parent; anchors.margins: 1; radius: 11; visible: snArea.containsMouse; color: Theme.hover }
            Image {
                id: snIcon
                x: 14
                anchors.verticalCenter: parent.verticalCenter
                width: 32
                height: 32
                source: "icons/obj-nearby.svg"
                sourceSize.width: 64
                sourceSize.height: 64
            }
            ColumnLayout {
                id: sn
                anchors.left: snIcon.right
                anchors.leftMargin: 14
                anchors.right: chev.left
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                spacing: 2
                Text { text: "Send Nearby"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
                Text { Layout.fillWidth: true; text: "Send files to phones and computers around you, faster than Bluetooth"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
            }
            Text { id: chev; anchors.right: parent.right; anchors.rightMargin: 18; anchors.verticalCenter: parent.verticalCenter; text: "›"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 20 }
            MouseArea { id: snArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: win.openPage("Send Nearby") }
        }
    }

    Item { Layout.preferredHeight: 4 }

    Sheet {
        id: forgetSheet
        property var dev: ({})
        title: "Forget “" + (dev.name || "") + "”?"
        body: "It disconnects and needs to pair again before it can connect."
        confirmText: "Forget Device"
        danger: true
        icon: ""
        onConfirmed: {
            details.forgetting = true
            details.close()
            page.act(dev.address, "removing", "kwick-bluetooth remove " + dev.address)
        }
    }

    Panel {
        id: details
        property string address: ""
        property bool forgetting: false
        readonly property var dev: {
            for (var i = 0; i < page.devices.length; i++)
                if (page.devices[i].address === details.address) return page.devices[i]
            return null
        }
        panelWidth: 480
        title: dev ? dev.name : ""
        subtitle: dev ? dev.kind_label + " · " + (dev.connected ? "Connected" : "Not Connected") : ""
        glyph: dev ? page.glyphs[dev.kind] || "bluetooth" : "bluetooth"
        glyphColor: dev && dev.connected ? "#0a84ff" : page.idleTile

        function openFor(a) {
            forgetting = false
            address = a
            renameField.text = dev ? dev.name : ""
            open()
        }

        function commitName() {
            if (forgetting || !dev) return
            var n = renameField.text.trim()
            if (n !== dev.name)
                page.act(dev.address, "", "kwick-bluetooth rename " + dev.address + " " + page.quote(n))
        }

        onClosed: commitName()

        leading: [
            Btn { text: "Forget This Device…"; danger: true; onClicked: { forgetSheet.dev = details.dev; forgetSheet.open() } },
            Btn { visible: details.dev !== null && details.dev.files; text: "Send Files…"; onClicked: { details.close(); win.openPage("Send Nearby") } }
        ]
        buttons: [Btn { text: "Done"; primary: true; onClicked: details.close() }]

        GridLayout {
            Layout.fillWidth: true
            columns: details.width < 440 ? 1 : 2
            columnSpacing: 12
            rowSpacing: 4
            Text { Layout.preferredWidth: details.width < 440 ? -1 : 140; Layout.fillWidth: details.width < 440; text: "Name"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; horizontalAlignment: details.width < 440 ? Text.AlignLeft : Text.AlignRight }
            Field { id: renameField; maximumLength: 64; placeholder: details.dev ? details.dev.system_name : ""; onAccepted: details.close() }
        }
        GridLayout {
            visible: details.dev !== null && details.dev.profiles.length > 1
            Layout.fillWidth: true
            columns: details.width < 440 ? 1 : 2
            columnSpacing: 12
            rowSpacing: 4
            Text { Layout.preferredWidth: details.width < 440 ? -1 : 140; Layout.fillWidth: details.width < 440; text: "Audio"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; horizontalAlignment: details.width < 440 ? Text.AlignLeft : Text.AlignRight }
            Pick {
                menuWidth: 340
                current: details.dev ? details.dev.profile : ""
                options: details.dev ? details.dev.profiles.map(function (p) { return { id: p.name, label: p.label } }) : []
                onPicked: id => page.act(details.dev.address, "", "kwick-bluetooth profile " + details.dev.address + " " + page.quote(id))
            }
        }
        Text {
            visible: details.dev !== null && details.dev.profiles.length > 1
            Layout.fillWidth: true
            Layout.leftMargin: details.width < 440 ? 0 : 152
            text: "High Quality is best for music and video. Headset turns the microphone on for calls, with lower sound quality."
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        RowLayout {
            visible: details.dev !== null
            Layout.fillWidth: true
            spacing: 12
            Item { visible: details.width >= 440; Layout.preferredWidth: 140 }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Text { text: "Connect automatically"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13 }
                Text { Layout.fillWidth: true; text: "Let this device reconnect without asking"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
            }
            Toggle {
                checked: details.dev !== null && details.dev.trusted
                onToggled: v => page.act(details.dev.address, "", "kwick-bluetooth trust " + details.dev.address + " " + (v ? "on" : "off"))
            }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }
        InfoRow { label: "Battery"; value: details.dev && details.dev.battery >= 0 ? details.dev.battery + "%" : "" }
        InfoRow { label: "Type"; value: details.dev ? details.dev.kind_label + (details.dev.audio ? " · Audio" : "") + (details.dev.input ? " · Input" : "") : "" }
        InfoRow { label: "Address"; value: details.dev ? details.dev.address : ""; mono: true }
        InfoRow { label: "Device name"; value: details.dev && details.dev.system_name !== details.dev.name ? details.dev.system_name : "" }
    }

    Panel {
        id: pairPanel
        property var prompt: ({})
        readonly property bool entry: prompt.type === "pin" || prompt.type === "passkey"
        readonly property bool display: prompt.type === "display-pin" || prompt.type === "display-passkey"
        readonly property string code: String(prompt.code || "")
        panelWidth: 420
        title: "Pair with “" + (prompt.name || "") + "”"
        subtitle: prompt.type === "confirm" ? "Check that the code matches on both devices" : entry ? "The device needs a PIN to pair" : "Type the code on the device"
        glyph: page.pairing ? page.glyphs[page.pairing.kind] || "bluetooth" : "bluetooth"
        closePolicy: Popup.NoAutoClose

        function show(m) {
            prompt = m
            pinField.text = ""
            if (!opened)
                open()
            if (entry)
                Qt.callLater(pinField.focusField)
        }

        buttons: [
            Btn {
                text: "Cancel"
                onClicked: {
                    if (pairPanel.prompt.needs)
                        page.reply("no")
                    else
                        page.cancelPair()
                    pairPanel.close()
                }
            },
            Btn {
                visible: !pairPanel.display
                text: "Pair"
                primary: true
                enabled: !pairPanel.entry || (pairPanel.prompt.type === "passkey" ? /^\d{1,6}$/.test(pinField.text) : /^[0-9A-Za-z]{1,16}$/.test(pinField.text))
                onClicked: {
                    page.reply(pairPanel.entry ? pinField.text : "yes")
                    pairPanel.close()
                }
            }
        ]

        Text {
            visible: pairPanel.code !== ""
            Layout.fillWidth: true
            Layout.topMargin: 4
            horizontalAlignment: Text.AlignHCenter
            text: pairPanel.code.length === 6 ? pairPanel.code.substr(0, 3) + " " + pairPanel.code.substr(3) : pairPanel.code
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: 34
            font.weight: Font.DemiBold
            font.letterSpacing: 3
        }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: pairPanel.prompt.type === "confirm" ? "Pair only if “" + pairPanel.prompt.name + "” shows the same code." : pairPanel.display ? "Type this code on “" + pairPanel.prompt.name + "”, then press Return or Enter on it." : "Enter the PIN shown on the device or in its manual. Many headsets use 0000."
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        Field {
            id: pinField
            visible: pairPanel.entry
            Layout.alignment: Qt.AlignHCenter
            Layout.fillWidth: false
            Layout.preferredWidth: 180
            mono: true
            maximumLength: pairPanel.prompt.type === "passkey" ? 6 : 16
            onAccepted: if (pairPanel.prompt.type === "passkey" ? /^\d{1,6}$/.test(text) : /^[0-9A-Za-z]{1,16}$/.test(text)) { page.reply(text); pairPanel.close() }
        }
    }
}
