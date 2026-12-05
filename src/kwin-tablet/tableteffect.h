#pragma once

#include "effect/globals.h"
#include "effect/quickeffect.h"

#include <QElapsedTimer>
#include <QHash>
#include <QList>
#include <QMetaObject>
#include <QPointF>
#include <QPointer>
#include <QRectF>
#include <QTimer>
#include <QVariantList>

#include <array>
#include <memory>

class QAction;

namespace KWin
{

class EffectWindow;
class GLFramebuffer;
class GLShader;
class GLTexture;
class Output;
class Window;

class TabletEffect : public QuickSceneEffect
{
    Q_OBJECT
    Q_PROPERTY(QVariantList windows READ windows NOTIFY windowsChanged)
    Q_PROPERTY(int cursor READ cursor NOTIFY cursorChanged)
    Q_PROPERTY(int target READ target NOTIFY targetChanged)
    Q_PROPERTY(QString phase READ phase NOTIFY phaseChanged)
    Q_PROPERTY(qreal dragX READ dragX NOTIFY dragChanged)
    Q_PROPERTY(qreal dragY READ dragY NOTIFY dragChanged)
    Q_PROPERTY(qreal velocityX READ velocityX NOTIFY dragChanged)
    Q_PROPERTY(qreal velocityY READ velocityY NOTIFY dragChanged)
    Q_PROPERTY(bool touching READ touching NOTIFY touchingChanged)
    Q_PROPERTY(bool lean READ lean NOTIFY configChanged)
    Q_PROPERTY(bool dark READ dark NOTIFY configChanged)
    Q_PROPERTY(bool reduceMotion READ reduceMotion NOTIFY configChanged)
    Q_PROPERTY(int radius READ radius NOTIFY configChanged)
    Q_PROPERTY(QString layout READ layout NOTIFY configChanged)
    Q_PROPERTY(int duration READ duration NOTIFY configChanged)
    Q_PROPERTY(int transitionDuration READ transitionDuration NOTIFY transitionDurationChanged)

public:
    TabletEffect();
    ~TabletEffect() override;

    static bool supported();

    void reconfigure(ReconfigureFlags flags) override;
    int requestedEffectChainPosition() const override;
    bool isActive() const override;
    void prePaintScreen(ScreenPrePaintData &data, std::chrono::milliseconds presentTime) override;
    void paintScreen(const RenderTarget &renderTarget, const RenderViewport &viewport, int mask, const QRegion &region, Output *screen) override;
    void prePaintWindow(EffectWindow *w, WindowPrePaintData &data, std::chrono::milliseconds presentTime) override;
    void paintWindow(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, int mask, QRegion region, WindowPaintData &data) override;
    void grabbedKeyboardEvent(QKeyEvent *keyEvent) override;
    QString debug(const QString &parameter) const override;
    bool touchDown(qint32 id, const QPointF &pos, std::chrono::microseconds time) override;
    bool touchMotion(qint32 id, const QPointF &pos, std::chrono::microseconds time) override;
    bool touchUp(qint32 id, std::chrono::microseconds time) override;
    void touchCancel() override;

    QVariantList windows() const;
    int cursor() const;
    int target() const;
    QString phase() const;
    qreal dragX() const;
    qreal dragY() const;
    qreal velocityX() const;
    qreal velocityY() const;
    bool touching() const;
    bool lean() const;
    bool dark() const;
    bool reduceMotion() const;
    int radius() const;
    QString layout() const;
    int duration() const;
    int transitionDuration() const;

    Q_INVOKABLE void activate(KWin::Window *window);
    Q_INVOKABLE void close(KWin::Window *window);
    Q_INVOKABLE void closeAll();
    Q_INVOKABLE void home();
    Q_INVOKABLE void dismiss();
    Q_INVOKABLE void finish();
    Q_INVOKABLE QString appName(KWin::Window *window);

Q_SIGNALS:
    void windowsChanged();
    void cursorChanged();
    void targetChanged();
    void phaseChanged();
    void dragChanged();
    void touchingChanged();
    void configChanged();
    void transitionDurationChanged();

private:
    struct Saved
    {
        bool noBorder = false;
        int mode = 0;
        QRectF restore;
        bool pending = false;
        QList<QMetaObject::Connection> connections;
        mutable QRect cachedFrame;
        mutable int cachedRadius = -1;
        mutable QRegion cachedCorners;
    };

    enum class Source {
        None,
        Edge,
        Touchpad,
        Zone,
        Multi,
    };

    enum class MultiMode {
        None,
        SwipeUp,
        SwipeHorizontal,
        Pinch,
    };

    struct DragSample {
        QPointF pos;
        qint64 time = 0;
    };

