import QtQuick
import QtQuick.Layouts

ColumnLayout {
    id: page
    spacing: 10

    property var st: ({})
    property bool loaded: false
    property bool installed: true

    function load() {
        Sys.run("kwick-capture --status 2>/dev/null", function (out, code) {
            page.installed = code === 0 && out.trim() !== ""
            if (page.installed) {
                try { page.st = JSON.parse(out.trim()) } catch (e) { page.st = ({}) }
            }
            page.loaded = true
        })
    }

    function size(bytes) {
        if (!bytes)
            return "0 KB"
        if (bytes >= 1073741824)
            return (bytes / 1073741824).toFixed(1) + " GB"
        if (bytes >= 1048576)
            return (bytes / 1048576).toFixed(1) + " MB"
        return Math.max(1, Math.round(bytes / 1024)) + " KB"
    }

    Component.onCompleted: load()

    Timer {
        interval: 5000
        running: page.visible && Qt.application.state === Qt.ApplicationActive
        repeat: true
        onTriggered: page.load()
    }

    Card {
        RowLayout {
            Layout.fillWidth: true
            Layout.margins: 16
            spacing: 14
            Image {
                source: "file:///usr/share/icons/hicolor/scalable/apps/kwick-capture.svg"
                sourceSize.width: 112
                sourceSize.height: 112
                Layout.preferredWidth: 56
                Layout.preferredHeight: 56
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3
                Text {
                    text: "Screenshots, Recordings and Uploads"
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 17
                    font.weight: Font.DemiBold
                }
                Text {
                    Layout.fillWidth: true
                    text: "Choose what happens after each capture, upload to Imgur, S3-compatible storage, WebDAV, SFTP, FTP or any HTTP API, set capture shortcuts and browse your capture history."
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    lineHeight: 1.12
                }
            }
            Btn {
                text: "Capture Settings…"
                primary: true
                enabled: page.installed
                onClicked: Sys.run("kwick-capture --settings")
            }
        }
    }

    Text {
        Layout.fillWidth: true
        visible: page.loaded && !page.installed
        text: "Capture is not installed. It comes with the kwick-desktop package."
        color: Theme.bad
        font.family: Theme.sans
        font.pixelSize: 12
    }

    SectionTitle { text: "AT A GLANCE" }
    Card {
        Cell {
            title: "Screenshots are saved to"
            subtitle: page.st.saveTo === "clipboard" ? "The clipboard only" : page.st.saveTo === "desktop" ? "The Desktop" : (page.st.imageFolder || "~/Pictures/Screenshots")
            Btn {
                text: "Change…"
                enabled: page.installed
                onClicked: Sys.run("kwick-capture --settings general")
            }
        }
        Cell {
            title: "Upload destinations"
            subtitle: (page.st.destinations || []).length === 0 ? "None yet" : (page.st.destinations || []).join(", ")
            Btn {
                text: "Manage…"
                enabled: page.installed
                onClicked: Sys.run("kwick-capture --settings destinations")
            }
        }
        Cell {
            title: "Shortcuts"
            subtitle: "Capture, an area, a window, the last area, recording and more"
            Btn {
                text: "Change…"
                enabled: page.installed
                onClicked: Sys.run("kwick-capture --settings shortcuts")
            }
        }
        Cell {
            last: true
            title: "History"
            subtitle: (page.st.history || 0) + ((page.st.history || 0) === 1 ? " capture" : " captures") + ", " + page.size(page.st.historyBytes) + (page.st.keepDays > 0 ? ", kept for " + page.st.keepDays + " days" : ", kept until you remove them")
            Btn {
                text: "Open History"
                enabled: page.installed
                onClicked: Sys.run("kwick-capture --history")
            }
        }
    }
}
