import QtQuick
import "file:///usr/share/kwick/qml/touch"

Item {
    id: row
    required property int index
    required property string uid
    required property string text
    property var app: null
    property var result: null
    readonly property bool editing: input.activeFocus
    readonly property string kind: result ? result.kind : ""
    readonly property bool valued: kind === "value" || kind === "solve" || (kind === "assign" && !!result && result.text !== text.slice(text.indexOf("=") + 1).replace(/^=/, "").trim())
    readonly property bool status: kind === "error" || kind === "pending" || kind === "needs_cas"
    readonly property bool shownInput: kind === "value" || kind === "assign" || kind === "solve" || kind === "define" || kind === "pending" || kind === "needs_cas"
    readonly property bool typeset: !editing && !!result && !!result.input && (shownInput || kind === "plot") && text.trim() !== ""
    readonly property bool heading: kind === "text" && !!result.heading
    readonly property real pad: 4
    readonly property real gap: 28
    readonly property real inputW: typeset ? (labelText.visible ? labelText.implicitWidth + 8 : 0) + inputMath.implicitWidth + (commentText.visible ? commentText.implicitWidth + 12 : 0) : Math.max(input.contentWidth + 4, 40)
    readonly property real resultW: resultBox.implicitWidth
    readonly property bool wrap: resultBox.visible && inputW + resultW + gap > width - 2 * pad
    readonly property real inputH: typeset ? Math.max(inputMath.implicitHeight, 30) : heading && !editing ? prose.implicitHeight + 10 : Math.max(input.implicitHeight, 30)
    readonly property real inputBase: typeset ? inputMath.y + inputMath.baseY : input.y + input.baselineOffset
    readonly property real lineH: wrap ? inputH + resultBox.implicitHeight + 4 : Math.max(inputH, resultBox.visible ? resultTop + resultBox.implicitHeight - 6 : 0)
    readonly property real resultTop: wrap ? inputH + 2 : Math.max(0, inputBase - resultBox.mathBase)
    implicitHeight: lineH + (heading ? 14 : 10) + (plot.visible ? plot.height + 12 : 0)
    height: implicitHeight

    signal requestMenu(var result, Item anchor)

    function focusAt(pos) {
        input.forceActiveFocus()
        input.cursorPosition = Math.max(0, Math.min(pos < 0 ? input.text.length : pos, input.text.length))
    }

    onTextChanged: if (input.text !== row.text) input.text = row.text

    Rectangle {
        anchors.fill: parent
        anchors.leftMargin: -10
        anchors.rightMargin: -10
        anchors.bottomMargin: 2
        radius: Look.controlRadius
        color: row.editing ? Look.hover : "transparent"
        opacity: 0.6
    }

    TextInput {
        id: input
        x: row.pad
        y: Math.max(0, (row.inputH - implicitHeight) / 2)
        width: row.wrap ? row.width - 2 * row.pad : Math.max(40, row.width - 2 * row.pad - (resultBox.visible ? row.resultW + row.gap : 0))
        visible: !row.typeset
        opacity: row.kind === "text" && !row.editing ? 0 : 1
        text: row.text
        color: Look.text
        selectionColor: Qt.rgba(Look.accent.r, Look.accent.g, Look.accent.b, 0.35)
        selectedTextColor: Look.text
        font.family: Look.sans
        font.pixelSize: 17
        clip: true
        selectByMouse: true
        onTextEdited: if (row.app) row.app.setText(row.index, text)
        Keys.onReturnPressed: (e) => {
            if (row.app)
                row.app.split(row.index, cursorPosition)
            e.accepted = true
        }
        Keys.onEnterPressed: (e) => {
            if (row.app)
                row.app.split(row.index, cursorPosition)
            e.accepted = true
        }
        Keys.onPressed: (e) => {
            if (!row.app)
                return
            if (e.key === Qt.Key_Backspace && cursorPosition === 0 && selectedText === "") {
                if (row.app.mergeUp(row.index))
                    e.accepted = true
            } else if (e.key === Qt.Key_Delete && cursorPosition === text.length && selectedText === "") {
                if (row.app.mergeDown(row.index))
                    e.accepted = true
            } else if (e.key === Qt.Key_Up && !(e.modifiers & Qt.ShiftModifier)) {
                row.app.focusCell(row.index - 1, cursorPosition)
                e.accepted = true
            } else if (e.key === Qt.Key_Down && !(e.modifiers & Qt.ShiftModifier)) {
                row.app.focusCell(row.index + 1, cursorPosition)
                e.accepted = true
            }
        }

        Text {
            visible: input.text === "" && input.activeFocus
            anchors.verticalCenter: parent.verticalCenter
            text: "Type math, an equation, a conversion, or plot something"
            color: Look.faint
            font: input.font
        }
    }

    Text {
        id: prose
        visible: row.kind === "text" && !row.editing
        x: row.pad
        y: row.heading ? 4 : input.y + input.baselineOffset - baselineOffset
        width: row.width - 2 * row.pad
        text: row.result && row.result.text !== undefined ? row.result.text : ""
        color: row.heading ? Look.text : Look.sub
        font.family: row.heading ? Look.display : Look.sans
        font.pixelSize: row.heading ? 24 : 16
        font.weight: row.heading ? Font.Bold : Font.Normal
        elide: Text.ElideRight
        textFormat: Text.PlainText
    }

    Row {
        id: typesetRow
        x: row.pad
        y: 0
        visible: row.typeset
        spacing: 8
        Text {
            id: labelText
            visible: !!row.result && !!row.result.label
            y: inputMath.baseY - baselineOffset
            text: row.result && row.result.label ? row.result.label + ":" : ""
            color: Look.sub
            font.family: Look.sans
            font.pixelSize: 16
        }
        MathView {
            id: inputMath
            latex: row.result && row.result.input ? row.result.input : ""
            color: Look.text
        }
        Text {
            id: commentText
            visible: !!row.result && !!row.result.comment
            y: inputMath.baseY - baselineOffset
            leftPadding: 4
            text: row.result && row.result.comment ? row.result.comment : ""
            color: Look.faint
            font.family: Look.sans
            font.pixelSize: 15
            font.italic: true
        }
    }

    MouseArea {
        anchors.fill: typesetRow
        visible: row.typeset
        cursorShape: Qt.IBeamCursor
        onClicked: row.focusAt(-1)
    }

    Item {
        id: resultBox
        visible: row.valued || row.status
        readonly property real mathBase: row.status ? errText.baselineOffset + 4 : resultMath.y + resultMath.baseY
        implicitWidth: row.status ? errRow.implicitWidth : Math.max(resultMath.implicitWidth, approx.visible ? approx.implicitWidth : 0) + copyBtn.width + 6
        implicitHeight: row.status ? errRow.implicitHeight + 8 : resultMath.implicitHeight + (approx.visible ? approx.implicitHeight : 0)
        width: implicitWidth
        height: implicitHeight
        x: row.width - row.pad - width
        y: row.resultTop

        Row {
            id: errRow
            visible: row.status
            y: 4
            spacing: 6
            Glyph {
                id: statusGlyph
                anchors.verticalCenter: errText.verticalCenter
                name: row.kind === "pending" ? "refresh" : row.kind === "needs_cas" ? "func" : "warning"
                size: 14
                color: row.kind === "error" ? Look.warn : Look.faint
                RotationAnimation on rotation {
                    running: row.kind === "pending"
                    from: 0
                    to: 360
                    duration: 1100
                    loops: Animation.Infinite
                    onRunningChanged: if (!running) statusGlyph.rotation = 0
                }
            }
            Text {
                id: errText
                text: row.kind === "pending" ? "Working it out…" : row.kind === "needs_cas" ? "Needs symbolic math" : row.result && row.result.error ? row.result.error : ""
                color: row.kind === "pending" ? Look.faint : Look.sub
                font.family: Look.sans
                font.pixelSize: 13
                width: Math.min(implicitWidth, row.width * 0.5)
                elide: Text.ElideRight
            }
            Text {
                visible: row.kind === "needs_cas"
                anchors.verticalCenter: errText.verticalCenter
                text: row.app && row.app.casInstalling ? "Installing…" : "Install"
                color: Look.accentText
                font.family: Look.sans
                font.pixelSize: 13
                font.weight: Font.DemiBold
                MouseArea {
                    anchors.fill: parent
                    anchors.margins: -6
                    enabled: !(row.app && row.app.casInstalling)
                    cursorShape: Qt.PointingHandCursor
                    onClicked: if (row.app) row.app.installCas()
                }
            }
        }

        Rectangle {
            id: copyBtn
            visible: !row.status
            opacity: hover.containsMouse || cm.containsMouse || row.editing ? 1 : 0
            Behavior on opacity { NumberAnimation { duration: 120 } }
            width: Touch.hit(24)
            height: Touch.hit(24)
            radius: Look.controlRadius
            x: 0
            y: resultMath.y + resultMath.baseY - height / 2 - 5
            color: cm.containsMouse ? Look.hover : "transparent"
            Glyph {
                anchors.centerIn: parent
                name: "copy"
                size: 15
                color: Look.sub
            }
            MouseArea {
                id: cm
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: row.requestMenu(row.result, copyBtn)
            }
        }

        MathView {
            id: resultMath
            visible: !row.status
            x: resultBox.width - width
            latex: row.valued && row.result ? row.result.latex || "" : ""
            color: row.kind === "assign" || row.kind === "define" ? Look.assign : Look.result
        }

        MathView {
            id: approx
            visible: row.valued && !!row.result && !!(row.result.approx || row.result.alt)
            x: resultBox.width - width
            y: resultMath.implicitHeight + 1
            size: 14
            display: false
            latex: !row.result ? "" : row.result.approx ? "\\approx " + row.result.approx : row.result.alt ? "= " + row.result.alt : ""
            color: Look.faint
        }

        MouseArea {
            id: hover
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.RightButton
            onClicked: row.requestMenu(row.result, copyBtn)
            visible: !row.status
        }
    }

    PlotView {
        id: plot
        visible: row.kind === "plot" && !!row.result && !!row.result.plot
        x: row.pad
        y: row.lineH + 8
        width: row.width - 2 * row.pad
        height: Math.min(360, Math.max(240, width * 0.42))
        spec: visible ? row.result.plot : null
    }
}
