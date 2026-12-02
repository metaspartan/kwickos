import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page
    spacing: 10

    readonly property var titles: ({
        "appearance": "Appearance & Style", "themes": "Appearance & Style", "font": "Appearance & Style",
        "applications": "Apps", "applications-defaults": "Apps", "applications-permissions": "Apps",
        "display": "Displays", "networksettings": "Network", "regionalsettings": "Language & Region",
        "input-devices": "Input Devices", "keyboard": "Input Devices", "pointing-devices": "Input Devices", "hardware-input-touchscreen": "Input Devices",
        "removable-storage": "Removable Storage", "search": "Search", "security-privacy": "Privacy & Security",
        "session": "Startup & Shutdown", "system-administration": "System", "windowmanagement": "Window Management", "workspace": "Workspace"
    })
    readonly property var curated: {
        const out = {}
        win.pages.forEach(function (p) { if (p.kcm) out[p.kcm] = true })
        return out
    }
    readonly property var groups: {
        const q = win.query
        const by = {}
        Platform.kcms().forEach(function (k) {
            if (page.curated[k.id] || k.id === "kcm_landingpage") return
            if (q !== "" && (k.name + " " + k.description + " " + k.keywords + " " + k.id).toLowerCase().indexOf(q) < 0) return
            const t = page.titles[k.category] || "Other"
            if (!by[t]) by[t] = []
            by[t].push(k)
        })
        return Object.keys(by).sort().map(function (t) {
            return { title: t, items: by[t].sort(function (a, b) { return a.name.localeCompare(b.name) }) }
        })
    }

    Text {
        Layout.fillWidth: true
        Layout.bottomMargin: 4
        text: "Everything else Plasma lets you change. Most pages open right here; a few open in their own window."
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }

    Text {
        visible: page.groups.length === 0
        text: "No matching settings."
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 13
    }

    Repeater {
        model: page.groups
        delegate: ColumnLayout {
            id: group
            required property var modelData
            Layout.fillWidth: true
            spacing: 10
            SectionTitle { text: group.modelData.title.toUpperCase() }
            Card {
                Repeater {
                    model: group.modelData.items
                    delegate: Item {
                        id: row
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        implicitHeight: Touch.hit(Math.max(48, texts.implicitHeight + 18))
                        Rectangle {
                            anchors.fill: parent
                            anchors.margins: 4
                            radius: 8
                            color: area.pressed ? Theme.controlPressed : area.containsMouse ? Theme.hover : "transparent"
                        }
                        Kirigami.Icon {
                            id: icon
                            anchors.left: parent.left
                            anchors.leftMargin: 14
                            anchors.verticalCenter: parent.verticalCenter
                            width: 24
                            height: 24
                            source: row.modelData.icon || "preferences-system"
                        }
                        ColumnLayout {
                            id: texts
                            anchors.left: icon.right
                            anchors.leftMargin: 12
                            anchors.right: chev.left
                            anchors.rightMargin: 8
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 1
                            Text { Layout.fillWidth: true; text: row.modelData.name; color: Theme.text; font.family: Theme.sans; font.pixelSize: 13; elide: Text.ElideRight }
                            Text { Layout.fillWidth: true; visible: text !== ""; text: row.modelData.description; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12; elide: Text.ElideRight }
                        }
                        Text { id: chev; anchors.right: parent.right; anchors.rightMargin: 16; anchors.verticalCenter: parent.verticalCenter; text: row.modelData.quick ? "›" : "↗"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 16 }
                        Rectangle {
                            visible: row.index < group.modelData.items.length - 1
                            height: 1
                            color: Theme.line
                            anchors.left: parent.left
                            anchors.leftMargin: 50
                            anchors.right: parent.right
                            anchors.bottom: parent.bottom
                        }
                        MouseArea { id: area; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: win.openKcm(row.modelData.id) }
                    }
                }
            }
        }
    }
}
