import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

RowLayout {
    id: row

    property alias on: glyph.on
    property alias icon: glyph.icon
    property alias fallback: glyph.fallback
    property alias title: title.text
    property alias subtitle: subtitle.text

    property bool hasDetails: false

    signal clicked()
    signal details()

    Layout.fillWidth: true
    Layout.minimumHeight: Touch.hit(32)
    spacing: Touch.pick(9, 10)
    scale: labelArea.pressed ? 0.96 : 1.0
    Behavior on scale { NumberAnimation { duration: 90; easing.type: Easing.OutCubic } }

    Glyph {
        id: glyph
        onClicked: row.clicked()
    }

    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true
        implicitHeight: labelCol.implicitHeight

        ColumnLayout {
            id: labelCol
            anchors.left: parent.left
            anchors.right: chevron.visible ? chevron.left : parent.right
            anchors.rightMargin: chevron.visible ? 4 : 0
            anchors.verticalCenter: parent.verticalCenter
            spacing: 0

            PlasmaComponents3.Label {
                id: title
                Layout.fillWidth: true
                font.weight: Font.DemiBold
                textFormat: Text.PlainText
                maximumLineCount: 1
                elide: Text.ElideRight
            }
            PlasmaComponents3.Label {
                id: subtitle
                Layout.fillWidth: true
                visible: text !== ""
                font: Kirigami.Theme.smallFont
                opacity: 0.65
                textFormat: Text.PlainText
                maximumLineCount: 1
                elide: Text.ElideRight
            }
        }

        Kirigami.Icon {
            id: chevron
            visible: row.hasDetails
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            width: 12
            height: 12
            source: "arrow-right"
            isMask: true
            color: Kirigami.Theme.textColor
            opacity: 0.45
        }

        MouseArea {
            id: labelArea
            anchors.fill: parent
            cursorShape: Qt.PointingHandCursor
            onClicked: row.hasDetails ? row.details() : row.clicked()
        }
    }
}
