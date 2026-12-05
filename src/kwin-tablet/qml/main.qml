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
    readonly property int animDuration: Math.max(1, effect.transitionDuration)
    readonly property bool reduceMotion: effect.reduceMotion
    readonly property string look: effect.layout
    readonly property bool compact: width < 520
    readonly property bool portrait: height > width
    readonly property real aspect: workArea.width / Math.max(1, workArea.height)
    readonly property real topSafe: Math.max(workArea.y, 0) + (compact ? 10 : 14)
    readonly property real closeAllH: 44
    readonly property real headerReserve: 46
    readonly property real topLimit: topSafe + closeAllH + (compact ? 14 : 18) + headerReserve
    readonly property real bottomLimit: 38
    readonly property real maxCardH: Math.max(120, height - topLimit - bottomLimit)
    readonly property real rawCardH: Math.round(Math.min(maxCardH, height * (portrait ? 0.58 : (look === "macos" ? 0.52 : 0.50))))
    readonly property real cardW: Math.round(Math.min(rawCardH * aspect, width * (portrait ? 0.74 : 0.72)))
    readonly property real cardH: Math.round(cardW / Math.max(0.2, aspect))
    readonly property real gap: Math.round(Math.max(compact ? 14 : 20, Math.min(40, cardW * 0.08)))
    readonly property real pitch: cardW + gap
    readonly property real cardRadius: look === "windows" ? 8 : look === "linux" ? 12 : 22
    readonly property real screenRadius: effect.radius
    readonly property real cardY: Math.round(topLimit + Math.max(0, (height - topLimit - bottomLimit - cardH) / 2))
    readonly property real homeBarW: Math.round(Math.max(100, Math.min(width < 600 ? 148 : 156, width * (width < 600 ? 0.34 : 0.13))))
    readonly property real up: Math.max(0, -effect.dragY)
    readonly property real lift: Math.min(1, up / (height * 0.55))
    readonly property real shrink: 1 - 0.62 * (1 - (1 - lift) * (1 - lift))
    readonly property real away: width + 48
    property real depthWeight: switcher && !reduceMotion ? 1 : 0
    property var lookup: ({})
    property real slideTo: 0
    property int homeSlideSign: 1

    Behavior on depthWeight {
        NumberAnimation {
            duration: root.reduceMotion ? 1 : Math.round(root.animDuration * 0.75)
            easing.type: Easing.OutCubic
        }
    }

    function sync() {
        const hadCards = cards.count > 0
        const oldOffset = flick.contentX - flick.baseX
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
        if (hadCards && !root.live) {
            const maxX = Math.max(0, flick.contentWidth - flick.width)
            flick.contentX = Math.max(0, Math.min(maxX, flick.baseX + oldOffset))
        }
    }

    function rubberBand(dx) {
        return dx * 0.22 / (1 + Math.abs(dx) / Math.max(1, width))
    }

    function slideOffset(rawX) {
        if (!hasApp) {
            if (count === 0 || (homeSlideSign > 0 && rawX < 0) || (homeSlideSign < 0 && rawX > 0))
                return rubberBand(rawX)
            return rawX
        }
        if ((focusIndex === 0 && rawX < 0) || (focusIndex >= count - 1 && rawX > 0))
            return rubberBand(rawX)
        return rawX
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
            const off = p === "slide" ? slideOffset(effect.dragX) : slideTo
            const lifted = p === "slide" ? Math.min(up, height * 0.2) * 0.35 : 0
            if (!hasApp) {
                const slot = homeSlideSign > 0 ? (-1 - i) : (1 + i)
                return shifted(base(win), slot * away + off, -lifted)
            }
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
        if (phase !== "switcher")
            flickSnap.stop()
        if (phase === "slide" && !hasApp)
            homeSlideSign = effect.dragX < 0 ? -1 : 1
        if (phase === "settle")
            slideTo = hasApp ? (effect.target - focusIndex) * away : (effect.target >= 0 ? homeSlideSign * away : 0)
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
        function onTouchingChanged() {
            if (root.effect.touching)
                flickSnap.stop()
        }
    }

    Component.onCompleted: {
        sync()
        flick.contentX = flick.baseX
    }

    Timer {
        id: finisher
        interval: root.reduceMotion ? 16 : (root.animDuration + 16)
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
                    duration: root.animDuration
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
        visible: opacity > 0.005
        Behavior on opacity {
            enabled: !root.live
            NumberAnimation {
                duration: root.animDuration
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
        maximumFlickVelocity: 7500
        flickDeceleration: 2800
        pressDelay: 0

        NumberAnimation {
            id: flickSnap
            target: flick
            property: "contentX"
            duration: root.reduceMotion ? 1 : (root.effect.lean ? 145 : 175)
            easing.type: Easing.OutCubic
        }

        onDraggingChanged: {
            if (dragging)
                flickSnap.stop()
        }

        onMovementEnded: {
            if (!root.switcher || root.count <= 1 || root.pitch <= 0)
                return
            const maxX = Math.max(0, contentWidth - width)
            const targetX = Math.max(0, Math.min(maxX, Math.round(contentX / root.pitch) * root.pitch))
            if (Math.abs(targetX - contentX) > 1) {
                flickSnap.to = targetX
                flickSnap.restart()
            }
        }

        Binding {
            target: flick
            property: "contentX"
            value: flick.baseX
            when: root.live
            restoreMode: Binding.RestoreNone
        }

        TapHandler {
            id: bgTap
            enabled: root.switcher && !flick.moving && !flick.dragging
            gesturePolicy: TapHandler.DragThreshold
            onTapped: {
                const p = bgTap.point.position
                const cx = p.x + flick.contentX
                const cy = p.y
                for (let i = 0; i < cardRepeater.count; ++i) {
                    const item = cardRepeater.itemAt(i)
                    if (item && cx >= item.x && cx <= item.x + item.width && cy >= item.y - 44 && cy <= item.y + item.height)
                        return
                }
                root.effect.home()
            }
        }

        Repeater {
            id: cardRepeater
            model: cards

            AppCard {
                id: card
                required property int index
                required property string wid
                window: root.lookup[wid] || null
                readonly property rect spot: root.place(index, window)
                readonly property rect full: root.base(window)
                readonly property real visualDist: Math.min(1.5, Math.abs((x - flick.contentX + width / 2) - root.width / 2) / Math.max(1, root.pitch))
                readonly property bool onScreen: (x - flick.contentX + width) > -48 && (x - flick.contentX) < root.width + 48
                x: spot.x + flick.contentX
                y: spot.y
                width: spot.width
                height: spot.height
                visible: onScreen && opacity > 0.005
                z: root.switcher ? Math.round((2 - visualDist) * 10) : (index === root.focusIndex ? 2 : (root.effect.target === index ? 3 : 1))
                opacity: root.opacityOf(index)
                depthScale: 1 - root.depthWeight * Math.min(0.08, visualDist * 0.065)
                depthOpacity: 1 - root.depthWeight * Math.min(0.28, visualDist * 0.22)
                centered: visualDist < 0.45
                animate: !root.live
                duration: root.animDuration
                reduceMotion: root.reduceMotion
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
        y: Math.round(root.topSafe)
        z: 10
        width: Math.min(Math.max(96, root.width - 32), Math.max(112, closeLabel.implicitWidth + 36))
        height: root.closeAllH
        radius: root.look === "windows" ? 8 : 22
        color: closeTap.pressed ? Qt.rgba(1, 1, 1, 0.34) : Qt.rgba(1, 1, 1, 0.2)
        border.width: 1
        border.color: Qt.rgba(1, 1, 1, 0.16)
        opacity: shown ? 1 : 0
        visible: opacity > 0
        Behavior on opacity {
            NumberAnimation {
                duration: root.reduceMotion ? 1 : root.animDuration
                easing.type: Easing.OutCubic
            }
        }

        Text {
            id: closeLabel
            anchors.centerIn: parent
            width: Math.min(implicitWidth, parent.width - 24)
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            maximumLineCount: 1
            text: "Close All"
            color: "#ffffff"
            font.family: Kirigami.Theme.defaultFont.family
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }

        TapHandler {
            id: closeTap
            enabled: closeAll.shown
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.effect.closeAll()
        }
    }

    Item {
        id: homeHint
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        z: 10
        width: Math.min(Math.max(120, root.width - 32), Math.max(root.homeBarW + 48, 180))
        height: 44
        opacity: root.switcher ? 1 : 0
        visible: opacity > 0.01
        Behavior on opacity {
            NumberAnimation {
                duration: root.reduceMotion ? 1 : root.animDuration
                easing.type: Easing.OutCubic
            }
        }

        Rectangle {
            anchors.horizontalCenter: parent.horizontalCenter
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 8
            width: homeHintTap.pressed && !root.reduceMotion ? Math.round(root.homeBarW * 1.08) : root.homeBarW
            height: 5
            radius: 2.5
            color: Qt.rgba(1, 1, 1, homeHintTap.pressed ? 0.98 : 0.86)
            border.width: 1
            border.color: Qt.rgba(0, 0, 0, 0.24)
            Behavior on width {
                NumberAnimation {
                    duration: root.reduceMotion ? 1 : 120
                    easing.type: Easing.OutCubic
                }
            }
        }

        TapHandler {
            id: homeHintTap
            enabled: root.switcher
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: root.effect.home()
        }
    }
}
