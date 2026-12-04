import QtQuick
import QtQuick.Layouts

Item {
    id: hint
    Layout.fillWidth: true
    implicitHeight: 196

    readonly property bool efficientMode: typeof Platform !== "undefined" && Platform.efficient === true
    property bool userToggle: false
    readonly property bool playing: efficientMode ? userToggle : !userToggle
    property bool running: hint.visible && Qt.application.state === Qt.ApplicationActive && hint.playing
    property real lift: 0
    property real spread: 0
    property real side: 0
    property real dot: 0
    property string caption: "Swipe up from the bottom edge to go home"

    onEfficientModeChanged: userToggle = false
    onRunningChanged: if (!running) { lift = 0; spread = 0; side = 0; dot = 0 }

    readonly property real sw: 236
    readonly property real sh: 150
    readonly property color glass: Theme.light ? "#e6e8ee" : "#3a3a3e"
    readonly property color appA: Theme.light ? "#ffffff" : "#5a5a60"
    readonly property color appB: Theme.info
    readonly property color appC: Theme.good

    Rectangle {
        id: device
        anchors.horizontalCenter: parent.horizontalCenter
        y: 8
        width: hint.sw + 16
        height: hint.sh + 16
        radius: 22
        color: Theme.light ? "#1c1c1e" : "#0c0c0d"

        Rectangle {
            id: screen
            x: 8
            y: 8
            width: hint.sw
            height: hint.sh
            radius: 15
            clip: true
            gradient: Gradient {
                GradientStop { position: 0; color: Theme.light ? "#6d7fd9" : "#3b3f8f" }
                GradientStop { position: 1; color: Theme.light ? "#c27ad6" : "#7a3f86" }
            }

            Repeater {
                model: [
                    { c: hint.appC, o: 2 },
                    { c: hint.appB, o: 1 },
                    { c: hint.appA, o: 0 }
                ]
                delegate: Rectangle {
                    required property var modelData
                    readonly property real s: 1 - 0.5 * Math.max(hint.lift, hint.spread * 0.92)
                    readonly property real offset: modelData.o * (screen.width * s + 10) * hint.spread
                    width: screen.width * s
                    height: screen.height * s
                    x: (screen.width - width) / 2 - offset + (modelData.o === 0 ? hint.side * (screen.width + 10) : modelData.o === 1 && hint.side > 0 ? (hint.side - 1) * (screen.width + 10) : 0)
                    y: (screen.height - height) / 2 - hint.lift * 18 - hint.spread * 6
                    radius: 15 * (0.6 + 0.4 * s)
                    color: modelData.c
                    opacity: modelData.o === 0 ? 1 - hint.lift * 0.9 : (modelData.o === 1 && hint.side > 0 ? 1 : hint.spread)
                    border.width: 1
                    border.color: Qt.rgba(0, 0, 0, 0.12)

                    Column {
                        x: 10 * parent.s
                        y: 10 * parent.s
                        spacing: 5 * parent.s
                        Repeater {
                            model: 3
                            delegate: Rectangle {
                                required property int index
                                width: (index === 0 ? 90 : 130 - index * 30) * parent.parent.s
                                height: 6 * parent.parent.s
                                radius: height / 2
                                color: Qt.rgba(0, 0, 0, 0.16)
                            }
                        }
                    }
                }
            }

            Rectangle {
                anchors.horizontalCenter: parent.horizontalCenter
                y: parent.height - 9
                width: 50
                height: 4
                radius: 2
                color: Qt.rgba(1, 1, 1, 0.85)
                opacity: 1 - Math.max(hint.lift, hint.spread)
            }

            Rectangle {
                width: 22
                height: 22
                radius: 11
                x: parent.width / 2 - 11 + hint.side * parent.width * 0.32
                y: parent.height - 14 - hint.dot * parent.height * 0.42
                color: Qt.rgba(1, 1, 1, 0.55)
                border.width: 2
                border.color: Qt.rgba(1, 1, 1, 0.9)
                opacity: hint.dot > 0 || hint.side > 0 ? 1 : 0
                Behavior on opacity {
                    NumberAnimation { duration: 140 }
                }
            }
        }
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: hint.userToggle = !hint.userToggle
        }
    }

    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: device.bottom
        anchors.topMargin: 8
        width: parent.width - 24
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.WordWrap
        text: hint.playing ? hint.caption : "Tap preview to animate gestures"
        color: Theme.sub
        font.family: Theme.sans
        font.pixelSize: 12
    }

    SequentialAnimation {
        running: hint.running
        loops: Animation.Infinite

        ScriptAction { script: hint.caption = "Swipe up from the bottom edge to go home" }
        PauseAnimation { duration: 500 }
        ParallelAnimation {
            NumberAnimation { target: hint; property: "dot"; from: 0; to: 1; duration: 420; easing.type: Easing.OutCubic }
            NumberAnimation { target: hint; property: "lift"; from: 0; to: 1; duration: 460; easing.type: Easing.OutCubic }
        }
        PropertyAction { target: hint; property: "dot"; value: 0 }
        PauseAnimation { duration: 900 }
        PropertyAction { target: hint; property: "lift"; value: 0 }
        ScriptAction { script: hint.caption = "Swipe up and hold for the app switcher" }
        PauseAnimation { duration: 500 }
        NumberAnimation { target: hint; property: "dot"; from: 0; to: 0.6; duration: 380; easing.type: Easing.OutCubic }
        PauseAnimation { duration: 260 }
        NumberAnimation { target: hint; property: "spread"; from: 0; to: 1; duration: 380; easing.type: Easing.OutCubic }
        PropertyAction { target: hint; property: "dot"; value: 0 }
        PauseAnimation { duration: 1300 }
        NumberAnimation { target: hint; property: "spread"; to: 0; duration: 300; easing.type: Easing.InOutCubic }
        ScriptAction { script: hint.caption = "Swipe along the bottom edge to switch apps" }
        PauseAnimation { duration: 500 }
        NumberAnimation { target: hint; property: "side"; from: 0; to: 1; duration: 520; easing.type: Easing.InOutCubic }
        PauseAnimation { duration: 1100 }
        PropertyAction { target: hint; property: "side"; value: 0 }
    }
}
