import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

Item {
    id: root

    property var osdValue
    property int osdMaxValue: 100
    property string osdAdditionalText: ""
    property string icon
    property bool showingProgress: false

    readonly property real fraction: Math.max(0, Math.min(1, (Number(osdValue) || 0) / Math.max(1, osdMaxValue)))
    readonly property string title: {
        const i = root.icon
        if (i.indexOf("microphone") >= 0)
            return "Microphone"
        if (i.indexOf("audio-volume") >= 0 || i.indexOf("audio-") === 0)
            return "Sound"
        if (i.indexOf("keyboard") >= 0)
            return "Keyboard Brightness"
        if (i.indexOf("brightness") >= 0 || i.indexOf("display") >= 0)
            return "Display"
        return ""
    }
    readonly property string barIcon: {
        const i = root.icon
        if (i.indexOf("brightness") >= 0 || i.indexOf("display") >= 0)
            return i.indexOf("keyboard") >= 0 ? "input-keyboard-brightness" : "brightness-high-symbolic"
        return i
    }
    readonly property string text: (showingProgress ? (title || osdAdditionalText) : osdValue) ?? ""

    readonly property int padding: 12
    readonly property int cardWidth: 268

    Layout.minimumWidth: cardWidth
    Layout.maximumWidth: cardWidth
    Layout.preferredWidth: cardWidth
    Layout.minimumHeight: implicitHeight
    Layout.maximumHeight: implicitHeight
    implicitWidth: cardWidth
    implicitHeight: column.implicitHeight + padding * 2
    width: cardWidth
    height: implicitHeight

    ColumnLayout {
        id: column
        anchors.fill: parent
        anchors.margins: root.padding
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Kirigami.Icon {
                visible: !root.showingProgress && valid
                Layout.preferredWidth: 18
                Layout.preferredHeight: 18
                source: root.icon
                isMask: true
                color: Kirigami.Theme.textColor
            }

            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: root.text
                font.weight: Font.DemiBold
                textFormat: Text.PlainText
                elide: Text.ElideRight
                maximumLineCount: 1
            }
        }

        Item {
            id: bar
            visible: root.showingProgress
            Layout.fillWidth: true
            implicitHeight: 24

            Rectangle {
                anchors.fill: parent
                radius: height / 2
                color: Qt.rgba(Kirigami.Theme.textColor.r, Kirigami.Theme.textColor.g, Kirigami.Theme.textColor.b, 0.14)
            }

            Rectangle {
                height: parent.height
                width: height + (parent.width - height) * root.fraction
                radius: height / 2
                color: "#f2f2f2"
                Behavior on width {
                    enabled: !!root.Window.window && root.Window.window.visible
                    NumberAnimation { duration: Kirigami.Units.shortDuration; easing.type: Easing.OutCubic }
                }
            }

            Kirigami.Icon {
                x: Math.round((bar.height - width) / 2) + 1
                anchors.verticalCenter: parent.verticalCenter
                width: 16
                height: 16
                source: root.barIcon
                isMask: true
                color: "#3a3a3c"
            }
        }
    }
}
