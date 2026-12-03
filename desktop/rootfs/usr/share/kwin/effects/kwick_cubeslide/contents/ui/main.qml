import QtQuick
import org.kde.kwin as KWinComponents
import org.kde.kirigami as Kirigami

KWinComponents.SceneEffect {
    id: effect

    readonly property int desktopCount: KWinComponents.Workspace.desktops.length
    readonly property int faceCount: Math.max(4, desktopCount)
    readonly property real tick: 360 / faceCount
    readonly property real speed: Kirigami.Units.longDuration / 200
    readonly property real stiffness: 11 * 900 / Math.max(150, number(configuration.Duration, 900)) / Math.max(0.05, speed)
    property real azimuth: 0
    property real velocity: 0
    property real goal: 0
    property real goalVelocity: 0
    property real target: 0
    property real pull: 0
    property real pullVelocity: 0
    property var lastDesktop: null
    property QtObject gesture: null
    property real gestureSign: 0
    property real gestureBase: 0
    property bool gestureClamp: false

    readonly property var screenComponent: Qt.createComponent("ScreenView.qml")
    delegate: screenComponent

    function number(v, d) {
        const n = Number(v);
        return v === undefined || v === null || isNaN(n) ? d : n;
    }

    function faceOf(desktop) {
        return desktop ? Math.max(0, desktop.x11DesktopNumber - 1) : 0;
    }

    function wrap(d) {
        while (d > 180) {
            d -= 360;
        }
        while (d <= -180) {
            d += 360;
        }
        return d;
    }

    function settle(x, v, t, w, dt) {
        const d = x - t;
        const e = Math.exp(-w * dt);
        const k = v + w * d;
        return [t + (d + k * dt) * e, (v - w * k * dt) * e];
    }

    function resync(desktop) {
        if (!runner.running && !gesture) {
            azimuth = faceOf(desktop) * tick;
            goal = azimuth;
            target = azimuth;
            velocity = 0;
            goalVelocity = 0;
        }
    }

    function start() {
        visible = true;
        runner.running = true;
    }

    function begin(desktop) {
        const previous = lastDesktop;
        lastDesktop = desktop;
        if (!previous || !desktop || previous === desktop || desktopCount < 2) {
            return;
        }
        resync(previous);
        let delta = wrap((faceOf(desktop) - faceOf(previous)) * tick);
        if (Math.abs(Math.abs(delta) - 180) < 0.01 && velocity + goalVelocity < -1) {
            delta = -180;
        }
        target += delta;
        if (speed <= 0) {
            finish();
            return;
        }
        start();
    }

    function gestureProgress(handler, sign) {
        if (handler.progress <= 0 || desktopCount < 2) {
            return;
        }
        if (!gesture) {
            resync(KWinComponents.Workspace.currentDesktop);
            gesture = handler;
            gestureSign = sign;
            gestureBase = target;
            const next = faceOf(KWinComponents.Workspace.currentDesktop) + sign;
            gestureClamp = desktopCount < faceCount && (next < 0 || next >= desktopCount);
            start();
        }
    }

    function gestureEnd(handler) {
        if (gesture !== handler) {
            return;
        }
        gesture = null;
        goal = azimuth;
        goalVelocity = velocity;
    }

    function step(dt) {
        const w = stiffness;
        let pullTarget = 0;
        if (gesture) {
            let p = Math.min(1.2, gesture.progress);
            if (gestureClamp) {
                p = 0.25 * (1 - Math.exp(-p * 2.5));
            }
            const desired = gestureBase + gestureSign * p * tick;
            const v = (desired - azimuth) / Math.max(dt, 0.001);
            velocity = velocity + (v - velocity) * Math.min(1, dt * 18);
            azimuth = desired;
            goal = desired;
            goalVelocity = velocity;
            pullTarget = Math.min(1, p * 4);
        } else {
            const g = settle(goal, goalVelocity, target, w, dt);
            goal = g[0];
            goalVelocity = g[1];
            const a = settle(azimuth, velocity, goal, w, dt);
            azimuth = a[0];
            velocity = a[1];
            pullTarget = Math.min(1, Math.abs(target - azimuth) / (0.4 * tick));
        }
        const p = settle(pull, pullVelocity, pullTarget, w * (pullTarget > pull ? 1.1 : 1.8), dt);
        pull = Math.max(0, Math.min(1.1, p[0]));
        pullVelocity = p[1];
        if (!gesture && scrub < 0 && Math.abs(target - azimuth) < 0.02 && Math.abs(goal - target) < 0.02 && Math.abs(velocity) < 0.3 && pull < 0.002) {
            finish();
        }
    }

    readonly property real scrub: number(configuration.Scrub, -1)

    onScrubChanged: applyScrub()

    function applyScrub() {
        if (scrub < 0) {
            if (!runner.running && !gesture) {
                finish();
            }
            return;
        }
        runner.running = false;
        gesture = null;
        azimuth = number(configuration.ScrubFrom, 0);
        goal = azimuth;
        target = number(configuration.ScrubTo, tick);
        velocity = 0;
        goalVelocity = 0;
        pull = 0;
        pullVelocity = 0;
        const frames = Math.round(scrub * 240);
        for (let i = 0; i < frames; i++) {
            step(1 / 240);
        }
        visible = true;
    }

    function finish() {
        runner.running = false;
        const rest = ((Math.round(target / tick) * tick) % 360 + 360) % 360;
        target = rest;
        goal = rest;
        azimuth = rest;
        velocity = 0;
        goalVelocity = 0;
        pull = 0;
        pullVelocity = 0;
        visible = false;
    }

    component Swipe: KWinComponents.SwipeGestureHandler {
        property int sign: 0
        onProgressChanged: effect.gestureProgress(this, sign)
        onActivated: effect.gestureEnd(this)
        onCancelled: effect.gestureEnd(this)
    }

    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Left; fingerCount: 3; sign: 1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchpad }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Right; fingerCount: 3; sign: -1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchpad }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Left; fingerCount: 4; sign: 1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchpad }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Right; fingerCount: 4; sign: -1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchpad }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Left; fingerCount: 3; sign: 1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchscreen }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Right; fingerCount: 3; sign: -1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchscreen }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Left; fingerCount: 4; sign: 1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchscreen }
    Swipe { direction: KWinComponents.SwipeGestureHandler.Direction.Right; fingerCount: 4; sign: -1; deviceType: KWinComponents.SwipeGestureHandler.Device.Touchscreen }

    FrameAnimation {
        id: runner
        onTriggered: effect.step(Math.min(frameTime > 0 ? frameTime : 1 / 60, 1 / 24))
    }

    Component.onCompleted: {
        lastDesktop = KWinComponents.Workspace.currentDesktop;
        resync(lastDesktop);
        if (scrub >= 0) {
            applyScrub();
            return;
        }
        warmShow.start();
        if (screenComponent.status === Component.Error) {
            console.log("kwick_cubeslide:", screenComponent.errorString());
        }
    }

    Connections {
        target: KWinComponents.Workspace
        function onCurrentDesktopChanged() {
            effect.begin(KWinComponents.Workspace.currentDesktop);
        }
    }

    Timer {
        id: warmShow
        interval: 900
        onTriggered: {
            if (!effect.visible) {
                effect.visible = true;
                warmHide.start();
            }
        }
    }

    Timer {
        id: warmHide
        interval: 400
        onTriggered: {
            if (!runner.running && !effect.gesture) {
                effect.visible = false;
            }
        }
    }
}
