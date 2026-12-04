import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    readonly property string session: st.session || "none"
    readonly property bool twelve: Sys.layout !== "linux"
    readonly property var days: st.days || ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
    readonly property var dayNames: [
        { id: "mon", short: "M", name: "Monday" }, { id: "tue", short: "T", name: "Tuesday" },
        { id: "wed", short: "W", name: "Wednesday" }, { id: "thu", short: "T", name: "Thursday" },
        { id: "fri", short: "F", name: "Friday" }, { id: "sat", short: "S", name: "Saturday" },
        { id: "sun", short: "S", name: "Sunday" }
    ]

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
        Sys.run("kwick-focus status --json", function (out) {
            try { page.st = JSON.parse(out) } catch (e) { }
        })
    }

    function run(args) {
        Sys.run("kwick-focus " + args + " 2>&1", function () { page.load() })
    }

    function toggleDay(id) {
        var d = page.days.slice()
        var i = d.indexOf(id)
        if (i >= 0) {
            if (d.length === 1)
                return
            d.splice(i, 1)
        } else {
            d.push(id)
        }
        var s = Object.assign({}, page.st)
        s.days = d
        page.st = s
        run("days " + d.join(","))
    }

    function stateLine() {
        if (!st.on)
            return st.in_schedule ? "Off for now; the schedule turns it on again next time." : "Notifications appear as usual."
        if (st.until > 0)
            return "Notifications are silenced until " + clock(st.until_text) + "."
        return "Notifications are silenced until you turn it off."
    }

    function scheduleLine() {
        if (!st.schedule)
            return "Turns Do Not Disturb on at the same time every day."
        var d = page.days
        var which = d.length === 7 ? "every day" : d.join(",") === "mon,tue,wed,thu,fri" ? "on weekdays" : d.join(",") === "sat,sun" ? "on weekends"
                  : "on " + page.dayNames.filter(function (x) { return d.indexOf(x.id) >= 0 }).map(function (x) { return x.name.substr(0, 3) }).join(", ")
        return "From " + clock(st.from) + " to " + clock(st.to) + " " + which + (st.to < st.from ? " (ends the next morning)" : "") + "."
    }

    Component.onCompleted: load()

    Timer {
        interval: 5000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    SectionTitle { text: "DO NOT DISTURB" }
    Card {
        Cell {
            title: "Do Not Disturb"
            subtitle: page.stateLine()
            Toggle {
                enabled: page.session !== "none"
                checked: page.st.on === true
                onToggled: (v) => page.run(v ? "on" : "off")
            }
        }
        Cell {
            last: true
            title: "Turn on for a while"
            Btn { text: "1 Hour"; enabled: page.session !== "none"; onClicked: page.run("on 60") }
            Btn { text: "Until This Evening"; enabled: page.session !== "none"; onClicked: page.run("on evening") }
            Btn { text: "Until Tomorrow"; enabled: page.session !== "none"; onClicked: page.run("on tomorrow") }
        }
    }

    SectionTitle { text: "SCHEDULE" }
    Card {
        Cell {
            title: "Turn on automatically"
            subtitle: page.scheduleLine()
            Toggle {
                checked: page.st.schedule === true
                onToggled: (v) => page.run("schedule " + (v ? "on" : "off"))
            }
        }
        Cell {
            title: "From"
            opacity: page.st.schedule ? 1 : 0.5
            Pick {
                implicitWidth: 130
                menuWidth: 150
                options: page.withTime(page.times, page.st.from || "22:00")
                current: page.st.from || "22:00"
                onPicked: (id) => page.run("from " + id)
            }
        }
        Cell {
            title: "To"
            opacity: page.st.schedule ? 1 : 0.5
            Pick {
                implicitWidth: 130
                menuWidth: 150
                options: page.withTime(page.times, page.st.to || "07:00")
                current: page.st.to || "07:00"
                onPicked: (id) => page.run("to " + id)
            }
        }
        Cell {
            last: true
            title: "Days"
            opacity: page.st.schedule ? 1 : 0.5
            Row {
                spacing: Touch.pick(6, 8)
                Repeater {
                    model: page.dayNames
                    delegate: Rectangle {
                        id: chip
                        required property var modelData
                        readonly property bool on: page.days.indexOf(modelData.id) >= 0
                        width: Touch.hit(30)
                        height: width
                        radius: width / 2
                        color: on ? Theme.accent : dayArea.containsMouse ? Theme.controlHover : Theme.control
                        border.width: Theme.light && !on ? 1 : 0
                        border.color: Theme.lineStrong
                        Text {
                            anchors.centerIn: parent
                            text: chip.modelData.short
                            color: chip.on ? "#ffffff" : Theme.controlText
                            font.family: Theme.sans
                            font.pixelSize: 12
                            font.weight: Font.DemiBold
                        }
                        MouseArea {
                            id: dayArea
                            anchors.fill: parent
                            anchors.margins: -4
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: page.toggleDay(chip.modelData.id)
                        }
                    }
                }
            }
        }
    }
    Text {
        Layout.leftMargin: 4
        Layout.fillWidth: true
        text: page.session === "kde" ? "Focus in Quick Settings and the notification center use the same switch. Critical alerts, like a nearly empty battery, still show."
              : page.session === "gnome" ? "The same switch as Do Not Disturb in GNOME's notification list."
              : page.session === "hyprland" || page.session === "sway" ? "Notifications are kept in mako's history while Do Not Disturb is on."
              : "Do Not Disturb works in a desktop session."
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
}
