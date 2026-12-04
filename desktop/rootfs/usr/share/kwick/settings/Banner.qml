import QtQuick
import QtQuick.Layouts
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: banner
    property string title
    property string text
    property string tone: "bad"
    default property alias actions: slot.data
    readonly property color ink: tone === "bad" ? Theme.bad : tone === "warn" ? Theme.warn : tone === "good" ? Theme.good : Theme.accent
    readonly property bool stacked: width > 0 && width < 480 && slot.implicitWidth > 100
    Layout.fillWidth: true
    implicitHeight: Math.max(Touch.hit(52), grid.implicitHeight + 24)
    radius: 12
    color: tone === "bad" ? Theme.badBg : tone === "warn" ? Theme.warnBg : tone === "good" ? Theme.goodBg : Theme.cardHi
    border.width: 1
    border.color: Qt.rgba(ink.r, ink.g, ink.b, 0.35)

    GridLayout {
        id: grid
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 16
        anchors.rightMargin: 12
        columns: banner.stacked ? 1 : 2
        columnSpacing: 12
        rowSpacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 12

            Rectangle {
                Layout.alignment: banner.text !== "" ? Qt.AlignTop : Qt.AlignVCenter
                Layout.topMargin: banner.text !== "" ? 4 : 0
                implicitWidth: 10
                implicitHeight: 10
                radius: 5
                color: banner.ink
            }

            ColumnLayout {
                id: body
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    text: banner.title
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                    wrapMode: Text.WordWrap
                }
                Text {
                    Layout.fillWidth: true
                    visible: banner.text !== ""
                    text: /^[a-z][a-z0-9-]*[.\/]/.test(banner.text) ? banner.text : banner.text.charAt(0).toUpperCase() + banner.text.slice(1)
                    color: Theme.sub
                    font.family: Theme.sans
                    font.pixelSize: 12
                    wrapMode: Text.WordWrap
                    maximumLineCount: 6
                    elide: Text.ElideRight
                }
            }
        }

        RowLayout {
            id: slot
            Layout.alignment: banner.stacked ? Qt.AlignRight : (Qt.AlignRight | Qt.AlignVCenter)
            spacing: 8
        }
    }
}
