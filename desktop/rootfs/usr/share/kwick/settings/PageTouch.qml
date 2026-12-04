import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    property var gestures: []
    readonly property string session: st.session || "kde"
    readonly property bool kde: session === "kde"
    readonly property bool tiling: session === "hyprland" || session === "sway"
    readonly property string padName: Sys.layout === "macos" ? "Trackpad" : "Touchpad"

    function load() {
        Sys.run("kwick-touch status", function (out) {
            var s = {}
            var g = []
            out.split("\n").forEach(function (l) {
                var p = l.split("|")
                if (p[0] === "gesture" && p.length === 4)
                    g.push({ device: p[1], motion: p[2], action: p[3] })
                else if (p.length === 2)
                    s[p[0]] = p[1].trim()
            })
            page.st = s
            page.gestures = g
        })
    }

    function set(key, value) {
        var s = Object.assign({}, page.st)
        s[key] = value
        page.st = s
        Sys.run("kwick-touch " + key + " " + value, function () { refresh.restart() })
    }

    function list(device) {
        return page.gestures.filter(function (x) { return x.device === device })
    }

    function found(key) {
        return page.st[key] === "yes"
    }

    Component.onCompleted: load()

    Timer {
        id: refresh
        interval: 700
        onTriggered: page.load()
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onConfigChanged() { page.load() }
    }

    Connections {
        target: Qt.application
        function onStateChanged() {
            if (Qt.application.state === Qt.ApplicationActive)
                page.load()
        }
    }

    Timer {
        interval: 15000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    SectionTitle { text: "TABLET MODE" }
    Card {
        Cell {
            title: "Tablet mode"
            subtitle: page.kde
                      ? "Automatic turns it on when the keyboard is folded away or detached and off when it comes back. Controls get larger and the keyboard shows up for touch."
                      : "GNOME and the tiling session follow touch input on their own."
            Seg {
                Layout.maximumWidth: Math.max(180, page.width - 32)
                opacity: page.kde ? 1 : 0.4
                enabled: page.kde
                options: [{ id: "auto", label: "Automatic" }, { id: "on", label: "On" }, { id: "off", label: "Off" }]
                current: page.st.tablet || "auto"
                onPicked: (id) => { if (page.kde) page.set("tablet", id) }
            }
        }
        Cell {
            last: true
            title: "Right now"
            Rectangle {
                readonly property bool on: page.st.tabletactive === "yes"
                implicitWidth: badge.implicitWidth + 20
                implicitHeight: 22
                radius: 11
                color: on ? Qt.rgba(Theme.good.r, Theme.good.g, Theme.good.b, 0.16) : Theme.light ? Theme.line : Theme.control
                Text {
                    id: badge
                    anchors.centerIn: parent
                    text: parent.on ? "Tablet" : "Desktop"
                    color: parent.on ? Theme.good : Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 12
                    font.weight: Font.Medium
                }
            }
        }
    }

    SectionTitle {
        visible: tabletApps.visible
        text: "TABLET APPS"
    }
    Card {
        id: tabletApps
        visible: page.kde && page.found("tabletapps")
        Cell {
            title: "Home screen in tablet mode"
            subtitle: "Shows swipeable pages of all your apps as the desktop and hides the dock while in tablet mode."
            Toggle {
                checked: page.st.homescreen !== "off"
                onToggled: (v) => page.set("homescreen", v ? "on" : "off")
            }
        }
        Cell {
            title: "Full-screen apps in tablet mode"
            subtitle: "Apps fill the screen without a title bar and keep rounded corners. Dialogs float on top. Leaving tablet mode brings back the title bars and window sizes."
            Toggle {
                checked: page.st.apps !== "off"
                onToggled: (v) => page.set("apps", v ? "on" : "off")
            }
        }
        Cell {
            title: "Tablet swipes"
            subtitle: page.st.edges === "off" ? "Turn on Swipe in from the screen edges below to use these."
                      : "A home bar sits at the bottom. Swipe up to go home, swipe up and hold for the app switcher, swipe along the bottom to switch apps, swipe down from the top for notifications and quick settings."
            Toggle {
                checked: page.st.swipes !== "off"
                onToggled: (v) => page.set("swipes", v ? "on" : "off")
            }
        }
        TabletHint {
            visible: page.st.swipes !== "off"
            Layout.topMargin: 6
            Layout.bottomMargin: 10
        }
    }

    SectionTitle { text: "TOUCH TARGETS" }
    Card {
        Cell {
            title: "Larger touch targets"
            subtitle: "Menus, buttons, switches, sliders and scroll bars in KwickOS apps, the panels and Qt apps grow to at least " + (page.st.size === "large" ? "52" : "44") + " pixels. Automatic follows tablet mode."
            Seg {
                Layout.maximumWidth: Math.max(180, page.width - 32)
                options: [{ id: "auto", label: "Automatic" }, { id: "on", label: "Always" }, { id: "off", label: "Off" }]
                current: page.st.targets || "auto"
                onPicked: (id) => page.set("targets", id)
            }
        }
        Cell {
            title: "Target size"
            subtitle: "Large suits bigger fingers, gloves and wall-mounted screens."
            opacity: page.st.targets === "off" ? 0.4 : 1
            Seg {
                options: [{ id: "standard", label: "Standard" }, { id: "large", label: "Large" }]
                current: page.st.size || "standard"
                onPicked: (id) => page.set("size", id)
            }
        }
        Cell {
            last: true
            title: "Right now"
            Rectangle {
                readonly property bool on: Touch.active
                implicitWidth: sizeBadge.implicitWidth + 20
                implicitHeight: 22
                radius: 11
                color: on ? Qt.rgba(Theme.good.r, Theme.good.g, Theme.good.b, 0.16) : Theme.light ? Theme.line : Theme.control
                Text {
                    id: sizeBadge
                    anchors.centerIn: parent
                    text: parent.on ? "Touch sized" : "Pointer sized"
                    color: parent.on ? Theme.good : Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 12
                    font.weight: Font.Medium
                }
            }
        }
    }

    SectionTitle { text: "TOUCH AND HOLD" }
    Card {
        Cell {
            last: true
            title: "Touch and hold to right-click"
            subtitle: "Opens the context menu in Qt apps and in KwickOS panels and apps. Kirigami and GTK apps always do this."
            Toggle {
                checked: page.st.hold !== "off"
                onToggled: (v) => page.set("hold", v ? "on" : "off")
            }
        }
    }

    SectionTitle { text: "KEYBOARD" }
    Card {
        Cell {
            title: "On-screen keyboard"
            subtitle: !page.found("oskhave") ? "No on-screen keyboard is installed for this session."
                      : page.tiling ? "Tap the keyboard button in the bar to show or hide it."
                      : page.session === "gnome" ? "GNOME shows its keyboard when you tap a text field."
                      : "Slides up when you tap a text field and stays away while you type on a real keyboard."
            Toggle {
                enabled: page.found("oskhave") && page.session !== "gnome"
                checked: page.st.osk !== "off"
                onToggled: (v) => page.set("osk", v ? "on" : "off")
            }
        }
        Cell {
            last: true
            title: "Show the keyboard now"
            subtitle: "Also on the lock screen, the login screen and in the installer."
            Btn {
                text: "Show"
                enabled: page.found("oskhave") && page.st.osk !== "off"
                onClicked: Sys.run("kwick-touch keyboard show")
            }
        }
    }

    SectionTitle { text: "GESTURES" }
    Card {
        Cell {
            title: "Swipe in from the screen edges"
            subtitle: !page.found("touchscreen") ? "Needs a touchscreen." : page.session === "gnome" ? "GNOME keeps its own edge swipes." : "The touchscreen gestures listed below that start at an edge."
            Toggle {
                enabled: page.session !== "gnome"
                checked: page.st.edges !== "off"
                onToggled: (v) => page.set("edges", v ? "on" : "off")
            }
        }
        Cell {
            last: true
            title: "Tap to click"
            subtitle: page.found("touchpad") ? "Tap the " + page.padName.toLowerCase() + " with one finger to click, two fingers to right-click." : "No " + page.padName.toLowerCase() + " connected. Applies when one is."
            Toggle {
                checked: page.st.tap !== "off"
                onToggled: (v) => page.set("tap", v ? "on" : "off")
            }
        }
    }

    SectionTitle { text: "ROTATION" }
    Card {
        Cell {
            last: true
            title: "Rotation lock"
            subtitle: !page.found("sensor") ? "This device has no orientation sensor."
                      : page.kde ? "When unlocked the screen turns with the device in tablet mode. Applies from the next login."
                      : "When unlocked the screen turns with the device."
            Toggle {
                enabled: page.found("sensor")
                checked: page.st.rotation === "locked"
                onToggled: (v) => page.set("rotation", v ? "locked" : "auto")
            }
        }
    }

    Repeater {
        model: [
            { device: "touchpad", title: page.padName.toUpperCase() + " GESTURES", have: "touchpad" },
            { device: "touchscreen", title: "TOUCHSCREEN GESTURES", have: "touchscreen" },
            { device: "tablet", title: "TABLET MODE GESTURES", have: "touchscreen" }
        ]
        delegate: ColumnLayout {
            id: grp
            required property var modelData
            readonly property var rows: page.list(modelData.device)
            Layout.fillWidth: true
            visible: rows.length > 0
            spacing: 10

            RowLayout {
                Layout.fillWidth: true
                SectionTitle { text: grp.modelData.title }
                Text {
                    Layout.topMargin: 6
                    visible: !page.found(grp.modelData.have)
                    text: "None connected"
                    color: Theme.faint
                    font.family: Theme.sans
                    font.pixelSize: 12
                }
            }
            Card {
                Repeater {
                    model: grp.rows
                    delegate: Cell {
                        required property var modelData
                        required property int index
                        last: index === grp.rows.length - 1
                        title: modelData.motion
                        Text {
                            Layout.fillWidth: true
                            text: modelData.action
                            color: Theme.sub
                            font.family: Theme.sans
                            font.pixelSize: 13
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }
    }

    SectionTitle { text: "DEVICES" }
    Card {
        Repeater {
            model: [
                { key: "touchscreen", name: "Touchscreen" },
                { key: "touchpad", name: page.padName },
                { key: "pen", name: "Pen or stylus" },
                { key: "sensor", name: "Orientation sensor" }
            ]
            delegate: Cell {
                required property var modelData
                required property int index
                last: index === 3
                title: modelData.name
                Text {
                    text: page.found(modelData.key) ? "Connected" : "Not found"
                    color: page.found(modelData.key) ? Theme.good : Theme.faint
                    font.family: Theme.sans
                    font.pixelSize: 13
                }
            }
        }
    }
    Text {
        Layout.leftMargin: 4
        Layout.fillWidth: true
        text: "Touch and hold opens the context menu in KDE and GTK apps. A pen's lower button right-clicks."
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
}
