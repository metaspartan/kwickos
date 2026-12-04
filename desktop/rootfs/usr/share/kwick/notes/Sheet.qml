import QtQuick
import QtQuick.Layouts
import QtQuick.Controls.Basic
import "file:///usr/share/kwick/qml/touch"

Popup {
    id: dlg
    property string title
    property string body
    property string confirmText: "OK"
    property string cancelText: "Cancel"
    property string altText: ""
    property bool danger: false
    property bool confirmEnabled: true
    property var fields: []
    property var values: ({})
    property var onAccept: null
    property var onAlt: null
    signal confirmed()

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(Look.win ? 460 : 400, (parent ? parent.width : 460) - 32)
    height: Math.min(implicitHeight, Math.max(200, (parent ? parent.height : implicitHeight + 40) - 40))
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape
    Overlay.modal: Rectangle { color: Look.win ? Qt.rgba(0, 0, 0, 0.3) : Qt.rgba(0, 0, 0, Look.light ? 0.18 : 0.45) }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 140 } NumberAnimation { property: "scale"; from: Look.win ? 1.05 : 0.96; to: 1; duration: 170; easing.type: Easing.OutCubic } }
    exit: Transition { NumberAnimation { property: "opacity"; to: 0; duration: 110 } }

    function ask(o) {
        title = o.title || ""
        body = o.body || ""
        confirmText = o.confirm || "OK"
        cancelText = o.cancel === undefined ? "Cancel" : o.cancel
        altText = o.alt || ""
        danger = !!o.danger
        fields = o.fields || []
        const v = {}
        for (const f of fields)
            v[f.id] = f.value || ""
        values = v
        onAccept = o.accept || null
        onAlt = o.altAccept || null
        open()
        Qt.callLater(function () {
            const first = fieldRep.itemAt(0)
            if (first) {
                first.input.forceActiveFocus()
                first.input.selectAll()
            } else {
                okBtn.forceActiveFocus()
            }
        })
    }

    function accept() {
        if (!confirmEnabled)
            return
        const cb = onAccept
        const v = values
        close()
        if (cb)
            cb(v)
        confirmed()
    }

    background: Rectangle {
        radius: Look.mac ? 14 : Look.win ? 8 : 18
        color: Look.popup
        border.width: 1
        border.color: Look.popupStroke
    }

    contentItem: ColumnLayout {
        spacing: 0
        Keys.onReturnPressed: dlg.accept()
        Keys.onEnterPressed: dlg.accept()

        Flickable {
            id: bodyFlick
            readonly property real side: Look.win ? 24 : 22
            readonly property real padEnd: Look.win ? 22 : 16
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.preferredHeight: contentHeight
            contentWidth: width
            contentHeight: bodyCol.implicitHeight + side + padEnd
            interactive: contentHeight > height + 1
            clip: interactive
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: bodyFlick.interactive ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }

            ColumnLayout {
                id: bodyCol
                x: bodyFlick.side
                y: bodyFlick.side
                width: bodyFlick.width - bodyFlick.side * 2
                spacing: Look.win ? 12 : 8

                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Look.win ? Text.AlignLeft : Text.AlignHCenter
                    text: dlg.title
                    color: Look.text
                    font.family: Look.display
                    font.pixelSize: Look.win ? 20 : Look.gnu ? 18 : 14
                    font.weight: Look.win ? Font.DemiBold : Font.Bold
                    wrapMode: Text.WordWrap
                }
                Text {
                    visible: dlg.body !== ""
                    Layout.fillWidth: true
                    horizontalAlignment: Look.win ? Text.AlignLeft : Text.AlignHCenter
                    text: dlg.body
                    color: Look.win ? Look.text : Look.sub
                    font.family: Look.sans
                    font.pixelSize: Look.win ? 14 : 12
                    lineHeight: 1.2
                    wrapMode: Text.WordWrap
                }
                Repeater {
                    id: fieldRep
                    model: dlg.fields
                    delegate: ColumnLayout {
                        id: fd
                        required property var modelData
                        property alias input: ti
                        Layout.fillWidth: true
                        Layout.topMargin: 4
                        spacing: 4
                        Text {
                            visible: !!fd.modelData.label
                            text: fd.modelData.label || ""
                            color: Look.sub
                            font.family: Look.sans
                            font.pixelSize: 12
                        }
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: Touch.hit(Look.mac ? 26 : 32)
                            radius: Look.controlRadius
                            color: Look.mac ? (Look.light ? "#ffffff" : "#1e1e1e") : Look.field
                            border.width: Look.mac || Look.win ? 1 : (ti.activeFocus ? 2 : 0)
                            border.color: ti.activeFocus ? Look.accent : Look.mac ? (Look.light ? "#c8c8cc" : "#4a4a4d") : Look.fieldStroke
                            TextInput {
                                id: ti
                                anchors.fill: parent
                                anchors.leftMargin: 8
                                anchors.rightMargin: 8
                                verticalAlignment: TextInput.AlignVCenter
                                text: fd.modelData.value || ""
                                color: Look.text
                                font.family: Look.sans
                                font.pixelSize: Look.uiSize
                                selectByMouse: true
                                selectionColor: Look.selection
                                selectedTextColor: Look.text
                                clip: true
                                onTextChanged: {
                                    const v = Object.assign({}, dlg.values)
                                    v[fd.modelData.id] = text
                                    dlg.values = v
                                }
                                onAccepted: dlg.accept()
                                Text {
                                    visible: !ti.text.length
                                    anchors.verticalCenter: parent.verticalCenter
                                    text: fd.modelData.placeholder || ""
                                    color: Look.faint
                                    font: ti.font
                                }
                            }
                        }
                    }
                }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Look.win ? 24 : 18
            Layout.rightMargin: Look.win ? 24 : 18
            Layout.bottomMargin: Look.win ? 24 : 18
            spacing: 8
            Btn {
                visible: dlg.altText !== ""
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                text: dlg.altText
                danger: true
                onClicked: { const cb = dlg.onAlt; dlg.close(); if (cb) cb(dlg.values) }
            }
            Btn {
                visible: dlg.cancelText !== ""
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                text: dlg.cancelText
                onClicked: dlg.close()
            }
            Btn {
                id: okBtn
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                text: dlg.confirmText
                primary: true
                danger: dlg.danger
                enabled: dlg.confirmEnabled
                onClicked: dlg.accept()
            }
        }
    }
}
