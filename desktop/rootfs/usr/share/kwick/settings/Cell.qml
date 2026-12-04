import QtQuick
import QtQuick.Layouts

Item {
    id: cell
    property string title
    property string subtitle
    property bool last: false
    property color titleColor: Theme.text
    default property alias trailing: slot.data
    readonly property bool stacked: width > 0 && width < 520 && slot.implicitWidth > width * 0.36
    Layout.fillWidth: true
    implicitHeight: Math.max(stacked ? 78 : 54, grid.implicitHeight + 24)

    GridLayout {
        id: grid
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        anchors.leftMargin: 16
        anchors.rightMargin: 16
        columns: cell.stacked ? 1 : 2
        columnSpacing: 12
        rowSpacing: 10

        Column {
            id: textCol
            Layout.fillWidth: true
            Layout.alignment: Qt.AlignVCenter
            spacing: 2
            Text {
                width: parent.width
                text: cell.title
                color: cell.titleColor
                font.family: Theme.sans
                font.pixelSize: 13
                elide: Text.ElideRight
            }
            Text {
                width: parent.width
                visible: cell.subtitle !== ""
                text: cell.subtitle
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
        }

        RowLayout {
            id: slot
            Layout.fillWidth: cell.stacked
            Layout.alignment: cell.stacked ? Qt.AlignLeft : (Qt.AlignRight | Qt.AlignVCenter)
            spacing: 8
        }
    }

    Rectangle {
        visible: !cell.last
        height: 1
        color: Theme.line
        anchors.left: parent.left
        anchors.leftMargin: 16
        anchors.right: parent.right
        anchors.bottom: parent.bottom
    }
}
