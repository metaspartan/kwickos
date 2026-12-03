import QtQuick
import QtQuick.Layouts
import QtQuick.Effects
import "file:///usr/share/kwick/qml/touch"

FocusScope {
    id: sb
    property string otherName: "Windows"
    property bool shrink: true
    property real other: 0
    property real otherUsed: 0
    property real value: 0
    property real minValue: 0
    property real maxValue: 0
    property real step: 1e9
    signal moved(real v)

    readonly property real total: shrink ? other : other + maxValue
    readonly property real otherNow: shrink ? other - value : other
    readonly property real spare: shrink ? 0 : maxValue - value
    readonly property color otherColor: Theme.dark ? "#3d8bfd" : "#2f6fde"
    readonly property color otherUsedColor: Theme.dark ? "#2a63b8" : "#1f4fa6"
    readonly property real knobSize: Math.round(22 * Touch.knob)
    readonly property real splitX: total > 0 ? bar.width * (shrink ? otherNow : other + value) / total : 0

    Layout.fillWidth: true
    implicitHeight: col.implicitHeight
    activeFocusOnTab: true

    Accessible.role: Accessible.Slider
    Accessible.name: "Space for KwickOS"
    Accessible.description: Inst.bytes(value) + " for KwickOS, " + Inst.bytes(otherNow) + " for " + otherName

    function setValue(v) {
        var s = Math.round(v / step) * step
        if (Math.abs(v - maxValue) < step / 2) s = maxValue
        if (Math.abs(v - minValue) < step / 2) s = minValue
        s = Math.max(minValue, Math.min(maxValue, s))
        if (s !== value) moved(s)
    }

    function fromX(x) {
        var f = Math.max(0, Math.min(1, x / bar.width))
        if (shrink) setValue(total - f * total)
        else setValue(f * total - other)
    }

    function nudge(n) {
        setValue(value + (shrink ? -n : n) * step)
    }

    Keys.onLeftPressed: nudge(-1)
    Keys.onRightPressed: nudge(1)
    Keys.onPressed: (e) => {
        if (e.key === Qt.Key_PageUp) { nudge(10); e.accepted = true }
        else if (e.key === Qt.Key_PageDown) { nudge(-10); e.accepted = true }
        else if (e.key === Qt.Key_Home) { setValue(shrink ? maxValue : minValue); e.accepted = true }
        else if (e.key === Qt.Key_End) { setValue(shrink ? minValue : maxValue); e.accepted = true }
    }

    ColumnLayout {
        id: col
        anchors.left: parent.left
        anchors.right: parent.right
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            ColumnLayout {
                spacing: 1
                Layout.fillWidth: true
                RowLayout {
                    spacing: 6
                    Rectangle { implicitWidth: 10; implicitHeight: 10; radius: 5; color: sb.otherColor }
                    Text {
                        Layout.fillWidth: true
                        text: sb.otherName
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: Theme.smallSize
                        elide: Text.ElideRight
                    }
                }
                Text {
                    text: Inst.bytes(sb.otherNow)
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 20
                    font.weight: Font.DemiBold
                    font.features: { "tnum": 1 }
                }
            }
            ColumnLayout {
                spacing: 1
                Layout.alignment: Qt.AlignRight
                RowLayout {
                    Layout.alignment: Qt.AlignRight
                    spacing: 6
                    Rectangle { implicitWidth: 10; implicitHeight: 10; radius: 5; color: Theme.accent }
                    Text {
                        text: "KwickOS"
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: Theme.smallSize
                    }
                }
                Text {
                    Layout.alignment: Qt.AlignRight
                    text: Inst.bytes(sb.value)
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 20
                    font.weight: Font.DemiBold
                    font.features: { "tnum": 1 }
                }
            }
        }

        Item {
            id: track
            Layout.fillWidth: true
            implicitHeight: Math.max(sb.knobSize + 8, Touch.hit(30))

            Rectangle {
                anchors.fill: bar
                anchors.margins: -3
                radius: bar.height / 2 + 3
                color: "transparent"
                border.width: 3.5
                border.color: Theme.focusRing
                visible: sb.activeFocus
            }

            Item {
                id: bar
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                height: 22
                layer.enabled: true
                layer.smooth: true
                layer.effect: MultiEffect { maskEnabled: true; maskSource: barMask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }

                Rectangle { anchors.fill: parent; color: Theme.track }
                Rectangle {
                    x: 0
                    width: sb.total > 0 ? bar.width * sb.otherNow / sb.total : 0
                    height: parent.height
                    color: sb.otherColor
                }
                Rectangle {
                    x: 0
                    width: sb.total > 0 ? bar.width * Math.min(sb.otherUsed, sb.otherNow) / sb.total : 0
                    height: parent.height
                    color: sb.otherUsedColor
                }
                Rectangle {
                    x: sb.total > 0 ? bar.width * sb.otherNow / sb.total : 0
                    width: sb.total > 0 ? bar.width * sb.value / sb.total : 0
                    height: parent.height
                    color: Theme.accent
                }
                Rectangle {
                    x: sb.total > 0 ? bar.width * sb.otherNow / sb.total - 1 : 0
                    width: 2
                    height: parent.height
                    color: Theme.card
                }
            }
            Rectangle {
                id: barMask
                width: bar.width
                height: bar.height
                radius: height / 2
                visible: false
                layer.enabled: true
            }

            Rectangle {
                id: knob
                width: sb.knobSize
                height: sb.knobSize
                radius: width / 2
                x: Math.max(0, Math.min(track.width - width, sb.splitX - width / 2))
                anchors.verticalCenter: bar.verticalCenter
                color: "#ffffff"
                border.width: 0.5
                border.color: "#33000000"
                scale: drag.pressed ? 1.08 : 1
                Behavior on scale { NumberAnimation { duration: 120 } }
                Rectangle {
                    z: -1
                    anchors.fill: parent
                    anchors.topMargin: 1.5
                    anchors.bottomMargin: -1.5
                    radius: width / 2
                    color: "#40000000"
                }
                Row {
                    anchors.centerIn: parent
                    spacing: 2.5
                    Repeater {
                        model: 2
                        Rectangle { width: 1.5; height: sb.knobSize * 0.36; radius: 0.75; color: "#59000000" }
                    }
                }
            }

            MouseArea {
                id: drag
                anchors.fill: parent
                anchors.topMargin: Touch.pick(-6, -12)
                anchors.bottomMargin: Touch.pick(-6, -12)
                cursorShape: Qt.SizeHorCursor
                preventStealing: true
                onPressed: (m) => { sb.forceActiveFocus(); sb.fromX(m.x) }
                onPositionChanged: (m) => { if (pressed) sb.fromX(m.x) }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Text {
                Layout.fillWidth: true
                text: sb.shrink ? sb.otherName + " keeps at least " + Inst.bytes(sb.other - sb.maxValue) : sb.otherName + " is not changed"
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 11
                elide: Text.ElideRight
            }
            Text {
                text: sb.spare > sb.step / 2 ? Inst.bytes(sb.spare) + " left unused" : "KwickOS needs at least " + Inst.bytes(sb.minValue)
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 11
                horizontalAlignment: Text.AlignRight
            }
        }
    }
}
