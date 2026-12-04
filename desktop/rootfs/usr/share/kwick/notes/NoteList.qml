import QtQuick
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import QtQuick.Effects
import "file:///usr/share/kwick/qml/touch"

Rectangle {
    id: list
    property var app
    readonly property alias search: searchField
    readonly property alias view: lv
    readonly property bool efficient: typeof Platform !== "undefined" && Platform.efficient === true
    readonly property real kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    color: Look.listBg

    function focusList() {
        lv.forceActiveFocus()
    }

    function positionOn(id) {
        const rows = list.app.rows
        for (let i = 0; i < rows.length; i++) {
            if (rows[i].kind === "note" && rows[i].note.id === id) {
                lv.positionViewAtIndex(i, ListView.Contain)
                return
            }
        }
    }

    function step(d) {
        const rows = list.app.rows
        let at = -1
        for (let i = 0; i < rows.length; i++)
            if (rows[i].kind === "note" && rows[i].note.id === list.app.selected)
                at = i
        let i = at
        do {
            i += d
        } while (i >= 0 && i < rows.length && rows[i].kind !== "note")
        if (i >= 0 && i < rows.length) {
            list.app.select(rows[i].note.id)
            lv.positionViewAtIndex(i, ListView.Contain)
        }
    }

    Rectangle {
        visible: !Look.win
        anchors.right: parent.right
        width: 1
        height: parent.height
        color: Look.mac ? (Look.light ? "#e3e3e5" : "#000000") : Look.headerStroke
        z: 2
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.rightMargin: Look.win ? 0 : 1
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: Math.max(Look.headerHeight, Touch.hit(44) + 8)
            color: Look.gnu ? Look.header : "transparent"
            Rectangle { visible: Look.gnu; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Look.headerStroke }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: Look.win ? 18 : 10
                anchors.rightMargin: 8
                spacing: 6
                ToolBtn {
                    visible: !list.app.sidebarShown
                    glyph: "sidebar"
                    tip: "Show Sidebar"
                    on: list.app.drawerOpen
                    onClicked: list.app.toggleSidebar()
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: Look.mac ? 6 : 0
                    spacing: 0
                    Text {
                        Layout.fillWidth: true
                        horizontalAlignment: Look.gnu ? Text.AlignHCenter : Text.AlignLeft
                        text: list.app.folderTitle
                        color: Look.text
                        font.family: Look.display
                        font.pixelSize: Look.mac ? 14 : Look.win ? 20 : 14
                        font.weight: Look.win ? Font.DemiBold : Font.Bold
                        elide: Text.ElideRight
                    }
                    Text {
                        visible: !Look.gnu
                        Layout.fillWidth: true
                        text: list.app.countText
                        color: Look.sub
                        font.family: Look.sans
                        font.pixelSize: 11
                        elide: Text.ElideRight
                    }
                }
                ToolBtn {
                    id: sortBtn
                    glyph: "sort"
                    tip: "Sort and Group"
                    onClicked: list.app.sortMenu(sortBtn, 0, sortBtn.height + 4)
                }
                ToolBtn {
                    visible: Look.gnu || (Look.mac && !list.app.wide)
                    glyph: "compose"
                    tip: "New Note"
                    onClicked: list.app.newNote()
                }
            }
        }

        SearchField {
            id: searchField
            Layout.fillWidth: true
            Layout.leftMargin: Look.win ? 18 : 12
            Layout.rightMargin: Look.win ? 18 : 12
            Layout.topMargin: Look.gnu ? 10 : 2
            Layout.bottomMargin: 8
            placeholder: list.app.folder === ".trash" ? "Search Recently Deleted" : "Search all notes"
            onTextChanged: list.app.setQuery(text)
            onCleared: list.app.setQuery("")
            onDown: list.focusList()
            onAccepted: function () { list.app.openFirst() }
        }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            PullRefresh {
                view: lv
                enabled: Touch.active || list.app.compact
                refreshing: list.app.reloading
                accent: Look.accent
                surface: Look.card
                borderColor: Look.line
                onTriggered: list.app.reload()
            }

            ListView {
                id: lv
                anchors.fill: parent
                clip: true
                focus: true
                activeFocusOnTab: true
                flickDeceleration: Touch.pick(1500, 2600)
                maximumFlickVelocity: Touch.pick(2500, 3800)
                boundsBehavior: (Touch.active || list.app.compact) ? Flickable.DragOverBounds : Flickable.StopAtBounds
                model: list.app.rows
                reuseItems: true
                cacheBuffer: 600
                footer: Item { width: lv.width; height: Math.max(Touch.homeInset, list.kbInset) + (list.app.compact ? 84 : 16) }
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            Keys.onUpPressed: list.step(-1)
            Keys.onDownPressed: list.step(1)
            Keys.onDeletePressed: list.app.deleteNote(list.app.selected)
            Keys.onReturnPressed: list.app.focusEditor()
            Keys.onEnterPressed: list.app.focusEditor()
            Keys.onPressed: function (e) {
                if (e.key === Qt.Key_Backspace && (e.modifiers & Qt.ControlModifier)) {
                    list.app.deleteNote(list.app.selected)
                    e.accepted = true
                }
            }

            delegate: Item {
                id: row
                required property var modelData
                required property int index
                readonly property bool section: modelData.kind === "section"
                readonly property var note: section ? null : modelData.note
                readonly property bool on: !section && note.id === list.app.selected
                readonly property bool nextOn: {
                    const r = list.app.rows[index + 1]
                    return !!r && r.kind === "note" && r.note.id === list.app.selected
                }
                readonly property bool lastInGroup: {
                    const r = list.app.rows[index + 1]
                    return !r || r.kind === "section"
                }
                readonly property bool showFolder: !section && (list.app.folder === "*" || list.app.query !== "") && list.app.folderCount > 0
                width: lv.width
                height: section ? (index === 0 ? 30 : 40) : Touch.hit(Look.mac ? (showFolder ? 72 : 56) : Look.win ? (showFolder ? 82 : 66) : (showFolder ? 80 : 64))

                Text {
                    visible: row.section
                    x: Look.mac ? 20 : Look.win ? 20 : 18
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: 6
                    text: row.section ? row.modelData.label : ""
                    color: Look.mac ? Look.text : Look.sub
                    font.family: Look.display
                    font.pixelSize: Look.mac ? 14 : 12
                    font.weight: Look.mac ? Font.Bold : Font.DemiBold
                }

                Rectangle {
                    id: card
                    visible: !row.section
                    x: Look.mac ? 10 : Look.win ? 12 : 8
                    width: parent.width - x * 2
                    height: parent.height - (Look.win ? 4 : 0)
                    y: Look.win ? 2 : 0
                    radius: Look.mac ? 8 : Look.win ? 6 : 8
                    color: row.on ? (lv.activeFocus || !Look.mac ? Look.rowActive : Look.rowIdle) : Look.win ? (rowArea.containsMouse ? Qt.tint(Look.card, Look.hover) : Look.card) : rowArea.containsMouse && !Look.mac ? Look.hover : "transparent"
                    border.width: Look.win ? 1 : 0
                    border.color: Look.cardStroke

                    Rectangle {
                        visible: Look.win && row.on
                        width: 3
                        height: 18
                        radius: 1.5
                        color: Look.accent
                        anchors.left: parent.left
                        anchors.leftMargin: 1
                        anchors.verticalCenter: parent.verticalCenter
                    }

                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: Look.mac ? 12 : 14
                        anchors.rightMargin: 10
                        spacing: 10

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.alignment: Qt.AlignVCenter
                            spacing: Look.mac ? 2 : 3
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 5
                                Glyph {
                                    visible: !!row.note && row.note.pinned && list.app.folder !== ".trash" && list.app.query !== ""
                                    name: "pin"
                                    size: 12
                                    stroke: 1.8
                                    color: row.on ? Look.rowActiveSub : Look.accentText
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: row.note ? row.note.title : ""
                                    color: row.on ? Look.rowActiveText : Look.text
                                    font.family: Look.sans
                                    font.pixelSize: Look.mac ? 13 : 14
                                    font.weight: Look.mac ? Font.Bold : Font.DemiBold
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                }
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                Text {
                                    text: row.note ? list.app.shortDate(list.app.folder === ".trash" && row.note.deleted ? row.note.deleted : list.app.sort === "created" ? row.note.created : row.note.modified) : ""
                                    color: row.on ? Look.rowActiveText : Look.mac ? Look.text : Look.sub
                                    font.family: Look.sans
                                    font.pixelSize: 12
                                    font.weight: Look.mac ? Font.Medium : Font.Normal
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: row.note ? (row.modelData.match ? list.app.mark(row.modelData.match) : (row.note.snippet || "No additional text")) : ""
                                    textFormat: row.modelData.match ? Text.StyledText : Text.PlainText
                                    color: row.on ? Look.rowActiveSub : Look.sub
                                    font.family: Look.sans
                                    font.pixelSize: 12
                                    elide: Text.ElideRight
                                    maximumLineCount: 1
                                }
                            }
                            RowLayout {
                                visible: row.showFolder
                                spacing: 4
                                Glyph { name: row.note && row.note.folder === ".trash" ? "trash" : "folder"; size: 12; stroke: 1.6; color: row.on ? Look.rowActiveSub : Look.faint }
                                Text {
                                    text: row.note ? list.app.folderName(row.note.folder) : ""
                                    color: row.on ? Look.rowActiveSub : Look.faint
                                    font.family: Look.sans
                                    font.pixelSize: 11
                                    elide: Text.ElideRight
                                }
                            }
                        }

                        Item {
                            id: thumbBox
                            visible: !!row.note && row.note.thumb !== "" && thumb.status !== Image.Error
                            Layout.preferredWidth: Look.mac ? 40 : 44
                            Layout.preferredHeight: Look.mac ? 40 : 44
                            Layout.alignment: Qt.AlignVCenter
                            Rectangle {
                                id: thumbMask
                                anchors.fill: parent
                                radius: 6
                                visible: false
                                layer.enabled: !list.efficient && thumbBox.visible
                            }
                            Item {
                                anchors.fill: parent
                                clip: list.efficient
                                layer.enabled: !list.efficient && thumbBox.visible
                                layer.smooth: !list.efficient
                                layer.effect: MultiEffect { maskEnabled: true; maskSource: thumbMask; maskThresholdMin: 0.5; maskSpreadAtMin: 1.0 }
                                Rectangle { anchors.fill: parent; color: Look.code }
                                Image {
                                    id: thumb
                                    anchors.fill: parent
                                    source: row.note && row.note.thumb ? "file://" + row.note.thumb : ""
                                    sourceSize.width: 96
                                    sourceSize.height: 96
                                    fillMode: Image.PreserveAspectCrop
                                    asynchronous: true
                                    cache: true
                                }
                            }
                            Rectangle {
                                anchors.fill: parent
                                radius: 6
                                color: "transparent"
                                border.width: 1
                                border.color: Look.light ? Qt.rgba(0, 0, 0, 0.1) : Qt.rgba(1, 1, 1, 0.1)
                            }
                        }
                    }
                }

                Rectangle {
                    visible: !row.section && Look.mac && !row.on && !row.nextOn && !row.lastInGroup
                    x: 22
                    width: parent.width - 32
                    height: 1
                    anchors.bottom: parent.bottom
                    color: Look.line
                }
                Rectangle {
                    visible: !row.section && Look.gnu && !row.lastInGroup
                    x: 8
                    width: parent.width - 16
                    height: 1
                    anchors.bottom: parent.bottom
                    color: Look.line
                }

                Hold {
                    id: rowHold
                    enabled: Touch.hold && !row.section
                    onHeld: function (p) { list.app.noteMenu(row.note, row, p.x, p.y) }
                }

                MouseArea {
                    id: rowArea
                    enabled: !row.section
                    anchors.fill: parent
                    hoverEnabled: true
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    drag.target: Touch.tablet ? null : list.app.dragProxy
                    drag.threshold: 8
                    onPressed: function (m) {
                        lv.forceActiveFocus()
                        if (!Touch.tablet && m.button === Qt.LeftButton)
                            list.app.prepareDrag(row.note, rowArea, m.x, m.y)
                    }
                    onClicked: function (m) {
                        if (rowHold.fired)
                            return
                        if (m.button === Qt.RightButton) {
                            list.app.select(row.note.id)
                            list.app.noteMenu(row.note, rowArea, m.x, m.y)
                        } else {
                            list.app.openNoteView(row.note.id)
                        }
                    }
                    onReleased: if (!Touch.tablet) list.app.endDrag()
                    onDoubleClicked: list.app.focusEditor()
                    drag.onActiveChanged: if (!Touch.tablet) list.app.dragging(drag.active)
                }
            }

            Column {
                visible: lv.count === 0 && list.app.ready
                anchors.centerIn: parent
                width: parent.width - 40
                spacing: 6
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    text: list.app.query !== "" ? "No Results" : list.app.folder === ".trash" ? "No Recently Deleted Notes" : "No Notes"
                    color: Look.sub
                    font.family: Look.display
                    font.pixelSize: Look.mac ? 15 : 16
                    font.weight: Font.DemiBold
                }
                Text {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.WordWrap
                    text: list.app.query !== "" ? "No notes contain “" + list.app.query + "”." : list.app.folder === ".trash" ? "Notes you delete stay here for 30 days." : "Notes are Markdown files in " + list.app.prettyDir + "."
                    color: Look.faint
                    font.family: Look.sans
                    font.pixelSize: 12
                }
            }
        }
        }
    }
}
