pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Layouts

Rectangle {
    id: overlay

    property bool active: false
    property string callId: ""
    property string callerName: ""
    property string callerNumber: ""
    property string callState: "dialing"
    property int elapsedSeconds: 0
    property bool muted: false
    property bool speakerOn: false
    property bool onHold: false
    property bool showKeypad: false
    property string dtmfLog: ""

    signal hangupRequested()
    signal answerRequested()
    signal dtmfPressed(string digit)
    signal muteToggled(bool muted)
    signal speakerToggled(bool enabled)
    signal holdToggled(bool held)

    visible: active
    z: 50
    gradient: Gradient {
        GradientStop { position: 0.0; color: Look.callTop }
        GradientStop { position: 0.55; color: Look.callMid }
        GradientStop { position: 1.0; color: Look.callBot }
    }

    function formatElapsed(sec) {
        const m = Math.floor(sec / 60)
        const s = sec % 60
        return (m < 10 ? "0" : "") + m + ":" + (s < 10 ? "0" : "") + s
    }

    function initials(text) {
        const parts = String(text || "").trim().split(/\s+/).filter(function (p) { return p.length > 0 })
        if (parts.length >= 2)
            return (parts[0][0] + parts[1][0]).toUpperCase()
        if (parts.length === 1 && /[A-Za-z]/.test(parts[0][0]))
            return parts[0].slice(0, 2).toUpperCase()
        return "#"
    }

    Timer {
        id: callTimer
        interval: 1000
        repeat: true
        running: overlay.active && overlay.callState === "active" && !overlay.onHold
        onTriggered: overlay.elapsedSeconds += 1
    }

    MouseArea {
        anchors.fill: parent
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 28
        spacing: 18

        Item { Layout.fillHeight: true; Layout.maximumHeight: 28 }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 12

            Rectangle {
                Layout.alignment: Qt.AlignHCenter
                Layout.preferredWidth: 88
                Layout.preferredHeight: 88
                radius: 44
                color: Qt.rgba(0.18, 0.78, 0.42, 0.22)
                border.width: 2
                border.color: Qt.rgba(0.24, 0.85, 0.48, 0.45)

                Text {
                    anchors.centerIn: parent
                    text: overlay.initials(overlay.callerName || overlay.callerNumber)
                    font.family: Look.sansFont
                    font.pixelSize: 32
                    font.weight: Font.DemiBold
                    color: "#ffffff"
                }
            }

            Text {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: overlay.callerName !== "" ? overlay.callerName : overlay.callerNumber
                font.family: Look.sansFont
                font.pixelSize: 28
                font.weight: Font.DemiBold
                color: "#ffffff"
                elide: Text.ElideRight
            }

            Text {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                visible: overlay.callerName !== ""
                text: overlay.callerNumber
                font.family: Look.sansFont
                font.pixelSize: 15
                color: Qt.rgba(1, 1, 1, 0.68)
            }

            Text {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                text: {
                    if (overlay.onHold) return "On Hold · " + overlay.formatElapsed(overlay.elapsedSeconds)
                    if (overlay.callState === "ringing-in") return "Incoming Call…"
                    if (overlay.callState === "dialing" || overlay.callState === "ringing-out") return "Calling…"
                    return overlay.formatElapsed(overlay.elapsedSeconds)
                }
                font.family: Look.monoFont
                font.pixelSize: 16
                font.weight: Font.Medium
                color: overlay.onHold ? "#ffd60a" : "#7ee8a3"
            }

            Text {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                visible: overlay.showKeypad && overlay.dtmfLog !== ""
                text: overlay.dtmfLog
                font.family: Look.monoFont
                font.pixelSize: 18
                color: "#ffffff"
                elide: Text.ElideLeft
            }
        }

        Item { Layout.fillHeight: true }

        GridLayout {
            visible: overlay.showKeypad
            Layout.alignment: Qt.AlignHCenter
            columns: 3
            columnSpacing: 18
            rowSpacing: 12

            Repeater {
                model: ["1", "2", "3", "4", "5", "6", "7", "8", "9", "*", "0", "#"]
                delegate: Rectangle {
                    id: dtmfKey
                    required property string modelData
                    Layout.preferredWidth: 64
                    Layout.preferredHeight: 64
                    radius: 32
                    color: dtmfArea.pressed ? Qt.rgba(1, 1, 1, 0.26) : Qt.rgba(1, 1, 1, 0.12)
                    border.width: 1
                    border.color: Qt.rgba(1, 1, 1, 0.14)
                    scale: dtmfArea.pressed ? 0.92 : 1.0
                    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                    Text {
                        anchors.centerIn: parent
                        text: dtmfKey.modelData
                        font.family: Look.sansFont
                        font.pixelSize: 24
                        font.weight: Font.Medium
                        color: "#ffffff"
                    }

                    MouseArea {
                        id: dtmfArea
                        anchors.fill: parent
                        onClicked: {
                            overlay.dtmfLog += dtmfKey.modelData
                            overlay.dtmfPressed(dtmfKey.modelData)
                        }
                    }
                }
            }
        }

        GridLayout {
            visible: !overlay.showKeypad && overlay.callState !== "ringing-in"
            Layout.alignment: Qt.AlignHCenter
            columns: 2
            columnSpacing: 36
            rowSpacing: 22

            Repeater {
                model: [
                    { id: "mute", label: "Mute", icon: "micoff" },
                    { id: "keypad", label: "Keypad", icon: "keypad" },
                    { id: "speaker", label: "Speaker", icon: "speaker" },
                    { id: "hold", label: "Hold", icon: "pause" }
                ]
                delegate: ColumnLayout {
                    id: actCol
                    required property var modelData
                    readonly property bool isOn: (modelData.id === "mute" && overlay.muted)
                        || (modelData.id === "speaker" && overlay.speakerOn)
                        || (modelData.id === "hold" && overlay.onHold)
                        || (modelData.id === "keypad" && overlay.showKeypad)
                    spacing: 8

                    Rectangle {
                        Layout.alignment: Qt.AlignHCenter
                        Layout.preferredWidth: 68
                        Layout.preferredHeight: 68
                        radius: 34
                        color: actCol.isOn ? Look.callBtnActive : (actArea.pressed ? Qt.rgba(1, 1, 1, 0.24) : Look.callBtn)
                        border.width: 1
                        border.color: Qt.rgba(1, 1, 1, 0.14)
                        scale: actArea.pressed ? 0.92 : 1.0
                        Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                        Glyph {
                            anchors.centerIn: parent
                            name: actCol.modelData.icon
                            size: 26
                            stroke: 2.0
                            color: actCol.isOn ? "#10141c" : "#ffffff"
                        }

                        MouseArea {
                            id: actArea
                            anchors.fill: parent
                            onClicked: {
                                if (actCol.modelData.id === "mute") {
                                    overlay.muted = !overlay.muted
                                    overlay.muteToggled(overlay.muted)
                                } else if (actCol.modelData.id === "speaker") {
                                    overlay.speakerOn = !overlay.speakerOn
                                    overlay.speakerToggled(overlay.speakerOn)
                                } else if (actCol.modelData.id === "hold") {
                                    overlay.onHold = !overlay.onHold
                                    overlay.holdToggled(overlay.onHold)
                                } else if (actCol.modelData.id === "keypad") {
                                    overlay.showKeypad = !overlay.showKeypad
                                }
                            }
                        }
                    }

                    Text {
                        Layout.alignment: Qt.AlignHCenter
                        text: actCol.modelData.label
                        font.family: Look.sansFont
                        font.pixelSize: 13
                        color: Qt.rgba(1, 1, 1, 0.86)
                    }
                }
            }
        }

        Item { Layout.fillHeight: true; Layout.maximumHeight: 28 }

        RowLayout {
            Layout.alignment: Qt.AlignHCenter
            spacing: 36

            Rectangle {
                visible: overlay.showKeypad
                Layout.preferredWidth: 56
                Layout.preferredHeight: 56
                radius: 28
                color: hideKpArea.pressed ? Qt.rgba(1, 1, 1, 0.24) : Qt.rgba(1, 1, 1, 0.14)
                Text {
                    anchors.centerIn: parent
                    text: "Hide"
                    font.family: Look.sansFont
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    color: "#ffffff"
                }
                MouseArea {
                    id: hideKpArea
                    anchors.fill: parent
                    onClicked: overlay.showKeypad = false
                }
            }

            Rectangle {
                visible: overlay.callState === "ringing-in"
                Layout.preferredWidth: 72
                Layout.preferredHeight: 72
                radius: 36
                color: ansArea.pressed ? Look.callGreenPressed : Look.callGreen
                scale: ansArea.pressed ? 0.92 : 1.0
                Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                Glyph {
                    anchors.centerIn: parent
                    name: "handset"
                    size: 30
                    filled: true
                    color: "#ffffff"
                }

                MouseArea {
                    id: ansArea
                    anchors.fill: parent
                    onClicked: overlay.answerRequested()
                }
            }

            Rectangle {
                Layout.preferredWidth: 72
                Layout.preferredHeight: 72
                radius: 36
                color: endArea.pressed ? Look.endRedPressed : Look.endRed
                scale: endArea.pressed ? 0.92 : 1.0
                Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

                Glyph {
                    anchors.centerIn: parent
                    name: "hangup"
                    size: 32
                    filled: true
                    color: "#ffffff"
                }

                MouseArea {
                    id: endArea
                    anchors.fill: parent
                    onClicked: overlay.hangupRequested()
                }
            }
        }

        Item { Layout.preferredHeight: 12 }
    }
}
