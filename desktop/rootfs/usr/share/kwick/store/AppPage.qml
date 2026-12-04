import QtQuick
import QtQuick.Effects
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    property string key
    property var seed: ({})
    property var d: ({})
    property bool loading: true
    property string error: ""
    property bool moreDesc: false
    readonly property var a: Object.assign({}, seed, d, { key: page.key })
    readonly property bool archLike: a.src === "arch" || a.src === "aur"
    readonly property bool vendor: a.src === "vendor"
    readonly property bool efficient: typeof Platform !== "undefined" && Platform.efficient === true
    readonly property var perms: d.permissions || []
    readonly property var sec: d.security || null
    readonly property var sandbox: d.sandbox || null
    readonly property string version: d.installedVer && d.remoteVer && d.installedVer !== d.remoteVer ? d.installedVer + " → " + d.remoteVer : (d.remoteVer || d.installedVer || a.ver || "")
    readonly property string sizeText: d.download ? d.download : d.installedSize || ""
    readonly property var catNames: ({ AudioVideo: "Music & Video", Audio: "Music & Audio", Video: "Video", Graphics: "Graphics & Design", Development: "Developer Tools", Game: "Games", Network: "Internet", Office: "Productivity", Utility: "Utilities", System: "System", Education: "Education", Science: "Science", Settings: "Settings", AI: "AI Agents" })
    readonly property string category: {
        var c = (a.cats || []).filter(function (c) { return ["GTK", "Qt", "KDE", "GNOME"].indexOf(c) < 0 })
        for (var i = 0; i < c.length; i++)
            if (catNames[c[i]]) return catNames[c[i]]
        return c[0] || ""
    }
    spacing: Look.mac ? 22 : 20

    function load(quiet) {
        if (!quiet) {
            page.loading = true
            page.error = ""
        }
        Store.call("app " + Store.q(page.key), function (j) {
            page.loading = false
            if (quiet && (!j || j.error)) return
            if (!j || j.error) {
                page.error = j && j.error ? j.error : "Could not load this app."
                return
            }
            page.d = j
            if (j.installed !== undefined) Store.mark(page.key, !!j.installed)
        })
    }

    Component.onCompleted: load()
    onKeyChanged: { d = ({}); load() }

    Connections {
        target: Store
        function onChanged(k) { if (k === page.key) page.load() }
        function onResync() { page.load(true) }
    }

    function niceLicense(l) {
        l = String(l || "")
        if (/^LicenseRef-proprietary/i.test(l)) return "Proprietary"
        if (/^LicenseRef-/i.test(l)) return "Custom licence"
        return l
    }

    function riskTint(r) {
        return r === "high" ? Look.bad : r === "medium" ? Look.warn : Look.good
    }

    component Label: Text {
        color: Look.sub
        font.family: Look.sans
        font.pixelSize: 12
    }

    component Head: Text {
        color: Look.text
        font.family: Look.display
        font.pixelSize: Look.section
        font.weight: Look.win ? Font.DemiBold : Font.Bold
    }

    component Card: Rectangle {
        default property alias content: col.data
        property real pad: page.width < 460 ? 12 : 16
        Layout.fillWidth: true
        implicitHeight: col.implicitHeight + pad * 2
        radius: Look.radius
        color: Look.card
        border.width: Look.mac ? 0 : 1
        border.color: Look.cardStroke
        ColumnLayout {
            id: col
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: parent.pad
            spacing: 10
        }
    }

    GridLayout {
        Layout.fillWidth: true
        columns: 2
        columnSpacing: page.width < 480 ? 14 : (Look.mac ? 22 : 20)
        rowSpacing: page.width < 480 ? 12 : 4

        AppIcon {
            readonly property int iconDim: page.width < 500 ? 72 : (Look.win ? 96 : 128)
            Layout.rowSpan: page.width < 480 ? 1 : 2
            Layout.preferredWidth: iconDim
            Layout.preferredHeight: iconDim
            Layout.alignment: Qt.AlignTop
            size: iconDim
            source: page.a.icon || ""
            name: page.a.name || ""
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            spacing: Look.mac ? 3 : 4
            RowLayout {
                spacing: 8
                Layout.fillWidth: true
                Text {
                    Layout.fillWidth: page.width < 480
                    Layout.preferredWidth: page.width < 480 ? -1 : implicitWidth
                    Layout.minimumWidth: Math.min(implicitWidth, 120)
                    text: page.a.name || ""
                    color: Look.text
                    font.family: Look.display
                    font.pixelSize: page.width < 480 ? 22 : (Look.mac ? 28 : Look.win ? 28 : 26)
                    font.weight: Look.win ? Font.DemiBold : Font.Bold
                    wrapMode: page.width < 480 ? Text.WordWrap : Text.NoWrap
                    maximumLineCount: 2
                    elide: Text.ElideRight
                }
                Glyph { visible: !!page.a.verified; name: "verified"; size: 20; stroke: 1.6; color: Look.accentText }
                Item { visible: page.width >= 480; Layout.fillWidth: true }
            }
            Text {
                Layout.fillWidth: true
                visible: text !== ""
                text: page.a.summary || ""
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: page.width < 480 ? 13 : (Look.mac ? 15 : 14)
                wrapMode: page.width < 480 ? Text.WordWrap : Text.NoWrap
                maximumLineCount: page.width < 480 ? 2 : 1
                elide: Text.ElideRight
            }
            Text {
                Layout.fillWidth: true
                visible: text !== "" && !page.vendor
                text: page.a.dev || ""
                color: Look.mac ? Look.accentText : Look.sub
                font.family: Look.sans
                font.pixelSize: 13
                elide: Text.ElideRight
            }
            Flow {
                visible: page.vendor
                Layout.fillWidth: true
                spacing: 6
                Glyph { name: "verified"; size: 15; stroke: 1.7; color: Look.sourceTint("vendor") }
                Text {
                    text: "From " + (page.a.vendor || "the vendor")
                    color: Look.sourceTint("vendor")
                    font.family: Look.sans
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                }
                Text {
                    text: "·  official repository"
                    color: Look.sub
                    font.family: Look.sans
                    font.pixelSize: 13
                }
            }
            Text {
                Layout.fillWidth: true
                visible: Look.win && text !== ""
                text: [Look.sourceLabel(page.a.src, page.a), page.sizeText, page.version, page.sandbox ? page.sandbox.rating : ""].filter(function (x) { return x }).join("   ·   ")
                color: Look.faint
                font.family: Look.sans
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }

        Flow {
            Layout.fillWidth: true
            Layout.columnSpan: page.width < 480 ? 2 : 1
            Layout.topMargin: page.width < 480 ? 2 : (Look.mac ? 6 : 4)
            spacing: 10
            GetButton { app: page.a; big: true }
            Btn {
                visible: Store.isInstalled(page.a) && !Store.ops[page.key] && !page.d.system
                text: "Remove…"
                danger: !Look.mac
                flat: Look.mac
                onClicked: page.ApplicationWindow.window.confirmRemove(page.a)
            }
            Btn {
                visible: !!page.d.update && !Store.ops[page.key]
                text: "Update"
                primary: true
                onClicked: Store.update(page.a)
            }
            Text {
                visible: !!page.d.system
                height: Touch.hit(30)
                verticalAlignment: Text.AlignVCenter
                text: "Included with KwickOS"
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 12
            }
            Text {
                visible: page.vendor && !Store.isInstalled(page.a) && !Store.ops[page.key] && !!page.d.packages
                height: Touch.hit(30)
                verticalAlignment: Text.AlignVCenter
                text: page.d.repoOn ? "The " + (page.a.vendor || "") + " repository is on" : "Adds the " + (page.a.vendor || "") + " repository"
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 12
            }
            Text {
                visible: !!Store.ops[page.key]
                height: Touch.hit(30)
                verticalAlignment: Text.AlignVCenter
                text: Store.ops[page.key] ? Store.ops[page.key].message || "" : ""
                color: Look.sub
                font.family: Look.sans
                font.pixelSize: 12
                width: Math.min(implicitWidth, Math.max(120, page.width - 140))
                elide: Text.ElideRight
            }
        }
    }

    Flow {
        Layout.fillWidth: true
        visible: (page.d.alts || []).length > 0 || page.archLike || page.a.src === "flathub" || page.a.src === "apt" || page.a.src === "nix" || page.vendor
        spacing: 8
        Repeater {
            model: [{ key: page.key, src: page.a.src, vendor: page.a.vendor || "", ver: page.d.remoteVer || page.a.ver || "", installed: Store.isInstalled(page.a), current: true }].concat(page.d.alts || [])
            delegate: Rectangle {
                id: chip
                required property var modelData
                implicitWidth: chipRow.implicitWidth + 20
                implicitHeight: 30
                radius: Look.win ? 4 : 15
                color: modelData.current ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, Look.light ? 0.12 : 0.22) : chipArea.containsMouse ? Look.hover : "transparent"
                border.width: 1
                border.color: modelData.current ? Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.6) : Look.line
                RowLayout {
                    id: chipRow
                    anchors.centerIn: parent
                    spacing: 6
                    Rectangle { implicitWidth: 8; implicitHeight: 8; radius: 4; color: Look.sourceTint(chip.modelData.src) }
                    Text { text: (chip.modelData.src === "vendor" && chip.modelData.vendor ? "From " + chip.modelData.vendor : Look.sourceName(chip.modelData.src)) + (chip.modelData.ver ? "  " + chip.modelData.ver : ""); color: Look.text; font.family: Look.sans; font.pixelSize: 12 }
                    Glyph { visible: chip.modelData.installed; name: "check"; size: 12; stroke: 2; color: Look.good }
                }
                MouseArea {
                    id: chipArea
                    anchors.fill: parent
                    anchors.topMargin: (chip.height - Touch.hit(chip.height)) / 2
                    anchors.bottomMargin: (chip.height - Touch.hit(chip.height)) / 2
                    hoverEnabled: true
                    cursorShape: chip.modelData.current ? Qt.ArrowCursor : Qt.PointingHandCursor
                    onClicked: if (!chip.modelData.current) page.ApplicationWindow.window.openApp({ key: chip.modelData.key, src: chip.modelData.src, name: page.a.name, icon: page.a.icon }, true)
                }
            }
        }
    }

    Text {
        visible: page.vendor && !!page.d.hint
        Layout.fillWidth: true
        text: page.d.hint || ""
        color: Look.sub
        font.family: Look.sans
        font.pixelSize: 12
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
    }

    Rectangle { visible: Look.mac; Layout.fillWidth: true; height: 1; color: Look.line }

    Item {
        id: strip
        visible: !Look.win
        Layout.fillWidth: true
        readonly property bool scroll: width > 0 && width < 520
        readonly property real cellH: Look.mac ? 64 : 96
        implicitHeight: cellH + (scroll ? 10 : 0)
        readonly property var cells: [
            { label: "SIZE", value: page.sizeText || "—", sub: page.d.download ? "download" : page.d.installedSize ? "installed" : "", glyph: "size" },
            { label: "VERSION", value: page.version || "—", sub: page.d.update ? "update available" : "", glyph: "tag" },
            { label: "SOURCE", value: Look.sourceLabel(page.a.src, page.a), sub: page.a.src === "flathub" ? (page.a.verified ? "verified" : "community") : page.a.src === "apt" ? (page.d.section || "") : page.vendor ? "official repo" : page.a.repo && page.a.repo !== page.a.src ? page.a.repo : page.a.src === "aur" ? "user repository" : "", glyph: "download" },
            { label: "SANDBOX", value: !page.sandbox ? "—" : page.a.src !== "flathub" ? "None" : page.sandbox.level >= 2 ? "Weak" : page.sandbox.level === 1 ? "Partial" : "Strict", sub: !page.sandbox ? "" : (page.d.permissions || []).length ? page.d.permissions.length + (page.d.permissions.length === 1 ? " permission" : " permissions") : page.sandbox.rating, glyph: "shield" },
            { label: page.archLike ? "RISK" : "LICENSE", value: page.archLike ? (page.d.risk || page.a.risk || "—") : (page.niceLicense(page.d.license || page.a.license) || "—").split(" ")[0], sub: page.archLike ? (page.d.cve || []).length + " known CVEs" : "", glyph: "lock" }
        ]
        Flickable {
            anchors.fill: parent
            contentWidth: Math.max(width, stripRow.implicitWidth)
            contentHeight: strip.cellH
            interactive: strip.scroll
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.horizontal: ScrollBar { policy: strip.scroll ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }
            Row {
                id: stripRow
                spacing: 0
                Repeater {
                    model: strip.cells
                    delegate: Item {
                        id: cell
                        required property var modelData
                        required property int index
                        width: strip.scroll ? Math.max(104, Math.round(strip.width / 3.4)) : strip.width / strip.cells.length
                        height: strip.cellH
                        Rectangle {
                            visible: Look.mac && cell.index > 0
                            width: 1
                            height: 40
                            anchors.verticalCenter: parent.verticalCenter
                            color: Look.line
                        }
                        Rectangle {
                            visible: Look.gnu
                            anchors.fill: parent
                            anchors.leftMargin: cell.index > 0 ? 5 : 0
                            anchors.rightMargin: cell.index < strip.cells.length - 1 ? 5 : 0
                            radius: 12
                            color: Look.card
                            border.width: 1
                            border.color: Look.cardStroke
                        }
                        ColumnLayout {
                            anchors.centerIn: parent
                            width: parent.width - 16
                            spacing: Look.mac ? 3 : 4
                            Text { visible: Look.mac; Layout.alignment: Qt.AlignHCenter; text: cell.modelData.label; color: Look.faint; font.family: Look.sans; font.pixelSize: 10; font.weight: Font.Bold; font.letterSpacing: 0.5 }
                            Rectangle {
                                visible: Look.gnu
                                Layout.alignment: Qt.AlignHCenter
                                implicitWidth: 32
                                implicitHeight: 32
                                radius: 16
                                color: cell.modelData.label === "SANDBOX" && page.sandbox ? (page.sandbox.level >= 2 ? Look.badBg : page.sandbox.level === 1 ? Look.warnBg : Look.goodBg) : Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.15)
                                Glyph { anchors.centerIn: parent; name: cell.modelData.glyph; size: 17; stroke: 1.8; color: cell.modelData.label === "SANDBOX" && page.sandbox ? (page.sandbox.level >= 2 ? Look.bad : page.sandbox.level === 1 ? Look.warn : Look.good) : Look.accentText }
                            }
                            Text { Layout.alignment: Qt.AlignHCenter; Layout.maximumWidth: parent.width; text: cell.modelData.value; color: Look.mac ? Look.sub : Look.text; font.family: Look.sans; font.pixelSize: Look.mac ? 17 : 14; font.weight: Font.Bold; elide: Text.ElideRight; font.capitalization: cell.modelData.label === "RISK" ? Font.Capitalize : Font.MixedCase }
                            Text { Layout.alignment: Qt.AlignHCenter; Layout.maximumWidth: parent.width; text: Look.gnu ? cell.modelData.label.charAt(0) + cell.modelData.label.slice(1).toLowerCase() + (cell.modelData.sub ? " · " + cell.modelData.sub : "") : cell.modelData.sub; visible: Look.mac || text !== ""; color: Look.faint; font.family: Look.sans; font.pixelSize: 11; elide: Text.ElideRight }
                        }
                    }
                }
            }
        }
    }

    Rectangle { visible: Look.mac; Layout.fillWidth: true; height: 1; color: Look.line }

    Text {
        visible: page.loading && !page.d.name
        text: "Loading…"
        color: Look.sub
        font.family: Look.sans
        font.pixelSize: 13
    }

    Text {
        visible: page.error !== ""
        Layout.fillWidth: true
        text: page.error
        color: Look.bad
        font.family: Look.sans
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }

    ListView {
        id: shots
        visible: (page.a.shots || []).length > 0
        Layout.fillWidth: true
        Layout.preferredHeight: page.width < 480 ? 216 : (Look.gnu ? 360 : 300)
        orientation: ListView.Horizontal
        spacing: page.width < 480 ? 10 : 14
        clip: true
        flickDeceleration: Touch.pick(1500, 2600)
        boundsBehavior: Flickable.StopAtBounds
        model: page.a.shots || []
        ScrollBar.horizontal: ScrollBar { policy: ScrollBar.AsNeeded }
        delegate: Rectangle {
            id: sh
            required property var modelData
            height: shots.height - 14
            width: img.status === Image.Ready && img.implicitHeight > 0 ? Math.min(shots.width * 0.88, height * img.implicitWidth / img.implicitHeight) : Math.min(shots.width * 0.88, height * 16 / 10)
            radius: Look.mac ? 10 : 8
            color: Look.card
            clip: page.efficient
            Image {
                id: img
                anchors.fill: parent
                source: sh.modelData.thumb
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                cache: true
                sourceSize.width: page.efficient ? 640 : 1200
                sourceSize.height: page.efficient ? 420 : 760
                smooth: !page.efficient
                mipmap: !page.efficient
                layer.enabled: !page.efficient
                layer.smooth: !page.efficient
                layer.effect: MultiEffect {
                    maskEnabled: true
                    maskSource: shMask
                    maskThresholdMin: 0.5
                    maskSpreadAtMin: 1.0
                }
            }
            Rectangle {
                id: shMask
                visible: false
                layer.enabled: !page.efficient
                layer.smooth: !page.efficient
                width: img.width
                height: img.height
                radius: sh.radius
                antialiasing: !page.efficient
            }
            Rectangle {
                anchors.fill: parent
                radius: sh.radius
                color: "transparent"
                border.width: 1
                border.color: Look.line
                antialiasing: true
            }
            BusyIndicator { anchors.centerIn: parent; running: img.status === Image.Loading; visible: running; width: 28; height: 28 }
            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: sh.ApplicationWindow.window.showShot(sh.modelData.full, sh.modelData.caption) }
        }
    }

    ColumnLayout {
        visible: (page.a.desc || "") !== ""
        Layout.fillWidth: true
        spacing: 6
        Head { visible: !Look.mac; text: "About" }
        Text {
            id: desc
            Layout.fillWidth: true
            text: page.a.desc || ""
            textFormat: Text.RichText
            color: Look.text
            font.family: Look.sans
            font.pixelSize: Look.mac ? 14 : Look.body
            wrapMode: Text.WordWrap
            lineHeight: 1.25
            maximumLineCount: page.moreDesc ? 400 : 6
            elide: Text.ElideRight
            onLinkActivated: function (l) { Qt.openUrlExternally(l) }
        }
        Text {
            visible: !page.moreDesc && desc.truncated
            text: "more"
            color: Look.accentText
            font.family: Look.sans
            font.pixelSize: 13
            MouseArea { anchors.fill: parent; anchors.margins: Touch.pick(-4, -14); cursorShape: Qt.PointingHandCursor; onClicked: page.moreDesc = true }
        }
    }

    ColumnLayout {
        visible: (page.a.notes || "") !== "" || !!(page.d.update && page.d.update.to)
        Layout.fillWidth: true
        spacing: 6
        RowLayout {
            Layout.fillWidth: true
            Head { Layout.fillWidth: true; text: "What’s New" }
            Label { text: page.a.ver ? "Version " + page.a.ver : "" }
        }
        Text {
            Layout.fillWidth: true
            text: page.a.notes || ("Version " + (page.d.update ? page.d.update.to : ""))
            textFormat: Text.RichText
            color: Look.text
            font.family: Look.sans
            font.pixelSize: 13
            wrapMode: Text.WordWrap
            lineHeight: 1.2
            maximumLineCount: 8
            elide: Text.ElideRight
        }
    }

    ColumnLayout {
        visible: page.archLike && page.a.src === "aur"
        Layout.fillWidth: true
        spacing: 8
        Head { text: "Build Script" }
        Card {
            GridLayout {
                Layout.fillWidth: true
                columns: page.width < 440 ? 1 : 2
                columnSpacing: 12
                rowSpacing: 8
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    Glyph { name: "code"; size: 22; stroke: 1.8; color: page.riskTint(page.d.risk || page.a.risk) }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2
                        Text { Layout.fillWidth: true; text: "PKGBUILD · " + ((page.d.risk || page.a.risk || "unknown") + " risk"); color: Look.text; font.family: Look.sans; font.pixelSize: 14; font.weight: Font.DemiBold; font.capitalization: Font.MixedCase; elide: Text.ElideRight }
                        Label { Layout.fillWidth: true; text: (page.d.findings || []).length + " finding" + ((page.d.findings || []).length === 1 ? "" : "s") + " from the KwickOS risk check. You review the script before anything is built."; wrapMode: Text.WordWrap }
                    }
                }
                Btn { Layout.alignment: page.width < 440 ? Qt.AlignRight : (Qt.AlignRight | Qt.AlignVCenter); text: "Review…"; onClicked: page.ApplicationWindow.window.reviewAur(page.a, page.d) }
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.min(180, pk.implicitHeight + 20)
                radius: 6
                color: Look.light ? "#f6f6f8" : "#1a1a1c"
                clip: true
                layer.enabled: !page.efficient
                layer.smooth: !page.efficient
                layer.effect: MultiEffect { maskEnabled: true; maskSource: roundMask15; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                Rectangle { id: roundMask15; width: parent.width; height: parent.height; radius: parent.radius; visible: false; layer.enabled: !page.efficient }
                Text {
                    id: pk
                    x: 10
                    y: 10
                    width: parent.width - 20
                    text: (page.d.pkgbuild || "").split("\n").slice(0, 14).join("\n")
                    color: Look.sub
                    font.family: Look.mono
                    font.pixelSize: 11
                    wrapMode: Text.NoWrap
                    elide: Text.ElideRight
                }
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        visible: !!page.sandbox || !!page.sec
        spacing: 10
        Head { text: Look.mac ? "App Privacy & Security" : Look.win ? "Permissions and security" : "Safety" }

        GridLayout {
            Layout.fillWidth: true
            columns: page.width > 760 ? 2 : 1
            columnSpacing: 12
            rowSpacing: 12

            Card {
                Layout.alignment: Qt.AlignTop
                RowLayout {
                    spacing: 10
                    Rectangle {
                        implicitWidth: 36
                        implicitHeight: 36
                        radius: 18
                        color: !page.sandbox ? Look.hover : page.sandbox.level >= 2 ? Look.badBg : page.sandbox.level === 1 ? Look.warnBg : Look.goodBg
                        Glyph { anchors.centerIn: parent; name: "shield"; size: 20; stroke: 1.8; color: !page.sandbox ? Look.sub : page.sandbox.level >= 2 ? Look.bad : page.sandbox.level === 1 ? Look.warn : Look.good }
                    }
                    ColumnLayout {
                        spacing: 1
                        Text { text: page.sandbox ? page.sandbox.rating : ""; color: Look.text; font.family: Look.sans; font.pixelSize: 14; font.weight: Font.DemiBold }
                        Label { text: "Sandbox" }
                    }
                }
                Label { Layout.fillWidth: true; text: page.sandbox ? page.sandbox.text : ""; wrapMode: Text.WordWrap }
                Repeater {
                    model: page.perms
                    delegate: RowLayout {
                        id: pr
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: 10
                        Glyph { name: pr.modelData.id === "escape" ? "escape" : pr.modelData.id; size: 18; stroke: 1.7; color: pr.modelData.level >= 2 ? Look.bad : pr.modelData.level === 1 ? Look.warn : pr.modelData.level < 0 ? Look.good : Look.sub }
                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0
                            Text { text: pr.modelData.title; color: Look.text; font.family: Look.sans; font.pixelSize: 13 }
                            Label { Layout.fillWidth: true; text: pr.modelData.detail; wrapMode: Text.WordWrap }
                        }
                    }
                }
            }

            Card {
                Layout.alignment: Qt.AlignTop
                RowLayout {
                    spacing: 10
                    Rectangle {
                        implicitWidth: 36
                        implicitHeight: 36
                        radius: 18
                        color: !page.sec ? Look.hover : page.sec.level === "bad" ? Look.badBg : page.sec.level === "warn" ? Look.warnBg : page.sec.level === "ok" ? Look.goodBg : Look.hover
                        Glyph { anchors.centerIn: parent; name: !page.sec || page.sec.level === "ok" ? "shieldok" : "warning"; size: 20; stroke: 1.8; color: !page.sec ? Look.sub : page.sec.level === "bad" ? Look.bad : page.sec.level === "warn" ? Look.warn : page.sec.level === "ok" ? Look.good : Look.sub }
                    }
                    ColumnLayout {
                        spacing: 1
                        Text { text: !page.sec ? "Checking…" : page.sec.level === "bad" ? "Known vulnerabilities" : page.sec.level === "warn" ? "Needs attention" : page.sec.level === "ok" ? "No known issues" : "Limited support"; color: Look.text; font.family: Look.sans; font.pixelSize: 14; font.weight: Font.DemiBold }
                        Label { text: "Security" }
                    }
                }
                Label { Layout.fillWidth: true; text: page.sec ? page.sec.text : ""; wrapMode: Text.WordWrap }
                Repeater {
                    model: page.d.cve || []
                    delegate: RowLayout {
                        id: cv
                        required property var modelData
                        readonly property string cid: typeof modelData === "string" ? modelData : (modelData.id || modelData.name || "")
                        spacing: 8
                        Rectangle { implicitWidth: 6; implicitHeight: 6; radius: 3; color: Look.bad }
                        Text {
                            Layout.minimumHeight: Touch.hit(0)
                            verticalAlignment: Touch.pick(Text.AlignTop, Text.AlignVCenter)
                            text: cv.cid + (typeof cv.modelData === "object" && cv.modelData.severity ? "  ·  " + cv.modelData.severity : "")
                            color: Look.accentText
                            font.family: Look.mono
                            font.pixelSize: 12
                            MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Qt.openUrlExternally("https://security.archlinux.org/" + cv.cid) }
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 8
        Head { text: "Information" }
        GridLayout {
            id: info
            Layout.fillWidth: true
            columns: page.width > 760 ? 3 : page.width < 360 ? 1 : 2
            columnSpacing: page.width < 480 ? 14 : 24
            rowSpacing: 14
            readonly property var rows: [
                ["Source", page.vendor ? (page.a.vendor || "Vendor") + " repository" + (page.d.source ? " (" + page.d.source.uri.replace(/^https?:\/\//, "") + " " + page.d.source.suite + ")" : "") : Look.sourceName(page.a.src) + (page.a.repo && page.a.repo !== page.a.src ? " (" + page.a.repo + ")" : page.d.remote && page.d.remote !== "flathub" ? " (" + page.d.remote + ")" : "")],
                ["Signing key", page.vendor && page.d.source ? (page.d.source.fingerprints || []).map(function (f) { return f.slice(-16) }).join(", ") : ""],
                ["Developer", page.a.dev || ""],
                ["Size", page.d.installedSize ? page.d.installedSize + " installed" + (page.d.download ? ", " + page.d.download + " download" : "") : page.d.download || ""],
                ["Category", page.category],
                ["Version", page.version],
                ["License", page.niceLicense(page.d.license || page.a.license)],
                ["Package", page.a.src === "flathub" ? page.a.id : page.vendor && page.d.packages ? page.d.packages.join(", ") : page.d.pkg || page.a.pkg || page.a.id || ""],
                ["Runtime", page.d.runtimeName || ""],
                ["Installed", Store.isInstalled(page.a) ? (page.d.installedVer ? "Yes, " + page.d.installedVer : "Yes") + (page.d.scope === "user" ? " (just for you)" : "") : "No"]
            ].filter(function (r) { return !!r[1] })
            Repeater {
                model: info.rows
                delegate: ColumnLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    spacing: 2
                    Label { text: String(parent.modelData[0] || "") }
                    Text { Layout.fillWidth: true; text: String(parent.modelData[1] || ""); color: Look.text; font.family: Look.sans; font.pixelSize: 13; wrapMode: Text.WrapAnywhere; maximumLineCount: 2; elide: Text.ElideRight }
                }
            }
        }
        RowLayout {
            visible: (page.d.home || page.a.home || "") !== ""
            spacing: 6
            Glyph { name: "external"; size: 14; stroke: 1.8; color: Look.accentText }
            Text {
                Layout.minimumHeight: Touch.hit(0)
                verticalAlignment: Touch.pick(Text.AlignTop, Text.AlignVCenter)
                text: "Website"
                color: Look.accentText
                font.family: Look.sans
                font.pixelSize: 13
                MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: Qt.openUrlExternally(page.d.home || page.a.home) }
            }
        }
    }

    Item { implicitHeight: 12 }
}
