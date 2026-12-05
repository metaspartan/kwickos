import QtQuick
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

MouseArea {
    id: toast

    property string appName
    property string appIcon
    property string summary
    property string body
    property var image
    property date time
    property date now
    property int groupCount: 0
    property int animMs: 160
    property bool swiped: false
    property bool dismissing: false
    signal activated()
    signal dismissed()

    function ago() {
        const m = Math.floor((now - time) / 60000)
        if (m < 1)
            return "Now"
        if (m < 60)
            return m + "m ago"
        if (m < 1440)
            return Qt.formatTime(time, "h:mm AP")
        return Qt.formatDate(time, "M/d")
    }

    height: Math.max(Touch.hit(48), content.implicitHeight + 28)
    hoverEnabled: true
    drag.target: toast
    drag.axis: Drag.XAxis
    preventStealing: Math.abs(toast.x) > 8
    opacity: dismissing ? 0 : Math.max(0.15, 1 - Math.abs(x) / Math.max(1, width * 0.75))
    onPressed: swiped = false
    onPositionChanged: {
        if (Math.abs(toast.x) > 6)
            swiped = true
    }
    onClicked: {
        if (!swiped && !dismissing)
            toast.activated()
    }
    onReleased: {
        if (Math.abs(toast.x) > toast.width * 0.3) {
            toast.dismissing = true
            toast.x = toast.x > 0 ? toast.width : -toast.width
            dismissTimer.start()
        } else {
            toast.x = 0
        }
    }
    onCanceled: {
        if (!dismissing)
            toast.x = 0
    }

    Timer {
        id: dismissTimer
        interval: toast.animMs > 0 ? Math.min(160, toast.animMs) : 1
        onTriggered: toast.dismissed()
    }

    Behavior on x {
        enabled: !toast.drag.active && toast.animMs > 0
        NumberAnimation { duration: Math.min(160, toast.animMs); easing.type: Easing.OutCubic }
    }

    Behavior on opacity {
        enabled: !toast.drag.active && toast.animMs > 0
        NumberAnimation { duration: Math.min(160, toast.animMs); easing.type: Easing.OutCubic }
    }

    Rectangle {
        anchors.fill: parent
        radius: Touch.pick(Fluent.overlayRadius, 14)
        color: toast.containsMouse ? Fluent.controlHover : Fluent.card
        border.width: 1
        border.color: Fluent.controlStroke
    }

    Column {
        id: content
        x: 14
        y: 12
        width: parent.width - 28
        spacing: 6

        Row {
            width: parent.width
            spacing: 8

            Kirigami.Icon {
                width: 16
                height: 16
                anchors.verticalCenter: parent.verticalCenter
                source: toast.appIcon || "preferences-desktop-notification"
            }

            FluentText {
                width: Math.max(0, parent.width - 16 - 8 - (groupPill.visible ? groupPill.width + 8 : 0) - Math.max(stamp.width, dismissBtn.visible ? dismissBtn.width : 0) - 8)
                anchors.verticalCenter: parent.verticalCenter
                text: toast.appName
                font.pixelSize: Fluent.caption
                level: 1
                elide: Text.ElideRight
            }

            Rectangle {
                id: groupPill
                visible: toast.groupCount > 0
                anchors.verticalCenter: parent.verticalCenter
                width: groupLabel.implicitWidth + 10
                height: 18
                radius: 9
                color: Qt.rgba(Fluent.accent.r, Fluent.accent.g, Fluent.accent.b, 0.2)

                FluentText {
                    id: groupLabel
                    anchors.centerIn: parent
                    text: "+" + toast.groupCount
                    font.pixelSize: 10
                    font.weight: Font.DemiBold
                    color: Fluent.accent
                }
            }

            FluentText {
                id: stamp
                anchors.verticalCenter: parent.verticalCenter
                text: toast.ago()
                font.pixelSize: Fluent.caption
                level: 2
                visible: !toast.containsMouse && !Touch.active
            }
        }

        Row {
            width: parent.width
            spacing: 12

            Kirigami.Icon {
                id: picture
                width: 48
                height: 48
                source: toast.image
                visible: !!toast.image && toast.image !== toast.appIcon
            }

            Column {
                width: parent.width - (picture.visible ? 60 : 0) - (dismissBtn.visible && !picture.visible ? Touch.pick(22, 32) : 0)
                spacing: 2

                FluentText {
                    width: parent.width
                    text: toast.summary
                    strong: true
                    elide: Text.ElideRight
                }

                FluentText {
                    width: parent.width
                    text: toast.body.replace(/<[^>]*>/g, "")
                    font.pixelSize: Fluent.caption
                    level: 1
                    wrapMode: Text.Wrap
                    maximumLineCount: 3
                    visible: text !== ""
                }
            }
        }
    }

    IconButton {
        id: dismissBtn
        z: 2
        anchors.right: parent.right
        anchors.rightMargin: Touch.pick(6, 2)
        y: Touch.pick(6, 2)
        width: Touch.hit(28)
        height: Touch.hit(28)
        iconSize: Touch.pick(12, 16)
        visible: toast.containsMouse || Touch.active
        icon: "window-close-symbolic"
        onClicked: toast.dismissed()
    }
}
