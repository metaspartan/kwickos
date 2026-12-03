import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    spacing: 10

    property var info: ({})

    function value(key) {
        return page.info[key] || "Unknown"
    }

    property var hw: null
    property bool hwBusy: false
    readonly property string hwTool: "/usr/bin/kwick-hwcheck"

    function loadHardware() {
        page.hwBusy = true
        Sys.run(page.hwTool + " --json", function (out, code) {
            page.hwBusy = false
            try {
                page.hw = JSON.parse(out)
            } catch (e) {
                page.hw = null
            }
        })
    }

    function fwMissing() {
        if (!page.hw) return []
        return page.hw.firmware.missing.filter(function (m) { return !m.optional && !m.present })
    }

    function issues() {
        return page.hw ? page.hw.issues : []
    }

    function hasCommand(c) {
        return page.issues().some(function (i) { return i.command === c })
    }

    function firmwareText() {
        if (!page.hw) return ""
        var n = page.fwMissing().length
        if (n > 0) return n === 1 ? "1 File Missing" : n + " Files Missing"
        return page.hw.firmware.log === "unreadable" ? "Not Checked" : "Complete"
    }

    function driversText() {
        if (!page.hw) return ""
        var n = page.hw.devices.unbound.filter(function (d) { return d.important }).length
        return n === 0 ? "All Devices" : (n === 1 ? "1 Device Without a Driver" : n + " Devices Without a Driver")
    }

    function graphicsText() {
        if (!page.hw) return ""
        var g = page.hw.gpu
        var card = g.cards.filter(function (c) { return c.hardware && c.boot_vga })[0] || g.cards.filter(function (c) { return c.hardware })[0] || g.cards[0]
        var who = card ? ((card.vendor_name ? card.vendor_name + " " : "") + (card.driver || "no driver")) : (g.renderer || "No display device")
        if (g.accelerated === true) return who + "  ·  Accelerated"
        if (g.accelerated === false) return who + "  ·  Software Rendering"
        return who
    }

    function microcodeText() {
        if (!page.hw) return ""
        var m = page.hw.microcode
        var s = { "current": "Up to Date", "no-update": "Up to Date", "not-loaded": "Not Loaded at Startup", "missing-package": "Not Installed", "virtual-machine": "Managed by the Host", "not-applicable": "Not Used", "unknown": "Unknown" }[m.status] || m.status
        return m.running && m.status !== "not-applicable" ? s + "  ·  " + m.running : s
    }

    function secureBootText() {
        if (!page.hw) return ""
        var s = page.hw.secure_boot
        return { "on": s.shim ? "On (shim)" : "On", "off": "Off", "setup-mode": "Off (Setup Mode)", "legacy-bios": "Not Available", "unsupported": "Not Supported" }[s.state] || "Unknown"
    }

    function tone(bad) {
        return bad ? "warn" : "good"
    }

    Component.onCompleted: {
        Sys.run("sh " + Sys.dir + "helpers/about.sh", function (out) {
            var map = {}
            out.split("\n").forEach(function (l) {
                var i = l.indexOf("=")
                if (i > 0)
                    map[l.slice(0, i)] = l.slice(i + 1).trim()
            })
            page.info = map
        })
        page.loadHardware()
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.topMargin: 6
        Layout.bottomMargin: 10
        spacing: 4

        Image {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: 96
            Layout.preferredHeight: 96
            Layout.bottomMargin: 10
            source: "icons/app.svg"
            sourceSize.width: 192
            sourceSize.height: 192
        }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: page.info.name || "KwickOS"
            color: Theme.text
            font.family: Theme.sans
            font.pixelSize: 26
            font.weight: Font.DemiBold
        }
        Text {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            text: "Version " + page.value("version") + (page.info.plasma ? "  ·  Plasma " + page.info.plasma : "")
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 13
        }
    }

    Card {
        Cell {
            title: "Name"
            Text { text: page.value("host"); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
        Cell {
            title: "Processor"
            Text {
                Layout.maximumWidth: 420
                text: page.value("cpu") + (page.info.cores ? "  (" + page.info.cores + " cores)" : "")
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 13
                elide: Text.ElideRight
            }
        }
        Cell {
            title: "Graphics"
            Text {
                Layout.maximumWidth: 420
                text: page.value("gpu")
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 13
                elide: Text.ElideRight
            }
        }
        Cell {
            title: "Memory"
            Text { text: page.info.memory ? page.info.memory + " GB" : "Unknown"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
        Cell {
            title: "Startup Disk"
            Text { text: page.value("disk"); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
        Cell {
            title: "Display"
            visible: !!page.info.display
            Text { text: page.value("display"); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
        Cell {
            title: "Kernel"
            last: true
            Text { text: page.value("kernel") + "  " + page.value("arch"); color: Theme.sub; font.family: Theme.mono; font.pixelSize: 12 }
        }
    }

    SectionTitle {
        visible: page.hw !== null
        text: "HARDWARE"
    }

    Card {
        visible: page.hw !== null
        Cell {
            title: "Firmware"
            subtitle: page.hw && page.hw.firmware.log === "unreadable" && page.fwMissing().length === 0 ? "Kernel messages need administrator rights" : ""
            Pill { text: page.firmwareText(); tone: page.fwMissing().length > 0 ? "warn" : page.hw && page.hw.firmware.log === "unreadable" ? "neutral" : "good" }
        }
        Cell {
            title: "Drivers"
            Pill { text: page.driversText(); tone: page.tone(page.hw && page.hw.devices.unbound.some(function (d) { return d.important })) }
        }
        Cell {
            title: "Graphics"
            Text {
                Layout.maximumWidth: 420
                text: page.graphicsText()
                color: page.hw && page.hw.gpu.accelerated === false ? Theme.warn : Theme.sub
                font.family: Theme.sans
                font.pixelSize: 13
                elide: Text.ElideRight
            }
        }
        Cell {
            title: "Processor Microcode"
            Text {
                text: page.microcodeText()
                color: page.hw && (page.hw.microcode.status === "not-loaded" || page.hw.microcode.status === "missing-package") ? Theme.warn : Theme.sub
                font.family: Theme.sans
                font.pixelSize: 13
            }
        }
        Cell {
            title: "Secure Boot"
            last: true
            Text { text: page.secureBootText(); color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
    }

    Card {
        visible: page.issues().length > 0
        Repeater {
            model: page.issues()
            delegate: Item {
                id: issue
                required property var modelData
                required property int index
                Layout.fillWidth: true
                implicitHeight: issueCol.implicitHeight + 22
                ColumnLayout {
                    id: issueCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.leftMargin: 16
                    anchors.rightMargin: 16
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 2
                    Text {
                        Layout.fillWidth: true
                        text: issue.modelData.text
                        color: issue.modelData.severity === "warning" ? Theme.text : Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 13
                        wrapMode: Text.Wrap
                    }
                    Text {
                        Layout.fillWidth: true
                        visible: issue.modelData.fix !== ""
                        text: issue.modelData.fix.charAt(0).toUpperCase() + issue.modelData.fix.slice(1)
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 12
                        wrapMode: Text.Wrap
                    }
                }
                Rectangle {
                    visible: issue.index < page.issues().length - 1
                    height: 1
                    color: Theme.line
                    anchors.left: parent.left
                    anchors.leftMargin: 16
                    anchors.right: parent.right
                    anchors.bottom: parent.bottom
                }
            }
        }
    }

    RowLayout {
        visible: page.hw !== null
        Layout.fillWidth: true
        spacing: 8
        Item { Layout.fillWidth: true }
        Btn {
            visible: page.hw !== null && page.hw.firmware.log === "unreadable"
            text: "Check Kernel Messages"
            onClicked: Sys.run(Sys.elevated(page.hwTool + " save"), page.loadHardware)
        }
        Btn {
            visible: page.hasCommand("sudo kwick-kernel sync")
            text: "Update Boot Entries"
            onClicked: Sys.terminal(Sys.elevated("/usr/sbin/kwick-kernel sync"), page.loadHardware)
        }
        Btn {
            visible: page.hasCommand("sudo kwick-gpu install")
            text: "Install GPU Driver"
            onClicked: Sys.terminal(Sys.elevated("/usr/sbin/kwick-gpu install"), page.loadHardware)
        }
        Btn {
            visible: page.hw !== null && page.hw.packages.length > 0
            primary: true
            text: "Install Missing Firmware"
            onClicked: Sys.terminal(Sys.elevated(page.hwTool + " install"), page.loadHardware)
        }
        Btn {
            text: page.hwBusy ? "Checking…" : "Check Again"
            enabled: !page.hwBusy
            onClicked: page.loadHardware()
        }
    }
}
