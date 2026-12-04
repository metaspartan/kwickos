import QtQuick
import QtQuick.Layouts
import QtCore
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    property bool loaded: false
    property bool alive: true
    property string ioTab: "output"
    property string focusOut: ""
    property string focusIn: ""
    property string editing: ""
    property string testing: ""
    property string micTest: ""
    property bool restarting: false
    property real level: 0
    property bool meterRunning: false
    property string meterFor: ""

    readonly property string look: Sys.layout === "windows" ? "windows" : Sys.layout === "linux" ? "linux" : "macos"
    readonly property bool mac: look === "macos"
    readonly property bool win11: look === "windows"
    readonly property var outputs: st.outputs || []
    readonly property var inputs: st.inputs || []
    readonly property var apps: st.apps || []
    readonly property var recording: st.recording || []
    readonly property var se: st.settings || ({})
    readonly property bool available: st.available !== false
    readonly property var out: pickDefault(outputs)
    readonly property var inp: pickDefault(inputs)
    readonly property var fo: mac ? out : byName(outputs, focusOut)
    readonly property var fi: mac ? inp : byName(inputs, focusIn)
    readonly property int maxVolume: se.max_volume || 100
    readonly property var order: mac ? ["effects", "io", "apps", "advanced"] : ["output", "input", "apps", "effects", "advanced"]
    readonly property var sections: ({ effects: effectsSection, io: ioSection, output: outputSection, input: inputSection, apps: appsSection, advanced: advancedSection })
    readonly property bool inputShown: available && inp !== null && (mac ? ioTab === "input" : true)
    readonly property bool meterWanted: alive && loaded && inputShown && !inp.mute && Qt.application.state === Qt.ApplicationActive
    readonly property string levelUrl: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/kwick-sound-level"
    readonly property var rates: [
        { id: "0", label: "Automatic", sub: st.rate && st.rate.current ? "Now " + khz(st.rate.current) : "Follows the apps that are playing" },
        { id: "44100", label: "44.1 kHz", sub: "CD quality" },
        { id: "48000", label: "48 kHz", sub: "Video and most games" },
        { id: "88200", label: "88.2 kHz", sub: "" },
        { id: "96000", label: "96 kHz", sub: "Studio quality" },
        { id: "176400", label: "176.4 kHz", sub: "" },
        { id: "192000", label: "192 kHz", sub: "Highest; uses more power" }
    ]

    function pickDefault(list) {
        for (var i = 0; i < list.length; i++)
            if (list[i].default) return list[i]
        return list.length ? list[0] : null
    }

    function byName(list, name) {
        if (!name) return null
        for (var i = 0; i < list.length; i++)
            if (list[i].name === name) return list[i]
        return null
    }

    function q(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'"
    }

    function khz(r) {
        if (!r) return ""
        return (r % 1000 ? (r / 1000).toFixed(1) : (r / 1000).toFixed(0)) + " kHz"
    }

    function quality(d) {
        if (!d || !d.rate) return ""
        if (d.bits >= 24 || d.float) return "Studio Quality"
        if (d.rate === 48000 && d.bits === 16) return "DVD Quality"
        if (d.rate === 44100 && d.bits === 16) return "CD Quality"
        return ""
    }

    function formatLine(d) {
        if (!d) return ""
        var parts = []
        if (d.rate) parts.push(khz(d.rate))
        if (d.bits) parts.push(d.float ? "32-bit float" : d.bits + "-bit")
        if (d.layout) parts.push(d.layout + (d.channels > 2 ? " (" + d.channels + " channels)" : ""))
        if (d.codec) parts.push(d.codec)
        var qy = quality(d)
        return parts.join(" · ") + (qy && page.win11 ? " · " + qy : "")
    }

    function channelNames(d) {
        var names = { MONO: "Mono", FL: "Front Left", FR: "Front Right", FC: "Center", LFE: "Subwoofer", RL: "Rear Left", RR: "Rear Right", SL: "Side Left", SR: "Side Right", RC: "Rear Center" }
        return (d && d.positions ? d.positions : []).map(function (p) { return names[p] || p }).join(", ")
    }

    function devSub(d) {
        if (!d) return ""
        var parts = []
        if (d.card && d.card !== d.label && d.card !== d.original) parts.push(d.card)
        else if (d.renamed) parts.push(d.original)
        if (!(d.type === "Built-in" && parts.length && /built-in/i.test(parts[0]))) parts.push(d.type)
        if (d.codec) parts.push(d.codec)
        return parts.join(" · ")
    }

    function appTitle(a) {
        return a.app.length ? a.app.charAt(0).toUpperCase() + a.app.slice(1) : "Unknown app"
    }

    function apply(s) {
        page.st = s
        page.loaded = true
    }

    function ks(args, cb, quiet) {
        Sys.run("kwick-sound " + args + " 2>&1", function (o, code) {
            try {
                if (cb) cb(o, code)
                if (page.alive && !quiet) page.refreshNow()
            } catch (e) {
            }
        })
    }

    function refreshNow() {
        Sys.run("kwick-sound status --json", function (o) {
            try {
                if (page.alive) page.apply(JSON.parse(o))
            } catch (e) {
            }
        })
    }

    function watch() {
        Sys.run("kwick-sound wait " + (st.hash || "none") + " --timeout 240", function (o) {
            try {
                if (!page.alive) return
                page.apply(JSON.parse(o))
                page.watch()
            } catch (e) {
                try { retry.start() } catch (e2) { }
            }
        })
    }

    function patchDevice(name, key, value) {
        function upd(list) {
            return list.map(function (d) {
                if (key === "default") return Object.assign({}, d, { default: d.name === name })
                if (d.name !== name) return d
                var c = Object.assign({}, d)
                c[key] = value
                return c
            })
        }
        var s = Object.assign({}, st)
        if (outputs.some(function (d) { return d.name === name })) s.outputs = upd(outputs)
        else s.inputs = upd(inputs)
        page.st = s
    }

    function patchSetting(key, value) {
        var s = Object.assign({}, st)
        s.settings = Object.assign({}, se)
        s.settings[key] = value
        if (key === "boost") s.settings.max_volume = value ? 150 : 100
        page.st = s
    }

    function patchApp(id, key, value) {
        var s = Object.assign({}, st)
        function upd(list) {
            return list.map(function (a) {
                if (a.id !== id) return a
                var c = Object.assign({}, a)
                c[key] = value
                return c
            })
        }
        s.apps = upd(apps)
        s.recording = upd(recording)
        page.st = s
    }

    function makeDefault(d) {
        if (!d || d.default) return
        patchDevice(d.name, "default", true)
        ks("default " + d.id)
    }

    function setVolume(d, v) {
        if (!d) return
        var n = Math.round(v)
        patchDevice(d.name, "volume", n)
        if (d.balance === 0)
            Sys.run("wpctl set-volume " + d.id + " " + (n / 100).toFixed(2))
        else
            ks("volume " + d.id + " " + n, null, true)
    }

    function setMute(d, on) {
        if (!d) return
        patchDevice(d.name, "mute", on)
        ks("mute " + d.id + " " + (on ? "on" : "off"))
    }

    function setSetting(key, value, after) {
        patchSetting(key.replace(/-/g, "_"), value)
        ks("set " + key + " " + (value === true ? "on" : value === false ? "off" : q(value)), after)
    }

    function feedback(d) {
        if (se.feedback && d)
            ks("feedback " + d.id, null, true)
    }

    function startMeter() {
        if (!meterWanted || meterRunning || !inp) return
        meterRunning = true
        meterFor = inp.name
        Sys.run("kwick-sound meter " + inp.id + " 60 2>/dev/null", function () {
            try {
                if (!page.alive) return
                page.meterRunning = false
                page.level = 0
                if (page.meterWanted) meterRestart.start()
            } catch (e) {
            }
        })
    }

    function stopMeter() {
        if (meterRunning) Sys.run("kwick-sound stop-meter")
    }

    onMeterWantedChanged: meterWanted ? startMeter() : stopMeter()
    onInpChanged: if (meterRunning && inp && inp.name !== meterFor) stopMeter()

    Component.onCompleted: {
        refreshNow()
        watch()
    }
    Component.onDestruction: {
        alive = false
        Sys.run("kwick-sound stop-wait")
    }

    Timer { id: retry; interval: 3000; onTriggered: if (page.alive) page.watch() }
    Timer { id: meterRestart; interval: 400; onTriggered: page.startMeter() }

    Timer {
        interval: 50
        repeat: true
        running: page.visible && page.meterRunning && Qt.application.state === Qt.ApplicationActive
        onTriggered: {
            var req = new XMLHttpRequest()
            req.open("GET", page.levelUrl, false)
            try {
                req.send()
                var v = parseFloat(req.responseText)
                if (!isNaN(v)) page.level = v >= page.level ? v : Math.max(v, page.level * 0.82)
            } catch (e) {
            }
        }
    }

    component Check: Rectangle {
        id: ck
        property bool checked: false
        property string text: ""
        signal toggled(bool value)
        implicitWidth: box.width + (label.text ? label.implicitWidth + 7 : 0)
        implicitHeight: Math.max(Touch.hit(16), 18)
        color: "transparent"
        Rectangle {
            id: box
            anchors.verticalCenter: parent.verticalCenter
            width: Touch.pick(14, 22)
            height: width
            radius: Touch.pick(3.5, 5)
            color: ck.checked ? Theme.fill : Theme.control
            border.width: ck.checked ? 0 : 1
            border.color: Theme.lineStrong
            Canvas {
                anchors.fill: parent
                visible: ck.checked
                onPaint: {
                    var c = getContext("2d")
                    c.reset()
                    c.strokeStyle = "#ffffff"
                    c.lineWidth = 1.8
                    c.lineCap = "round"
                    c.lineJoin = "round"
                    c.beginPath()
                    c.moveTo(width * 0.25, height * 0.52)
                    c.lineTo(width * 0.43, height * 0.7)
                    c.lineTo(width * 0.76, height * 0.32)
                    c.stroke()
                }
            }
        }
        Text {
            id: label
            anchors.left: box.right
            anchors.leftMargin: 7
            anchors.verticalCenter: parent.verticalCenter
            text: ck.text
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: 13
        }
        MouseArea { anchors.fill: parent; anchors.margins: -4; cursorShape: Qt.PointingHandCursor; onClicked: ck.toggled(!ck.checked) }
    }

    component LiveSld: Sld {
        id: ls
        property real live: 0
        signal moved(real value)
        onLiveChanged: if (!pressed) value = live
        Component.onCompleted: value = live
        onValueChanged: if (pressed && !throttle.running) throttle.start()
        onPressedChanged: if (!pressed) { throttle.stop(); ls.moved(ls.value) }
        Timer { id: throttle; interval: 90; onTriggered: ls.moved(ls.value) }
    }

    component IconButton: Rectangle {
        id: ib
        property bool muted: false
        property bool mic: false
        property int waves: 2
        signal clicked()
        implicitWidth: Touch.hit(30)
        implicitHeight: Touch.hit(30)
        radius: Touch.pick(7, 10)
        color: ia.pressed ? Theme.controlPressed : ia.containsMouse ? Theme.hover : "transparent"
        VolumeGlyph {
            anchors.centerIn: parent
            width: 18
            height: 18
            muted: ib.muted
            mic: ib.mic
            waves: ib.waves
            ink: ib.muted ? Theme.bad : Theme.text
        }
        MouseArea { id: ia; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: ib.clicked() }
    }

    component Empty: Item {
        id: em
        property string title
        property string sub
        property string kind: "speakers"
        Layout.fillWidth: true
        implicitHeight: col.implicitHeight + 36
        ColumnLayout {
            id: col
            anchors.centerIn: parent
            width: parent.width - 40
            spacing: 6
            DeviceGlyph { Layout.alignment: Qt.AlignHCenter; width: 28; height: 28; kind: em.kind; ink: Theme.faint }
            Text { Layout.fillWidth: true; horizontalAlignment: Text.AlignHCenter; text: em.title; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.Medium }
            Text { Layout.fillWidth: true; visible: em.sub !== ""; horizontalAlignment: Text.AlignHCenter; text: em.sub; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
        }
    }

    component Note: Text {
        Layout.fillWidth: true
        Layout.leftMargin: 4
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }

    Card {
        visible: page.loaded && !page.available
        Item {
            Layout.fillWidth: true
            implicitHeight: banner.implicitHeight + 28
            GridLayout {
                id: banner
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                anchors.verticalCenter: parent.verticalCenter
                columns: page.width < 460 ? 1 : 2
                columnSpacing: 12
                rowSpacing: 10
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    DeviceGlyph { Layout.preferredWidth: 26; Layout.preferredHeight: 26; kind: "speakers"; ink: Theme.warn }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text { text: "Sound isn't running"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.DemiBold }
                        Text { Layout.fillWidth: true; text: "PipeWire, the service that plays and records audio, has stopped. Restarting it usually brings your speakers and microphones back."; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; wrapMode: Text.WordWrap }
                    }
                }
                Btn {
                    Layout.alignment: page.width < 460 ? Qt.AlignRight : (Qt.AlignRight | Qt.AlignVCenter)
                    text: page.restarting ? "Restarting…" : "Restart Sound"
                    primary: true
                    enabled: !page.restarting
                    onClicked: { page.restarting = true; page.ks("restart", function () { page.restarting = false }) }
                }
            }
        }
    }

    Repeater {
        model: !page.loaded ? [] : page.available ? page.order : ["advanced"]
        delegate: Loader {
            required property var modelData
            Layout.fillWidth: true
            sourceComponent: page.sections[modelData]
        }
    }

    Component {
        id: deviceList
        Card {
            id: dl
            property string direction: "output"
            readonly property var items: direction === "output" ? page.outputs : page.inputs
            Item {
                visible: page.mac && dl.items.length > 0
                Layout.fillWidth: true
                implicitHeight: 26
                Text { x: 16; anchors.verticalCenter: parent.verticalCenter; anchors.verticalCenterOffset: 1; text: "Name"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11; font.weight: Font.DemiBold }
                Text { x: parent.width * 0.62; anchors.verticalCenter: parent.verticalCenter; anchors.verticalCenterOffset: 1; text: "Type"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11; font.weight: Font.DemiBold }
                Rectangle { anchors.bottom: parent.bottom; anchors.left: parent.left; anchors.right: parent.right; anchors.leftMargin: 8; anchors.rightMargin: 8; height: 1; color: Theme.line }
            }
            Empty {
                visible: dl.items.length === 0
                kind: dl.direction === "output" ? "speakers" : "microphone"
                title: dl.direction === "output" ? "No output devices" : "No input devices"
                sub: dl.direction === "output" ? "Connect headphones, speakers or a display with sound, or pair a Bluetooth device." : "Connect a microphone or a headset, or pair a Bluetooth headset."
            }
            Repeater {
                model: dl.items
                delegate: Item {
                    id: row
                    required property var modelData
                    required property int index
                    readonly property bool on: modelData.default
                    readonly property bool focused: (dl.direction === "output" ? page.focusOut : page.focusIn) === modelData.name
                    Layout.fillWidth: true
                    Layout.topMargin: page.mac && index === 0 ? 4 : 0
                    Layout.bottomMargin: page.mac && index === dl.items.length - 1 ? 6 : 0
                    implicitHeight: page.mac ? Touch.hit(26) : page.win11 ? Math.max(Touch.hit(56), 60) : Touch.hit(50)

                    Rectangle {
                        anchors.fill: parent
                        anchors.leftMargin: page.mac ? 6 : 0
                        anchors.rightMargin: page.mac ? 6 : 0
                        radius: page.mac ? 5 : 0
                        color: page.mac && row.on ? Theme.selection : rowArea.containsMouse ? Theme.hover : "transparent"
                        topLeftRadius: page.mac ? 5 : row.index === 0 ? 12 : 0
                        topRightRadius: page.mac ? 5 : row.index === 0 ? 12 : 0
                        bottomLeftRadius: page.mac ? 5 : row.index === dl.items.length - 1 ? 12 : 0
                        bottomRightRadius: page.mac ? 5 : row.index === dl.items.length - 1 ? 12 : 0
                    }

                    RowLayout {
                        visible: page.mac
                        anchors.fill: parent
                        anchors.leftMargin: 16
                        anchors.rightMargin: 16
                        spacing: 8
                        Text {
                            Layout.preferredWidth: row.width * 0.62 - 24
                            text: row.modelData.label
                            color: row.on ? Theme.selectionText : Theme.text
                            font.family: Theme.sans
                            font.pixelSize: 13
                            elide: Text.ElideRight
                        }
                        Text {
                            Layout.fillWidth: true
                            text: row.modelData.type + (row.modelData.codec ? " · " + row.modelData.codec : "")
                            color: row.on ? Theme.selectionText : Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 13
                            elide: Text.ElideRight
                        }
                    }

                    RowLayout {
                        visible: !page.mac
                        anchors.fill: parent
                        anchors.leftMargin: 16
                        anchors.rightMargin: 10
                        spacing: 12
                        Item {
                            Layout.preferredWidth: page.win11 ? 32 : 28
                            Layout.preferredHeight: 28
                            DeviceGlyph {
                                anchors.centerIn: parent
                                width: page.win11 ? 22 : 20
                                height: width
                                kind: row.modelData.kind
                                ink: Theme.text
                                weight: page.win11 ? 1.3 : 1.6
                            }
                        }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1
                            Text { Layout.fillWidth: true; text: row.modelData.label; color: Theme.text; font.family: Theme.sans; font.pixelSize: page.win11 ? 14 : 13; font.weight: page.mac ? Font.Normal : Font.Medium; elide: Text.ElideRight }
                            Text { Layout.fillWidth: true; text: page.devSub(row.modelData); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
                        }
                        Rectangle {
                            visible: page.win11
                            Layout.preferredWidth: 20
                            Layout.preferredHeight: 20
                            radius: 10
                            color: row.on ? Theme.fill : "transparent"
                            border.width: row.on ? 0 : 1.5
                            border.color: Theme.sub
                            Rectangle { anchors.centerIn: parent; visible: row.on; width: 8; height: 8; radius: 4; color: "#ffffff" }
                        }
                        Text {
                            visible: !page.win11
                            Layout.preferredWidth: 18
                            text: row.on ? "✓" : ""
                            color: Theme.accentText
                            font.family: Theme.sans
                            font.pixelSize: 15
                            font.weight: Font.DemiBold
                            horizontalAlignment: Text.AlignHCenter
                        }
                        Rectangle {
                            id: more
                            Layout.preferredWidth: Touch.hit(28)
                            Layout.preferredHeight: Touch.hit(28)
                            radius: 6
                            color: moreArea.pressed ? Theme.controlPressed : moreArea.containsMouse ? Theme.hover : "transparent"
                            Canvas {
                                anchors.centerIn: parent
                                width: 12
                                height: 12
                                property color ink: row.focused ? Theme.accentText : Theme.sub
                                property bool open: row.focused
                                onInkChanged: requestPaint()
                                onOpenChanged: requestPaint()
                                onPaint: {
                                    var c = getContext("2d")
                                    c.reset()
                                    c.strokeStyle = String(ink)
                                    c.lineWidth = 1.6
                                    c.lineCap = "round"
                                    c.lineJoin = "round"
                                    c.beginPath()
                                    if (open) { c.moveTo(2, 4.5); c.lineTo(6, 8.5); c.lineTo(10, 4.5) }
                                    else { c.moveTo(4.5, 2); c.lineTo(8.5, 6); c.lineTo(4.5, 10) }
                                    c.stroke()
                                }
                            }
                            MouseArea {
                                id: moreArea
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: {
                                    var n = row.focused ? "" : row.modelData.name
                                    if (dl.direction === "output") page.focusOut = n
                                    else page.focusIn = n
                                }
                            }
                        }
                    }

                    Rectangle {
                        visible: !page.mac && row.index < dl.items.length - 1
                        anchors.bottom: parent.bottom
                        anchors.left: parent.left
                        anchors.right: parent.right
                        anchors.leftMargin: page.win11 ? 0 : 56
                        height: 1
                        color: Theme.line
                    }

                    MouseArea {
                        id: rowArea
                        anchors.fill: parent
                        anchors.rightMargin: page.mac ? 0 : more.width + 12
                        hoverEnabled: !page.mac
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            if (dl.direction === "output") page.focusOut = ""
                            else page.focusIn = ""
                            page.makeDefault(row.modelData)
                        }
                    }
                }
            }
        }
    }

    Component {
        id: outputVolume
        Card {
            visible: page.out !== null
            Cell {
                title: page.mac ? "Output volume" : "Volume"
                subtitle: page.out && page.out.mute ? "Muted" : ""
                RowLayout {
                    Layout.fillWidth: page.width < 500
                    spacing: 8
                    IconButton {
                        visible: !page.mac
                        muted: page.out ? page.out.mute : false
                        waves: page.out ? (page.out.volume > 66 ? 3 : page.out.volume > 33 ? 2 : 1) : 2
                        onClicked: page.setMute(page.out, !page.out.mute)
                    }
                    VolumeGlyph { visible: page.mac; width: 14; height: 14; waves: 0 }
                    LiveSld {
                        Layout.fillWidth: page.width < 500
                        Layout.minimumWidth: 100
                        Layout.preferredWidth: page.width < 500 ? 150 : (page.mac ? 220 : 240)
                        from: 0
                        to: page.maxVolume
                        step: 1
                        live: page.out ? page.out.volume : 0
                        opacity: page.out && page.out.mute ? 0.55 : 1
                        onMoved: (v) => page.setVolume(page.out, v)
                        onReleased: page.feedback(page.out)
                    }
                    VolumeGlyph { visible: page.mac; width: 18; height: 18; waves: 3 }
                    Text {
                        visible: !page.mac
                        Layout.preferredWidth: 34
                        text: page.out ? page.out.volume : ""
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: 13
                        horizontalAlignment: Text.AlignRight
                    }
                    Check {
                        visible: page.mac
                        Layout.leftMargin: 6
                        text: "Mute"
                        checked: page.out ? page.out.mute : false
                        onToggled: (v) => page.setMute(page.out, v)
                    }
                }
            }
            Cell {
                last: true
                visible: page.out !== null && page.out.positions.length > 1
                title: "Balance"
                subtitle: page.out && page.out.balance !== 0 ? (page.out.balance < 0 ? "More to the left (" + (-page.out.balance) + "%)" : "More to the right (" + page.out.balance + "%)") : ""
                RowLayout {
                    Layout.fillWidth: page.width < 500
                    spacing: 10
                    Text { text: "Left"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                    Item {
                        Layout.fillWidth: page.width < 500
                        Layout.minimumWidth: 100
                        Layout.preferredWidth: page.width < 500 ? 160 : (page.mac ? 220 : 240)
                        implicitHeight: bal.implicitHeight
                        Rectangle { anchors.horizontalCenter: parent.horizontalCenter; anchors.verticalCenter: parent.verticalCenter; anchors.verticalCenterOffset: -9; width: 1; height: 4; color: Theme.faint }
                        Rectangle { anchors.horizontalCenter: parent.horizontalCenter; anchors.verticalCenter: parent.verticalCenter; anchors.verticalCenterOffset: 9; width: 1; height: 4; color: Theme.faint }
                        LiveSld {
                            id: bal
                            anchors.fill: parent
                            from: -100
                            to: 100
                            step: 1
                            live: page.out ? page.out.balance : 0
                            onMoved: (v) => {
                                var b = Math.abs(v) < 5 ? 0 : Math.round(v)
                                page.patchDevice(page.out.name, "balance", b)
                                page.ks("balance " + page.out.id + " " + b, null, true)
                            }
                            onReleased: (v) => { if (Math.abs(v) < 5) bal.value = 0 }
                        }
                    }
                    Text { text: "Right"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                }
            }
        }
    }

    Component {
        id: inputVolume
        Card {
            visible: page.inp !== null
            Cell {
                title: page.mac ? "Input volume" : "Volume"
                subtitle: page.inp && page.inp.mute ? "Muted, apps hear silence" : ""
                RowLayout {
                    Layout.fillWidth: page.width < 500
                    spacing: 8
                    IconButton {
                        visible: !page.mac
                        mic: true
                        muted: page.inp ? page.inp.mute : false
                        onClicked: page.setMute(page.inp, !page.inp.mute)
                    }
                    VolumeGlyph { visible: page.mac; mic: true; width: 13; height: 13 }
                    LiveSld {
                        Layout.fillWidth: page.width < 500
                        Layout.minimumWidth: 100
                        Layout.preferredWidth: page.width < 500 ? 150 : (page.mac ? 220 : 240)
                        from: 0
                        to: 100
                        step: 1
                        live: page.inp ? Math.min(100, page.inp.volume) : 0
                        opacity: page.inp && page.inp.mute ? 0.55 : 1
                        onMoved: (v) => page.setVolume(page.inp, v)
                    }
                    VolumeGlyph { visible: page.mac; mic: true; width: 18; height: 18 }
                    Text {
                        visible: !page.mac
                        Layout.preferredWidth: 34
                        text: page.inp ? page.inp.volume : ""
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: 13
                        horizontalAlignment: Text.AlignRight
                    }
                    Check {
                        visible: page.mac
                        Layout.leftMargin: 6
                        text: "Mute"
                        checked: page.inp ? page.inp.mute : false
                        onToggled: (v) => page.setMute(page.inp, v)
                    }
                }
            }
            Cell {
                title: "Input level"
                RowLayout {
                    Layout.fillWidth: page.width < 500 && page.win11
                    spacing: 0
                    Item {
                        visible: page.win11
                        Layout.fillWidth: page.width < 500
                        Layout.preferredWidth: page.width < 500 ? 180 : 282
                        implicitHeight: 6
                        Rectangle {
                            anchors.fill: parent
                            radius: 3
                            color: Theme.track
                            Rectangle { width: Math.max(0, parent.width * page.level); height: parent.height; radius: 3; color: Theme.fill }
                        }
                    }
                    Row {
                        visible: !page.win11
                        spacing: page.mac ? 4 : 3
                        Repeater {
                            model: page.mac ? 15 : 20
                            delegate: Rectangle {
                                required property int index
                                readonly property int count: page.mac ? 15 : 20
                                readonly property bool lit: page.level > index / count + 0.001
                                width: page.mac ? 10 : 9
                                height: page.mac ? 10 : 6
                                radius: page.mac ? 5 : 2
                                color: !lit ? Theme.track : index >= count * 0.86 ? Theme.bad : index >= count * 0.7 ? Theme.warn : page.mac ? Theme.good : Theme.fill
                            }
                        }
                    }
                }
            }
            Cell {
                visible: page.st.noise_available === true
                title: "Noise suppression"
                subtitle: "Removes background noise like fans, keyboards and traffic, and echo from your speakers, for every app. Uses PipeWire's WebRTC filter."
                Toggle { checked: page.se.noise === true; onToggled: (v) => page.setSetting("noise", v) }
            }
            Cell {
                last: true
                title: "Test your microphone"
                subtitle: page.micTest === "rec" ? "Recording… say something." : page.micTest === "play" ? "Playing back what was recorded…" : "Records five seconds, then plays them back."
                Btn {
                    text: page.micTest === "rec" ? "Recording…" : page.micTest === "play" ? "Playing…" : "Start Test"
                    enabled: page.micTest === "" && page.inp !== null
                    onClicked: {
                        page.micTest = "rec"
                        Sys.run("kwick-sound record " + page.inp.id + " 5 2>&1", function () {
                            try {
                                page.micTest = "play"
                                Sys.run("kwick-sound playback 2>&1", function () { try { page.micTest = "" } catch (e) { } })
                            } catch (e) {
                            }
                        })
                    }
                }
            }
        }
    }

    Component {
        id: outputDetails
        ColumnLayout {
            spacing: 10
            visible: page.fo !== null
            SectionTitle { text: page.fo ? page.fo.label.toUpperCase() : "" }
            Card {
                Cell {
                    title: "Name"
                    subtitle: page.fo ? page.devSub(page.fo) : ""
                    Loader { sourceComponent: renameField; property var dev: page.fo }
                }
                Cell {
                    visible: page.fo && !page.fo.default
                    title: "Volume"
                    LiveSld {
                        Layout.preferredWidth: 200
                        from: 0
                        to: page.maxVolume
                        live: page.fo ? page.fo.volume : 0
                        onMoved: (v) => page.setVolume(page.fo, v)
                    }
                }
                Cell {
                    visible: page.fo !== null && page.fo.profiles.length > 1
                    title: page.fo && page.fo.bus === "bluetooth" ? "Audio quality" : "Profile"
                    subtitle: page.fo && page.fo.bus === "bluetooth" ? "High Fidelity sounds best; Headset also turns on the microphone at lower quality." : "How the device is used: analog, digital (HDMI or S/PDIF) or off."
                    Pick {
                        implicitWidth: 230
                        menuWidth: 360
                        options: page.fo ? page.fo.profiles.map(function (p) { return { id: String(p.index), label: p.label, sub: p.available === "no" ? "Unplugged" : "" } }) : []
                        current: page.fo && page.fo.profile !== null ? String(page.fo.profile) : ""
                        onPicked: (id) => page.ks("profile " + page.fo.id + " " + id)
                    }
                }
                Cell {
                    visible: page.fo !== null && page.fo.ports.length > 1
                    title: "Connector"
                    Pick {
                        implicitWidth: 230
                        menuWidth: 300
                        options: page.fo ? page.fo.ports.map(function (p) { return { id: String(p.index), label: p.label, sub: p.available === "no" ? "Nothing plugged in" : "" } }) : []
                        current: page.fo && page.fo.port !== null ? String(page.fo.port) : ""
                        onPicked: (id) => page.ks("port " + page.fo.id + " " + id)
                    }
                }
                Cell {
                    title: "Format"
                    subtitle: page.fo && page.fo.positions.length > 2 ? "Speakers: " + page.channelNames(page.fo) : ""
                    Text {
                        text: page.fo ? (page.formatLine(page.fo) || "Not in use") : ""
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 13
                    }
                }
                Cell {
                    title: "Test sound"
                    subtitle: page.fo && page.fo.positions.length > 1 ? "Plays a voice from each speaker in turn, so you can check left and right." : "Plays a short test sound."
                    Btn {
                        text: page.testing === (page.fo ? page.fo.name : "-") ? "Playing…" : "Test"
                        enabled: page.testing === ""
                        onClicked: {
                            page.testing = page.fo.name
                            Sys.run("kwick-sound test " + page.fo.id + " 2>&1", function () { try { page.testing = "" } catch (e) { } })
                        }
                    }
                }
                Cell {
                    last: true
                    title: "Hide this device"
                    subtitle: "Apps stop seeing it until you show it again under Advanced."
                    Btn { text: "Hide Device"; onClicked: page.ks("hide " + page.q(page.fo.name)) }
                }
            }
        }
    }

    Component {
        id: inputDetails
        ColumnLayout {
            spacing: 10
            visible: page.fi !== null
            SectionTitle { text: page.fi ? page.fi.label.toUpperCase() : "" }
            Card {
                Cell {
                    title: "Name"
                    subtitle: page.fi ? page.devSub(page.fi) : ""
                    Loader { sourceComponent: renameField; property var dev: page.fi }
                }
                Cell {
                    visible: page.fi && !page.fi.default
                    title: "Volume"
                    LiveSld {
                        Layout.preferredWidth: 200
                        from: 0
                        to: 100
                        live: page.fi ? page.fi.volume : 0
                        onMoved: (v) => page.setVolume(page.fi, v)
                    }
                }
                Cell {
                    visible: page.fi !== null && page.fi.profiles.length > 1
                    title: page.fi && page.fi.bus === "bluetooth" ? "Audio quality" : "Profile"
                    Pick {
                        implicitWidth: 230
                        menuWidth: 360
                        options: page.fi ? page.fi.profiles.map(function (p) { return { id: String(p.index), label: p.label, sub: p.available === "no" ? "Unplugged" : "" } }) : []
                        current: page.fi && page.fi.profile !== null ? String(page.fi.profile) : ""
                        onPicked: (id) => page.ks("profile " + page.fi.id + " " + id)
                    }
                }
                Cell {
                    visible: page.fi !== null && page.fi.ports.length > 1
                    title: "Connector"
                    Pick {
                        implicitWidth: 230
                        menuWidth: 300
                        options: page.fi ? page.fi.ports.map(function (p) { return { id: String(p.index), label: p.label, sub: p.available === "no" ? "Nothing plugged in" : "" } }) : []
                        current: page.fi && page.fi.port !== null ? String(page.fi.port) : ""
                        onPicked: (id) => page.ks("port " + page.fi.id + " " + id)
                    }
                }
                Cell {
                    title: "Format"
                    Text {
                        text: page.fi ? (page.formatLine(page.fi) || "Not in use") : ""
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 13
                    }
                }
                Cell {
                    last: true
                    title: "Hide this device"
                    subtitle: "Apps stop seeing it until you show it again under Advanced."
                    Btn { text: "Hide Device"; onClicked: page.ks("hide " + page.q(page.fi.name)) }
                }
            }
        }
    }

    Component {
        id: renameField
        RowLayout {
            spacing: 8
            readonly property var dev: parent ? parent.dev : null
            readonly property bool editingThis: dev !== null && dev !== undefined && page.editing === dev.name
            Rectangle {
                visible: editingThis
                Layout.fillWidth: page.width < 460
                Layout.minimumWidth: 0
                implicitWidth: page.width < 460 ? Math.max(140, page.width - 120) : 200
                implicitHeight: Touch.pick(26, 34)
                radius: 6
                color: Theme.field
                border.width: 1
                border.color: Theme.accent
                TextInput {
                    id: nameInput
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    verticalAlignment: TextInput.AlignVCenter
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                    selectionColor: Theme.textSelection
                    selectedTextColor: Theme.text
                    maximumLength: 64
                    clip: true
                    onVisibleChanged: if (visible) { text = dev ? dev.label : ""; forceActiveFocus(); selectAll() }
                    onAccepted: {
                        page.patchDevice(dev.name, "label", text.trim() || dev.original)
                        page.ks("rename " + page.q(dev.name) + " " + page.q(text.trim()))
                        page.editing = ""
                    }
                    Keys.onEscapePressed: page.editing = ""
                }
            }
            Text {
                visible: !editingThis
                text: dev ? dev.label : ""
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: 13
                elide: Text.ElideRight
                Layout.maximumWidth: 220
            }
            Btn {
                text: editingThis ? "Done" : "Rename…"
                onClicked: {
                    if (editingThis) nameInput.accepted()
                    else page.editing = dev.name
                }
            }
        }
    }

    Component {
        id: effectsSection
        ColumnLayout {
            spacing: 10
            SectionTitle { text: "SOUND EFFECTS" }
            Card {
                Cell {
                    title: "Alert sound"
                    subtitle: page.mac ? "" : "Plays when an app needs your attention or something can't be done."
                    RowLayout {
                        spacing: 8
                        Btn {
                            text: "▶"
                            implicitWidth: Touch.hit(30)
                            onClicked: page.ks("play-alert " + page.q(page.se.alert || "default"), null, true)
                        }
                        Pick {
                            implicitWidth: 180
                            menuWidth: 220
                            options: (page.st.alerts || []).map(function (a) { return { id: a.id, label: a.label } })
                            current: page.se.alert || "default"
                            onPicked: (id) => page.setSetting("alert", id, function () { page.ks("play-alert " + page.q(id), null, true) })
                        }
                    }
                }
                Cell {
                    title: "Alert volume"
                    RowLayout {
                        Layout.fillWidth: page.width < 500
                        spacing: 8
                        VolumeGlyph { width: 14; height: 14; waves: 0 }
                        LiveSld {
                            Layout.fillWidth: page.width < 500
                            Layout.minimumWidth: 100
                            Layout.preferredWidth: page.width < 500 ? 160 : 220
                            from: 0
                            to: 100
                            live: page.se.alert_volume !== undefined ? page.se.alert_volume : 100
                            onReleased: (v) => page.setSetting("alert-volume", Math.round(v), function () { page.ks("play-alert", null, true) })
                        }
                        VolumeGlyph { width: 18; height: 18; waves: 3 }
                    }
                }
                Cell {
                    title: page.win11 ? "Play a sound when you sign in" : "Play sound on startup"
                    subtitle: "A short chime when you log in."
                    Toggle { checked: page.se.startup === true; onToggled: (v) => page.setSetting("startup", v) }
                }
                Cell {
                    title: "Play user interface sound effects"
                    subtitle: "Sounds for things like emptying the trash, finished copies and plugged-in devices."
                    Toggle { checked: page.se.ui_sounds !== false; onToggled: (v) => page.setSetting("ui-sounds", v) }
                }
                Cell {
                    last: true
                    title: "Play feedback when volume is changed"
                    subtitle: "A short pop at the new volume when you use the volume keys or sliders."
                    Toggle { checked: page.se.feedback !== false; onToggled: (v) => page.setSetting("feedback", v) }
                }
            }
        }
    }

    Component {
        id: ioSection
        ColumnLayout {
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                SectionTitle { Layout.fillWidth: true; text: "OUTPUT & INPUT" }
                Seg {
                    options: [{ id: "output", label: "Output" }, { id: "input", label: "Input" }]
                    current: page.ioTab
                    onPicked: (id) => page.ioTab = id
                }
            }
            Loader {
                Layout.fillWidth: true
                sourceComponent: deviceList
                onLoaded: item.direction = Qt.binding(function () { return page.ioTab })
            }
            Loader { Layout.fillWidth: true; active: page.ioTab === "output" ? page.out !== null : page.inp !== null; visible: active; sourceComponent: page.ioTab === "output" ? outputVolume : inputVolume }
            Loader { Layout.fillWidth: true; Layout.topMargin: 6; active: page.ioTab === "output" ? page.fo !== null : page.fi !== null; visible: active; sourceComponent: page.ioTab === "output" ? outputDetails : inputDetails }
        }
    }

    Component {
        id: outputSection
        ColumnLayout {
            spacing: 10
            SectionTitle { text: page.win11 ? "CHOOSE WHERE TO PLAY SOUND" : "OUTPUT" }
            Loader { Layout.fillWidth: true; sourceComponent: deviceList; onLoaded: item.direction = "output" }
            Loader { Layout.fillWidth: true; active: page.out !== null; visible: active; sourceComponent: outputVolume }
            Loader { Layout.fillWidth: true; Layout.topMargin: 6; active: page.fo !== null; visible: active; sourceComponent: outputDetails }
        }
    }

    Component {
        id: inputSection
        ColumnLayout {
            spacing: 10
            SectionTitle { Layout.topMargin: 10; text: page.win11 ? "CHOOSE A DEVICE FOR SPEAKING OR RECORDING" : "INPUT" }
            Loader { Layout.fillWidth: true; sourceComponent: deviceList; onLoaded: item.direction = "input" }
            Loader { Layout.fillWidth: true; active: page.inp !== null; visible: active; sourceComponent: inputVolume }
            Loader { Layout.fillWidth: true; Layout.topMargin: 6; active: page.fi !== null; visible: active; sourceComponent: inputDetails }
        }
    }

    Component {
        id: appsSection
        ColumnLayout {
            spacing: 10
            SectionTitle { Layout.topMargin: page.mac ? 0 : 10; text: page.win11 ? "VOLUME MIXER" : "APPS" }
            Card {
                Empty {
                    visible: page.apps.length === 0
                    kind: "virtual"
                    title: "No apps are playing sound"
                    sub: "Apps show up here while they play, with their own volume and output."
                }
                Repeater {
                    model: page.apps
                    delegate: Item {
                        id: app
                        required property var modelData
                        required property int index
                        readonly property bool stacked: width > 0 && width < 560
                        Layout.fillWidth: true
                        implicitHeight: Math.max(Touch.hit(56), appGrid.implicitHeight + 18)
                        GridLayout {
                            id: appGrid
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            anchors.verticalCenter: parent.verticalCenter
                            columns: app.stacked ? 1 : 2
                            columnSpacing: 10
                            rowSpacing: 8
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                AppIcon { name: page.appTitle(app.modelData); icon: app.modelData.icon }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 80
                                    spacing: 1
                                    Text { Layout.fillWidth: true; text: page.appTitle(app.modelData); color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.Medium; elide: Text.ElideRight }
                                    Text { Layout.fillWidth: true; visible: text !== ""; text: app.modelData.media; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
                                }
                            }
                            GridLayout {
                                Layout.fillWidth: app.stacked
                                columns: app.width > 0 && app.width < 460 ? 1 : 2
                                columnSpacing: 10
                                rowSpacing: 8
                                RowLayout {
                                    Layout.fillWidth: app.stacked
                                    spacing: 8
                                    IconButton {
                                        muted: app.modelData.mute
                                        waves: app.modelData.volume > 66 ? 3 : app.modelData.volume > 33 ? 2 : 1
                                        onClicked: { page.patchApp(app.modelData.id, "mute", !app.modelData.mute); page.ks("app-mute " + app.modelData.id + " " + (app.modelData.mute ? "off" : "on")) }
                                    }
                                    LiveSld {
                                        Layout.fillWidth: app.stacked
                                        Layout.minimumWidth: 90
                                        Layout.preferredWidth: 140
                                        from: 0
                                        to: 100
                                        live: Math.min(100, app.modelData.volume)
                                        opacity: app.modelData.mute ? 0.55 : 1
                                        onMoved: (v) => { page.patchApp(app.modelData.id, "volume", Math.round(v)); Sys.run("wpctl set-volume " + app.modelData.id + " " + (Math.round(v) / 100).toFixed(2)) }
                                    }
                                    Text { Layout.preferredWidth: 28; text: app.modelData.volume; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; horizontalAlignment: Text.AlignRight }
                                }
                                Pick {
                                    Layout.fillWidth: app.width > 0 && app.width < 460
                                    implicitWidth: 170
                                    menuWidth: 260
                                    options: [{ id: "", label: "Default", sub: page.out ? page.out.label : "" }].concat(page.outputs.map(function (d) { return { id: d.name, label: d.label, sub: page.devSub(d) } }))
                                    current: app.modelData.target
                                    onPicked: (id) => { page.patchApp(app.modelData.id, "target", id); page.ks("app-move " + app.modelData.id + " " + (id === "" ? "default" : page.q(id))) }
                                }
                            }
                        }
                        Rectangle { visible: app.index < page.apps.length - 1; anchors.bottom: parent.bottom; anchors.left: parent.left; anchors.right: parent.right; anchors.leftMargin: 58; height: 1; color: Theme.line }
                    }
                }
            }
            SectionTitle { visible: page.recording.length > 0; Layout.topMargin: 6; text: "USING THE MICROPHONE" }
            Card {
                visible: page.recording.length > 0
                Repeater {
                    model: page.recording
                    delegate: Item {
                        id: recApp
                        required property var modelData
                        required property int index
                        readonly property bool stacked: width > 0 && width < 480
                        Layout.fillWidth: true
                        implicitHeight: Math.max(Touch.hit(52), recGrid.implicitHeight + 18)
                        GridLayout {
                            id: recGrid
                            anchors.left: parent.left
                            anchors.right: parent.right
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            anchors.verticalCenter: parent.verticalCenter
                            columns: recApp.stacked ? 1 : 2
                            columnSpacing: 10
                            rowSpacing: 8
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                AppIcon { name: page.appTitle(recApp.modelData); icon: recApp.modelData.icon }
                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1
                                    Text { Layout.fillWidth: true; text: page.appTitle(recApp.modelData); color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; font.weight: Font.Medium; elide: Text.ElideRight }
                                    Text {
                                        Layout.fillWidth: true
                                        text: {
                                            var m = recApp.modelData
                                            var d = page.byName(page.inputs, m.device)
                                            var o = page.byName(page.outputs, m.device)
                                            return m.mute ? "Muted for this app" : d ? "Listening to " + d.label : o ? "Recording what plays on " + o.label : "Listening"
                                        }
                                        color: recApp.modelData.mute ? Theme.bad : Theme.sub
                                        font.family: Theme.sans
                                        font.pixelSize: 12
                                        elide: Text.ElideRight
                                    }
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: recApp.stacked
                                spacing: 8
                                IconButton {
                                    mic: true
                                    muted: recApp.modelData.mute
                                    onClicked: { page.patchApp(recApp.modelData.id, "mute", !recApp.modelData.mute); page.ks("app-mute " + recApp.modelData.id + " " + (recApp.modelData.mute ? "off" : "on")) }
                                }
                                Pick {
                                    Layout.fillWidth: recApp.stacked
                                    implicitWidth: 170
                                    menuWidth: 260
                                    options: [{ id: "", label: "Default", sub: page.inp ? page.inp.label : "" }].concat(page.inputs.map(function (d) { return { id: d.name, label: d.label, sub: page.devSub(d) } }))
                                    current: recApp.modelData.target
                                    onPicked: (id) => { page.patchApp(recApp.modelData.id, "target", id); page.ks("app-move " + recApp.modelData.id + " " + (id === "" ? "default" : page.q(id))) }
                                }
                            }
                        }
                        Rectangle { visible: recApp.index < page.recording.length - 1; anchors.bottom: parent.bottom; anchors.left: parent.left; anchors.right: parent.right; anchors.leftMargin: 58; height: 1; color: Theme.line }
                    }
                }
            }
        }
    }

    Component {
        id: advancedSection
        ColumnLayout {
            spacing: 10
            SectionTitle { Layout.topMargin: page.mac ? 0 : 10; text: "ADVANCED" }
            Card {
                Cell {
                    visible: page.available
                    title: "Mono audio"
                    subtitle: "Plays left and right as one channel on every speaker, so nothing is missed with one earbud or one ear."
                    Toggle { checked: page.se.mono === true; onToggled: (v) => page.setSetting("mono", v) }
                }
                Cell {
                    visible: page.available
                    title: "Allow volume above 100%"
                    subtitle: "Boosts quiet sources up to 150%. Very loud sound can distort and harm your hearing or speakers."
                    Toggle { checked: page.se.boost === true; onToggled: (v) => page.setSetting("boost", v) }
                }
                Cell {
                    visible: page.available
                    title: "Lower other sounds during calls"
                    subtitle: "While an app makes a call, music, videos and alerts play at 20%. Works with apps that mark their audio as a call."
                    Toggle { checked: page.se.ducking === true; onToggled: (v) => page.setSetting("ducking", v) }
                }
                Cell {
                    visible: page.available && page.out !== null && page.out.channels > 2
                    title: "Use all speakers for stereo"
                    subtitle: "Spreads stereo music and videos across " + (page.out ? page.out.layout : "") + " instead of only the front speakers."
                    Toggle { checked: page.se.upmix === true; onToggled: (v) => page.setSetting("upmix", v) }
                }
                Cell {
                    visible: page.available
                    title: "Sample rate"
                    subtitle: page.out ? "Speaker layout of " + page.out.label + ": " + (page.out.layout || "unknown") + (page.out.positions.length > 2 ? " (" + page.channelNames(page.out) + ")" : "") : ""
                    Pick {
                        implicitWidth: 170
                        menuWidth: 260
                        options: page.rates
                        current: String(page.se.rate || 0)
                        onPicked: (id) => page.setSetting("rate", id === "0" ? "auto" : id)
                    }
                }
                Cell {
                    last: !kdeRow.visible
                    title: "Restart sound"
                    subtitle: "Fixes crackling, missing devices or apps without sound. Everything that plays stops for a moment."
                    Btn {
                        text: page.restarting ? "Restarting…" : "Restart"
                        enabled: !page.restarting
                        onClicked: { page.restarting = true; page.ks("restart", function () { page.restarting = false }) }
                    }
                }
                Cell {
                    id: kdeRow
                    last: true
                    visible: typeof win !== "undefined" && win.hasKcm("kcm_pulseaudio")
                    title: "More audio settings"
                    subtitle: "Plasma's Audio page: every card, port and stream in detail."
                    Btn { text: "Open…"; onClicked: win.openKcm("kcm_pulseaudio") }
                }
            }
            SectionTitle { visible: (page.st.hidden || []).length > 0; Layout.topMargin: 6; text: "HIDDEN DEVICES" }
            Card {
                visible: (page.st.hidden || []).length > 0
                Repeater {
                    model: page.st.hidden || []
                    delegate: Cell {
                        required property var modelData
                        required property int index
                        last: index === (page.st.hidden || []).length - 1
                        title: modelData.label || modelData.name
                        subtitle: (modelData.direction === "input" ? "Input" : "Output") + (modelData.type ? " · " + modelData.type : "")
                        Btn { text: "Show"; onClicked: page.ks("unhide " + page.q(modelData.name)) }
                    }
                }
            }
            Note {
                visible: page.available
                text: "kwick-sound does all of this from a terminal: kwick-sound status, kwick-sound set volume 40, kwick-sound set output \"AirPods\"."
            }
        }
    }
}
