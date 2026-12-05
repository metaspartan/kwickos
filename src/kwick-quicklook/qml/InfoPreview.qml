import QtQuick

Item {
    id: view
    required property var theme

    Grid {
        anchors.centerIn: parent
        columns: view.theme.compact ? 1 : 2
        rowSpacing: 16
        columnSpacing: 26

        Item {
            width: view.theme.compact ? infoCol.width : 128
            height: view.theme.compact ? 96 : 128
            Image {
                anchors.centerIn: parent
                width: view.theme.compact ? 96 : 128
                height: width
                sourceSize: Qt.size(256, 256)
                asynchronous: true
                cache: true
                source: "image://icon/" + ql.iconName
            }
        }

        Column {
            id: infoCol
            spacing: 6
            width: view.theme.compact ? Math.max(160, view.width - 48) : Math.min(320, Math.max(160, view.width - 210))
            Text {
                width: parent.width
                text: ql.name
                color: view.theme.label
                horizontalAlignment: view.theme.compact ? Text.AlignHCenter : Text.AlignLeft
                font.family: view.theme.sans
                font.pixelSize: 18
                font.weight: Font.DemiBold
                wrapMode: Text.WrapAnywhere
                maximumLineCount: 3
                elide: Text.ElideRight
                renderType: Text.NativeRendering
            }
            Repeater {
                model: ql.details.split("  ·  ")
                Text {
                    required property string modelData
                    width: parent.width
                    text: modelData
                    color: view.theme.secondary
                    horizontalAlignment: view.theme.compact ? Text.AlignHCenter : Text.AlignLeft
                    font.family: view.theme.sans
                    font.pixelSize: 13
                    elide: Text.ElideRight
                    renderType: Text.NativeRendering
                }
            }
        }
    }
}
