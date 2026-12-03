pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Shapes
import "MathLayout.js" as ML

Item {
    id: view
    property string latex
    property real size: Look.mathSize
    property color color: Look.text
    property bool display: true
    readonly property var box: compute(latex, size, display, Look.mathFont)
    readonly property real ascent: Math.max(box.a, size * 0.78)
    readonly property real descent: Math.max(box.d, size * 0.28)
    readonly property real baseY: ascent + 1
    implicitWidth: Math.ceil(box.w) + 2
    implicitHeight: Math.ceil(ascent + descent) + 2

    function compute(src, sz, disp, family) {
        ML.setMeasure(Look.measure, family)
        return ML.layout(src || "", Math.round(sz), disp)
    }

    Repeater {
        model: view.box.glyphs
        delegate: Text {
            required property var modelData
            x: modelData.x + 1
            y: view.baseY + modelData.y - baselineOffset
            text: modelData.s
            textFormat: Text.PlainText
            color: view.color
            font.family: modelData.f === 2 ? Look.codeFont : Look.mathFont
            font.pixelSize: modelData.px
            font.bold: modelData.f === 1
            font.kerning: false
        }
    }

    Repeater {
        model: view.box.rules
        delegate: Rectangle {
            required property var modelData
            x: modelData.x + 1
            y: Math.round(view.baseY + modelData.y)
            width: modelData.w
            height: Math.max(1, Math.round(modelData.h))
            color: view.color
        }
    }

    Repeater {
        model: view.box.paths
        delegate: Shape {
            id: pathItem
            required property var modelData
            x: pathItem.modelData.x + 1
            y: view.baseY + pathItem.modelData.y
            width: pathItem.modelData.w
            height: pathItem.modelData.h
            preferredRendererType: Shape.CurveRenderer
            ShapePath {
                strokeColor: pathItem.modelData.fill ? "transparent" : view.color
                strokeWidth: pathItem.modelData.fill ? -1 : pathItem.modelData.sw
                fillColor: pathItem.modelData.fill ? view.color : "transparent"
                capStyle: ShapePath.RoundCap
                joinStyle: ShapePath.RoundJoin
                PathSvg { path: pathItem.modelData.d }
            }
        }
    }
}
