import QtQuick
import QtQuick.Controls as QQC2
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/fluent"
import "file:///usr/share/kwick/qml/touch"

Item {
    id: page

    property var qs: null
    readonly property var cell: qs ? qs.cell : null
    readonly property bool available: !!cell && cell.available
    readonly property bool dataOn: available && cell.enabled
    readonly property bool locked: available && cell.locked
    readonly property bool roamingOn: available && cell.roaming
    readonly property string currentMode: cell && cell.mode ? cell.mode : "auto"
    readonly property bool reduceMotion: !!qs && qs.reduceMotion === true
    readonly property color accentBlue: "#0A84FF"
    readonly property color statusGreen: "#30D158"
    readonly property color statusAmber: "#FF9F0A"
    readonly property color cardBg: Fluent.dark ? Qt.rgba(1, 1, 1, 0.065) : Fluent.card
    readonly property color cardStroke: Fluent.dark ? Qt.rgba(1, 1, 1, 0.1) : Fluent.controlStroke
    readonly property color trackBg: Fluent.dark ? Qt.rgba(0, 0, 0, 0.28) : Qt.rgba(0, 0, 0, 0.06)
    readonly property color dotColor: !dataOn ? Fluent.text3 : locked || (cell && cell.state === "searching") ? statusAmber : statusGreen
    readonly property string statusLine: !available ? "No cellular modem"
        : locked ? "SIM card locked"
        : !dataOn ? "Mobile data off"
        : cell && cell.state === "searching" ? "Searching for signal…"
        : cell && cell.number !== "" ? cell.number
        : "Connected"

    signal back()

    PageHeader {
        id: header
        title: page.cell && page.cell.tech && page.cell.tech.indexOf("5G") === 0 ? "5G Mobile" : "Cellular"
        switchable: false
        onBack: page.back()
    }

    Flickable {
        y: header.height
        width: parent.width
        height: parent.height - header.height
        contentWidth: width
        contentHeight: body.implicitHeight + 18
        interactive: contentHeight > height
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        QQC2.ScrollBar.vertical: QQC2.ScrollBar {}

        ColumnLayout {
            id: body
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.leftMargin: 14
            anchors.rightMargin: 14
            anchors.topMargin: 4
            spacing: 10

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: heroRow.implicitHeight + 28
                radius: 16
                color: page.cardBg
                border.width: 1
                border.color: page.cardStroke

                RowLayout {
                    id: heroRow
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.leftMargin: 14
                    anchors.rightMargin: 14
                    spacing: 12

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 4

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Rectangle {
                                Layout.preferredWidth: 9
                                Layout.preferredHeight: 9
                                Layout.alignment: Qt.AlignVCenter
                                radius: 4.5
                                color: page.dotColor
                            }

                            FluentText {
                                Layout.fillWidth: !techPill.visible
                                Layout.maximumWidth: techPill.visible ? 168 : 240
                                Layout.alignment: Qt.AlignVCenter
                                text: page.cell && page.cell.carrier !== "" ? page.cell.carrier : "Cellular"
                                font.pixelSize: 16
                                font.weight: Font.DemiBold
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
                                    font.family: Fluent.family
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

                        FluentText {
                            Layout.fillWidth: true
                            text: page.statusLine
                            font.pixelSize: 12
                            level: 1
                            color: page.locked ? page.statusAmber : Fluent.text2
                            maximumLineCount: 1
                            elide: Text.ElideRight
                        }
                    }

                    ColumnLayout {
                        Layout.alignment: Qt.AlignVCenter
                        spacing: 4

                        Row {
                            Layout.alignment: Qt.AlignHCenter
                            height: 18
                            spacing: 2.5

                            Repeater {
                                model: 4
                                delegate: Rectangle {
                                    id: sigBar
                                    required property int index
                                    width: 4
                                    height: 6 + sigBar.index * 4
                                    radius: 2
                                    anchors.bottom: parent.bottom
                                    color: page.dataOn && page.cell && sigBar.index < page.cell.bars
                                        ? page.accentBlue
                                        : Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.22)
                                }
                            }
                        }

                        FluentText {
                            Layout.alignment: Qt.AlignHCenter
                            text: page.dataOn && page.cell ? page.cell.signalPercent + "%" : "Off"
                            font.pixelSize: 11
                            font.weight: Font.DemiBold
                            level: 1
                        }
                    }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                implicitHeight: switchesCol.implicitHeight
                radius: 16
                color: page.cardBg
                border.width: 1
                border.color: page.cardStroke
                clip: true

                ColumnLayout {
                    id: switchesCol
                    anchors.fill: parent
                    spacing: 0

                    MouseArea {
                        id: dataRow
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.max(48, Touch.hit(48))
                        enabled: page.available
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: if (page.cell) page.cell.setEnabled(!page.dataOn)

                        Rectangle {
                            anchors.fill: parent
                            color: dataRow.pressed ? Fluent.subtlePressed : dataRow.containsMouse ? Fluent.subtleHover : "transparent"
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            spacing: 10

                            Kirigami.Icon {
                                Layout.preferredWidth: 18
                                Layout.preferredHeight: 18
                                Layout.alignment: Qt.AlignVCenter
                                source: page.dataOn ? "network-mobile-100-symbolic" : "network-mobile-0-symbolic"
                                fallback: "network-wireless-connected-100-symbolic"
                                isMask: true
                                color: page.dataOn ? page.accentBlue : Fluent.text2
                            }

                            FluentText {
                                Layout.fillWidth: true
                                Layout.alignment: Qt.AlignVCenter
                                text: "Mobile Data"
                                font.pixelSize: 14
                                font.weight: Font.Medium
                            }

                            Rectangle {
                                Layout.preferredWidth: 46
                                Layout.preferredHeight: 26
                                Layout.alignment: Qt.AlignVCenter
                                radius: 13
                                color: page.dataOn ? page.accentBlue : Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.18)

                                Behavior on color {
                                    enabled: !page.reduceMotion
                                    ColorAnimation { duration: 140; easing.type: Easing.OutCubic }
                                }

                                Rectangle {
                                    width: 22
                                    height: 22
                                    radius: 11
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
                        Layout.leftMargin: 42
                        Layout.rightMargin: 14
                        Layout.preferredHeight: 1
                        color: Fluent.divider
                    }

                    MouseArea {
                        id: roamRow
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.max(48, Touch.hit(48))
                        enabled: page.available
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: if (page.cell) page.cell.setRoaming(!page.roamingOn)

                        Rectangle {
                            anchors.fill: parent
                            color: roamRow.pressed ? Fluent.subtlePressed : roamRow.containsMouse ? Fluent.subtleHover : "transparent"
                        }

                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 14
                            anchors.rightMargin: 14
                            spacing: 10

                            Kirigami.Icon {
                                Layout.preferredWidth: 18
                                Layout.preferredHeight: 18
                                Layout.alignment: Qt.AlignVCenter
                                source: "globe-symbolic"
                                fallback: "network-mobile-100-symbolic"
                                isMask: true
                                color: page.roamingOn ? page.accentBlue : Fluent.text2
                            }

                            FluentText {
                                Layout.fillWidth: true
                                Layout.alignment: Qt.AlignVCenter
                                text: "Data Roaming"
                                font.pixelSize: 14
                                font.weight: Font.Medium
                            }

                            Rectangle {
                                Layout.preferredWidth: 46
                                Layout.preferredHeight: 26
                                Layout.alignment: Qt.AlignVCenter
                                radius: 13
                                color: page.roamingOn ? page.accentBlue : Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.18)

                                Behavior on color {
                                    enabled: !page.reduceMotion
                                    ColorAnimation { duration: 140; easing.type: Easing.OutCubic }
                                }

                                Rectangle {
                                    width: 22
                                    height: 22
                                    radius: 11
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
                implicitHeight: modeCol.implicitHeight + 24
                radius: 16
                color: page.cardBg
                border.width: 1
                border.color: page.cardStroke

                ColumnLayout {
                    id: modeCol
                    anchors.left: parent.left
                    anchors.right: parent.right
                    anchors.top: parent.top
                    anchors.margins: 12
                    spacing: 8

                    FluentText {
                        Layout.fillWidth: true
                        text: "Network Mode"
                        font.pixelSize: 13
                        font.weight: Font.DemiBold
                        level: 1
                    }

                    Rectangle {
                        Layout.fillWidth: true
                        Layout.preferredHeight: 50
                        radius: 13
                        color: page.trackBg

                        RowLayout {
                            anchors.fill: parent
                            anchors.margins: 3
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
                                        : (segArea.pressed ? Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.14)
                                           : segArea.containsMouse ? Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.08)
                                           : "transparent")

                                    Behavior on color {
                                        enabled: !page.reduceMotion
                                        ColorAnimation { duration: 120; easing.type: Easing.OutCubic }
                                    }

                                    Text {
                                        anchors.centerIn: parent
                                        text: seg.modelData.label
                                        color: seg.selected ? "#ffffff" : Fluent.text2
                                        font.family: Fluent.family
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
                spacing: 8

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: Math.max(44, Touch.hit(44))
                    radius: 13
                    color: phoneBtn.pressed ? Qt.darker(page.accentBlue, 1.14)
                        : phoneBtn.containsMouse ? Qt.lighter(page.accentBlue, 1.07)
                        : page.accentBlue

                    Behavior on color {
                        enabled: !page.reduceMotion
                        ColorAnimation { duration: 120; easing.type: Easing.OutCubic }
                    }

                    RowLayout {
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 16, implicitWidth)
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
                            font.family: Fluent.family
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
                        onClicked: if (page.qs) page.qs.open("kwick-phone")
                    }
                }

                Rectangle {
                    Layout.fillWidth: true
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: Math.max(44, Touch.hit(44))
                    radius: 13
                    color: settingsBtn.pressed ? Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.16)
                        : settingsBtn.containsMouse ? Qt.rgba(Fluent.text.r, Fluent.text.g, Fluent.text.b, 0.11)
                        : page.cardBg
                    border.width: 1
                    border.color: page.cardStroke

                    Behavior on color {
                        enabled: !page.reduceMotion
                        ColorAnimation { duration: 120; easing.type: Easing.OutCubic }
                    }

                    RowLayout {
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 16, implicitWidth)
                        spacing: 6

                        Kirigami.Icon {
                            Layout.preferredWidth: 16
                            Layout.preferredHeight: 16
                            Layout.alignment: Qt.AlignVCenter
                            source: "configure-symbolic"
                            isMask: true
                            color: Fluent.text
                        }

                        Text {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                            text: "Network Settings"
                            color: Fluent.text
                            font.family: Fluent.family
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
                        onClicked: if (page.qs) page.qs.open("kwick-settings network")
                    }
                }
            }
        }
    }
}
