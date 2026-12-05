"use strict";

const skipClasses = [
    "ksmserver ksmserver",
    "ksmserver-logout-greeter ksmserver-logout-greeter",
    "ksplashqml ksplashqml",
    "spectacle spectacle",
    "spectacle org.kde.spectacle"
];

class KwickFlameEffect {
    constructor() {
        effect.configChanged.connect(this.loadConfig.bind(this));
        effect.animationEnded.connect(this.release.bind(this));
        effects.windowAdded.connect(this.onWindowAdded.bind(this));
        effects.windowClosed.connect(this.onWindowClosed.bind(this));
        effects.windowDataChanged.connect(this.onWindowDataChanged.bind(this));
        this.shader = effect.addFragmentShader(Effect.MapTexture, "flame.frag");
        this.loadConfig();
    }

    loadConfig() {
        this.style = effect.readConfig("Style", 0);
        this.rawDuration = this.style === 4 ? effect.readConfig("LegacyDuration", 1000) : effect.readConfig("Duration", 1100);
        this.duration = animationTime(this.rawDuration);
        this.opening = effect.readConfig("Opening", true);
        this.heightScale = effect.readConfig("Height", 100) / 100;
        effect.setUniform(this.shader, "uStyle", this.style);
        effect.setUniform(this.shader, "uHeight", this.heightScale);
    }

    static wanted(w) {
        if (skipClasses.indexOf(w.windowClass) != -1) {
            return false;
        }
        if (w.popupWindow || w.outline || w.lockScreen || !w.managed || !w.visible) {
            return false;
        }
        if (!w.hasDecoration && w.onAllDesktops) {
            return false;
        }
        return w.hasDecoration || w.normalWindow || w.dialog;
    }

    hold(w) {
        w.setData(Effect.WindowForceBackgroundContrastRole, false);
        w.setData(Effect.WindowForceBlurRole, false);
    }

    release(w) {
        w.setData(Effect.WindowForceBackgroundContrastRole, null);
        w.setData(Effect.WindowForceBlurRole, null);
    }

    run(w, opening, elapsed, from, clock) {
        this.duration = animationTime(this.rawDuration);
        if (this.duration <= 1) {
            return null;
        }
        this.hold(w);
        const done = Math.min(Math.max(elapsed || 0, 0), this.duration - 1);
        const resume = !opening && from > 0 && w.KwickFlameSeed !== undefined;
        if (!done) {
            w.KwickFlameStart = Date.now();
            if (!resume) {
                w.KwickFlameSeed = Math.random() * 64.0;
            }
        }
        const u = 1 - done / this.duration;
        const start = opening ? u * u * u : (resume ? Math.min(from, 1.0) : 0.0);
        const t0 = resume ? Math.max(clock || 0, 0) : 0.0;
        const hs = Math.max(0.3, this.heightScale);
        const eg = w.expandedGeometry;
        const fg = w.frameGeometry || w.geometry;
        const ew = Math.max(1, eg.width);
        const eh = Math.max(1, eg.height);
        const fh = Math.max(1, fg.height);
        const room = Math.max(0, fg.y - eg.y);
        const over = Math.min(room, Math.round(Math.min(0.08 * fh, 40) * hs * (this.style === 1 ? 1.15 : 1.0)));
        const bottom = 1 - (fg.y + fg.height - eg.y) / eh;
        const fixed = {
            uSeed: w.KwickFlameSeed,
            uFrameL: (fg.x - eg.x) / ew,
            uFrameR: (fg.x + fg.width - eg.x) / ew,
            uFrameB: bottom,
            uFrameT: 1 - (fg.y - eg.y) / eh,
            uLogW: ew,
            uLogH: eh,
            uOver: over
        };
        const held = Object.keys(fixed).map(uniform => ({
            type: Effect.ShaderUniform,
            fragmentShader: this.shader,
            uniform: uniform,
            curve: QEasingCurve.Linear,
            from: fixed[uniform],
            to: fixed[uniform]
        }));
        return animate({
            window: w,
            curve: opening ? QEasingCurve.OutCubic : QEasingCurve.InQuad,
            duration: this.duration - done,
            animations: [{
                type: Effect.ShaderUniform,
                fragmentShader: this.shader,
                uniform: "uProgress",
                from: start,
                to: opening ? 0.0 : 1.0
            }, {
                type: Effect.ShaderUniform,
                fragmentShader: this.shader,
                uniform: "uClock",
                curve: QEasingCurve.Linear,
                from: t0 + done * 0.001,
                to: t0 + this.duration * 0.001
            }].concat(held)
        });
    }

    onWindowAdded(w) {
        if (!this.opening || effects.hasActiveFullScreenEffect || !KwickFlameEffect.wanted(w)) {
            return;
        }
        if (effect.isGrabbed(w, Effect.WindowAddedGrabRole)) {
            return;
        }
        if (!w.KwickFlameHooked && w.windowFrameGeometryChanged) {
            w.KwickFlameHooked = true;
            w.windowFrameGeometryChanged.connect(this.onGeometryChanged.bind(this, w));
        }
        w.KwickFlameIn = this.run(w, true);
    }

    onGeometryChanged(w) {
        if (!w.KwickFlameIn || w.KwickFlameOut) {
            return;
        }
        const elapsed = Date.now() - w.KwickFlameStart;
        if (elapsed >= this.duration * 0.6) {
            return;
        }
        cancel(w.KwickFlameIn);
        w.KwickFlameIn = this.run(w, true, Math.max(elapsed, 1));
    }

    onWindowClosed(w) {
        if (effects.hasActiveFullScreenEffect || !KwickFlameEffect.wanted(w) || w.skipsCloseAnimation) {
            return;
        }
        if (effect.isGrabbed(w, Effect.WindowClosedGrabRole)) {
            return;
        }
        let from = 0.0;
        let clock = 0.0;
        if (w.KwickFlameIn) {
            const elapsed = Math.max(Date.now() - w.KwickFlameStart, 0);
            const u = 1 - Math.min(elapsed / Math.max(this.duration, 1), 1);
            from = u * u * u;
            clock = elapsed * 0.001;
            cancel(w.KwickFlameIn);
            delete w.KwickFlameIn;
        }
        w.KwickFlameOut = this.run(w, false, 0, from, clock);
    }

    onWindowDataChanged(w, role) {
        if (role == Effect.WindowAddedGrabRole && w.KwickFlameIn && effect.isGrabbed(w, role)) {
            cancel(w.KwickFlameIn);
            delete w.KwickFlameIn;
            this.release(w);
        } else if (role == Effect.WindowClosedGrabRole && w.KwickFlameOut && effect.isGrabbed(w, role)) {
            cancel(w.KwickFlameOut);
            delete w.KwickFlameOut;
            this.release(w);
        }
    }
}

new KwickFlameEffect();
