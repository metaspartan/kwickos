import QtQuick
import QtQuick.Effects
import Qt5Compat.GraphicalEffects as Compat
import org.kde.kirigami as Kirigami
import org.kde.kwin as KWinComponents

Item {
    id: card

    property QtObject window: null
    property bool animate: false
    property int duration: 260
    property real radius: 12
    property real chrome: 0
    property bool lean: false
    property bool dark: true
    property bool switcher: false
    property string name: ""
    property real pull: 0
    property bool closing: false

    signal tapped()
    signal dismissed()

    Behavior on x {
        enabled: card.animate
        NumberAnimation {
            duration: card.duration
            easing.type: Easing.OutCubic
        }
    }
    Behavior on y {
        enabled: card.animate
        NumberAnimation {
            duration: card.duration
            easing.type: Easing.OutCubic
        }
    }
    Behavior on width {
        enabled: card.animate
        NumberAnimation {
            duration: card.duration
            easing.type: Easing.OutCubic
        }
    }
    Behavior on height {
        enabled: card.animate
        NumberAnimation {
            duration: card.duration
            easing.type: Easing.OutCubic
        }
    }
    Behavior on opacity {
        enabled: card.animate
        NumberAnimation {
            duration: card.duration
            easing.type: Easing.OutCubic
        }
    }

    NumberAnimation {
        id: settle
        target: card
        property: "pull"
        to: 0
        duration: 220
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: fling
        target: card
        property: "pull"
        duration: 200
        easing.type: Easing.InCubic
        onFinished: card.dismissed()
    }

    Timer {
        id: comeBack
        interval: 2000
        onTriggered: {
            card.closing = false
            settle.restart()
        }
    }

    onWindowChanged: {
        comeBack.stop()
        closing = false
        pull = 0
    }

    Item {
        id: body
        width: card.width
        height: card.height
        y: card.pull
        opacity: Math.max(0, 1 + card.pull / Math.max(1, card.height * 1.2))

        Row {
            id: header
            anchors.left: parent.left
            anchors.bottom: parent.top
            anchors.bottomMargin: 12
            spacing: 9
            opacity: card.chrome
            visible: opacity > 0.01

            Kirigami.Icon {
                width: 30
                height: 30
                anchors.verticalCenter: parent.verticalCenter
                source: card.window ? card.window.icon : ""
            }

            Text {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, card.width - 40)
                text: card.name
                elide: Text.ElideRight
                color: "#ffffff"
                font.family: Kirigami.Theme.defaultFont.family
                font.pixelSize: 15
                font.weight: Font.DemiBold
                style: Text.Raised
                styleColor: Qt.rgba(0, 0, 0, 0.28)
            }
        }

        Compat.RectangularGlow {
            anchors.fill: parent
            visible: !card.lean && card.chrome > 0.01
            opacity: card.chrome
            glowRadius: 18
            spread: 0.08
            cornerRadius: card.radius + glowRadius
            color: Qt.rgba(0, 0, 0, 0.32)
        }

        Rectangle {
            anchors.fill: parent
            radius: card.radius
            color: card.dark ? "#1c1c1e" : "#f2f2f4"
            visible: card.chrome > 0.01
            opacity: card.chrome
        }

        KWinComponents.WindowThumbnail {
            id: thumb
            anchors.fill: parent
            client: card.window
            opacity: 0
        }

        Rectangle {
            id: shape
            anchors.fill: parent
            radius: card.radius
            antialiasing: true
            visible: false
            layer.enabled: true
        }

        MultiEffect {
            anchors.fill: parent
            source: thumb
            maskEnabled: true
            maskSource: shape
            maskThresholdMin: 0.5
            maskSpreadAtMin: 1.0
        }

        Rectangle {
            anchors.fill: parent
            radius: card.radius
            color: "transparent"
            border.width: 1
            border.color: Qt.rgba(1, 1, 1, card.dark ? 0.12 : 0.3)
            opacity: card.chrome
            visible: opacity > 0.01
        }

        TapHandler {
            enabled: card.switcher && !card.closing
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: card.tapped()
        }

        DragHandler {
            id: lifter
            enabled: card.switcher && !card.closing
            target: null
            xAxis.enabled: false
            yAxis.enabled: true
            onTranslationChanged: {
                if (active) {
                    const t = translation.y
                    card.pull = t < 0 ? t : t * 0.25
                }
            }
            onActiveChanged: {
                if (active) {
                    settle.stop()
                    return
                }
                const v = centroid.velocity.y
                if (card.pull < -card.height * 0.3 || (v < -700 && card.pull < -24)) {
                    card.closing = true
                    fling.to = -(card.y + card.height + 120)
                    fling.duration = Math.max(110, Math.min(240, 240 * (1 - Math.min(1, -v / 4000))))
                    fling.restart()
                    comeBack.restart()
                } else {
                    settle.restart()
                }
            }
        }
    }
}
