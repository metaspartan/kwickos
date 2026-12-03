import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

FocusScope {
    id: sh
    property string title
    property string message
    property string icon: "file:///usr/share/icons/hicolor/scalable/apps/kwickos-logo.svg"
    property string confirmText: "OK"
    property string cancelText: "Cancel"
    property bool destructive: false
    property bool shown: false
    property bool single: false
    property string ackText: ""
    property bool acked: false
    signal confirmed()
    signal cancelled()
    anchors.fill: parent
    visible: fade.opacity > 0.01
    z: 100

    function show() {
        acked = false
        shown = true
        if (single) okBtn.forceActiveFocus()
        else cancelBtn.forceActiveFocus()
    }
    function hide() { shown = false }

    Rectangle {
        id: fade
        anchors.fill: parent
        color: Theme.scrim
        opacity: sh.shown ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: 200; easing.type: Easing.OutCubic } }
        MouseArea { anchors.fill: parent; hoverEnabled: true; acceptedButtons: Qt.AllButtons; onWheel: (w) => w.accepted = true }
    }

    Rectangle {
        id: panel
        width: Math.min(sh.width - 32, sh.ackText !== "" ? 400 : 340)
        height: Math.min(col.implicitHeight + 40, sh.height - 32)
        anchors.centerIn: parent
        radius: 16
        color: Theme.dark ? "#323232" : "#f6f6f8"
        border.width: 1
        border.color: Theme.dark ? "#26ffffff" : "#1a000000"
        opacity: sh.shown ? 1 : 0
        scale: sh.shown ? 1 : 0.94
        Behavior on opacity { NumberAnimation { duration: 200; easing.type: Easing.OutCubic } }
        Behavior on scale { NumberAnimation { duration: 260; easing.type: Easing.OutBack; easing.overshoot: 1.2 } }

        Rectangle {
            z: -1
            anchors.fill: parent
            anchors.topMargin: 10
            anchors.bottomMargin: -14
            anchors.leftMargin: 6
            anchors.rightMargin: 6
            radius: 22
            color: Theme.shadow
            opacity: 0.55
        }

        Flickable {
            id: sheetFlick
            anchors.fill: parent
            anchors.leftMargin: 22
            anchors.rightMargin: 22
            anchors.topMargin: 24
            anchors.bottomMargin: 16
            contentWidth: width
            contentHeight: col.implicitHeight
            interactive: contentHeight > height + 1
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds

            ColumnLayout {
                id: col
                width: sheetFlick.width
                spacing: 10

                Image {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.preferredWidth: 60
                    Layout.preferredHeight: 60
                    source: sh.icon
                    sourceSize.width: 120
                    sourceSize.height: 120
                    fillMode: Image.PreserveAspectFit
                    smooth: true
                }
                Text {
                    Layout.fillWidth: true
                    Layout.topMargin: 4
                    text: sh.title
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 15
                    font.weight: Font.Bold
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                }
                Text {
                    Layout.fillWidth: true
                    text: sh.message
                    visible: text !== ""
                    color: Theme.text
                    opacity: 0.85
                    font.family: Theme.sans
                    font.pixelSize: 13
                    lineHeight: 1.15
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                }
                Item {
                    id: ack
                    Layout.fillWidth: true
                    Layout.topMargin: 6
                    visible: sh.ackText !== ""
                    implicitHeight: Math.max(Touch.hit(34), ackLabel.implicitHeight + 16)
                    activeFocusOnTab: visible
                    Accessible.role: Accessible.CheckBox
                    Accessible.name: sh.ackText
                    Accessible.checked: sh.acked
                    Keys.onSpacePressed: sh.acked = !sh.acked
                    KeyNavigation.tab: okBtn.enabled ? okBtn : cancelBtn

                    Rectangle {
                        anchors.fill: parent
                        radius: 9
                        color: sh.acked ? Qt.rgba(Theme.bad.r, Theme.bad.g, Theme.bad.b, Theme.dark ? 0.16 : 0.08) : ackMa.containsMouse ? Theme.hover : "transparent"
                        border.width: ack.activeFocus ? 2 : 1
                        border.color: ack.activeFocus ? Theme.focusRing : Theme.line
                    }
                    Rectangle {
                        id: box
                        x: 12
                        anchors.verticalCenter: parent.verticalCenter
                        width: 18
                        height: 18
                        radius: 5
                        color: sh.acked ? Theme.bad : "transparent"
                        border.width: sh.acked ? 0 : 1.5
                        border.color: Theme.faint
                        Text {
                            anchors.centerIn: parent
                            visible: sh.acked
                            text: "✓"
                            color: "#ffffff"
                            font.family: Theme.sans
                            font.pixelSize: 13
                            font.weight: Font.Bold
                        }
                    }
                    Text {
                        id: ackLabel
                        anchors.left: box.right
                        anchors.leftMargin: 10
                        anchors.right: parent.right
                        anchors.rightMargin: 12
                        anchors.verticalCenter: parent.verticalCenter
                        text: sh.ackText
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: 12
                        lineHeight: 1.12
                        wrapMode: Text.WordWrap
                    }
                    MouseArea {
                        id: ackMa
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: { sh.acked = !sh.acked; ack.forceActiveFocus() }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.topMargin: 10
                    spacing: 10
                    KButton {
                        id: cancelBtn
                        Layout.fillWidth: true
                        visible: !sh.single
                        text: sh.cancelText
                        KeyNavigation.right: okBtn
                        KeyNavigation.tab: sh.ackText !== "" ? ack : okBtn
                        onClicked: { sh.hide(); sh.cancelled() }
                        Keys.onReturnPressed: clicked()
                        Keys.onEnterPressed: clicked()
                    }
                    KButton {
                        id: okBtn
                        Layout.fillWidth: true
                        text: sh.confirmText
                        kind: sh.destructive ? "destructive" : "primary"
                        enabled: sh.ackText === "" || sh.acked
                        KeyNavigation.left: cancelBtn
                        KeyNavigation.tab: cancelBtn
                        onClicked: { sh.hide(); sh.confirmed() }
                        Keys.onReturnPressed: clicked()
                        Keys.onEnterPressed: clicked()
                    }
                }
            }
        }
    }

    Keys.onEscapePressed: { hide(); cancelled() }
}
