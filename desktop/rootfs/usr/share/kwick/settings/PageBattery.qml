import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    property var hist: ({})
    property bool days: false
    property bool loaded: false
    readonly property var limit: st.charge_limit || ({})
    readonly property var profiles: st.profiles || []
    readonly property bool charging: st.state === "charging"
    readonly property bool held: st.ac === true && st.state === "not-charging" && limit.current_end > 0 && limit.current_end < 100
    readonly property var modes: {
        var o = []
        if (profiles.indexOf("power-saver") >= 0) o.push({ id: "power-saver", label: "Low Power" })
        o.push({ id: "balanced", label: "Automatic" })
        if (profiles.indexOf("performance") >= 0) o.push({ id: "performance", label: "High Power" })
        return o
    }

    function duration(m) {
        if (m <= 0)
            return ""
        var h = Math.floor(m / 60)
        return (h > 0 ? h + " h " : "") + (m % 60) + " min"
    }

    function stateLine() {
        if (!st.battery)
            return "No battery found"
        if (st.state === "full")
            return "Fully charged on power adapter"
        if (held)
            return "Charging on hold at " + limit.current_end + "% to protect the battery"
        if (charging)
            return st.minutes > 0 ? duration(st.minutes) + " until " + (limit.current_end > 0 && limit.current_end < 100 ? limit.current_end + "%" : "full") : "Charging"
        if (st.ac)
            return "On power adapter, not charging"
        return st.minutes > 0 ? duration(st.minutes) + " remaining at the current use" : "Estimating time remaining…"
    }

    function load() {
        Sys.run("kwick-power status --json", function (out) {
            try {
                page.st = JSON.parse(out)
                page.loaded = true
            } catch (e) {
            }
        })
    }

    function loadHistory() {
        Sys.run("kwick-power history " + (page.days ? "--days 10" : "--hours 24") + " --json", function (out) {
            try {
                page.hist = JSON.parse(out)
            } catch (e) {
            }
        })
    }

    function set(key, value) {
        Sys.run("kwick-power set " + key + " " + value + " 2>&1", function () { page.load() })
    }

    onDaysChanged: loadHistory()
    Component.onCompleted: { load(); loadHistory() }

    Timer {
        interval: 5000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    Timer {
        interval: 60000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.loadHistory()
    }

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: 96
        radius: 12
        color: Theme.card
        border.width: 1
        border.color: Theme.line

        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 20
            anchors.rightMargin: 20
            spacing: 18

            Item {
                id: gauge
                Layout.preferredWidth: 72
                Layout.preferredHeight: 36
                readonly property real p: Math.max(0, Math.min(100, page.st.percent || 0))
                Rectangle {
                    width: 66
                    height: 34
                    y: 1
                    radius: 9
                    color: "transparent"
                    border.width: 2
                    border.color: Theme.faint
                    Rectangle {
                        x: 5
                        y: 5
                        height: parent.height - 10
                        radius: 4
                        width: (parent.width - 10) * gauge.p / 100
                        color: page.st.low_power || page.st.profile === "power-saver" ? "#ffcc00" : gauge.p <= 10 && !page.st.ac ? Theme.bad : Theme.good
                        Behavior on width { NumberAnimation { duration: 400; easing.type: Easing.OutCubic } }
                    }
                }
                Rectangle { x: 68; y: 12; width: 4; height: 12; radius: 2; color: Theme.faint }
                Text {
                    visible: page.charging
                    x: 33 - width / 2
                    y: 18 - height / 2
                    text: "⚡"
                    color: Theme.text
                    font.pixelSize: 18
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3
                RowLayout {
                    spacing: 10
                    Text {
                        text: page.loaded && page.st.battery ? page.st.percent + "%" : "—"
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: 26
                        font.weight: Font.DemiBold
                    }
                    Pill {
                        visible: page.st.low_power === true || page.st.profile === "power-saver"
                        text: "Low Power Mode"
                        tone: "warn"
                    }
                }
                Text {
                    Layout.fillWidth: true
                    text: page.stateLine()
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 13
                    elide: Text.ElideRight
                }
            }

            ColumnLayout {
                spacing: 3
                Text {
                    Layout.alignment: Qt.AlignRight
                    text: page.st.ac ? "Power Adapter" : "Battery"
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                    font.weight: Font.Medium
                }
                Text {
                    Layout.alignment: Qt.AlignRight
                    visible: (page.st.watts || 0) > 0.2
                    text: (page.st.watts || 0).toFixed(1) + " W " + (page.charging ? "charging" : "draw")
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                }
            }
        }
    }

    GridLayout {
        Layout.fillWidth: true
        Layout.topMargin: 6
        columns: page.width < 460 ? 1 : 2
        columnSpacing: 10
        rowSpacing: 6
        SectionTitle { text: "BATTERY USAGE"; Layout.fillWidth: true }
        Seg {
            Layout.maximumWidth: Math.max(180, page.width - 32)
            options: [{ id: "h", label: "Last 24 Hours" }, { id: "d", label: "Last 10 Days" }]
            current: page.days ? "d" : "h"
            onPicked: id => page.days = id === "d"
        }
    }

    Card {
        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 16
            spacing: 6

            Text {
                visible: !page.days
                text: "Battery Level"
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: 13
                font.weight: Font.Medium
            }
            BatteryChart {
                visible: !page.days
                Layout.topMargin: 22
                history: page.hist
                days: false
                kind: "level"
            }
            RowLayout {
                visible: !page.days
                spacing: 14
                Row {
                    spacing: 6
                    Rectangle { width: 10; height: 10; radius: 2; color: Theme.good; anchors.verticalCenter: parent.verticalCenter }
                    Text { text: "On battery"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11 }
                }
                Row {
                    spacing: 6
                    Rectangle { width: 10; height: 10; radius: 2; color: Theme.good; opacity: 0.5; anchors.verticalCenter: parent.verticalCenter }
                    Text { text: "Charging"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11 }
                }
            }

            Text {
                Layout.topMargin: page.days ? 0 : 12
                text: page.days ? "Battery Used per Day" : "Battery Used per Hour"
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: 13
                font.weight: Font.Medium
            }
            BatteryChart {
                Layout.topMargin: 22
                history: page.hist
                days: page.days
                kind: "used"
            }

            RowLayout {
                Layout.topMargin: 8
                Layout.fillWidth: true
                spacing: page.width < 460 ? 12 : 28
                Repeater {
                    model: [
                        { label: page.days ? "Used in 10 days" : "Used in 24 hours", value: (page.hist.used || 0).toFixed(0) + "%" },
                        { label: page.days ? "Average per day" : "Average per hour", value: page.days ? ((page.hist.used || 0) / 10).toFixed(0) + "%" : ((page.hist.used || 0) / Math.max(1, (page.hist.buckets || []).filter(function (b) { return b.used > 0 }).length)).toFixed(1) + "%" },
                        { label: "Average draw", value: (page.hist.watts || 0) > 0 ? page.hist.watts.toFixed(1) + " W" : "—" }
                    ]
                    delegate: ColumnLayout {
                        id: stat
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.minimumWidth: 0
                        spacing: 1
                        Text { Layout.fillWidth: true; text: stat.modelData.value; color: Theme.text; font.family: Theme.sans; font.pixelSize: 17; font.weight: Font.DemiBold; elide: Text.ElideRight }
                        Text { Layout.fillWidth: true; text: stat.modelData.label; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 11; elide: Text.ElideRight }
                    }
                }
            }

            Text {
                Layout.fillWidth: true
                visible: (page.hist.points || []).length === 0 && (page.hist.used || 0) === 0
                text: "History builds up as you use the computer on battery (from UPower and kwick-power)."
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }
    }

    SectionTitle { text: "ENERGY MODE" }
    Card {
        Cell {
            title: "On battery"
            subtitle: "Low Power reduces speed and background work to make the battery last longer"
            Seg {
                options: page.modes
                current: page.st.profile_battery || "balanced"
                onPicked: id => page.set("profile-battery", id)
            }
        }
        Cell {
            title: "On power adapter"
            Seg {
                options: page.modes
                current: page.st.profile_ac || "balanced"
                onPicked: id => page.set("profile-ac", id)
            }
        }
        Cell {
            title: "Turn on Low Power Mode automatically"
            subtitle: "On battery, at or below this charge, until you plug in"
            Seg {
                options: [{ id: "0", label: "Never" }, { id: "10", label: "10%" }, { id: "20", label: "20%" }, { id: "30", label: "30%" }]
                current: String(page.st.low_power_at === undefined ? 20 : page.st.low_power_at)
                onPicked: id => page.set("low-power-at", id)
            }
        }
        Cell {
            last: true
            title: "Save power on battery"
            subtitle: "Lets idle PCI devices and audio sleep and writes to disk less often while unplugged; undone on the power adapter"
            Toggle {
                checked: page.st.tuning !== false
                onToggled: v => page.set("tuning", v ? "on" : "off")
            }
        }
    }

    SectionTitle { text: "CHARGING" }
    Card {
        Cell {
            title: "Limit charging"
            subtitle: page.limit.supported ? "Stops charging at the limit to slow battery aging; best when the computer is mostly plugged in"
                                           : "This battery's firmware does not offer a charge limit"
            Toggle {
                enabled: page.limit.supported === true
                checked: page.limit.setting === "on" && !page.limit.once
                onToggled: v => page.set("charge-limit", v ? "on" : "off")
            }
        }
        Cell {
            visible: page.limit.supported === true
            title: "Charge limit"
            Seg {
                options: [{ id: "80", label: "80%" }, { id: "85", label: "85%" }, { id: "90", label: "90%" }, { id: "95", label: "95%" }]
                current: String(page.limit.end || 80)
                onPicked: id => page.set("charge-limit-end", id)
            }
        }
        Cell {
            last: true
            visible: page.limit.supported === true
            title: "Charge to full once"
            subtitle: page.limit.once ? "Charging to 100% now; the limit comes back when you unplug" : "For a long day away from power: charge to 100% once, then the limit comes back"
            Btn {
                text: page.limit.once ? "Charging to Full" : "Charge to Full"
                enabled: !page.limit.once
                onClicked: page.set("charge-limit", "once")
            }
        }
    }

    SectionTitle { text: "BATTERY HEALTH" }
    Card {
        Cell {
            title: "Maximum capacity"
            subtitle: (page.st.full_wh || 0) > 0 ? page.st.full_wh + " Wh of " + page.st.design_wh + " Wh when new" : "Not reported by this battery"
            Pill {
                visible: (page.st.health || -1) >= 0
                text: (page.st.health || 0) + "%  ·  " + ((page.st.health || 0) >= 80 ? "Normal" : "Service Recommended")
                tone: (page.st.health || 0) >= 80 ? "good" : "warn"
            }
        }
        Cell {
            title: "Cycle count"
            Text { text: (page.st.cycles || -1) > 0 ? String(page.st.cycles) : "Not reported"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 13 }
        }
        Cell {
            last: true
            title: "Battery"
            Text {
                text: [page.st.vendor, page.st.model, page.st.technology].filter(function (s) { return !!s }).join("  ·  ") || "—"
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 13
            }
        }
    }

    SectionTitle { text: "SLEEP" }
    Card {
        Cell {
            visible: !!page.st.last_sleep
            title: "Last sleep"
            subtitle: page.st.last_sleep ? page.duration(page.st.last_sleep.minutes) + ", used " + page.st.last_sleep.used.toFixed(1) + "% (" + page.st.last_sleep.per_hour.toFixed(2) + "% per hour)" : ""
        }
        Cell {
            title: "Hibernate after a long sleep on battery"
            subtitle: page.st.hibernate === "ready" ? "Sleep switches to hibernation after 3 hours on battery, so a sleeping laptop does not run flat"
                    : page.st.hibernate === "no-swap" ? "Needs a swap file or partition at least as large as memory"
                    : page.st.hibernate === "no-resume" ? "Needs a swap file or partition and a resume= boot option"
                    : "This kernel or machine does not support hibernation"
            Pill {
                text: page.st.hibernate === "ready" ? "On" : "Off"
                tone: page.st.hibernate === "ready" ? "good" : "neutral"
            }
        }
        Cell {
            last: true
            title: "Screen and sleep timers"
            subtitle: Sys.backend === "kde" ? "Dim, screen off, sleep and lid actions for battery and power adapter" : "Tiling desktops lock after 4 minutes, turn the screen off after 5 and sleep after 15 on battery"
            Btn {
                visible: Sys.backend === "kde"
                text: "Power Management…"
                onClicked: win.openModule("kcm_powerdevilprofilesconfig")
            }
        }
    }
}
