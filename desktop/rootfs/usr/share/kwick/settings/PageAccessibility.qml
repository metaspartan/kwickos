import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    readonly property var sup: st.supported || ({})
    readonly property string session: st.session || "none"
    readonly property bool mac: Sys.layout === "macos"
    readonly property var filterInfo: ({
        none: { label: "None", sub: "Normal colors" },
        grayscale: { label: "Grayscale", sub: "Shades of grey only" },
        invert: { label: "Invert Colors", sub: "Light becomes dark and dark light" },
        protanopia: { label: "Red/Green (Protanopia)", sub: "For weak or missing red" },
        deuteranopia: { label: "Green/Red (Deuteranopia)", sub: "For weak or missing green" },
        tritanopia: { label: "Blue/Yellow (Tritanopia)", sub: "For weak or missing blue" }
    })
    readonly property var filters: (sup.filters || ["none"]).map(function (f) {
        return { id: f, label: page.filterInfo[f].label, sub: page.filterInfo[f].sub }
    })
    readonly property var sizes: [
        { id: "default", label: "Default" }, { id: "large", label: "Large" },
        { id: "larger", label: "Larger" }, { id: "largest", label: "Largest" }
    ]

    function load() {
        Sys.run("kwick-a11y status --json", function (out) {
            try { page.st = JSON.parse(out) } catch (e) { }
        })
    }

    function set(cmd, key, value) {
        var s = Object.assign({}, page.st)
        s[key] = value
        page.st = s
        Sys.run("kwick-a11y " + cmd + " 2>&1", function () { refresh.restart() })
    }

    function zoomKeys() {
        switch (session) {
        case "kde": return page.mac ? "Zoom in with ⌘= and out with ⌘−, back to normal with ⌘0." : "Zoom in with Meta+= and out with Meta+−, back to normal with Meta+0."
        case "gnome": return "Turn zoom on and off with Alt+Super+8, zoom in and out with Alt+Super+= and Alt+Super+−."
        case "hyprland": return "Zoom in with Super+Alt+= and out with Super+Alt+−, back to normal with Super+Alt+8."
        }
        return "Zoom is not available in this session."
    }

    function filterLine() {
        if ((sup.filters || []).length <= 1)
            return "Color filters are not available in this session."
        if (session === "gnome")
            return "Shows the screen in grayscale or with inverted colors."
        return "Corrects colors for color blindness, or inverts them" + ((sup.filters || []).indexOf("grayscale") >= 0 ? ", or shows them in grayscale." : ".")
    }

    Component.onCompleted: load()

    Timer {
        id: refresh
        interval: 600
        onTriggered: page.load()
    }

    SectionTitle { text: "VISION" }
    Card {
        Cell {
            title: "Use keyboard shortcuts to zoom"
            subtitle: page.zoomKeys()
            Toggle {
                enabled: page.sup.zoom === true
                checked: page.st.zoom === true
                onToggled: (v) => page.set("zoom " + (v ? "on" : "off"), "zoom", v)
            }
        }
        Cell {
            title: "Color filter"
            subtitle: page.filterLine()
            Pick {
                enabled: page.filters.length > 1
                opacity: enabled ? 1 : 0.5
                menuWidth: 300
                options: page.filters
                current: page.st.filter || "none"
                onPicked: (id) => page.set("filter " + id, "filter", id)
            }
        }
        Cell {
            title: "Pointer size"
            subtitle: page.session === "kde" || page.session === "gnome" ? "" : "Apps started before the change keep the old size."
            Seg {
                enabled: page.sup.pointer === true
                options: page.sizes
                current: page.st.pointer || "default"
                onPicked: (id) => page.set("pointer " + id, "pointer", id)
            }
        }
        Cell {
            last: true
            title: "Text size"
            subtitle: "Makes text in KwickOS, KDE and GTK apps 15, 30 or 50% larger. Apps pick it up when they are opened again."
            Seg {
                enabled: page.sup.text === true
                options: page.sizes
                current: page.st.text || "default"
                onPicked: (id) => page.set("text " + id, "text", id)
            }
        }
    }

    SectionTitle { text: "MOTION" }
    Card {
        Cell {
            last: true
            title: "Reduce motion"
            subtitle: page.session === "sway" ? "sway has no animations." : "Turns off window, workspace and menu animations. Turning it off brings back the speed of your Effects preset."
            Toggle {
                enabled: page.sup.reduce_motion === true
                checked: page.st.reduce_motion === true
                onToggled: (v) => page.set("motion " + (v ? "reduced" : "full"), "reduce_motion", v)
            }
        }
    }

    SectionTitle { text: "KEYBOARD" }
    Card {
        Cell {
            last: true
            title: "Sticky keys"
            subtitle: page.sup.sticky_keys ? "Press modifier keys like Shift and " + (page.mac ? "⌘" : "Ctrl") + " one at a time for shortcuts." : "Sticky keys are not available in this session."
            Toggle {
                enabled: page.sup.sticky_keys === true
                checked: page.st.sticky_keys === true
                onToggled: (v) => page.set("sticky " + (v ? "on" : "off"), "sticky_keys", v)
            }
        }
    }

    RowLayout {
        visible: page.session === "kde" || page.session === "gnome"
        Layout.fillWidth: true
        Layout.topMargin: 4
        Text {
            Layout.leftMargin: 4
            Layout.fillWidth: true
            text: "Screen reader, mouse keys, bounce keys and the visual bell are in " + (page.session === "gnome" ? "GNOME" : "KDE") + "'s Accessibility settings."
            color: Theme.sub
            font.family: Theme.sans
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        Btn {
            text: "More Options…"
            onClicked: page.session === "gnome" ? Sys.run("gnome-control-center universal-access") : win.openModule("kcm_access")
        }
    }
}
