import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

Item {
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
    property bool dismissing: false
    signal activated()
    signal dismissed()

    function ago() {
        const m = Math.floor((now - time) / 60000)
        if (m < 1)
            return "Now"
        if (m < 60)
            return m + "m"
        if (m < 1440)
            return Qt.formatTime(time, "h:mm AP")
        return Qt.formatDate(time, "M/d")
    }

    function triggerDismiss(dir) {
        if (dismissing)
            return
        dismissing = true
        card.x = (dir < 0 ? -1 : 1) * Math.max(width, 200)
        dismissTimer.start()
    }

    implicitHeight: Math.max(Touch.hit(54), content.implicitHeight + 28)
    height: dismissing ? 0 : implicitHeight
    clip: true

    Behavior on height {
        enabled: toast.animMs > 0
        NumberAnimation { duration: Math.min(160, toast.animMs); easing.type: Easing.OutCubic }
    }

    Timer {
        id: dismissTimer
        interval: toast.animMs > 0 ? Math.min(160, toast.animMs) : 1
        onTriggered: toast.dismissed()
    }

    MouseArea {
        id: cardArea
        property real startX: 0
        property real startY: 0
        property real lastX: 0
        property double lastT: 0
        property real velocityX: 0
        property string axis: ""
        anchors.fill: parent
        hoverEnabled: true
        preventStealing: axis === "x"
        cursorShape: Qt.PointingHandCursor
        onPressed: mouse => {
            if (toast.dismissing)
                return
            startX = mouse.x
            startY = mouse.y
            lastX = mouse.x
            lastT = Date.now()
            velocityX = 0
            axis = ""
        }
        onPositionChanged: mouse => {
            if (!pressed || toast.dismissing)
                return
            const dx = mouse.x - startX
            const dy = mouse.y - startY
            if (axis === "") {
                if (Math.abs(dx) > 8 && Math.abs(dx) > Math.abs(dy) * 1.2) {
                    axis = "x"
                } else if (Math.abs(dy) > 8 && Math.abs(dy) >= Math.abs(dx)) {
                    axis = "y"
                    return
                } else {
                    return
                }
            }
            if (axis !== "x")
                return
            const t = Date.now()
            const dt = Math.max(1, t - lastT)
            const iv = (mouse.x - lastX) * 1000 / dt
            velocityX = dt > 80 ? iv : velocityX * 0.4 + iv * 0.6
            lastX = mouse.x
            lastT = t
            card.x = dx
        }
        onReleased: {
            if (toast.dismissing)
                return
            if (axis === "x") {
                if (Date.now() - lastT > 80)
                    velocityX = 0
                if (Math.abs(card.x) > card.width * 0.3 || (Math.abs(card.x) > 28 && Math.abs(velocityX) > 480 && card.x * velocityX > 0)) {
                    toast.triggerDismiss(card.x >= 0 ? 1 : -1)
                } else {
                    card.x = 0
                }
            } else if (axis === "") {
                toast.activated()
            }
            axis = ""
        }
        onCanceled: {
            axis = ""
            if (!toast.dismissing)
                card.x = 0
        }
    }

    Item {
        id: card
        width: toast.width
        height: toast.implicitHeight
        opacity: toast.dismissing ? 0 : Math.max(0.15, 1 - Math.abs(x) / Math.max(1, width * 0.72))

        Behavior on x {
            enabled: cardArea.axis !== "x" && toast.animMs > 0
            NumberAnimation { duration: Math.min(160, toast.animMs); easing.type: Easing.OutCubic }
        }

        Behavior on opacity {
            enabled: cardArea.axis !== "x" && toast.animMs > 0
            NumberAnimation { duration: Math.min(160, toast.animMs); easing.type: Easing.OutCubic }
        }

        Rectangle {
            anchors.fill: parent
            radius: 16
            color: cardArea.containsMouse || dismissBtn.containsMouse ? Fluent.controlHover : Fluent.card
            border.width: 1
            border.color: Fluent.controlStroke
        }

        ColumnLayout {
            id: content
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 14
            spacing: 6

            RowLayout {
                Layout.fillWidth: true
                spacing: 8

                Kirigami.Icon {
                    Layout.preferredWidth: 18
                    Layout.preferredHeight: 18
                    Layout.alignment: Qt.AlignVCenter
                    source: toast.appIcon || "preferences-desktop-notification"
                }

                FluentText {
                    Layout.alignment: Qt.AlignVCenter
                    Layout.maximumWidth: Math.max(56, content.width - 140)
                    text: toast.appName || "Notification"
                    font.pixelSize: 12
                    font.weight: Font.Medium
                    level: 1
                    maximumLineCount: 1
                    elide: Text.ElideRight
                }

                Rectangle {
                    id: groupPill
                    visible: toast.groupCount > 0
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: Math.max(24, groupLabel.implicitWidth + 12)
                    Layout.preferredHeight: 18
                    radius: 9
                    color: "#0A84FF"

                    FluentText {
                        id: groupLabel
                        anchors.centerIn: parent
                        horizontalAlignment: Text.AlignHCenter
                        verticalAlignment: Text.AlignVCenter
                        text: "+" + toast.groupCount
                        font.pixelSize: 10
                        font.weight: Font.Bold
                        color: "#ffffff"
                    }
                }

                Item {
                    Layout.fillWidth: true
                }

                FluentText {
                    id: stamp
                    Layout.alignment: Qt.AlignVCenter
                    text: toast.ago()
                    font.pixelSize: 11
                    level: 2
                    visible: text !== ""
                }

                MouseArea {
                    id: dismissBtn
                    Layout.alignment: Qt.AlignVCenter
                    Layout.preferredWidth: 28
                    Layout.preferredHeight: 28
                    hoverEnabled: true
                    visible: cardArea.containsMouse || dismissBtn.containsMouse || Touch.active
                    cursorShape: Qt.PointingHandCursor
                    onClicked: toast.triggerDismiss(1)

                    Rectangle {
                        anchors.fill: parent
                        radius: 14
                        color: dismissBtn.pressed ? Fluent.subtlePressed
                            : dismissBtn.containsMouse ? Fluent.subtleHover : "transparent"
                    }

                    Kirigami.Icon {
                        anchors.centerIn: parent
                        width: 12
                        height: 12
                        source: "window-close-symbolic"
                        isMask: true
                        color: Fluent.text2
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 12

                Kirigami.Icon {
                    id: picture
                    Layout.preferredWidth: 44
                    Layout.preferredHeight: 44
                    Layout.alignment: Qt.AlignTop
                    source: toast.image
                    visible: !!toast.image && toast.image !== toast.appIcon
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3

                    FluentText {
                        Layout.fillWidth: true
                        text: toast.summary
                        font.pixelSize: 14
                        font.weight: Font.Bold
                        color: Fluent.text
                        maximumLineCount: 1
                        elide: Text.ElideRight
                        visible: text !== ""
                    }

                    FluentText {
                        Layout.fillWidth: true
                        text: toast.body.replace(/<[^>]*>/g, "")
                        font.pixelSize: 13
                        level: 1
                        wrapMode: Text.Wrap
                        maximumLineCount: 3
                        elide: Text.ElideRight
                        visible: text !== ""
                    }
                }
            }
        }
    }
}
