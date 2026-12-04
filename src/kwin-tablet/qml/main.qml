import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.kwin as KWinComponents

FocusScope {
    id: root
    focus: true

    readonly property QtObject effect: KWinComponents.SceneView.effect
    readonly property QtObject targetScreen: KWinComponents.SceneView.screen
    readonly property rect screenGeometry: targetScreen.geometry
    readonly property rect workArea: {
        const a = KWinComponents.Workspace.clientArea(KWinComponents.Workspace.MaximizeArea, targetScreen, KWinComponents.Workspace.currentDesktop)
        return Qt.rect(a.x - screenGeometry.x, a.y - screenGeometry.y, a.width, a.height)
    }
    readonly property string phase: effect.phase
    readonly property bool live: phase === "drag" || phase === "slide"
    readonly property bool switcher: phase === "switcher"
    readonly property bool hasApp: effect.cursor >= 0
    readonly property int count: cards.count
    readonly property int focusIndex: Math.max(0, Math.min(count - 1, effect.cursor >= 0 ? effect.cursor : 0))
    readonly property int duration: Math.max(1, effect.duration)
    readonly property string look: effect.layout
    readonly property real cardH: Math.round(height * (look === "macos" ? 0.47 : 0.45))
    readonly property real cardW: Math.round(cardH * workArea.width / Math.max(1, workArea.height))
    readonly property real gap: Math.round(Math.max(28, cardW * 0.09))
    readonly property real pitch: cardW + gap
    readonly property real cardRadius: look === "windows" ? 8 : look === "linux" ? 12 : 22
    readonly property real screenRadius: effect.radius
    readonly property real cardY: Math.round((height - cardH) / 2 + height * 0.02)
    readonly property real up: Math.max(0, -effect.dragY)
    readonly property real lift: Math.min(1, up / (height * 0.55))
    readonly property real shrink: 1 - 0.62 * (1 - (1 - lift) * (1 - lift))
    readonly property real away: width + 48
    property var lookup: ({})
    property real slideTo: 0

    function sync() {
        const list = effect.windows
        const map = {}
        const ids = []
        for (let i = 0; i < list.length; ++i) {
            const id = String(list[i].internalId)
            map[id] = list[i]
            ids.push(id)
        }
        lookup = map
        for (let i = cards.count - 1; i >= 0; --i) {
            if (!(cards.get(i).wid in map))
                cards.remove(i)
        }
        for (let i = 0; i < ids.length; ++i) {
            if (i < cards.count && cards.get(i).wid === ids[i])
                continue
            let found = -1
            for (let k = i + 1; k < cards.count; ++k) {
                if (cards.get(k).wid === ids[i]) {
                    found = k
                    break
                }
            }
            if (found >= 0)
                cards.move(found, i, 1)
            else
                cards.insert(i, { wid: ids[i] })
        }
    }

    function base(win) {
        if (win && !win.deleted) {
            const r = Qt.rect(win.x - screenGeometry.x, win.y - screenGeometry.y, win.width, win.height)
            if (r.width > 1 && r.height > 1 && r.x < width && r.y < height && r.x + r.width > 0 && r.y + r.height > 0)
                return r
        }
        return workArea
    }

    function centered(cx, cy, w, h) {
        return Qt.rect(cx - w / 2, cy - h / 2, w, h)
    }

    function shifted(r, dx, dy) {
        return Qt.rect(r.x + dx, r.y + dy, r.width, r.height)
    }

    function switcherRect(i) {
        const cx = width / 2 + (focusIndex - i) * pitch - (flick.contentX - flick.baseX)
        return Qt.rect(cx - cardW / 2, cardY, cardW, cardH)
    }

    function place(i, win) {
        const p = phase
        if (p === "switcher")
            return switcherRect(i)
        if (p === "home") {
            const b = base(win)
            const w = b.width * 0.16
            const h = b.height * 0.16
            return centered(width / 2 + (focusIndex - i) * w * 1.2, height - Math.max(70, height * 0.1), w, h)
        }
        if (p === "open" || p === "back") {
            const t = effect.target >= 0 ? effect.target : focusIndex
            return shifted(base(win), (t - i) * away, 0)
        }
        if (p === "slide" || p === "settle") {
            const off = p === "slide" ? effect.dragX : slideTo
            const lifted = p === "slide" ? Math.min(up, height * 0.2) * 0.35 : 0
            return shifted(base(win), (focusIndex - i) * away + off, -lifted)
        }
        if (!hasApp) {
            return shifted(switcherRect(i), 0, (1 - lift) * height * 0.7)
        }
        const f = base(lookup[cards.count > focusIndex ? cards.get(focusIndex).wid : ""])
        const w = f.width * shrink
        const h = f.height * shrink
        const cx = f.x + f.width / 2 + effect.dragX
        const bottom = f.y + f.height - up * 0.92
        return Qt.rect(cx - w / 2 + (focusIndex - i) * (w + gap * shrink), bottom - h, w, h)
    }

    function opacityOf(i) {
        const p = phase
        if (p === "home")
            return 0
        if (p === "drag" && i !== focusIndex)
            return hasApp ? Math.min(1, lift * 3) : Math.min(1, lift * 2)
        if (p === "drag" && !hasApp)
            return Math.min(1, lift * 2)
        return 1
    }

    readonly property real dim: {
        if (phase === "switcher")
            return 1
        if (phase === "drag")
            return hasApp ? lift : Math.min(1, lift * 1.5)
        return 0
    }

    onPhaseChanged: {
        if (phase === "settle")
            slideTo = (effect.target - focusIndex) * away
        if (phase === "home" || phase === "back" || phase === "open" || phase === "settle")
            finisher.restart()
        else
            finisher.stop()
        if (phase === "switcher")
            root.forceActiveFocus()
    }

    Connections {
        target: root.effect
        function onWindowsChanged() {
            root.sync()
        }
    }

    Component.onCompleted: {
        sync()
        flick.contentX = flick.baseX
    }

    Timer {
        id: finisher
        interval: root.duration + 40
        onTriggered: root.effect.finish()
    }

    ListModel {
        id: cards
    }

    KWinComponents.DesktopBackground {
        anchors.fill: parent
        activity: KWinComponents.Workspace.currentActivity
        desktop: KWinComponents.Workspace.currentDesktop
        outputName: root.targetScreen.name
    }

    Repeater {
        model: KWinComponents.WindowFilterModel {
            desktop: KWinComponents.Workspace.currentDesktop
            screenName: root.targetScreen.name
            windowModel: stackModel
            windowType: KWinComponents.WindowFilterModel.Dock
        }

        KWinComponents.WindowThumbnail {
            readonly property bool low: y > root.height / 2
            visible: !model.window.hidden && opacity > 0.01
            wId: model.window.internalId
            x: model.window.x - root.screenGeometry.x
            y: model.window.y - root.screenGeometry.y
            z: model.window.stackingOrder
            width: model.window.width
            height: model.window.height
            opacity: low ? 1 - Math.min(1, root.dim * 1.6) : 1
            Behavior on opacity {
                enabled: !root.live
                NumberAnimation {
                    duration: root.duration
                    easing.type: Easing.OutCubic
                }
            }
        }
    }

    KWinComponents.WindowModel {
        id: stackModel
    }

    Rectangle {
        anchors.fill: parent
        color: "#000000"
        opacity: root.dim * (root.effect.dark ? 0.55 : 0.42)
        Behavior on opacity {
            enabled: !root.live
            NumberAnimation {
                duration: root.duration
                easing.type: Easing.OutCubic
            }
        }
    }

    Flickable {
        id: flick
        anchors.fill: parent
        readonly property real baseX: Math.max(0, (root.count - 1 - root.focusIndex) * root.pitch)
        contentWidth: root.width + Math.max(0, root.count - 1) * root.pitch
        contentHeight: height
        flickableDirection: Flickable.HorizontalFlick
        boundsBehavior: Flickable.DragAndOvershootBounds
        interactive: root.switcher && !root.effect.touching
        maximumFlickVelocity: 6000
        flickDeceleration: 1800
        pressDelay: 0

        Binding {
            target: flick
            property: "contentX"
            value: flick.baseX
            when: root.live
            restoreMode: Binding.RestoreNone
        }

        TapHandler {
            enabled: root.switcher
            onTapped: root.effect.home()
        }

        Repeater {
            model: cards

            AppCard {
                id: card
                required property int index
                required property string wid
                window: root.lookup[wid] || null
                readonly property rect spot: root.place(index, window)
                readonly property rect full: root.base(window)
                x: spot.x + flick.contentX
                y: spot.y
                width: spot.width
                height: spot.height
                z: index === root.focusIndex ? 2 : (root.effect.target === index ? 3 : 1)
                opacity: root.opacityOf(index)
                animate: !root.live
                duration: root.duration
                lean: root.effect.lean
                dark: root.effect.dark
                switcher: root.switcher
                name: root.effect.appName(window)
                radius: {
                    const span = Math.max(1, full.width - root.cardW)
                    const k = Math.max(0, Math.min(1, (full.width - width) / span))
                    return root.screenRadius + (root.cardRadius - root.screenRadius) * k
                }
                chrome: root.switcher ? 1 : (root.phase === "drag" ? Math.max(0, Math.min(1, (root.lift - 0.35) / 0.35)) : 0)
                onTapped: root.effect.activate(window)
                onDismissed: root.effect.close(window)
            }
        }
    }

    Rectangle {
        id: closeAll
        readonly property bool shown: root.switcher && root.count > 1
        anchors.horizontalCenter: parent.horizontalCenter
        y: Math.round(root.cardY + root.cardH + Math.max(28, (root.height - root.cardY - root.cardH) * 0.28))
        width: closeLabel.implicitWidth + 40
        height: 40
        radius: root.look === "windows" ? 6 : 20
        color: closeTap.pressed ? Qt.rgba(1, 1, 1, 0.34) : Qt.rgba(1, 1, 1, 0.2)
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, 0.14)
        opacity: shown ? 1 : 0
        visible: opacity > 0
        Behavior on opacity {
            NumberAnimation {
                duration: root.duration
                easing.type: Easing.OutCubic
            }
        }

        Text {
            id: closeLabel
            anchors.centerIn: parent
            text: "Close All"
            color: "#ffffff"
            font.family: Kirigami.Theme.defaultFont.family
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }

        TapHandler {
            id: closeTap
            enabled: closeAll.shown
            onTapped: root.effect.closeAll()
        }
    }
}
