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
    property bool reduceMotion: false
    property real radius: 12
    property real chrome: 0
    property real depthScale: 1
    property real depthOpacity: 1
    property bool lean: false
    property bool dark: true
    property bool switcher: false
    property bool centered: false
    property string name: ""
    property real pull: 0
    property bool closing: false
    readonly property bool narrow: width < 260
    readonly property real dismissProgress: Math.max(0, Math.min(1, -pull / Math.max(1, height * 0.75)))
    readonly property real restoreProgress: centered ? Math.max(0, Math.min(1, pull / 110)) : 0
    readonly property real pullScale: reduceMotion ? 1 : (pull < 0 ? (1 - dismissProgress * 0.14) : (1 + restoreProgress * 0.05))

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
        duration: card.reduceMotion ? 80 : 220
        easing.type: Easing.OutCubic
    }

    NumberAnimation {
        id: fling
        target: card
        property: "pull"
        duration: card.reduceMotion ? 80 : 200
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

    onSwitcherChanged: {
        if (!switcher && pull !== 0 && !closing)
            settle.restart()
    }

    Item {
        id: body
        width: card.width
        height: card.height
        y: card.pull
        transformOrigin: Item.Center
        scale: card.depthScale * card.pullScale
        opacity: Math.max(0, 1 - Math.pow(card.dismissProgress, 1.35)) * card.depthOpacity

        Item {
            id: header
            z: 5
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.top
            anchors.bottomMargin: 12
            height: 30
            opacity: card.chrome
            visible: opacity > 0.01

            Kirigami.Icon {
                id: appIcon
                anchors.left: parent.left
                anchors.verticalCenter: parent.verticalCenter
                width: card.narrow ? 24 : 28
                height: width
                source: card.window ? card.window.icon : ""
            }

            Text {
                anchors.left: appIcon.right
                anchors.leftMargin: card.narrow ? 7 : 9
                anchors.right: closeBtn.visible ? closeBtn.left : parent.right
                anchors.rightMargin: closeBtn.visible ? 10 : 0
                anchors.verticalCenter: parent.verticalCenter
                text: card.name
                elide: Text.ElideRight
                maximumLineCount: 1
                color: "#ffffff"
                font.family: Kirigami.Theme.defaultFont.family
                font.pixelSize: card.narrow ? 14 : 15
                font.weight: Font.DemiBold
                style: Text.Raised
                styleColor: Qt.rgba(0, 0, 0, 0.28)
            }

            Rectangle {
                id: closeBtn
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: 28
                height: 28
                radius: 14
                visible: card.switcher && !card.closing
                color: cardCloseTap.pressed ? Qt.rgba(1, 1, 1, 0.4) : Qt.rgba(1, 1, 1, 0.22)
                border.width: 1
                border.color: Qt.rgba(1, 1, 1, 0.16)

                Repeater {
                    model: [45, -45]
                    delegate: Rectangle {
                        required property int modelData
                        anchors.centerIn: parent
                        width: 1.8
                        height: 11
                        radius: 0.9
                        rotation: modelData
                        color: "#ffffff"
                    }
                }

                Item {
                    anchors.centerIn: parent
                    width: 44
                    height: 44
                    TapHandler {
                        id: cardCloseTap
                        enabled: closeBtn.visible
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        grabPermissions: PointerHandler.CanTakeOverFromAnything
                        onTapped: {
                            card.closing = true
                            fling.to = -(card.y + card.height + 120)
                            fling.duration = card.reduceMotion ? 80 : 190
                            fling.restart()
                            comeBack.restart()
                        }
                    }
                }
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
                    if (t < 0)
                        card.pull = t
                    else if (card.centered)
                        card.pull = 110 * (1 - Math.exp(-t / 100))
                    else
                        card.pull = Math.min(44, t * 0.22)
                }
            }
            onActiveChanged: {
                if (active) {
                    settle.stop()
                    return
                }
                const v = centroid.velocity.y
                const threshold = Math.min(card.height * 0.28, 130)
                if (card.pull < -threshold || (v < -650 && card.pull < -24)) {
                    card.closing = true
                    fling.to = -(card.y + card.height + 120)
                    fling.duration = card.reduceMotion ? 80 : Math.max(110, Math.min(240, 240 * (1 - Math.min(1, -v / 4000))))
                    fling.restart()
                    comeBack.restart()
                } else if (card.centered && (card.pull >= 68 || (v > 550 && card.pull > 24))) {
                    settle.restart()
                    card.tapped()
                } else {
                    settle.restart()
                }
            }
        }
    }
}
