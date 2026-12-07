import QtQuick
import QtCore
import QtQuick.Window
import QtQuick.Layouts
import QtQuick.Controls.Basic
import QtQuick.Effects
import "file:///usr/share/kwick/qml/touch"

ApplicationWindow {
    id: win
    visible: false
    width: 1000
    height: 760
    minimumWidth: 320
    minimumHeight: 420
    title: "Settings"
    color: Theme.tint && !Touch.tablet ? "transparent" : Theme.bg

    readonly property bool phone: width < 700
    readonly property bool narrow: width < 860
    readonly property bool efficient: typeof Platform !== "undefined" && Platform.efficient === true
    readonly property real kbInset: Touch.keyboardInset(Screen.devicePixelRatio, height)
    readonly property int pageMargin: phone ? 16 : 36
    property bool navOpen: false
    property bool detailShown: false
    onNarrowChanged: navOpen = false
    onPhoneChanged: if (!phone) detailShown = false

    readonly property int availW: Screen.desktopAvailableWidth
    readonly property int availH: Screen.desktopAvailableHeight
    readonly property bool mobileFrame: Touch.tablet
    readonly property string screenKey: availW + "x" + availH
    property bool sized: false
    flags: mobileFrame ? (Qt.Window | Qt.FramelessWindowHint) : Qt.Window
    onMobileFrameChanged: {
        if (!visible)
            return
        if (mobileFrame)
            showMaximized()
        else
            showNormal()
    }

    Settings {
        id: winMem
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/kwick/settings-app.conf"
        category: "window"
    }

    function fitWindow() {
        var aw = availW, ah = availH
        if (aw <= 0 || ah <= 0)
            return false
        var w = Number(winMem.value(screenKey + "/width", 0))
        var h = Number(winMem.value(screenKey + "/height", 0))
        var m = String(winMem.value(screenKey + "/maximized", "false")) === "true"
        if (w >= minimumWidth && h >= minimumHeight && w <= aw && h <= ah) {
            width = w
            height = h
            return m
        }
        var dw = width, dh = height
        width = Math.max(minimumWidth, Math.min(dw, aw - 40))
        height = Math.max(minimumHeight, Math.min(dh, ah - 40))
        return m || dw > aw * 0.9 || dh > ah * 0.9
    }

    function rememberSize() {
        if (visibility === Window.Maximized || visibility === Window.FullScreen) {
            winMem.setValue(screenKey + "/maximized", true)
            return
        }
        if (visibility !== Window.Windowed)
            return
        winMem.setValue(screenKey + "/maximized", false)
        winMem.setValue(screenKey + "/width", width)
        winMem.setValue(screenKey + "/height", height)
    }

    Timer { id: memTimer; interval: 400; onTriggered: win.rememberSize() }
    onWidthChanged: if (sized) memTimer.restart()
    onHeightChanged: if (sized) memTimer.restart()
    onVisibilityChanged: if (sized) memTimer.restart()

    Shortcut {
        sequence: "Escape"
        enabled: win.narrow && win.navOpen
        onActivated: win.navOpen = false
    }

    function updateBlur() {
        if (typeof Platform !== "undefined")
            Platform.setBlur(win, Theme.tint)
    }

    Connections {
        target: Theme
        function onTintChanged() { win.updateBlur() }
    }

    Connections {
        target: typeof Platform !== "undefined" ? Platform : null
        function onShownChanged() { Sys.refreshAll() }
        function onActivated(page) {
            if (page !== "")
                win.openPage(page)
            Platform.activate(win)
        }
    }

    property string kcmOpen: ""
    readonly property string activeKcm: kcmOpen !== "" ? kcmOpen : sub === "" ? (pages[current].kcm || "") : ""
    readonly property bool kcmSupport: typeof Platform !== "undefined" && Platform.kcmSupport === true

    function hasKcm(id) {
        return kcmSupport && Platform.hasKcm(id)
    }

    function kdeMatches(q) {
        if (!kcmSupport || q === "")
            return false
        return Platform.kcms().some(function (k) { return (k.name + " " + k.keywords + " " + k.id).toLowerCase().indexOf(q) >= 0 })
    }

    function openKcm(id) {
        for (var i = 0; i < pages.length; i++)
            if (pages[i].kcm === id && pageShown(pages[i])) { sub = ""; kcmOpen = ""; current = i; detailShown = true; return }
        if (!hasKcm(id))
            return
        sub = ""
        kcmOpen = id
        detailShown = true
    }

    function openModule(id) {
        if (hasKcm(id))
            openKcm(id)
        else
            Sys.run("kcmshell6 " + id + " || /usr/bin/systemsettings " + id)
    }

    function pageShown(p) {
        return (!p.battery || Sys.hasBattery) && (!p.noBattery || !Sys.hasBattery) && (!p.kcm || hasKcm(p.kcm)) && (!p.kde || kcmSupport)
    }

    property int current: Math.max(0, pages.findIndex(function (p) { return p.name === "Appearance" }))
    property string query: ""
    property string sub: ""
    property string subArg: ""
    readonly property var subs: ({ "PageLocalModels.qml": { name: "Local Models", parent: "Agents" }, "PageAgentActivity.qml": { name: "Agent Activity", parent: "Agents" } })
    readonly property var pages: [
        { name: "Network", icon: "network", color: "#0a84ff", page: "PageNetwork.qml", keys: "wifi wi-fi wireless wlan ethernet wired lan internet connections known networks join hidden network password share qr code hotspot internet sharing mobile hotspot tethering usb thunderbolt metered low data mode private address mac random proxy pac ip ipv4 ipv6 dhcp router dns dns over tls firewall data usage" },
        { name: "Bluetooth", icon: "bluetooth", color: "#0a84ff", page: "PageBluetooth.qml", keys: "pair pairing devices headphones airpods earbuds speaker keyboard mouse controller gamepad battery discoverable connect disconnect forget audio profile a2dp headset" },
        { name: "VPN", icon: "vpn", color: "#2c5aa0", page: "PageVPN.qml" },
        { name: "Send Nearby", icon: "nearby", color: "#0a84ff", page: "PageNearby.qml", keys: "nearby share airdrop localsend quick share send receive files phone transfer pin" },
        { name: "Capture", icon: "capture", color: "#ff9f0a", page: "PageCapture.qml", keys: "screenshot screenshots screen recording capture upload uploads imgur s3 r2 b2 minio webdav nextcloud owncloud sftp ftp sxcu custom uploader history ocr pin workflow print" },
        { name: "Notifications", icon: "notifications", color: "#ff453a", gap: true, kcm: "kcm_notifications", keys: "alerts banners popups badges" },
        { name: "Sound", icon: "sound", color: "#ff375f", page: "PageSound.qml", keys: "audio volume mute speakers headphones headset airpods hdmi displayport bluetooth usb microphone mic input level output devices balance mono alert beep sound effects startup chime feedback app volume mixer per-app noise suppression echo cancellation boost above 100 surround spatial sample rate format profile codec ducking calls restart pipewire pulseaudio wireplumber" },
        { name: "Focus", icon: "focus", color: "#6e5ad8", page: "PageFocus.qml", keys: "do not disturb dnd notifications silence quiet hours schedule bedtime sleep focus mode" },
        { name: "Appearance", icon: "layout", color: "#0a84ff", gap: true, page: "PageAppearance.qml" },
        { name: "Dock", icon: "dock", color: "#5e5ce6", page: "PageDock.qml" },
        { name: "Effects", icon: "effects", color: "#bf5af2", page: "PageEffects.qml" },
        { name: "Fonts", icon: "fonts", color: "#8e8e93", page: "PageFonts.qml" },
        { name: "Wallpaper", icon: "wallpaper", color: "#30b0c7", kcm: "kcm_wallpaper", keys: "background desktop picture image slideshow" },
        { name: "Displays", icon: "displays", color: "#2f6fe0", page: "PageDisplays.qml", keys: "display night shift light warm warmer blue light colour color temperature sunset sunrise schedule keep awake caffeinate amphetamine stay awake sleep screen off resolution scale arrangement monitor" },
        { name: "Desktop Session", icon: "desktop", color: "#ff9f0a", page: "PageDesktop.qml" },
        { name: "Accessibility", icon: "accessibility", color: "#1a8cff", page: "PageAccessibility.qml", keys: "a11y zoom magnifier colour color filters grayscale greyscale invert colour blind color blind protanopia deuteranopia tritanopia reduce motion animations pointer cursor size larger text font size sticky keys vision" },
        { name: "Touch & Tablet", icon: "touch", color: "#1f8f8a", page: "PageTouch.qml", keys: "touchscreen keyboard gestures rotation pen trackpad touchpad tap to click larger touch targets hit size right-click hold edge swipe tablet mode" },
        { name: "Battery", icon: "battery", color: "#30d158", gap: true, page: "PageBattery.qml", battery: true, keys: "power energy charging charge limit low power mode saver sleep hibernate health cycles usage history laptop" },
        { name: "Energy", icon: "energy", color: "#30d158", gap: true, kcm: "kcm_powerdevilprofilesconfig", noBattery: true, keys: "power sleep suspend screen off energy saver" },
        { name: "Keyboard", icon: "keyboard", color: "#8e8e93", page: "PageKeyboard.qml", keys: "shortcuts hotkeys keybindings bindings cheat sheet keys chords spotlight" },
        { name: "Keyboard Layouts", icon: "keyboardlayout", color: "#5e5ce6", kcm: "kcm_keyboard", keys: "input sources language layout repeat delay numlock compose" },
        { name: "Mouse", icon: "mouse", color: "#8e8e93", kcm: "kcm_mouse", keys: "pointer speed acceleration scrolling buttons left handed" },
        { name: "Trackpad", icon: "trackpad", color: "#8e8e93", kcm: "kcm_touchpad", keys: "touchpad tap to click two finger scrolling natural scrolling gestures" },
        { name: "Printers", icon: "printers", color: "#8e8e93", kcm: "kcm_printer_manager", keys: "printer printing scanners cups queue" },
        { name: "GPU", icon: "gpu", color: "#30d158", page: "PageGpu.qml" },
        { name: "Gaming", icon: "gaming", color: "#ff453a", page: "PageGaming.qml" },
        { name: "Storage", icon: "storage", color: "#64d2ff", page: "PageStorage.qml" },
        { name: "Shells", icon: "shells", color: "#3c4048", page: "PageShells.qml", keys: "terminal zsh bash fish nushell nu elvish xonsh powershell pwsh ash prompt starship powerline quickshell dux dms noctalia hyprland plasma gnome sway waybar login shell" },
        { name: "Users", icon: "users", color: "#8e8e93", gap: true, kcm: "kcm_users", keys: "accounts account password avatar login administrator" },
        { name: "Date & Time", icon: "datetime", color: "#ff9f0a", kcm: "kcm_clock", keys: "clock time zone timezone ntp date" },
        { name: "Language & Region", icon: "region", color: "#0a84ff", kcm: "kcm_regionandlang", keys: "language locale region formats currency numbers measurement units translation" },
        { name: "Default Apps", icon: "defaultapps", color: "#5e5ce6", kcm: "kcm_componentchooser", keys: "default browser email client file manager terminal applications" },
        { name: "Login Items", icon: "loginitems", color: "#30d158", kcm: "kcm_autostart", keys: "autostart startup apps login scripts" },
        { name: "Privacy & Security", icon: "privacy", color: "#0a84ff", page: "PagePrivacy.qml", keys: "camera microphone mic screen recording sharing location permissions flatpak portal firmware fwupd lvfs secure boot encryption security" },
        { name: "Agents", icon: "agents", color: "#5e5ce6", page: "PageAgents.qml", keys: "ai agents mcp claude codex gemini opencode ollama llama keys permissions sandbox local models inference gguf huggingface hugging face" },
        { name: "About", icon: "about", color: "#64d2ff", gap: true, page: "PageAbout.qml", keys: "hardware firmware missing firmware drivers microcode secure boot graphics acceleration gpu driver wifi bluetooth version kernel" },
        { name: "Updates", icon: "update", color: "#8e8e93", page: "PageUpdate.qml", keys: "software update upgrade kernel" },
        { name: "Snapshots", icon: "snapshots", color: "#22b39a", page: "PageSnapshots.qml", keys: "time machine backup restore rollback undo btrfs history versions" },
        { name: "More KDE Settings", icon: "kde", color: "#8e8e93", page: "PageKde.qml", kde: true, keys: "kde plasma system settings kcm" }
    ]

    function matches(p, q) {
        var n = p.name.toLowerCase().replace(/[^a-z0-9]+/g, " ")
        return n.indexOf(q) === 0 || (" " + n + " " + (p.keys || "")).indexOf(" " + q.trim()) >= 0
    }

    readonly property var mobileGroups: {
        var groups = []
        var cur = []
        for (var i = 0; i < pages.length; i++) {
            var p = pages[i]
            if (!pageShown(p))
                continue
            var hit = query === "" || p.name.toLowerCase().indexOf(query) >= 0 || matches(p, query) || (p.kde === true && kdeMatches(query))
            if (!hit)
                continue
            if (p.gap && cur.length > 0 && query === "") {
                groups.push(cur)
                cur = []
            }
            cur.push({ page: p, index: i })
        }
        if (cur.length > 0)
            groups.push(cur)
        return groups
    }

    Component.onCompleted: {
        Qt.application.domain = "settings.kwickos.org"
        var maxed = fitWindow()
        if (maxed || Touch.tablet)
            showMaximized()
        else
            visible = true
        sized = true
        updateBlur()
        Sys.loadCache()
        if (typeof Platform === "undefined" || Platform.shown !== false)
            Sys.refreshAll()
        var args = Qt.application.arguments
        for (var i = 0; i < args.length - 1; i++) {
            if (args[i] === "--page") {
                openPage(args[i + 1])
                return
            }
        }
        Sys.run("printenv KWICK_SETTINGS_PAGE", function (out) { win.openPage(out) })
    }

    property var pendingLeave: null
    property bool leaving: false
    readonly property bool kcmDirty: kcmHost.item !== null && kcmHost.item.module !== null && kcmHost.item.module.needsSave === true

    function leave(action) {
        if (!kcmDirty) {
            action()
            return
        }
        pendingLeave = action
        unsaved.open()
    }

    function finishLeave(save) {
        if (typeof Platform !== "undefined") {
            if (save)
                Platform.kcmSave()
            else
                Platform.kcmLoad()
        }
        var action = pendingLeave
        pendingLeave = null
        if (action) {
            leaving = true
            action()
            leaving = false
        }
    }

    onClosing: function (close) {
        if (!leaving && kcmDirty) {
            close.accepted = false
            leave(function () { win.close() })
        }
    }

    function openPage(name) {
        leave(function () { win.goPage(name) })
    }

    function goPage(name) {
        var raw = String(name || "").trim()
        if (/^kcm/.test(raw) && (hasKcm(raw) || pages.some(function (p) { return p.kcm === raw }))) {
            openKcm(raw)
            return
        }
        if (raw !== "" && hasKcm("kcm_" + raw) && !pages.some(function (p) { return p.page && p.name.toLowerCase() === raw.toLowerCase() })) {
            openKcm("kcm_" + raw)
            return
        }
        kcmOpen = ""
        var want = raw.toLowerCase().replace(/[-_]/g, " ")
        if (want === "")
            return
        if (/^(local models?|local ai|inference)$/.test(want)) {
            for (var k = 0; k < pages.length; k++)
                if (pages[k].name === "Agents") current = k
            sub = "PageLocalModels.qml"
            detailShown = true
            return
        }
        if (/^(agent activity|agent logs|agents activity|agents logs|agent sessions)$/.test(want)) {
            for (var a = 0; a < pages.length; a++)
                if (pages[a].name === "Agents") current = a
            subArg = ""
            sub = "PageAgentActivity.qml"
            detailShown = true
            return
        }
        for (var i = 0; i < pages.length; i++)
            if (pages[i].name.toLowerCase() === want) { current = i; detailShown = true; return }
        for (var j = 0; j < pages.length; j++)
            if (matches(pages[j], want)) { current = j; detailShown = true; return }
    }

    Timer {
        interval: 20000
        running: win.active
        repeat: true
        onTriggered: Sys.checkStale()
    }

    onActiveChanged: if (active && (typeof Platform === "undefined" || Platform.shown !== false)) Sys.checkStale()

    Rectangle {
        visible: Theme.tint
        anchors.fill: parent
        anchors.leftMargin: win.narrow ? 0 : 252
        color: Theme.bg
    }

    RowLayout {
        anchors.fill: parent
        z: win.phone && edgeSwipe.active ? 2 : 0
        spacing: 0

        Item {
            Layout.fillHeight: true
            Layout.preferredWidth: win.narrow ? 0 : 252
        }

        Rectangle {
            id: detailPane
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: Theme.bg
            transform: Translate { x: edgeSwipe.offset }

            Rectangle {
                visible: edgeSwipe.active
                x: -1
                width: 1
                height: parent.height
                color: Theme.lineStrong
            }

            ColumnLayout {
                anchors.fill: parent
                spacing: 0

                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: win.pageMargin
                    Layout.rightMargin: win.pageMargin
                    Layout.topMargin: win.phone ? 14 : 28
                    Layout.bottomMargin: win.phone ? 10 : 14
                    spacing: 12
                    Rectangle {
                        visible: win.narrow && !win.phone
                        Layout.preferredWidth: Touch.hit(32)
                        Layout.preferredHeight: Touch.hit(32)
                        radius: 9
                        color: navArea.pressed ? Theme.controlPressed : navArea.containsMouse ? Theme.controlHover : Theme.control
                        border.width: Theme.light ? 1 : 0
                        border.color: Theme.lineStrong
                        Rectangle {
                            anchors.centerIn: parent
                            width: 16
                            height: 13
                            radius: 3
                            color: "transparent"
                            border.width: 1.5
                            border.color: Theme.controlText
                            Rectangle { x: 5; y: 1; width: 1.5; height: parent.height - 2; color: Theme.controlText }
                        }
                        MouseArea { id: navArea; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: win.navOpen = !win.navOpen }
                    }
                    Rectangle {
                        visible: win.sub !== "" || win.kcmOpen !== "" || (win.phone && win.detailShown)
                        Layout.preferredWidth: Touch.hit(32)
                        Layout.preferredHeight: Touch.hit(32)
                        radius: 9
                        color: backArea.pressed ? Theme.controlPressed : backArea.containsMouse ? Theme.controlHover : Theme.control
                        border.width: Theme.light ? 1 : 0
                        border.color: Theme.lineStrong
                        Text { anchors.centerIn: parent; anchors.verticalCenterOffset: -1; text: "‹"; color: Theme.controlText; font.family: Theme.sans; font.pixelSize: 24 }
                        MouseArea {
                            id: backArea
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (win.sub !== "" || win.kcmOpen !== "")
                                    win.leave(function () { win.sub = ""; win.kcmOpen = "" })
                                else if (win.phone)
                                    win.leave(function () { win.detailShown = false })
                            }
                        }
                    }
                    Text {
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        text: win.kcmOpen !== "" ? (Platform.kcmInfo(win.kcmOpen).name || win.kcmOpen) : win.sub !== "" ? win.subs[win.sub].name : win.pages[win.current].name
                        color: Theme.text
                        font.family: Theme.sans
                        font.pixelSize: win.phone ? 22 : 26
                        font.weight: Font.DemiBold
                    }
                }

                Flickable {
                    id: flick
                    visible: win.activeKcm === ""
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.bottomMargin: win.kbInset
                    clip: true
                    contentWidth: width
                    contentHeight: loader.implicitHeight + 40 + (win.kbInset > 0 ? 12 : Touch.homeInset)
                    flickDeceleration: Touch.pick(1500, 2600)
                    maximumFlickVelocity: Touch.pick(2500, 3800)
                    boundsBehavior: Flickable.StopAtBounds
                    ScrollBar.vertical: ScrollBar { }

                    Loader {
                        id: loader
                        active: win.sized && win.activeKcm === "" && (!win.phone || win.detailShown || edgeSwipe.active || sidebar.x < 0)
                        x: win.pageMargin
                        width: flick.width - win.pageMargin * 2
                        source: active ? (win.sub !== "" ? win.sub : win.pages[win.current].page) : ""
                        onLoaded: flick.contentY = 0
                    }
                }

                Loader {
                    id: kcmHost
                    visible: win.activeKcm !== ""
                    active: win.activeKcm !== "" || status === Loader.Ready
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.bottomMargin: win.kbInset
                    source: "KcmHost.qml"
                    Binding { target: kcmHost.item; property: "kcmId"; value: win.activeKcm; when: kcmHost.item !== null }
                }
            }
        }
    }

    Rectangle {
        anchors.fill: parent
        z: 1
        visible: (win.narrow && !win.phone && opacity > 0) || (win.phone && edgeSwipe.active)
        color: Qt.rgba(0, 0, 0, Theme.light ? 0.18 : 0.32)
        opacity: win.phone && edgeSwipe.active ? 0.72 * (1 - edgeSwipe.progress) : (win.narrow && !win.phone && win.navOpen ? 1 : 0)
        Behavior on opacity { enabled: !edgeSwipe.active; NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }
        MouseArea { anchors.fill: parent; enabled: !edgeSwipe.active; onClicked: win.navOpen = false }
    }

    SwipeBack {
        id: edgeSwipe
        visible: (win.phone && win.detailShown) || ((win.sub !== "" || win.kcmOpen !== "") && (win.phone || Touch.tablet))
        span: detailPane.width
        efficient: win.efficient
        onTriggered: {
            if (win.sub !== "" || win.kcmOpen !== "")
                win.leave(function () { win.sub = ""; win.kcmOpen = "" })
            else
                win.leave(function () { win.detailShown = false })
        }
    }

    Rectangle {
        id: sidebar
        z: win.phone && edgeSwipe.active ? 0 : 2
        width: win.phone ? parent.width : 252
        height: parent.height
        x: win.phone ? (win.detailShown ? (edgeSwipe.active ? -Math.round(width * 0.24 * (1 - edgeSwipe.progress)) : -width - 1) : 0) : (!win.narrow || win.navOpen ? 0 : -width - 1)
        visible: !win.narrow || x > -width - 1 || (win.phone && edgeSwipe.active)
        color: win.phone ? Theme.bg : (Theme.tint && !win.narrow ? Qt.rgba(Theme.sidebar.r, Theme.sidebar.g, Theme.sidebar.b, Theme.light ? 0.84 : 0.82) : Theme.sidebar)
        Behavior on x { enabled: win.narrow && !edgeSwipe.active; NumberAnimation { duration: Touch.navMs(win.efficient, false); easing.type: Easing.OutCubic } }

        Rectangle {
            visible: !win.phone
            width: 1
            height: parent.height
            anchors.right: parent.right
            color: Theme.line
        }

        ColumnLayout {
            anchors.fill: parent
            anchors.leftMargin: win.phone ? 16 : 14
            anchors.rightMargin: win.phone ? 16 : 14
            anchors.topMargin: win.phone ? 14 : 14
            anchors.bottomMargin: (win.phone ? 8 : 14) + Math.max(Touch.homeInset, win.kbInset)
            spacing: win.phone ? 10 : 4

            Text {
                visible: win.phone
                Layout.fillWidth: true
                Layout.leftMargin: 2
                Layout.topMargin: 6
                Layout.bottomMargin: 2
                text: "Settings"
                color: Theme.text
                font.family: Theme.sans
                font.pixelSize: 28
                font.weight: Font.Bold
            }

            RowLayout {
                visible: !win.phone
                Layout.fillWidth: true
                Layout.topMargin: 4
                Layout.bottomMargin: 12
                spacing: 10
                Image { asynchronous: true; cache: true; source: "icons/app.svg"; sourceSize.width: 80; sourceSize.height: 80; Layout.preferredWidth: 40; Layout.preferredHeight: 40 }
                ColumnLayout {
                    spacing: 0
                    Text { text: "KwickOS"; color: Theme.text; font.family: Theme.sans; font.pixelSize: 15; font.weight: Font.DemiBold }
                    Text { text: "Settings"; color: Theme.sub; font.family: Theme.sans; font.pixelSize: 12 }
                }
            }

            Rectangle {
                Layout.fillWidth: true
                Layout.minimumWidth: 0
                Layout.bottomMargin: win.phone ? 4 : 10
                implicitHeight: win.phone ? Math.max(44, Touch.hit(44)) : Touch.hit(30)
                radius: win.phone ? 12 : 8
                color: Theme.field
                border.width: 1
                border.color: searchField.activeFocus ? Theme.accent : Theme.line
                Item {
                    x: win.phone ? 14 : 9
                    anchors.verticalCenter: parent.verticalCenter
                    width: win.phone ? 15 : 13
                    height: win.phone ? 15 : 13
                    Rectangle { width: win.phone ? 10 : 9; height: win.phone ? 10 : 9; radius: win.phone ? 5 : 4.5; color: "transparent"; border.width: 1.6; border.color: Theme.sub }
                    Rectangle { x: win.phone ? 9 : 8; y: win.phone ? 10 : 9; width: win.phone ? 6 : 5; height: 1.6; color: Theme.sub; rotation: 45; transformOrigin: Item.Left }
                }
                TextInput {
                    id: searchField
                    anchors.fill: parent
                    anchors.leftMargin: win.phone ? 38 : 30
                    anchors.rightMargin: searchClear.visible ? (win.phone ? 36 : 30) : 10
                    verticalAlignment: TextInput.AlignVCenter
                    color: Theme.text
                    font.family: Theme.sans
                    font.pixelSize: win.phone ? 15 : 13
                    selectionColor: Theme.textSelection
                    selectedTextColor: Theme.text
                    clip: true
                    onTextChanged: win.query = text.toLowerCase()
                    Text {
                        visible: !searchField.text.length
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width
                        elide: Text.ElideRight
                        text: win.phone ? "Search Settings" : "Search"
                        color: Theme.sub
                        font: searchField.font
                    }
                }
                Rectangle {
                    id: searchClear
                    visible: searchField.text.length > 0
                    anchors.right: parent.right
                    anchors.rightMargin: win.phone ? 10 : 7
                    anchors.verticalCenter: parent.verticalCenter
                    width: win.phone ? 18 : 16
                    height: win.phone ? 18 : 16
                    radius: width / 2
                    color: Theme.faint
                    Text { anchors.centerIn: parent; text: "×"; color: Theme.field; font.pixelSize: 12; font.weight: Font.Bold }
                    MouseArea {
                        anchors.fill: parent
                        anchors.margins: (parent.width - Touch.hit(24)) / 2
                        cursorShape: Qt.PointingHandCursor
                        onClicked: { searchField.text = ""; searchField.forceActiveFocus() }
                    }
                }
            }

            Flickable {
                id: navFlick
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: width
                contentHeight: (win.phone ? mobileCol.implicitHeight : navCol.implicitHeight) + (win.phone ? 16 : 6)
                clip: true
                flickDeceleration: Touch.pick(1500, 2600)
                maximumFlickVelocity: Touch.pick(2500, 3800)
                layer.enabled: !win.efficient && !win.phone && contentHeight > height
                layer.effect: MultiEffect {
                    maskEnabled: true
                    maskSource: navMask
                    maskThresholdMin: 0.0
                    maskSpreadAtMin: 1.0
                }
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: navFlick.contentHeight > navFlick.height ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff }
                function reveal(it) {
                    if (win.phone)
                        return
                    if (it.y < contentY)
                        contentY = it.y
                    else if (it.y + it.height > contentY + height)
                        contentY = Math.min(it.y + it.height + 6 - height, Math.max(0, contentHeight - height))
                }

                ColumnLayout {
                    id: mobileCol
                    visible: win.phone
                    width: navFlick.width
                    spacing: 14

                    Repeater {
                        model: win.phone ? win.mobileGroups : []
                        delegate: Rectangle {
                            id: mCard
                            required property var modelData
                            Layout.fillWidth: true
                            implicitHeight: mCardCol.implicitHeight
                            radius: 14
                            color: Theme.card
                            border.width: 1
                            border.color: Theme.line
                            clip: true

                            ColumnLayout {
                                id: mCardCol
                                anchors.left: parent.left
                                anchors.right: parent.right
                                anchors.top: parent.top
                                spacing: 0

                                Repeater {
                                    model: mCard.modelData
                                    delegate: Rectangle {
                                        id: mRow
                                        required property var modelData
                                        required property int index
                                        readonly property bool last: index === mCard.modelData.length - 1
                                        Layout.fillWidth: true
                                        implicitHeight: Math.max(48, Touch.hit(48))
                                        color: mArea.pressed ? Theme.hover : "transparent"
                                        Behavior on color { ColorAnimation { duration: 90 } }

                                        RowLayout {
                                            anchors.fill: parent
                                            anchors.leftMargin: 14
                                            anchors.rightMargin: 14
                                            spacing: 14
                                            Image {
                                                Layout.preferredWidth: 28
                                                Layout.preferredHeight: 28
                                                asynchronous: true
                                                cache: true
                                                source: "icons/obj-" + mRow.modelData.page.icon + ".svg"
                                                sourceSize.width: 64
                                                sourceSize.height: 64
                                            }
                                            Text {
                                                Layout.fillWidth: true
                                                text: mRow.modelData.page.name
                                                color: Theme.text
                                                font.family: Theme.sans
                                                font.pixelSize: 15
                                                elide: Text.ElideRight
                                            }
                                            Text {
                                                text: "›"
                                                color: Theme.sub
                                                font.family: Theme.sans
                                                font.pixelSize: 20
                                            }
                                        }

                                        Rectangle {
                                            visible: !mRow.last
                                            height: 1
                                            color: Theme.line
                                            anchors.left: parent.left
                                            anchors.leftMargin: 56
                                            anchors.right: parent.right
                                            anchors.bottom: parent.bottom
                                        }

                                        MouseArea {
                                            id: mArea
                                            anchors.fill: parent
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: {
                                                win.navOpen = false
                                                win.leave(function () {
                                                    win.sub = ""
                                                    win.kcmOpen = ""
                                                    win.current = mRow.modelData.index
                                                    win.detailShown = true
                                                })
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    Text {
                        visible: win.phone && win.mobileGroups.length === 0
                        Layout.fillWidth: true
                        Layout.topMargin: 32
                        horizontalAlignment: Text.AlignHCenter
                        text: "No matching settings"
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 14
                    }

                    Text {
                        visible: win.phone && win.mobileGroups.length > 0
                        Layout.fillWidth: true
                        Layout.topMargin: 2
                        Layout.bottomMargin: 6
                        horizontalAlignment: Text.AlignHCenter
                        text: "Layout: " + ({ macos: "Cupertino", windows: "Redmond", linux: "Helsinki" }[Sys.layout] || Sys.layout) + "  •  Effects: " + Sys.preset.charAt(0).toUpperCase() + Sys.preset.slice(1)
                        color: Theme.sub
                        font.family: Theme.sans
                        font.pixelSize: 12
                        elide: Text.ElideRight
                    }
                }

                ColumnLayout {
                    id: navCol
                    visible: !win.phone
                    width: navFlick.width
                    spacing: 2
                    Repeater {
                        model: !win.phone ? win.pages : []
                        delegate: Rectangle {
                            id: item
                            required property var modelData
                            required property int index
                            readonly property bool on: win.current === index && win.kcmOpen === ""
                            Layout.fillWidth: true
                            Layout.topMargin: modelData.gap ? 10 : 0
                            visible: win.pageShown(modelData) && (win.query === "" || modelData.name.toLowerCase().indexOf(win.query) >= 0 || win.matches(modelData, win.query) || (modelData.kde === true && win.kdeMatches(win.query)))
                            implicitHeight: Touch.hit(30)
                            radius: 6
                            color: on ? Theme.sidebarSelection : hover.containsMouse ? Theme.hover : "transparent"
                            onOnChanged: if (on) Qt.callLater(navFlick.reveal, item)
                            Component.onCompleted: if (on) Qt.callLater(navFlick.reveal, item)
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 6
                                spacing: 8
                                Image {
                                    Layout.preferredWidth: 20
                                    Layout.preferredHeight: 20
                                    asynchronous: true
                                    cache: true
                                    source: "icons/obj-" + item.modelData.icon + ".svg"
                                    sourceSize.width: 64
                                    sourceSize.height: 64
                                }
                                Text {
                                    Layout.fillWidth: true
                                    text: item.modelData.name
                                    color: item.on ? Theme.sidebarSelectionText : Theme.text
                                    font.family: Theme.sans
                                    font.pixelSize: 13
                                    elide: Text.ElideRight
                                }
                            }
                            MouseArea { id: hover; anchors.fill: parent; hoverEnabled: true; onClicked: { win.navOpen = false; win.leave(function () { win.sub = ""; win.kcmOpen = ""; win.current = item.index; if (win.phone) win.detailShown = true }) } }
                        }
                    }
                }
            }

            Item {
                id: navMask
                visible: false
                layer.enabled: !win.efficient && !win.phone && navFlick.contentHeight > navFlick.height
                width: navFlick.width
                height: navFlick.height
                readonly property real fade: navFlick.contentY + navFlick.height < navFlick.contentHeight - 1 ? Math.min(24, height / 4) : 0
                Rectangle {
                    anchors.fill: parent
                    gradient: Gradient {
                        GradientStop { position: 0.0; color: "black" }
                        GradientStop { position: Math.max(0, 1 - navMask.fade / Math.max(1, navMask.height)); color: "black" }
                        GradientStop { position: 1.0; color: navMask.fade > 0 ? "transparent" : "black" }
                    }
                }
            }

            Text {
                visible: !win.phone
                Layout.fillWidth: true
                Layout.leftMargin: 6
                Layout.topMargin: 6
                text: "Layout: " + ({ macos: "Cupertino", windows: "Redmond", linux: "Helsinki" }[Sys.layout] || Sys.layout) + "  •  Effects: " + Sys.preset.charAt(0).toUpperCase() + Sys.preset.slice(1)
                color: Theme.sub
                font.family: Theme.sans
                font.pixelSize: 11
                elide: Text.ElideRight
            }
        }
    }

    Sheet {
        id: unsaved
        icon: win.kcmOpen === "" && win.pages[win.current].icon ? "icons/obj-" + win.pages[win.current].icon + ".svg" : "icons/settings.svg"
        title: "Apply changes to " + (win.kcmOpen === "" ? win.pages[win.current].name : typeof Platform !== "undefined" ? (Platform.kcmInfo(win.kcmOpen).name || "this page") : "this page") + "?"
        body: "You changed settings on this page that haven’t been applied yet."
        confirmText: "Apply"
        onConfirmed: win.finishLeave(true)
        onClosed: if (win.pendingLeave !== null && !discard.pressedOnce) win.pendingLeave = null
        Btn {
            id: discard
            property bool pressedOnce: false
            Layout.fillWidth: true
            Layout.topMargin: 6
            text: "Don’t Apply"
            onClicked: { pressedOnce = true; unsaved.close(); win.finishLeave(false); pressedOnce = false }
        }
    }
}
