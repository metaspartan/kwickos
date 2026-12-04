import QtQuick
import "file:///usr/share/kwick/qml/fluent"

Item {
    id: header

    property string title
    property bool switchable: false
    property bool on: false
    signal back()
    signal toggled(bool value)

    width: parent ? parent.width : 0
    height: 56

    IconButton {
        id: backBtn
        x: 12
        anchors.verticalCenter: parent.verticalCenter
        icon: "go-previous-symbolic"
        onClicked: header.back()
    }

    FluentText {
        anchors.left: backBtn.right
        anchors.leftMargin: 8
        anchors.right: headerToggle.visible ? headerToggle.left : parent.right
        anchors.rightMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        text: header.title
        strong: true
        maximumLineCount: 1
        elide: Text.ElideRight
    }

    Toggle {
        id: headerToggle
        visible: header.switchable
        anchors.right: parent.right
        anchors.rightMargin: 20
        anchors.verticalCenter: parent.verticalCenter
        checked: header.on
        onToggled: value => header.toggled(value)
    }
}
