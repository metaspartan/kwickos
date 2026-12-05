import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

ColumnLayout {
    id: page

    property var cell: null
    property bool reduceMotion: false

    readonly property bool available: !!cell && cell.available
    readonly property bool dataOn: available && cell.enabled
    readonly property bool locked: available && cell.locked
    readonly property bool roamingOn: available && cell.roaming
    readonly property string currentMode: cell && cell.mode ? cell.mode : "auto"
    readonly property color accentBlue: "#0A84FF"
    readonly property color statusGreen: "#30D158"
    readonly property color statusAmber: "#FF9F0A"
    readonly property color cardBg: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.07)
    readonly property color cardStroke: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.09)
    readonly property color trackBg: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.09)
    readonly property color dotColor: !dataOn ? Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.35)
        : locked || (cell && cell.state === "searching") ? statusAmber : statusGreen
    readonly property string statusLine: !available ? "No cellular modem"
        : locked ? "SIM card locked"
        : !dataOn ? "Mobile data off"
        : cell && cell.state === "searching" ? "Searching for signal…"
        : cell && cell.number !== "" ? cell.number
        : "Connected"

    signal back()
    signal openPhone()
    signal openSettings()

    spacing: 8

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 4
        Layout.rightMargin: 10
        spacing: 6

        MouseArea {
            implicitWidth: Touch.hit(32)
            implicitHeight: Touch.hit(32)
            cursorShape: Qt.PointingHandCursor
            onClicked: page.back()

            Kirigami.Icon {
                anchors.centerIn: parent
                width: 16
                height: 16
                source: "go-previous-symbolic"
            }
        }

        PlasmaComponents3.Label {
            Layout.fillWidth: true
            text: page.cell && page.cell.tech && page.cell.tech.indexOf("5G") === 0 ? "5G Mobile" : "Cellular"
            font.weight: Font.Bold
            maximumLineCount: 1
            elide: Text.ElideRight
            textFormat: Text.PlainText
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 8
        Layout.rightMargin: 8
        implicitHeight: heroRow.implicitHeight + 24
        radius: 14
        color: page.cardBg
        border.width: 1
        border.color: page.cardStroke

        RowLayout {
            id: heroRow
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 10

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 3

                RowLayout {
                    Layout.fillWidth: true
                    spacing: 7

                    Rectangle {
                        Layout.preferredWidth: 9
                        Layout.preferredHeight: 9
                        Layout.alignment: Qt.AlignVCenter
                        radius: 4.5
                        color: page.dotColor
                    }

                    PlasmaComponents3.Label {
                        Layout.fillWidth: !techPill.visible
                        Layout.maximumWidth: techPill.visible ? 150 : 220
                        Layout.alignment: Qt.AlignVCenter
                        text: page.cell && page.cell.carrier !== "" ? page.cell.carrier : "Cellular"
                        font.pixelSize: 15
                        font.weight: Font.DemiBold
                        textFormat: Text.PlainText
                        maximumLineCount: 1
                        elide: Text.ElideRight
                    }

                    Rectangle {
                        id: techPill
                        visible: page.dataOn && !!page.cell && page.cell.tech !== ""
                        Layout.alignment: Qt.AlignVCenter
                        Layout.preferredHeight: 20
                        Layout.preferredWidth: Math.max(28, techText.implicitWidth + 14)
                        radius: 10
                        color: page.accentBlue

                        Text {
                            id: techText
                            anchors.fill: parent
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            text: page.cell ? page.cell.tech : ""
                            color: "#ffffff"
                            font.pixelSize: 11
                            font.weight: Font.Bold
                            lineHeight: 1.0
                            textFormat: Text.PlainText
                        }
                    }

                    Item {
                        visible: techPill.visible
                        Layout.fillWidth: true
                    }
                }

                PlasmaComponents3.Label {
                    Layout.fillWidth: true
                    text: page.statusLine
                    font: Kirigami.Theme.smallFont
                    opacity: page.locked ? 1.0 : 0.7
                    color: page.locked ? page.statusAmber : Kirigami.Theme.textColor
                    textFormat: Text.PlainText
                    maximumLineCount: 1
                    elide: Text.ElideRight
                }
            }

            ColumnLayout {
                Layout.alignment: Qt.AlignVCenter
                spacing: 3

                Row {
                    Layout.alignment: Qt.AlignHCenter
                    height: 16
                    spacing: 2.5

                    Repeater {
                        model: 4
                        delegate: Rectangle {
                            id: sigBar
                            required property int index
                            width: 3.5
                            height: 5 + sigBar.index * 3.5
                            radius: 1.5
                            anchors.bottom: parent.bottom
                            color: page.dataOn && page.cell && sigBar.index < page.cell.bars
                                ? page.accentBlue
                                : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.22)
                        }
                    }
                }

                PlasmaComponents3.Label {
                    Layout.alignment: Qt.AlignHCenter
                    text: page.dataOn && page.cell ? page.cell.signalPercent + "%" : "Off"
                    font.pixelSize: 11
                    font.weight: Font.DemiBold
                    opacity: 0.75
                    textFormat: Text.PlainText
                }
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 8
        Layout.rightMargin: 8
        implicitHeight: togglesCol.implicitHeight
        radius: 14
        color: page.cardBg
        border.width: 1
        border.color: page.cardStroke
        clip: true

        ColumnLayout {
            id: togglesCol
            anchors.fill: parent
            spacing: 0

            MouseArea {
                id: dataRow
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(46, Touch.hit(46))
                enabled: page.available
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: if (page.cell) page.cell.setEnabled(!page.dataOn)

                Rectangle {
                    anchors.fill: parent
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, dataRow.pressed ? 0.12 : dataRow.containsMouse ? 0.06 : 0)
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    spacing: 10

                    Kirigami.Icon {
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        Layout.alignment: Qt.AlignVCenter
                        source: page.dataOn ? "network-mobile-100-symbolic" : "network-mobile-0-symbolic"
                        fallback: "network-wireless-connected-100-symbolic"
                        isMask: true
                        color: page.dataOn ? page.accentBlue : Kirigami.Theme.textColor
                    }

                    PlasmaComponents3.Label {
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignVCenter
                        text: "Mobile Data"
                        font.weight: Font.Medium
                        textFormat: Text.PlainText
                    }

                    Rectangle {
                        Layout.preferredWidth: 44
                        Layout.preferredHeight: 24
                        Layout.alignment: Qt.AlignVCenter
                        radius: 12
                        color: page.dataOn ? page.accentBlue : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.18)

                        Behavior on color {
                            enabled: !page.reduceMotion
                            ColorAnimation { duration: 140; easing.type: Easing.OutCubic }
                        }

                        Rectangle {
                            width: 20
                            height: 20
                            radius: 10
                            y: 2
                            x: page.dataOn ? parent.width - width - 2 : 2
                            color: "#ffffff"

                            Behavior on x {
                                enabled: !page.reduceMotion
                                NumberAnimation { duration: 140; easing.type: Easing.OutCubic }
                            }
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.leftMargin: 40
                Layout.rightMargin: 12
                Layout.preferredHeight: 1
                color: Kirigami.Theme.textColor
                opacity: 0.1
            }

            MouseArea {
                id: roamRow
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(46, Touch.hit(46))
                enabled: page.available
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: if (page.cell) page.cell.setRoaming(!page.roamingOn)

                Rectangle {
                    anchors.fill: parent
                    color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, roamRow.pressed ? 0.12 : roamRow.containsMouse ? 0.06 : 0)
                }

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 12
                    spacing: 10

                    Kirigami.Icon {
                        Layout.preferredWidth: 18
                        Layout.preferredHeight: 18
                        Layout.alignment: Qt.AlignVCenter
                        source: "globe-symbolic"
                        fallback: "network-mobile-100-symbolic"
                        isMask: true
                        color: page.roamingOn ? page.accentBlue : Kirigami.Theme.textColor
                    }

                    PlasmaComponents3.Label {
                        Layout.fillWidth: true
                        Layout.alignment: Qt.AlignVCenter
                        text: "Data Roaming"
                        font.weight: Font.Medium
                        textFormat: Text.PlainText
                    }

                    Rectangle {
                        Layout.preferredWidth: 44
                        Layout.preferredHeight: 24
                        Layout.alignment: Qt.AlignVCenter
                        radius: 12
                        color: page.roamingOn ? page.accentBlue : Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.18)

                        Behavior on color {
                            enabled: !page.reduceMotion
                            ColorAnimation { duration: 140; easing.type: Easing.OutCubic }
                        }

                        Rectangle {
                            width: 20
                            height: 20
                            radius: 10
                            y: 2
                            x: page.roamingOn ? parent.width - width - 2 : 2
                            color: "#ffffff"

                            Behavior on x {
                                enabled: !page.reduceMotion
                                NumberAnimation { duration: 140; easing.type: Easing.OutCubic }
                            }
                        }
                    }
                }
            }
        }
    }

    Rectangle {
        Layout.fillWidth: true
        Layout.leftMargin: 8
        Layout.rightMargin: 8
        implicitHeight: modeCol.implicitHeight + 20
        radius: 14
        color: page.cardBg
        border.width: 1
        border.color: page.cardStroke

        ColumnLayout {
            id: modeCol
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 10
            spacing: 8

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: "Network Mode"
                font: Kirigami.Theme.smallFont
                font.weight: Font.DemiBold
                opacity: 0.72
                textFormat: Text.PlainText
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 48
                radius: 12
                color: page.trackBg

                RowLayout {
                    anchors.fill: parent
                    anchors.margins: 2
                    spacing: 3

                    Repeater {
                        model: [
                            { id: "auto", label: "Auto" },
                            { id: "5g", label: "5G" },
                            { id: "4g", label: "4G" },
                            { id: "3g", label: "3G" }
                        ]

                        delegate: Rectangle {
                            id: seg
                            required property var modelData
                            readonly property bool selected: page.currentMode === seg.modelData.id

                            Layout.fillWidth: true
                            Layout.preferredWidth: 1
                            Layout.fillHeight: true
                            radius: 10
                            color: seg.selected
                                ? (segArea.pressed ? Qt.darker(page.accentBlue, 1.12) : page.accentBlue)
                                : (segArea.pressed ? Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.14)
                                   : segArea.containsMouse ? Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.08)
                                   : "transparent")

                            Behavior on color {
                                enabled: !page.reduceMotion
                                ColorAnimation { duration: 120; easing.type: Easing.OutCubic }
                            }

                            Text {
                                anchors.centerIn: parent
                                text: seg.modelData.label
                                color: seg.selected ? "#ffffff" : Kirigami.Theme.textColor
                                opacity: seg.selected ? 1.0 : 0.75
                                font.pixelSize: 13
                                font.weight: seg.selected ? Font.DemiBold : Font.Medium
                                textFormat: Text.PlainText
                            }

                            MouseArea {
                                id: segArea
                                anchors.fill: parent
                                enabled: page.available
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: if (page.cell) page.cell.setMode(seg.modelData.id)
                            }
                        }
                    }
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 8
        Layout.rightMargin: 8
        Layout.bottomMargin: 4
        spacing: 8

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            Layout.preferredHeight: Math.max(44, Touch.hit(44))
            radius: 12
            color: phoneBtn.pressed ? Qt.darker(page.accentBlue, 1.14)
                : phoneBtn.containsMouse ? Qt.lighter(page.accentBlue, 1.07)
                : page.accentBlue

            RowLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 14, implicitWidth)
                spacing: 6

                Kirigami.Icon {
                    Layout.preferredWidth: 16
                    Layout.preferredHeight: 16
                    Layout.alignment: Qt.AlignVCenter
                    source: "call-start-symbolic"
                    fallback: "phone-symbolic"
                    isMask: true
                    color: "#ffffff"
                }

                Text {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    text: "Open Phone"
                    color: "#ffffff"
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                    textFormat: Text.PlainText
                    maximumLineCount: 1
                    elide: Text.ElideRight
                }
            }

            MouseArea {
                id: phoneBtn
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: page.openPhone()
            }
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            Layout.preferredHeight: Math.max(44, Touch.hit(44))
            radius: 12
            color: settingsBtn.pressed ? Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.16)
                : settingsBtn.containsMouse ? Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.11)
                : page.cardBg
            border.width: 1
            border.color: page.cardStroke

            RowLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - 14, implicitWidth)
                spacing: 6

                Kirigami.Icon {
                    Layout.preferredWidth: 16
                    Layout.preferredHeight: 16
                    Layout.alignment: Qt.AlignVCenter
                    source: "configure-symbolic"
                    isMask: true
                    color: Kirigami.Theme.textColor
                }

                Text {
                    Layout.fillWidth: true
                    Layout.alignment: Qt.AlignVCenter
                    text: "Network Settings"
                    color: Kirigami.Theme.textColor
                    font.pixelSize: 13
                    font.weight: Font.Medium
                    textFormat: Text.PlainText
                    maximumLineCount: 1
                    elide: Text.ElideRight
                }
            }

            MouseArea {
                id: settingsBtn
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: page.openSettings()
            }
        }
    }
}
