import QtQuick
import QtQuick.Effects
import "file:///usr/share/kwick/qml/touch"

Item {
    id: look
    property real lw: 1920
    property real lh: 1080
    property bool on: false
    property string caption: ""
    property string wallpaper: ""
    signal clicked()
    signal hovered(bool inside)
    readonly property real screenW: width - 12
    readonly property real screenH: Math.round(screenW * lh / lw)
    readonly property real k: screenW / lw
    implicitHeight: screenH + 34

    Rectangle {
        id: ring
        x: 2
        y: 2
        width: look.screenW + 8
        height: look.screenH + 8
        radius: 9
        color: "transparent"
        border.width: look.on ? 2.5 : 0
        border.color: Theme.accent
    }

    Rectangle {
        id: shape
        x: 6
        y: 6
        width: look.screenW
        height: look.screenH
        radius: 5
        visible: false
        layer.enabled: true
    }

    MultiEffect {
        x: 6
        y: 6
        width: look.screenW
        height: look.screenH
        source: screen
        maskEnabled: true
        maskSource: shape
        maskThresholdMin: 0.5
        maskSpreadAtMin: 1.0
    }

    Rectangle {
        x: 6
        y: 6
        z: 2
        width: look.screenW
        height: look.screenH
        radius: 5
        color: "transparent"
        border.width: 1
        border.color: Theme.light ? "#33000000" : "#2effffff"
    }

    Item {
        id: screen
        x: 6
        y: 6
        width: look.screenW
        height: look.screenH
        visible: false
        layer.enabled: true

        Rectangle {
            anchors.fill: parent
            gradient: Gradient {
                GradientStop { position: 0; color: Theme.light ? "#b9c3d9" : "#4a5068" }
                GradientStop { position: 1; color: Theme.light ? "#7d88a6" : "#23263a" }
            }
        }

        Image {
            anchors.fill: parent
            visible: status === Image.Ready
            asynchronous: true
            fillMode: Image.PreserveAspectCrop
            sourceSize.width: 320
            source: look.wallpaper !== "" ? "file://" + look.wallpaper : ""
        }

        Rectangle {
            visible: Sys.layout !== "windows"
            width: parent.width
            height: Math.max(2, Math.round((Sys.layout === "macos" ? 26 : 32) * look.k))
            color: Sys.layout === "macos" ? (Theme.light ? "#d9ffffff" : "#b3262626") : "#e61a1b26"
        }

        Rectangle {
            visible: Sys.layout === "windows"
            y: parent.height - height
            width: parent.width
            height: Math.max(3, Math.round(48 * look.k))
            color: Theme.light ? "#d9f3f3f3" : "#e6202020"
        }

        Rectangle {
            id: sample
            readonly property real ww: Math.min(parent.width * 0.9, 700 * look.k)
            readonly property real wh: Math.min(parent.height * 0.74, 440 * look.k)
            width: Math.round(ww)
            height: Math.round(wh)
            anchors.centerIn: parent
            anchors.verticalCenterOffset: Math.round((Sys.layout === "windows" ? -16 : 10) * look.k)
            radius: Math.max(2, Math.round(10 * look.k))
            color: Theme.light ? "#ffffff" : "#2c2c2e"
            border.width: 1
            border.color: Theme.light ? "#26000000" : "#26ffffff"
            clip: true

            Rectangle {
                width: parent.width
                height: Math.max(3, Math.round(36 * look.k))
                color: Theme.light ? "#f2f2f2" : "#3a3a3c"
                Row {
                    visible: Sys.layout === "macos"
                    x: Math.round(13 * look.k)
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Math.max(1, Math.round(8 * look.k))
                    Repeater {
                        model: ["#ff5f57", "#febc2e", "#28c840"]
                        delegate: Rectangle {
                            required property string modelData
                            width: Math.max(2, Math.round(12 * look.k))
                            height: width
                            radius: width / 2
                            color: modelData
                        }
                    }
                }
                Row {
                    visible: Sys.layout !== "macos"
                    anchors.right: parent.right
                    anchors.rightMargin: Math.round(12 * look.k)
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Math.max(1, Math.round(14 * look.k))
                    Repeater {
                        model: 3
                        delegate: Rectangle {
                            width: Math.max(2, Math.round(11 * look.k))
                            height: Math.max(1, Math.round(2 * look.k))
                            color: Theme.sub
                        }
                    }
                }
            }

            Column {
                x: Math.round(22 * look.k)
                y: Math.round(58 * look.k)
                spacing: Math.max(1, Math.round(12 * look.k))
                Rectangle {
                    width: Math.round(300 * look.k)
                    height: Math.max(2, Math.round(20 * look.k))
                    radius: height / 2
                    color: Theme.light ? "#d0d0d0" : "#5a5a5e"
                }
                Repeater {
                    model: [0.92, 0.8, 0.88, 0.6, 0.85, 0.7, 0.9]
                    delegate: Rectangle {
                        required property real modelData
                        width: Math.round((sample.width - 44 * look.k) * modelData)
                        height: Math.max(1, Math.round(11 * look.k))
                        radius: height / 2
                        color: Theme.light ? "#e4e4e4" : "#48484c"
                    }
                }
            }
        }
    }

    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        y: look.screenH + 18
        width: parent.width
        horizontalAlignment: Text.AlignHCenter
        text: look.caption
        color: look.on ? Theme.text : Theme.sub
        elide: Text.ElideRight
        font.family: Theme.sans
        font.pixelSize: 11
        font.weight: look.on ? Font.Medium : Font.Normal
    }

    MouseArea {
        anchors.fill: parent
        anchors.topMargin: Touch.pick(0, -4)
        anchors.bottomMargin: Touch.pick(0, -4)
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onClicked: look.clicked()
        onContainsMouseChanged: look.hovered(containsMouse)
    }
}
