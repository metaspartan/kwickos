import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    spacing: 10

    property var night: ({})
    property var awake: ({})
    property string awakePick: ""
    property bool keepDisplay: true
    readonly property string session: night.session || "none"
    readonly property bool tiling: session === "hyprland" || session === "sway"
    readonly property string schedule: night.schedule || "off"
    readonly property bool twelve: Sys.layout !== "linux"

    function clock(hm) {
        if (!hm || hm.indexOf(":") < 0)
            return hm || ""
        var h = parseInt(hm.split(":")[0], 10)
        var m = hm.split(":")[1]
        if (!page.twelve)
            return (h < 10 ? "0" : "") + h + ":" + m
        return ((h % 12) || 12) + ":" + m + (h < 12 ? " AM" : " PM")
    }

    readonly property var times: {
        var out = []
        for (var i = 0; i < 48; i++) {
            var h = Math.floor(i / 2)
            var id = (h < 10 ? "0" : "") + h + ":" + (i % 2 ? "30" : "00")
            out.push({ id: id, label: clock(id) })
        }
        return out
    }

    function withTime(list, hm) {
        for (var i = 0; i < list.length; i++)
            if (list[i].id === hm) return list
        var out = list.slice()
        out.push({ id: hm, label: clock(hm) })
        out.sort(function (a, b) { return a.id < b.id ? -1 : 1 })
        return out
    }

    function load() {
        Sys.run("kwick-night status --json", function (out) {
            try { page.night = JSON.parse(out) } catch (e) { }
        })
        Sys.run("kwick-awake status --json", function (out) {
            try {
                var a = JSON.parse(out)
                page.awake = a
                if (!a.on)
                    page.awakePick = "off"
                else if (a.until === 0)
                    page.awakePick = "on"
                else if (["30m", "1h", "2h", "5h"].indexOf(page.awakePick) < 0)
                    page.awakePick = ""
                if (a.on)
                    page.keepDisplay = a.display
            } catch (e) { }
        })
    }

    function setNight(key, value) {
        var n = Object.assign({}, page.night)
        n[key] = value
        page.night = n
        Sys.run("kwick-night " + key + " " + value + " 2>&1", function () { page.load() })
    }

    function setAwake(id) {
        page.awakePick = id
        var flag = page.keepDisplay ? "" : " --system"
        if (id === "off")
            Sys.run("kwick-awake off", function () { page.load() })
        else if (id === "on")
            Sys.run("kwick-awake on" + flag, function () { page.load() })
        else
            Sys.run("kwick-awake on " + id + flag, function () { page.load() })
    }

    function nightLine() {
        if (!night.supported)
            return page.tiling ? "Night Light needs wlsunset in this session (sudo apt install wlsunset)." : "Night Light is not available in this session."
        var loc = night.zone ? " Uses the location of your time zone (" + night.zone.replace(/_/g, " ") + "); no location service is used." : ""
        switch (schedule) {
        case "sunset":
            if (night.sunrise === "never")
                return "The sun does not rise today here, so Night Light stays on." + loc
            if (night.sunrise === "always")
                return "The sun does not set today here, so Night Light stays off." + loc
            if (night.sunset)
                return "Turns on at sunset (" + clock(night.sunset) + ") and off at sunrise (" + clock(night.sunrise) + ")." + loc
            return "Turns on at sunset and off at sunrise."
        case "custom":
            return "Turns on at " + clock(night.from) + " and off at " + clock(night.to) + "."
        case "always":
            return "On all the time."
        }
        return "Shifts the colors of the display to the warmer end of the spectrum after dark."
    }

    function awakeLine() {
        if (!awake.on)
            return "The computer sleeps and the display turns off when idle, as set in Power."
        var what = awake.display ? "the display stays on" : "the computer stays on, the display may turn off"
        if (awake.until > 0)
            return "Until " + clock(awake.until_text) + ": " + what + "."
        return "Until you turn it off: " + what + "."
    }

    Component.onCompleted: load()

    Timer {
        interval: 5000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    function showNight() {
        var y = nightTitle.mapToItem(page, 0, 0).y - 8
        if (typeof flick !== "undefined" && flick)
            flick.contentY = Math.max(0, Math.min(y, flick.contentHeight - flick.height))
    }

    DisplayOutputs {
        Layout.fillWidth: true
        visible: page.session === "plasma" || page.session === "kde"
        nightText: page.night.supported ? page.nightLine() : "Not available in this session."
        onNightRequested: page.showNight()
        onAdvancedRequested: win.openModule("kcm_kscreen")
    }

    SectionTitle {
        visible: page.session === "gnome"
        text: "ARRANGEMENT"
    }
    Card {
        visible: page.session === "gnome"
        Cell {
            last: true
            title: "Resolution, scale and arrangement"
            Btn {
                text: "Open…"
                onClicked: Sys.run("gnome-control-center display")
            }
        }
    }

    SectionTitle { id: nightTitle; text: "NIGHT LIGHT" }
    Card {
        Cell {
            title: "Schedule"
            subtitle: page.nightLine()
            Pick {
                enabled: page.night.supported === true
                opacity: enabled ? 1 : 0.5
                menuWidth: 300
                options: [
                    { id: "off", label: "Off", sub: "Normal colors all the time" },
                    { id: "sunset", label: "Sunset to Sunrise", sub: "Follows the sun where you are" },
                    { id: "custom", label: "Custom", sub: "Pick the hours yourself" },
                    { id: "always", label: "Always On", sub: "Warmer colors all the time" }
                ]
                current: page.schedule
                onPicked: (id) => page.setNight("schedule", id)
            }
        }
        Cell {
            visible: page.schedule === "custom"
            title: "From"
            Pick {
                implicitWidth: 130
                menuWidth: 150
                options: page.withTime(page.times, page.night.from || "22:00")
                current: page.night.from || "22:00"
                onPicked: (id) => page.setNight("from", id)
            }
        }
        Cell {
            visible: page.schedule === "custom"
            title: "To"
            Pick {
                implicitWidth: 130
                menuWidth: 150
                options: page.withTime(page.times, page.night.to || "07:00")
                current: page.night.to || "07:00"
                onPicked: (id) => page.setNight("to", id)
            }
        }
        Cell {
            last: true
            title: "Color temperature"
            opacity: page.schedule === "off" ? 0.5 : 1
            RowLayout {
                Layout.fillWidth: page.width < 520
                spacing: 10
                Text { text: "Less Warm"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                Sld {
                    Layout.fillWidth: page.width < 520
                    Layout.minimumWidth: 100
                    Layout.preferredWidth: page.width < 520 ? 160 : 200
                    from: 0
                    to: 100
                    step: 5
                    value: page.night.warmth !== undefined ? page.night.warmth : 50
                    onReleased: (v) => page.setNight("warmth", Math.round(v))
                }
                Text { text: "More Warm"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
            }
        }
    }

    SectionTitle { text: "KEEP AWAKE" }
    Card {
        Cell {
            title: "Keep this computer awake"
            subtitle: page.awakeLine()
            Seg {
                Layout.maximumWidth: Math.max(180, page.width - 32)
                options: [
                    { id: "off", label: "Off" },
                    { id: "30m", label: "30 min" },
                    { id: "1h", label: "1 hour" },
                    { id: "2h", label: "2 hours" },
                    { id: "5h", label: "5 hours" },
                    { id: "on", label: "Always" }
                ]
                current: page.awakePick
                onPicked: (id) => page.setAwake(id)
            }
        }
        Cell {
            last: true
            title: "Keep the display on"
            subtitle: "Off lets the screen turn off and lock while the computer keeps running, for downloads, builds and music."
            Toggle {
                checked: page.keepDisplay
                onToggled: (v) => {
                    page.keepDisplay = v
                    if (page.awake.on) {
                        var left = page.awake.until > 0 ? Math.max(60, page.awake.until - Math.floor(Date.now() / 1000)) : 0
                        Sys.run("kwick-awake on" + (left > 0 ? " " + left + "s" : "") + (v ? "" : " --system"), function () { page.load() })
                    }
                }
            }
        }
    }
    Text {
        Layout.leftMargin: 4
        Layout.fillWidth: true
        text: "Closing the lid or choosing Sleep still puts the computer to sleep. In a terminal, kwick-awake COMMAND keeps it awake while the command runs, like caffeinate on a Mac."
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
}
