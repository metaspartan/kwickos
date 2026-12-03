import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic

Popup {
    id: dlg
    property var target: null
    property bool force: false
    property string error: ""
    property bool perm: false
    property bool busy: false
    anchors.centerIn: Overlay.overlay
    modal: true
    focus: true
    padding: Look.win ? 24 : 20
    width: Math.min(Look.win ? 460 : 400, parent ? parent.width - 40 : 400)
    height: parent ? Math.min(implicitHeight, parent.height - 40) : implicitHeight
    closePolicy: Popup.CloseOnEscape

    function ask(t, f) {
        if (!t || !t.tokens || !t.tokens.length)
            return
        target = t
        force = !!f
        error = ""
        perm = false
        busy = false
        open()
    }

    function finish(reply) {
        busy = false
        if (reply.perm) {
            perm = true
            error = "“" + target.name + "” belongs to another user or to the system. You can end it as an administrator."
        } else if (reply.error) {
            error = reply.error
        } else {
            close()
        }
    }

    function run(f) {
        busy = true
        force = f
        if (perm) {
            if (!Mon.endAsAdmin(target.tokens, f)) {
                busy = false
                error = "The administrator request couldn’t be started."
            }
            return
        }
        Mon.endProcesses(target.tokens, f, dlg.finish)
    }

    Connections {
        target: Mon
        function onAdminDone(code) {
            if (!dlg.opened)
                return
            dlg.busy = false
            if (code === 0)
                dlg.close()
            else if (code !== 126 && code !== 127)
                dlg.error = "“" + (dlg.target ? dlg.target.name : "") + "” couldn’t be ended."
        }
    }

    Overlay.modal: Rectangle { color: Look.light ? Qt.rgba(0, 0, 0, 0.18) : Qt.rgba(0, 0, 0, 0.45) }

    background: Rectangle {
        radius: Look.mac ? 14 : Look.win ? 8 : 14
        color: Look.popup
        border.width: 1
        border.color: Look.light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.1)
    }

    contentItem: ColumnLayout {
        spacing: 14
        Flickable {
            id: bodyFlick
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: body.implicitHeight
            contentWidth: width
            contentHeight: body.implicitHeight
            interactive: contentHeight > height + 1
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            RowLayout {
                id: body
                width: bodyFlick.width
                spacing: 14
                Rectangle {
                    Layout.alignment: Qt.AlignTop
                    implicitWidth: 40
                    implicitHeight: 40
                    radius: 20
                    color: dlg.target && dlg.target.sys || dlg.perm ? Look.warnBg : Look.badBg
                    Glyph {
                        anchors.centerIn: parent
                        name: dlg.perm ? "lock" : dlg.target && dlg.target.sys ? "warning" : "stop"
                        size: 22
                        stroke: 1.8
                        color: dlg.target && dlg.target.sys || dlg.perm ? Look.warn : Look.bad
                    }
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Text {
                        Layout.fillWidth: true
                        text: !dlg.target ? "" : dlg.target.group ? "End " + dlg.target.name + " and its " + dlg.target.kids + " processes?" : "End “" + dlg.target.name + "”?"
                        wrapMode: Text.WordWrap
                        color: Look.text
                        font.family: Look.sans
                        font.pixelSize: Look.win ? 18 : 14
                        font.weight: Font.DemiBold
                    }
                    Text {
                        Layout.fillWidth: true
                        text: dlg.error !== "" ? dlg.error
                            : !dlg.target ? ""
                            : dlg.target.sys ? "This is part of the desktop session or the system. Ending it can log you out or stop the desktop from working."
                            : "End asks the app to quit and lets it save its work. Force End stops it at once, and unsaved changes are lost."
                        wrapMode: Text.WordWrap
                        color: dlg.error !== "" && !dlg.perm ? Look.bad : Look.sub
                        font.family: Look.sans
                        font.pixelSize: Look.body
                    }
                    Text {
                        visible: !!dlg.target && !dlg.target.group && dlg.target.pid > 0
                        text: dlg.target ? "Process ID " + dlg.target.pid : ""
                        color: Look.faint
                        font.family: Look.sans
                        font.pixelSize: Look.small
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Item { Layout.fillWidth: true }
            Btn {
                text: "Cancel"
                onClicked: dlg.close()
            }
            Btn {
                text: dlg.perm ? "Force End as Admin" : "Force End"
                danger: true
                enabled: !dlg.busy
                onClicked: dlg.run(true)
            }
            Btn {
                text: dlg.perm ? "End as Admin" : "End"
                primary: true
                enabled: !dlg.busy
                onClicked: dlg.run(false)
            }
        }
    }
}
