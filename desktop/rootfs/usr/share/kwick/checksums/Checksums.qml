pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Effects
import QtQuick.Window
import org.kde.plasma.plasma5support as P5
import "file:///usr/share/kwick/qml/touch"

Window {
    id: win

    readonly property var cfg: {
        const a = Qt.application.arguments
        for (let i = a.length - 1; i >= 0; i--) {
            if (String(a[i]).charAt(0) === "{") {
                try { return JSON.parse(a[i]) } catch (e) {}
            }
        }
        return {}
    }
    readonly property string layout: cfg.layout || "macos"
    readonly property bool mac: layout === "macos"
    readonly property bool windows: layout === "windows"
    readonly property bool light: cfg.appearance === "light"
    readonly property var scheme: (cfg.colors || {})[light ? "light" : "dark"] || ({})
    readonly property string backend: cfg.backend || "kwick-checksums"
    readonly property string statePath: cfg.state || ""
    readonly property string sans: cfg.font || (windows ? "Selawik" : layout === "linux" ? "Ubuntu Sans" : "Inter")
    readonly property string mono: cfg.mono || (windows ? "Cascadia Code" : layout === "linux" ? "Ubuntu Sans Mono" : "JetBrains Mono")

    readonly property color fill: scheme.fill || (light ? "#d97f00" : "#d28308")
    readonly property color fillHover: scheme.hover || (light ? "#c87500" : "#c17907")
    readonly property color fillPressed: scheme.pressed || (light ? "#b66b00" : "#b06e07")
    readonly property color selection: scheme.selected || (light ? "#e07a00" : "#d06f00")
    readonly property color selectionText: scheme.selectedtext || "#ffffff"
    readonly property color bg: light ? (mac ? "#ececec" : windows ? "#f3f3f3" : "#fafafa") : (mac ? "#2a2a2a" : windows ? "#202020" : "#242424")
    readonly property color card: light ? "#ffffff" : (mac ? "#1e1e1e" : windows ? "#2b2b2b" : "#303030")
    readonly property color stripe: light ? "#f4f5f5" : (mac ? "#262626" : windows ? "#2b2b2b" : "#303030")
    readonly property color control: light ? "#ffffff" : "#3fffffff"
    readonly property color controlHover: light ? "#f5f5f5" : "#4cffffff"
    readonly property color controlPressed: light ? "#e6e6e6" : "#59ffffff"
    readonly property color field: light ? "#ffffff" : (mac ? "#1fffffff" : windows ? "#0fffffff" : "#1affffff")
    readonly property color text: light ? "#d8000000" : "#e6ffffff"
    readonly property color sub: light ? "#8c000000" : "#8cffffff"
    readonly property color faint: light ? "#40000000" : "#40ffffff"
    readonly property color line: light ? "#1f000000" : "#1fffffff"
    readonly property color lineStrong: light ? "#2e000000" : "#33ffffff"
    readonly property color hover: light ? "#0d000000" : "#14ffffff"
    readonly property color bad: light ? "#d70015" : "#ff453a"
    readonly property color good: light ? "#248a3d" : "#30d158"
    readonly property color goodFill: light ? "#28cd41" : "#30d158"
    readonly property color goodTint: light ? "#1f28cd41" : "#2930d158"
    readonly property color badTint: light ? "#14d70015" : "#24ff453a"
    readonly property int pad: mac ? 20 : 24
    readonly property int fontSize: mac ? 13 : 14
    readonly property int smallSize: mac ? 11 : 12
    readonly property int monoSize: mac ? 11 : 12
    readonly property int labelWidth: mac ? 70 : 82
    readonly property int rowMin: mac ? 24 : 32

    readonly property var algos: [
        { id: "md5", label: "MD5" }, { id: "sha1", label: "SHA-1" }, { id: "sha256", label: "SHA-256" },
        { id: "sha512", label: "SHA-512" }, { id: "sha3_256", label: "SHA3-256" }, { id: "sha3_512", label: "SHA3-512" },
        { id: "blake2b", label: "BLAKE2b" }
    ]

    property var job: ({ files: [], total: 0, done: 0, finished: false })
    readonly property var files: job.files || []
    readonly property int count: files.length || cfg.count || 0
    readonly property int ready: files.filter(f => f.state === "done").length
    readonly property bool finished: job.finished === true
    property var match: ({ status: "empty" })
    property string copied: ""
    property int counter: 0
    property var callbacks: ({})
    property bool loading: false
    property bool useExec: false
    property int lastReady: -1
    property real fitted: 0
    property bool matchBusy: false
    property bool matchAgain: false
    readonly property real chromeHeight: pad * 2 + (heading.visible ? heading.height + 14 : 0) + compareBox.height + footer.height + (mac ? 14 : 18) * 2

    title: "Checksums"
    color: bg
    width: mac ? 620 : 660
    height: mac ? 470 : 520
    minimumWidth: mac ? 480 : 520
    minimumHeight: 300
    visible: true

    function sh(s) {
        return "'" + String(s).replace(/'/g, "'\\''") + "'"
    }

    function run(cmd, cb) {
        const src = cmd + " #" + (counter++)
        callbacks[src] = cb
        exec.connectSource(src)
    }

    function apply(textData) {
        let v = null
        try { v = JSON.parse(textData) } catch (e) {}
        if (v === null || !Array.isArray(v.files))
            return
        const first = files.length === 0
        job = v
        if (first)
            Qt.callLater(fit)
        if (ready !== lastReady) {
            lastReady = ready
            if (compare.text.trim() !== "")
                compareNow()
            if (finished)
                Qt.callLater(fit)
        }
    }

    function poll() {
        if (statePath === "" || loading)
            return
        loading = true
        if (useExec) {
            run("cat " + sh(statePath), function (out) {
                loading = false
                win.apply(out)
            })
            return
        }
        const x = new XMLHttpRequest()
        x.onreadystatechange = function () {
            if (x.readyState !== XMLHttpRequest.DONE)
                return
            loading = false
            if (String(x.responseText || "") === "")
                useExec = true
            else
                win.apply(x.responseText)
        }
        try {
            x.open("GET", "file://" + statePath.split("/").map(encodeURIComponent).join("/"))
            x.send()
        } catch (e) {
            loading = false
            useExec = true
        }
    }

    function fit() {
        if (fitted > 0 && height > fitted + 1)
            return
        const want = Math.ceil(chromeHeight + sections.implicitHeight)
        const cap = Math.max(minimumHeight, Math.round(Screen.desktopAvailableHeight * 0.85))
        const h = Math.max(minimumHeight, Math.min(cap, want))
        if (h > height || fitted === 0)
            height = h
        fitted = height
    }

    function compareNow() {
        const t = compare.text
        if (t.trim() === "") {
            match = { status: "empty" }
            return
        }
        if (matchBusy) {
            matchAgain = true
            return
        }
        matchBusy = true
        run(sh(backend) + " match " + sh(statePath) + " -- " + sh(t.slice(0, 8192)), function (out) {
            matchBusy = false
            let v = null
            try { v = JSON.parse(out) } catch (e) {}
            if (v !== null && compare.text === t)
                match = v
            if (matchAgain || compare.text !== t) {
                matchAgain = false
                win.compareNow()
            }
        })
    }

    function copy(textData, key) {
        clip.text = textData
        clip.selectAll()
        clip.copy()
        clip.deselect()
        copied = key
        copiedTimer.restart()
    }

    function allText() {
        const w = 9
        const out = []
        files.forEach(f => {
            if (f.state !== "done")
                return
            const lines = [f.name]
            algos.forEach(a => lines.push((a.label + "         ").slice(0, w) + " " + f.hashes[a.id]))
            out.push(lines.join("\n"))
        })
        return out.join("\n\n") + "\n"
    }

    function size(n) {
        if (n < 1000)
            return n + (n === 1 ? " byte" : " bytes")
        const units = ["KB", "MB", "GB", "TB", "PB"]
        let v = n
        let u = ""
        for (let i = 0; i < units.length; i++) {
            v /= 1000
            u = units[i]
            if (v < 1000)
                break
        }
        return (v >= 100 ? v.toFixed(0) : v.toFixed(1)) + " " + u
    }

    function extension(name) {
        const i = String(name).lastIndexOf(".")
        return i > 0 && i >= String(name).length - 6 ? String(name).slice(i + 1).toUpperCase() : ""
    }

    function matchText() {
        const m = match
        if (m.status === "match")
            return count > 1 ? "Matches the " + m.label + " of “" + m.name + "”" : "Matches the " + m.label + " checksum"
        if (m.status === "nomatch")
            return count > 1 ? "Doesn’t match any of these files" : "Doesn’t match this file"
        if (m.status === "invalid")
            return "That doesn’t look like a checksum"
        if (m.status === "pending")
            return "Checking…"
        return ""
    }

    onActiveChanged: if (active && compare.text === "") keys.forceActiveFocus()
    Component.onCompleted: {
        requestActivate()
        keys.forceActiveFocus()
        poll()
    }

    P5.DataSource {
        id: exec
        engine: "executable"
        onNewData: (src, data) => {
            disconnectSource(src)
            const cb = win.callbacks[src]
            delete win.callbacks[src]
            if (cb)
                cb(String(data["stdout"]), data["exit code"])
        }
    }

    Timer {
        interval: 150
        repeat: true
        running: !win.finished && win.statePath !== ""
        onTriggered: win.poll()
    }
    Timer { id: copiedTimer; interval: 1400; onTriggered: win.copied = "" }
    Timer { id: compareTimer; interval: 120; onTriggered: win.compareNow() }

    TextEdit {
        id: clip
        width: 0
        height: 0
        opacity: 0
        activeFocusOnPress: false
    }

    component Btn: Rectangle {
        id: b
        property string label: ""
        property bool primary: false
        property bool active: true
        signal clicked()
        implicitWidth: Math.max(win.mac ? 80 : 96, t.implicitWidth + (win.mac ? 26 : 32))
        implicitHeight: win.mac ? 24 : win.windows ? 32 : 34
        radius: win.mac ? 6 : win.windows ? 4 : 8
        opacity: active ? 1 : 0.42
        color: primary ? (m.pressed ? win.fillPressed : m.containsMouse ? win.fillHover : win.fill)
                       : (m.pressed ? win.controlPressed : m.containsMouse ? win.controlHover : win.control)
        border.width: primary ? 0 : 1
        border.color: win.light ? win.lineStrong : "transparent"

        Rectangle {
            visible: win.mac && b.primary
            anchors.fill: parent
            radius: parent.radius
            gradient: Gradient {
                GradientStop { position: 0; color: Qt.rgba(1, 1, 1, 0.16) }
                GradientStop { position: 1; color: Qt.rgba(1, 1, 1, 0) }
            }
        }
        Text {
            id: t
            anchors.centerIn: parent
            text: b.label
            color: b.primary ? win.selectionText : win.text
            font.family: win.sans
            font.pixelSize: win.fontSize
            font.weight: !win.mac && b.primary ? Font.DemiBold : Font.Normal
        }
        MouseArea {
            id: m
            anchors.fill: parent
            anchors.topMargin: (b.height - Touch.hit(b.height)) / 2
            anchors.bottomMargin: (b.height - Touch.hit(b.height)) / 2
            hoverEnabled: true
            enabled: b.active
            onClicked: b.clicked()
        }
    }

    component Badge: Rectangle {
        id: badge
        property bool ok: true
        property int size: 14
        width: size
        height: size
        radius: size / 2
        color: ok ? win.goodFill : win.bad
        Text {
            anchors.centerIn: parent
            anchors.verticalCenterOffset: badge.ok ? 0 : -0.5
            text: badge.ok ? "✓" : "✕"
            color: "#ffffff"
            font.family: win.sans
            font.pixelSize: Math.round(badge.size * 0.66)
            font.weight: Font.Bold
        }
    }

    component CopyGlyph: Item {
        id: cg
        property color tint: win.sub
        width: 12
        height: 13
        Rectangle {
            x: 3
            y: 0
            width: 9
            height: 10
            radius: 2
            color: "transparent"
            border.width: 1.2
            border.color: cg.tint
        }
        Rectangle {
            x: 0
            y: 3
            width: 9
            height: 10
            radius: 2
            color: win.card
            border.width: 1.2
            border.color: cg.tint
        }
    }

    component FileGlyph: Canvas {
        id: glyph
        property bool folder: false
        property string ext: ""
        readonly property color edge: win.lineStrong
        readonly property color paper: win.light ? "#ffffff" : "#4a4a4a"
        readonly property color fold: win.light ? "#e4e4e4" : "#5e5e5e"
        width: win.mac ? 28 : 30
        height: win.mac ? 34 : 34
        onEdgeChanged: requestPaint()
        onPaperChanged: requestPaint()
        onFolderChanged: requestPaint()
        onPaint: {
            const c = getContext("2d")
            c.reset()
            const w = width, h = height
            if (folder) {
                const top = h * 0.24
                c.fillStyle = win.light ? "#4fa7ee" : "#3b8fd6"
                c.beginPath()
                c.moveTo(1.5, top + 3)
                c.lineTo(1.5, top - 2)
                c.quadraticCurveTo(1.5, top - 5, 4.5, top - 5)
                c.lineTo(w * 0.36, top - 5)
                c.lineTo(w * 0.44, top - 1)
                c.lineTo(w - 4.5, top - 1)
                c.quadraticCurveTo(w - 1.5, top - 1, w - 1.5, top + 2)
                c.lineTo(w - 1.5, top + 3)
                c.closePath()
                c.fill()
                c.fillStyle = win.light ? "#74bdf5" : "#5aa8ea"
                c.beginPath()
                c.moveTo(4.5, top + 1)
                c.lineTo(w - 4.5, top + 1)
                c.quadraticCurveTo(w - 1.5, top + 1, w - 1.5, top + 4)
                c.lineTo(w - 1.5, h - 7)
                c.quadraticCurveTo(w - 1.5, h - 4, w - 4.5, h - 4)
                c.lineTo(4.5, h - 4)
                c.quadraticCurveTo(1.5, h - 4, 1.5, h - 7)
                c.lineTo(1.5, top + 4)
                c.quadraticCurveTo(1.5, top + 1, 4.5, top + 1)
                c.closePath()
                c.fill()
                return
            }
            const f = 8
            const l = 3.5, r = w - 3.5, t = 0.5, b = h - 0.5
            c.beginPath()
            c.moveTo(l + 2, t)
            c.lineTo(r - f, t)
            c.lineTo(r, t + f)
            c.lineTo(r, b - 2)
            c.quadraticCurveTo(r, b, r - 2, b)
            c.lineTo(l + 2, b)
            c.quadraticCurveTo(l, b, l, b - 2)
            c.lineTo(l, t + 2)
            c.quadraticCurveTo(l, t, l + 2, t)
            c.closePath()
            c.fillStyle = paper
            c.fill()
            c.lineWidth = 1
            c.strokeStyle = edge
            c.stroke()
            c.beginPath()
            c.moveTo(r - f, t)
            c.lineTo(r - f, t + f - 1.5)
            c.quadraticCurveTo(r - f, t + f, r - f + 1.5, t + f)
            c.lineTo(r, t + f)
            c.closePath()
            c.fillStyle = fold
            c.fill()
            c.stroke()
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 4
            visible: !glyph.folder && glyph.ext !== ""
            width: parent.width - 8
            horizontalAlignment: Text.AlignHCenter
            text: glyph.ext
            elide: Text.ElideRight
            color: win.sub
            font.family: win.sans
            font.pixelSize: 7
            font.weight: Font.Bold
        }
    }

    Item {
        id: keys
        anchors.fill: parent
        focus: true
        Keys.onPressed: event => {
            const cmd = event.modifiers & (Qt.ControlModifier | Qt.MetaModifier)
            if (event.key === Qt.Key_Escape || (event.key === Qt.Key_W && cmd)) {
                win.close()
            } else if (event.key === Qt.Key_C && cmd && win.ready > 0) {
                win.copy(win.allText(), "all")
            } else if (event.key === Qt.Key_V && cmd) {
                compare.forceActiveFocus()
                compare.selectAll()
                compare.paste()
            } else {
                return
            }
            event.accepted = true
        }
        MouseArea {
            anchors.fill: parent
            onPressed: keys.forceActiveFocus()
        }
    }

    Item {
        id: body
        anchors.fill: parent
        anchors.margins: win.pad

        Text {
            id: heading
            visible: !win.mac
            width: parent.width
            height: visible ? implicitHeight : 0
            text: "Checksums"
            color: win.text
            font.family: win.sans
            font.pixelSize: win.windows ? 20 : 18
            font.weight: win.windows ? Font.DemiBold : Font.Bold
        }

        Flickable {
            id: flick
            anchors.top: heading.bottom
            anchors.topMargin: heading.visible ? 14 : 0
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: compareBox.top
            anchors.bottomMargin: win.mac ? 14 : 18
            contentWidth: width
            contentHeight: sections.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            clip: true

            Column {
                id: sections
                width: flick.width - (flick.contentHeight > flick.height ? 10 : 0)
                spacing: win.mac ? 18 : 22
                onImplicitHeightChanged: if (win.files.length > 0) Qt.callLater(win.fit)

                Repeater {
                    model: win.count

                    Column {
                        id: section
                        required property int index
                        readonly property var f: win.files[index] || ({ name: "", state: "waiting", size: 0, done: 0, hashes: {}, checks: [], error: "" })
                        readonly property bool done: f.state === "done"
                        readonly property bool busy: f.state === "waiting" || f.state === "hashing"
                        readonly property bool failed: f.state === "error" || f.state === "skipped"
                        width: sections.width
                        spacing: win.mac ? 8 : 10

                        Item {
                            width: parent.width
                            height: Math.max(glyph.height, info.implicitHeight)

                            FileGlyph {
                                id: glyph
                                anchors.verticalCenter: parent.verticalCenter
                                folder: section.f.kind === "folder"
                                ext: win.extension(section.f.name)
                            }
                            Column {
                                id: info
                                anchors.left: glyph.right
                                anchors.leftMargin: win.mac ? 8 : 12
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                spacing: 3
                                Text {
                                    width: parent.width
                                    text: section.f.name
                                    elide: Text.ElideMiddle
                                    color: win.text
                                    font.family: win.sans
                                    font.pixelSize: win.fontSize
                                    font.weight: Font.DemiBold
                                }
                                Text {
                                    width: parent.width
                                    text: section.failed ? section.f.error
                                        : section.f.state === "hashing" ? "Calculating… " + win.size(section.f.done) + " of " + win.size(section.f.size)
                                        : section.f.state === "waiting" ? (win.files.length ? "Waiting…" : "")
                                        : win.size(section.f.size)
                                    wrapMode: Text.Wrap
                                    color: section.f.state === "error" ? win.bad : win.sub
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize
                                }
                                Rectangle {
                                    visible: section.f.state === "hashing" && section.f.size > 0
                                    width: parent.width
                                    height: win.mac ? 5 : 4
                                    radius: height / 2
                                    color: win.hover
                                    border.width: win.mac && win.light ? 0.5 : 0
                                    border.color: win.line
                                    Rectangle {
                                        width: Math.max(parent.height, parent.width * Math.min(1, section.f.done / Math.max(1, section.f.size)))
                                        height: parent.height
                                        radius: parent.radius
                                        color: win.fill
                                        Behavior on width { NumberAnimation { duration: 140 } }
                                    }
                                }
                            }
                        }

                        Rectangle {
                            id: table
                            visible: !section.failed
                            width: parent.width
                            height: rows.implicitHeight + 2
                            radius: win.mac ? 6 : win.windows ? 4 : 10
                            color: win.card
                            border.width: 1
                            border.color: win.line
                            clip: true
                            layer.enabled: true
                            layer.smooth: true
                            layer.effect: MultiEffect { maskEnabled: true; maskSource: roundMask1; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                            Rectangle { id: roundMask1; width: parent.width; height: parent.height; radius: parent.radius; visible: false; layer.enabled: true }

                            Column {
                                id: rows
                                x: 1
                                y: 1
                                width: parent.width - 2

                                Repeater {
                                    model: win.algos.length

                                    Item {
                                        id: row
                                        required property int index
                                        readonly property var algo: win.algos[index]
                                        readonly property string value: (section.f.hashes || {})[algo.id] || ""
                                        readonly property int length: [32, 40, 64, 128, 64, 128, 128][index]
                                        readonly property bool hit: win.match.status === "match" && win.match.file === section.index && win.match.algo === algo.id
                                        readonly property string key: section.index + ":" + algo.id
                                        readonly property int inset: Touch.pick(win.mac ? 5 : 7, Math.max(win.mac ? 5 : 7, Math.round((Touch.target - valueText.contentHeight) / 2)))
                                        width: rows.width
                                        height: Math.max(win.rowMin, valueText.contentHeight + row.inset * 2)

                                        Rectangle {
                                            anchors.fill: parent
                                            radius: row.index === 0 || row.index === win.algos.length - 1 ? table.radius - 1 : 0
                                            color: row.hit ? win.goodTint : win.mac && row.index % 2 === 1 ? win.stripe : "transparent"
                                            Rectangle {
                                                visible: row.index === 0 && parent.radius > 0
                                                anchors.bottom: parent.bottom
                                                width: parent.width
                                                height: parent.radius
                                                color: parent.color
                                            }
                                            Rectangle {
                                                visible: row.index === win.algos.length - 1 && parent.radius > 0
                                                width: parent.width
                                                height: parent.radius
                                                color: parent.color
                                            }
                                        }
                                        Rectangle {
                                            visible: !win.mac && row.index > 0
                                            x: 12
                                            width: parent.width - 24
                                            height: 1
                                            color: win.line
                                        }

                                        Text {
                                            id: label
                                            x: win.mac ? 10 : 14
                                            y: row.inset
                                            width: win.labelWidth
                                            height: valueText.lineHeightPx
                                            verticalAlignment: Text.AlignVCenter
                                            text: row.algo.label
                                            color: row.hit ? win.good : win.sub
                                            font.family: win.sans
                                            font.pixelSize: win.smallSize
                                            font.weight: row.hit ? Font.DemiBold : Font.Medium
                                        }

                                        TextEdit {
                                            id: valueText
                                            readonly property real lineHeightPx: fm.height
                                            anchors.left: label.right
                                            width: Math.min(copyButton.x - 8 - label.x - label.width, Math.ceil(fm.advanceWidth("0".repeat(64))) + 2)
                                            y: row.inset
                                            opacity: row.value !== "" ? 1 : 0
                                            text: row.value !== "" ? row.value : "0".repeat(row.length)
                                            readOnly: true
                                            selectByMouse: row.value !== ""
                                            activeFocusOnPress: row.value !== ""
                                            wrapMode: TextEdit.WrapAnywhere
                                            color: row.hit ? win.good : win.text
                                            selectionColor: win.selection
                                            selectedTextColor: win.selectionText
                                            font.family: win.mono
                                            font.pixelSize: win.monoSize
                                            FontMetrics { id: fm; font: valueText.font }
                                        }
                                        Item {
                                            visible: row.value === ""
                                            anchors.fill: valueText
                                            SequentialAnimation on opacity {
                                                running: section.busy && row.value === ""
                                                loops: Animation.Infinite
                                                NumberAnimation { from: 1; to: 0.45; duration: 700; easing.type: Easing.InOutSine }
                                                NumberAnimation { from: 0.45; to: 1; duration: 700; easing.type: Easing.InOutSine }
                                            }
                                            Repeater {
                                                model: Math.max(1, valueText.lineCount)
                                                Rectangle {
                                                    required property int index
                                                    y: index * valueText.lineHeightPx + (valueText.lineHeightPx - height) / 2
                                                    width: index < valueText.lineCount - 1 ? valueText.contentWidth : Math.min(valueText.width, valueText.contentWidth) * (valueText.lineCount > 1 ? 1 : 0.92)
                                                    height: win.mac ? 8 : 9
                                                    radius: height / 2
                                                    color: win.hover
                                                }
                                            }
                                        }

                                        Rectangle {
                                            id: copyButton
                                            anchors.right: parent.right
                                            anchors.rightMargin: win.mac ? 6 : 8
                                            y: valueText.y + Math.round((valueText.lineHeightPx - height) / 2)
                                            width: win.mac ? 22 : 26
                                            height: win.mac ? 20 : 24
                                            radius: win.mac ? 5 : 4
                                            opacity: row.value !== "" ? 1 : 0.35
                                            color: copyMouse.pressed ? win.controlPressed : copyMouse.containsMouse ? win.hover : "transparent"
                                            CopyGlyph {
                                                anchors.centerIn: parent
                                                visible: win.copied !== row.key
                                                tint: copyMouse.containsMouse ? win.text : win.sub
                                            }
                                            Text {
                                                anchors.centerIn: parent
                                                visible: win.copied === row.key
                                                text: "✓"
                                                color: win.good
                                                font.family: win.sans
                                                font.pixelSize: 13
                                                font.weight: Font.Bold
                                            }
                                            MouseArea {
                                                id: copyMouse
                                                anchors.fill: parent
                                                anchors.leftMargin: (copyButton.width - Touch.hit(copyButton.width)) / 2
                                                anchors.rightMargin: (copyButton.width - Touch.hit(copyButton.width)) / 2
                                                anchors.topMargin: (copyButton.height - Touch.hit(copyButton.height)) / 2
                                                anchors.bottomMargin: (copyButton.height - Touch.hit(copyButton.height)) / 2
                                                hoverEnabled: true
                                                enabled: row.value !== ""
                                                onClicked: win.copy(row.value, row.key)
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        Repeater {
                            model: (section.f.checks || []).length

                            Item {
                                id: check
                                required property int index
                                readonly property var c: section.f.checks[index] || ({ ok: true, source: "", label: "" })
                                width: section.width
                                height: Math.max(16, checkText.implicitHeight)

                                Badge {
                                    id: checkBadge
                                    x: win.mac ? 2 : 4
                                    anchors.verticalCenter: parent.verticalCenter
                                    ok: check.c.ok
                                }
                                Text {
                                    id: checkText
                                    anchors.left: checkBadge.right
                                    anchors.leftMargin: 7
                                    anchors.right: parent.right
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: check.c.ok ? "Verified: matches the " + check.c.label + " in “" + check.c.source + "”"
                                                     : "Doesn’t match the " + check.c.label + " in “" + check.c.source + "”. The file may be damaged or changed."
                                    wrapMode: Text.Wrap
                                    color: check.c.ok ? win.text : win.bad
                                    font.family: win.sans
                                    font.pixelSize: win.smallSize + 1
                                }
                            }
                        }
                    }
                }
            }
        }

        Rectangle {
            id: scrollBar
            visible: flick.contentHeight > flick.height
            anchors.right: flick.right
            y: flick.y + flick.visibleArea.yPosition * flick.height
            width: win.mac ? 6 : 4
            height: Math.max(24, flick.visibleArea.heightRatio * flick.height)
            radius: width / 2
            color: win.faint
            opacity: flick.moving || scrollHover.containsMouse ? 1 : 0.6
        }
        MouseArea {
            id: scrollHover
            anchors.fill: flick
            hoverEnabled: true
            acceptedButtons: Qt.NoButton
        }

        Column {
            id: compareBox
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: footer.top
            anchors.bottomMargin: win.mac ? 14 : 18
            spacing: 6

            Text {
                text: win.windows ? "Compare with a checksum" : "Compare with a Checksum"
                color: win.text
                font.family: win.sans
                font.pixelSize: win.smallSize + 1
                font.weight: win.mac ? Font.Medium : Font.DemiBold
            }

            Rectangle {
                id: fieldBox
                width: parent.width
                height: Touch.hit(win.mac ? 24 : win.windows ? 32 : 34)
                radius: win.mac ? 5 : win.windows ? 4 : 8
                color: win.match.status === "match" ? Qt.tint(win.field, win.goodTint)
                     : win.match.status === "nomatch" || win.match.status === "invalid" ? Qt.tint(win.field, win.badTint) : win.field
                border.width: 1
                border.color: win.match.status === "match" ? win.good
                            : win.match.status === "nomatch" || win.match.status === "invalid" ? win.bad
                            : win.mac && compare.activeFocus ? win.fill : win.light ? win.lineStrong : win.line

                Rectangle {
                    visible: win.mac && compare.activeFocus && win.match.status !== "match" && win.match.status !== "nomatch" && win.match.status !== "invalid"
                    anchors.fill: parent
                    anchors.margins: -3
                    radius: parent.radius + 3
                    color: "transparent"
                    border.width: 3
                    border.color: Qt.rgba(win.fill.r, win.fill.g, win.fill.b, 0.4)
                }
                Rectangle {
                    visible: win.windows
                    anchors.bottom: parent.bottom
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.margins: 1
                    height: compare.activeFocus ? 2 : 1
                    radius: 1
                    color: compare.activeFocus ? win.fill : win.lineStrong
                }

                Badge {
                    id: fieldBadge
                    visible: win.match.status === "match" || win.match.status === "nomatch"
                    anchors.left: parent.left
                    anchors.leftMargin: win.mac ? 6 : 9
                    anchors.verticalCenter: parent.verticalCenter
                    ok: win.match.status === "match"
                }

                TextInput {
                    id: compare
                    anchors.left: fieldBadge.visible ? fieldBadge.right : parent.left
                    anchors.leftMargin: fieldBadge.visible ? 6 : (win.mac ? 7 : 10)
                    anchors.right: fieldAction.left
                    anchors.rightMargin: 6
                    anchors.verticalCenter: parent.verticalCenter
                    clip: true
                    selectByMouse: true
                    color: win.text
                    selectionColor: win.selection
                    selectedTextColor: win.selectionText
                    font.family: win.mono
                    font.pixelSize: win.monoSize + 1
                    onTextChanged: {
                        if (text.trim() === "")
                            win.match = { status: "empty" }
                        compareTimer.restart()
                    }
                    Keys.onEscapePressed: event => {
                        if (text !== "")
                            text = ""
                        else
                            win.close()
                        event.accepted = true
                    }
                    Keys.onReturnPressed: win.compareNow()

                    Text {
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        visible: compare.text === ""
                        text: "Paste the checksum from the download page"
                        elide: Text.ElideRight
                        color: win.faint
                        font.family: win.sans
                        font.pixelSize: win.fontSize
                    }
                }

                Rectangle {
                    id: fieldAction
                    anchors.right: parent.right
                    anchors.rightMargin: win.mac ? 3 : 4
                    anchors.verticalCenter: parent.verticalCenter
                    width: compare.text === "" ? pasteLabel.implicitWidth + 14 : height
                    height: parent.height - (win.mac ? 6 : 8)
                    radius: win.mac ? 4 : win.windows ? 3 : 6
                    color: actionMouse.pressed ? win.controlPressed : actionMouse.containsMouse ? win.hover : "transparent"
                    Text {
                        id: pasteLabel
                        anchors.centerIn: parent
                        visible: compare.text === ""
                        text: "Paste"
                        color: win.fill
                        font.family: win.sans
                        font.pixelSize: win.smallSize + 1
                        font.weight: Font.Medium
                    }
                    Rectangle {
                        visible: compare.text !== ""
                        anchors.centerIn: parent
                        width: 14
                        height: 14
                        radius: 7
                        color: win.faint
                        Text {
                            anchors.centerIn: parent
                            anchors.verticalCenterOffset: -0.5
                            text: "✕"
                            color: win.light ? "#ffffff" : "#1e1e1e"
                            font.family: win.sans
                            font.pixelSize: 9
                            font.weight: Font.Bold
                        }
                    }
                    MouseArea {
                        id: actionMouse
                        anchors.fill: parent
                        anchors.leftMargin: (fieldAction.width - Touch.hit(fieldAction.width)) / 2
                        anchors.rightMargin: (fieldAction.width - Touch.hit(fieldAction.width)) / 2
                        anchors.topMargin: (fieldAction.height - Touch.hit(fieldAction.height)) / 2
                        anchors.bottomMargin: (fieldAction.height - Touch.hit(fieldAction.height)) / 2
                        hoverEnabled: true
                        onClicked: {
                            if (compare.text === "") {
                                compare.forceActiveFocus()
                                compare.paste()
                            } else {
                                compare.text = ""
                                compare.forceActiveFocus()
                            }
                        }
                    }
                }
            }

        }

        Item {
            id: footer
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: doneButton.implicitHeight

            readonly property bool verdict: win.matchText() !== ""
            readonly property bool decided: win.match.status === "match" || win.match.status === "nomatch"

            Badge {
                id: footerBadge
                visible: footer.decided
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                size: 16
                ok: win.match.status === "match"
            }
            Text {
                anchors.left: footer.decided ? footerBadge.right : parent.left
                anchors.leftMargin: footer.decided ? 7 : 0
                anchors.right: buttons.left
                anchors.rightMargin: 12
                anchors.verticalCenter: parent.verticalCenter
                text: footer.verdict ? win.matchText()
                      : win.copied === "all" ? "Copied all checksums."
                      : win.count > 1 && !win.finished && win.job.total > 0 ? Math.min(100, Math.floor(100 * win.job.done / Math.max(1, win.job.total))) + "% of " + win.size(win.job.total) : ""
                elide: Text.ElideRight
                color: !footer.verdict ? win.sub : win.match.status === "match" ? win.good : win.match.status === "pending" ? win.sub : win.bad
                font.family: win.sans
                font.pixelSize: footer.verdict ? win.fontSize : win.smallSize
                font.weight: footer.decided ? Font.DemiBold : Font.Normal
            }

            Row {
                id: buttons
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                spacing: win.mac ? 12 : 8
                Btn {
                    label: win.copied === "all" ? "Copied" : win.windows ? "Copy all" : "Copy All"
                    active: win.ready > 0
                    onClicked: win.copy(win.allText(), "all")
                }
                Btn {
                    id: doneButton
                    label: win.mac ? "Done" : "Close"
                    primary: win.mac
                    onClicked: win.close()
                }
            }
        }
    }
}