    void updateTablet();
    void setTablet(bool on);
    void updateBorders();
    void manage(Window *window, bool fresh);
    void unmanage(Window *window);
    void enforce(Window *window);
    void reveal(Window *window);
    bool fillable(Window *window) const;
    bool switchable(Window *window) const;
    bool hasSwitchable() const;
    void windowAdded(Window *window);
    void windowRemoved(Window *window);
    void windowActivated(Window *window);
    void rebuildOrder();
    void commitOrder();
    Window *activeApp() const;
    void setPhase(const QString &phase);
    void setTarget(int index);
    void setTouching(bool touching);
    void setTransitionDuration(int ms);
    int computeTransitionDuration(qreal remainingDist, qreal velocityToward, int minMs, int maxMs) const;
    qreal effectiveSlideX(qreal rawX, qreal screenW) const;
    void updateNeedsPaint();
    void begin(Source source);
    void seedDrag(const QPointF &delta);
    void track(const QPointF &delta);
    void release();
    void held();
    void topRelease();
    void clearTopTracking();
    bool topIsRight(Output *output) const;
    qreal topThreshold() const;
    QRectF topPreviewRect(Output *output) const;
    QRectF topScrimRect(Output *output) const;
    QRect topPreviewDamageRect(Output *output) const;
    bool ensureTopTexture(bool right, bool armed, qreal dpr);
    void drawTopPreview(const RenderTarget &renderTarget, const RenderViewport &viewport, Output *screen);
    void complete();
    void goHome(int durationMs);
    void resetGestureState();
    void resetMultiTouch();
    QPointF pinchDrag(const QPointF &centroid, qreal ratio) const;
    static QPointF touchCentroid(const QHash<qint32, QPointF> &points);
    static qreal touchSpread(const QHash<qint32, QPointF> &points, const QPointF &centroid);
    void startScene();
    void preload();
    void run(const QString &action);
    void updateHomeBar();
    bool homeBarTracking() const;
    QRectF homeBarRect(Output *output, qreal bottom) const;
    QRectF homeBarRect(Window *window) const;
    QRect homeBarRepaintRect(const QRectF &bar, bool tracking = false) const;
    QRectF homeBarZone() const;
    bool ensureShader();
    bool ensureCornerTexture(int size, uint format);
    void drawCorners(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, const std::array<QRect, 4> &corners, int count, int texel);
    void drawHomeBar(const RenderTarget &renderTarget, const RenderViewport &viewport, Output *screen, const QRectF &baseBar);

    bool m_tablet = false;
    bool m_fullScreen = true;
    bool m_gestures = true;
    bool m_homeApps = true;
    bool m_lean = false;
    bool m_dark = true;
    bool m_reduceMotion = false;
    int m_radius = 12;
    QString m_layout;
    int m_duration = 220;
    int m_transitionDuration = 220;
    bool m_needsPaint = false;

    QHash<Window *, Saved> m_saved;
    QHash<QString, QString> m_names;
    QList<QPointer<Window>> m_order;
    int m_visible = 0;
    int m_cursor = 0;
    int m_target = -1;
    QString m_phase = QStringLiteral("idle");
    QTimer m_session;

    Source m_source = Source::None;
    bool m_fromScene = false;
    bool m_touching = false;
    QPointF m_drag;
    QPointF m_velocity;
    QPointF m_lastDrag;
    qint64 m_lastTime = 0;
    QList<DragSample> m_samples;
    QPointF m_holdAnchor;
    QElapsedTimer m_clock;
    QTimer m_hold;
    QString m_axis;
    int m_homeSlideSign = 1;
    qint32 m_zoneId = -1;
    QPointF m_zoneStart;
    QHash<qint32, QPointF> m_touchStart;
    QHash<qint32, QPointF> m_touchCurrent;
    MultiMode m_multiMode = MultiMode::None;
    bool m_multiPrimed = false;
    bool m_multiDrain = false;
    QPointF m_multiStartCentroid;
    qreal m_multiStartSpread = 0.0;
    qreal m_multiLastRatio = 1.0;

    std::unique_ptr<QAction> m_bottomAction;
    std::unique_ptr<QAction> m_topAction;
    std::unique_ptr<QAction> m_padAction;
    bool m_bordersOn = false;
    bool m_topTracking = false;
    QPointF m_topStart;
    QPointF m_topDelta;
    QPointer<Output> m_topOutput;
    QRect m_topDamage;
    std::unique_ptr<GLTexture> m_topTexture;
    bool m_topTexRight = false;
    bool m_topTexArmed = false;
    bool m_topTexDark = true;
    bool m_topTexLean = false;
    qreal m_topTexScale = 0.0;

    QPointer<Window> m_homeBarWindow;
    QRectF m_homeBarPainted;
    QRect m_homeBarDamage;
    QRectF m_homeBarZoneCached;
    QRectF m_trackBar;

    std::unique_ptr<GLShader> m_shader;
    bool m_shaderFailed = false;
    int m_uMvp = -1;
    int m_uMode = -1;
    int m_uRect = -1;
    int m_uRadius = -1;
    int m_uScale = -1;
    int m_uTex = -1;
    int m_uColor = -1;
    int m_uEdge = -1;
    std::unique_ptr<GLTexture> m_cornerTexture;
    std::unique_ptr<GLFramebuffer> m_cornerFramebuffer;
};

}
