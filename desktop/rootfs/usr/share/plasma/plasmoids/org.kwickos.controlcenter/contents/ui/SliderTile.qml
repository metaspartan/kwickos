import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami
import "file:///usr/share/kwick/qml/touch"

Tile {
    id: tile

    property alias title: label.text
    property alias value: bar.value
    property alias icon: bar.icon
    property alias barActive: bar.active
    property alias trailing: extra.data

    signal moved(real value)
    signal iconClicked()

    padding: Touch.pick(10, 12)

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        PlasmaComponents3.Label {
            id: label
            Layout.fillWidth: true
            font.weight: Font.DemiBold
            textFormat: Text.PlainText
            maximumLineCount: 1
            elide: Text.ElideRight
        }

        PlasmaComponents3.Label {
            visible: bar.active
            text: Math.round(bar.clamped * 100) + "%"
            font: Kirigami.Theme.smallFont
            opacity: 0.6
            textFormat: Text.PlainText
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8

        Bar {
            id: bar
            Layout.fillWidth: true
            Layout.minimumHeight: Touch.active ? Touch.hit(44) : 24
            Layout.preferredHeight: Touch.active ? Touch.hit(44) : 24
            onMoved: v => tile.moved(v)
            onIconClicked: tile.iconClicked()
        }

        RowLayout {
            id: extra
            spacing: 6
            visible: children.length > 0
        }
    }
}
