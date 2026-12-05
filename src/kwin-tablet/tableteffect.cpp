#include "tableteffect.h"

#include "core/output.h"
#include "core/rendertarget.h"
#include "core/renderviewport.h"
#include "effect/effecthandler.h"
#include "effect/effectwindow.h"
#include "input.h"
#include "main.h"
#include "opengl/glframebuffer.h"
#include "opengl/glshader.h"
#include "opengl/glshadermanager.h"
#include "opengl/gltexture.h"
#include "opengl/glvertexbuffer.h"
#include "opengl/openglcontext.h"
#include "tabletmodemanager.h"
#include "touch_input.h"
#include "window.h"
#include "workspace.h"

#include <KConfigGroup>
#include <KDesktopFile>
#include <KSharedConfig>

#include <QAction>
#include <QColor>
#include <QFile>
#include <QFont>
#include <QFontMetrics>
#include <QImage>
#include <QKeyEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QProcess>
#include <QQmlComponent>
#include <QStandardPaths>
#include <QVector2D>
#include <QVector4D>

#include <algorithm>
#include <array>
#include <span>
#include <cmath>

using namespace std::chrono_literals;

namespace KWin
{

static QByteArray readResource(const QString &path)
{
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        return QByteArray();
    }
    QByteArray source = file.readAll();
    source.replace('\r', QByteArray());
    return source;
}

static QString readKwickFile(const QString &name)
{
    QFile file(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick/") + name);
    if (!file.open(QIODevice::ReadOnly)) {
        return QString();
    }
    return QString::fromUtf8(file.readAll());
}

static bool isShellOrHome(Window *window)
{
    if (!window || window->isDeleted()) {
        return true;
    }
    if (window->isDesktop() || window->isDock() || window->isSplash() || window->isSpecialWindow() || window->isInputMethod() || window->isPopupWindow() || window->isLockScreen() || window->isLockScreenOverlay()) {
        return true;
    }
    if (window->inherits("KWin::LayerShellV1Window") || window->layer() == DesktopLayer) {
        return true;
    }
    const QString desktop = window->desktopFileName().toLower();
    const QString klass = window->resourceClass().toLower();
    const QString name = window->resourceName().toLower();
    if (desktop == QLatin1String("kwick-apps") || desktop == QLatin1String("kwick-apps-view")
        || desktop == QLatin1String("org.kde.plasmashell") || desktop == QLatin1String("plasmashell")
        || klass == QLatin1String("kwick-apps") || klass == QLatin1String("kwick-apps-view")
        || klass == QLatin1String("plasmashell")
        || name == QLatin1String("kwick-apps") || name == QLatin1String("kwick-apps-view")
        || name == QLatin1String("plasmashell")) {
        return true;
    }
    return false;
}

TabletEffect::TabletEffect()
{
    setSource(QUrl(QStringLiteral("qrc:/effects/kwick_tablet/qml/main.qml")));
    m_clock.start();

    m_hold.setSingleShot(true);
    m_hold.setInterval(165);
    connect(&m_hold, &QTimer::timeout, this, &TabletEffect::held);

    m_session.setSingleShot(true);
    m_session.setInterval(2500);
    connect(&m_session, &QTimer::timeout, this, &TabletEffect::commitOrder);

    m_bottomAction = std::make_unique<QAction>();
    connect(m_bottomAction.get(), &QAction::triggered, this, &TabletEffect::release);
    m_topAction = std::make_unique<QAction>();
    connect(m_topAction.get(), &QAction::triggered, this, &TabletEffect::topRelease);

    connect(workspace(), &Workspace::windowAdded, this, &TabletEffect::windowAdded);
    connect(workspace(), &Workspace::windowRemoved, this, &TabletEffect::windowRemoved);
    connect(workspace(), &Workspace::windowActivated, this, &TabletEffect::windowActivated);
    connect(effects, &EffectsHandler::hasActiveFullScreenEffectChanged, this, &TabletEffect::updateHomeBar);
    connect(effects, &EffectsHandler::screenLockingChanged, this, [this](bool locked) {
        if (locked) {
            clearTopTracking();
            resetMultiTouch();
            resetGestureState();
            if (isRunning()) {
                setTarget(-1);
                setPhase(QStringLiteral("idle"));
                setRunning(false);
            }
        }
        updateHomeBar();
    });
    if (TabletModeManager *manager = kwinApp()->tabletModeManager()) {
        connect(manager, &TabletModeManager::tabletModeChanged, this, &TabletEffect::updateTablet);
    }

    const QList<Window *> stack = workspace()->stackingOrder();
    for (auto it = stack.crbegin(); it != stack.crend(); ++it) {
        if (!isShellOrHome(*it) && (*it)->isClient() && (*it)->isNormalWindow() && !(*it)->skipSwitcher() && !(*it)->skipTaskbar()) {
            m_order.append(QPointer<Window>(*it));
        }
    }

    reconfigure(ReconfigureAll);
}

TabletEffect::~TabletEffect()
{
    if (m_bordersOn) {
        effects->unregisterTouchBorder(ElectricBottom, m_bottomAction.get());
        effects->unregisterTouchBorder(ElectricTop, m_topAction.get());
    }
    m_padAction.reset();
    if (kwinApp()->isTerminating() || !workspace()) {
        return;
    }
    const QList<Window *> managed = m_saved.keys();
    for (Window *window : managed) {
        unmanage(window);
    }
}

bool TabletEffect::supported()
{
    return QuickSceneEffect::supported() && effects->isOpenGLCompositing();
}

void TabletEffect::reconfigure(ReconfigureFlags flags)
{
    Q_UNUSED(flags)
    const bool wasTablet = m_tablet;
    const bool oldFullScreen = m_fullScreen;
    const int oldRadius = m_radius;
    const bool oldDark = m_dark;
    const bool oldLean = m_lean;
    const bool oldReduceMotion = m_reduceMotion;

    KSharedConfigPtr config = effects->config();
    config->reparseConfiguration();
    const KConfigGroup group = config->group(QStringLiteral("Effect-kwick_tablet"));
    m_fullScreen = group.readEntry("FullScreen", true);
    m_gestures = group.readEntry("Gestures", true);
    m_homeApps = group.readEntry("HomeApps", true);

    QString layout = group.readEntry("Layout", QString());
    if (layout.isEmpty()) {
        layout = readKwickFile(QStringLiteral("layout")).trimmed();
    }
    if (layout != QLatin1String("windows") && layout != QLatin1String("linux")) {
        layout = QStringLiteral("macos");
    }
    m_layout = layout;

    const int size = std::clamp(config->group(QStringLiteral("Round-Corners")).readEntry("Size", m_layout == QLatin1String("macos") ? 10 : 8), 0, 40);
    int radius = m_layout == QLatin1String("macos") ? int(std::lround(std::max(size, 10) * 1.6)) : size;
    if (group.hasKey("Radius")) {
        radius = group.readEntry("Radius", radius);
    }
    m_radius = std::clamp(radius, 0, 48);

    m_lean = readKwickFile(QStringLiteral("performance")).contains(QLatin1String("efficient=true"));

    KSharedConfigPtr globals = KSharedConfig::openConfig(QStringLiteral("kdeglobals"));
    globals->reparseConfiguration();
    const KConfigGroup colors = globals->group(QStringLiteral("Colors:Window"));
    const QColor window = colors.readEntry("BackgroundNormal", QColor(32, 32, 34));
    m_dark = window.lightnessF() < 0.5;

    const QString factor = globals->group(QStringLiteral("KDE")).readEntry("AnimationDurationFactor", QString()).trimmed();
    bool numeric = false;
    const double animFactor = factor.toDouble(&numeric);
    m_reduceMotion = readKwickFile(QStringLiteral("a11y")).contains(QLatin1String("motion=reduced")) || (numeric && animFactor <= 0.0);

    if (m_reduceMotion) {
        m_duration = 1;
    } else if (group.hasKey("Duration")) {
        m_duration = int(std::max(1.0, animationTime(std::chrono::milliseconds(group.readEntry("Duration", 220)))));
    } else if (m_lean) {
        const double scaled = animationTime(std::chrono::milliseconds(280));
        m_duration = scaled <= 0.0 ? 1 : int(std::clamp(scaled, 145.0, 170.0));
    } else {
        const double scaled = animationTime(std::chrono::milliseconds(235));
        m_duration = scaled <= 0.0 ? 1 : int(std::clamp(scaled, 165.0, 235.0));
    }
    setTransitionDuration(m_duration);

    if (m_dark != oldDark || m_lean != oldLean) {
        m_topTexture.reset();
        m_topTexScale = 0.0;
    }

    Q_EMIT configChanged();
    updateTablet();
    if ((m_tablet || wasTablet) && (m_tablet != wasTablet || m_radius != oldRadius || m_fullScreen != oldFullScreen)) {
        effects->addRepaintFull();
    } else if ((m_dark != oldDark || m_reduceMotion != oldReduceMotion) && m_homeBarDamage.isValid()) {
        effects->addRepaint(m_homeBarDamage);
    }
}

int TabletEffect::requestedEffectChainPosition() const
{
    return 70;
}

bool TabletEffect::isActive() const
{
    if (QuickSceneEffect::isActive()) {
        return true;
    }
    return m_needsPaint && !effects->isScreenLocked();
}

void TabletEffect::updateNeedsPaint()
{
    bool need = false;
    if (m_tablet) {
        if (m_homeBarWindow || m_topTracking) {
            need = true;
        } else if (m_fullScreen) {
            for (auto it = m_saved.constBegin(); it != m_saved.constEnd(); ++it) {
                Window *w = it.key();
                if (!w || w->isDeleted()) {
                    continue;
                }
                if (it->pending || (m_radius > 0 && w->maximizeMode() == MaximizeFull && !w->isFullScreen() && !w->isMinimized())) {
                    need = true;
                    break;
                }
            }
        }
    }
    m_needsPaint = need;
}

void TabletEffect::updateTablet()
{
    TabletModeManager *manager = kwinApp()->tabletModeManager();
    setTablet(manager && manager->effectiveTabletMode());
}

void TabletEffect::setTablet(bool on)
{
    const bool fill = on && m_fullScreen;
    const bool wasFilling = m_tablet && m_fullScreen && !m_saved.isEmpty();
    m_tablet = on;
    if (fill) {
        const QList<Window *> windows = workspace()->windows();
        for (Window *window : windows) {
            manage(window, false);
        }
    } else if (wasFilling || !m_saved.isEmpty()) {
        const QList<Window *> managed = m_saved.keys();
        for (Window *window : managed) {
            unmanage(window);
        }
    }
    updateBorders();
    if (!on) {
        resetGestureState();
        if (isRunning()) {
            setTarget(-1);
            setPhase(QStringLiteral("idle"));
            setRunning(false);
        }
    }
    if (on) {
        preload();
    }
    updateHomeBar();
}

void TabletEffect::updateBorders()
{
    const bool want = m_tablet && m_gestures;
    if (want == m_bordersOn) {
        return;
    }
    m_bordersOn = want;
    if (want) {
        effects->registerRealtimeTouchBorder(ElectricBottom, m_bottomAction.get(), [this](ElectricBorder, const QPointF &delta, Output *) {
            if (m_source == Source::None) {
                begin(Source::Edge);
            }
            if (m_source == Source::Edge) {
                track(delta);
            }
        });
        effects->registerRealtimeTouchBorder(ElectricTop, m_topAction.get(), [this](ElectricBorder, const QPointF &delta, Output *output) {
            if (effects->isScreenLocked()) {
                return;
            }
            if (!m_topTracking) {
                m_topTracking = true;
                m_topStart = input()->touch()->position() - delta;
                m_topOutput = output;
                updateNeedsPaint();
            }
            m_topDelta = delta;
            Output *target = output ? output : (m_topOutput ? m_topOutput.data() : effects->activeScreen());
            const QRect nextDamage = topPreviewDamageRect(target);
            if (m_topDamage.isValid()) {
                effects->addRepaint(m_topDamage);
            }
            if (nextDamage.isValid()) {
                effects->addRepaint(nextDamage);
            }
            m_topDamage = nextDamage;
        });
        m_padAction = std::make_unique<QAction>();
        connect(m_padAction.get(), &QAction::triggered, this, &TabletEffect::release);
        effects->registerTouchpadSwipeShortcut(SwipeDirection::Up, 3, m_padAction.get(), [this](qreal progress) {
            if (progress <= 0.0 && m_source == Source::None) {
                return;
            }
            if (m_source == Source::None) {
                begin(Source::Touchpad);
            }
            if (m_source == Source::Touchpad) {
                Output *output = effects->activeScreen();
                const qreal height = output ? output->geometry().height() : 900.0;
                track(QPointF(0.0, -progress * height * 0.5));
            }
        });
    } else {
        effects->unregisterTouchBorder(ElectricBottom, m_bottomAction.get());
        effects->unregisterTouchBorder(ElectricTop, m_topAction.get());
        m_padAction.reset();
        resetGestureState();
        clearTopTracking();
        resetMultiTouch();
    }
}

bool TabletEffect::fillable(Window *window) const
{
    if (isShellOrHome(window) || !window->isClient() || !window->isNormalWindow()) {
        return false;
    }
    if (window->skipTaskbar() || window->skipSwitcher() || window->keepAbove() || window->keepBelow() || !window->isPlaceable() || !window->isMaximizable() || !window->isResizable()) {
        return false;
    }
    const QRectF area = workspace()->clientArea(MaximizeArea, window);
    const QSizeF most = window->maxSize();
    if (most.width() < area.width() - 1.0 && most.height() < area.height() - 1.0) {
        return false;
    }
    return true;
}

bool TabletEffect::switchable(Window *window) const
{
    return !isShellOrHome(window) && window->isClient() && window->isNormalWindow()
        && !window->skipSwitcher() && !window->skipTaskbar() && window->isOnCurrentDesktop() && window->isOnCurrentActivity();
}

bool TabletEffect::hasSwitchable() const
{
    const QList<Window *> stack = workspace()->stackingOrder();
    for (Window *window : stack) {
        if (switchable(window)) {
            return true;
        }
    }
    return false;
}

void TabletEffect::manage(Window *window, bool fresh)
{
    if (m_saved.contains(window) || !fillable(window)) {
        return;
    }
    Saved saved;
    saved.noBorder = window->noBorder();
    saved.mode = window->requestedMaximizeMode();
    saved.restore = saved.mode == MaximizeRestore ? window->frameGeometry() : window->geometryRestore();
    const QPointer<Window> guard(window);
    saved.connections << connect(window, &Window::maximizedChanged, this, [this, guard]() {
        updateNeedsPaint();
        QTimer::singleShot(0, this, [this, guard]() {
            if (guard) {
                enforce(guard);
            }
        });
    });
    saved.connections << connect(window, &Window::interactiveMoveResizeFinished, this, [this, guard]() {
        if (guard) {
            enforce(guard);
        }
    });
    saved.connections << connect(window, &Window::frameGeometryChanged, this, [this, guard]() {
        if (!guard) {
            return;
        }
        auto it = m_saved.find(guard.data());
        if (it == m_saved.end() || !it->pending) {
            if (guard == m_homeBarWindow) {
                updateHomeBar();
            }
            return;
        }
        const QRectF area = workspace()->clientArea(MaximizeArea, guard.data());
        const QRectF frame = guard->frameGeometry();
        if (std::abs(frame.width() - area.width()) < 2.0 && std::abs(frame.height() - area.height()) < 2.0) {
            reveal(guard);
        }
    });
    saved.connections << connect(window, &Window::minimizedChanged, this, &TabletEffect::updateHomeBar);
    saved.connections << connect(window, &Window::fullScreenChanged, this, &TabletEffect::updateHomeBar);
    if (fresh) {
        const QRectF area = workspace()->clientArea(MaximizeArea, window);
        const QRectF frame = window->frameGeometry();
        saved.pending = std::abs(frame.width() - area.width()) >= 2.0 || std::abs(frame.height() - area.height()) >= 2.0;
    }
    const bool pending = saved.pending;
    m_saved.insert(window, saved);
    if (pending) {
        QTimer::singleShot(450, this, [this, guard]() {
            if (guard) {
                reveal(guard);
            }
        });
    }
    if (window->userCanSetNoBorder() && !window->noBorder()) {
        window->setNoBorder(true);
    }
    if (window->requestedMaximizeMode() != MaximizeFull) {
        window->maximize(MaximizeFull);
    }
    updateNeedsPaint();
}

void TabletEffect::unmanage(Window *window)
{
    auto it = m_saved.find(window);
    if (it == m_saved.end()) {
        return;
    }
    const Saved saved = it.value();
    m_saved.erase(it);
    updateNeedsPaint();
    for (const QMetaObject::Connection &connection : saved.connections) {
        disconnect(connection);
    }
    if (window->isDeleted()) {
        return;
    }
    if (saved.pending) {
        effects->addRepaint(window->frameGeometry().adjusted(-64, -64, 64, 64));
    }
    if (window->userCanSetNoBorder() && window->noBorder() != saved.noBorder) {
        window->setNoBorder(saved.noBorder);
    }
    if (window->isFullScreen()) {
        return;
    }
    if (saved.mode == MaximizeRestore && saved.restore.isValid()) {
        window->maximize(MaximizeRestore, saved.restore);
    } else if (window->requestedMaximizeMode() != MaximizeMode(saved.mode)) {
        window->maximize(MaximizeMode(saved.mode));
    }
}

void TabletEffect::enforce(Window *window)
{
    if (!m_tablet || !m_fullScreen || !m_saved.contains(window) || window->isDeleted()) {
        return;
    }
    if (window->isFullScreen() || window->isInteractiveMove() || window->isInteractiveResize()) {
        return;
    }
    if (window->userCanSetNoBorder() && !window->noBorder()) {
        window->setNoBorder(true);
    }
    if (window->requestedMaximizeMode() != MaximizeFull && window->isMaximizable()) {
        window->maximize(MaximizeFull);
    }
    updateHomeBar();
}

void TabletEffect::reveal(Window *window)
{
    auto it = m_saved.find(window);
    if (it == m_saved.end() || !it->pending) {
        return;
    }
    it->pending = false;
    effects->addRepaint(window->frameGeometry().adjusted(-64, -64, 64, 64));
    updateHomeBar();
}

void TabletEffect::windowAdded(Window *window)
{
    if (!isShellOrHome(window) && window->isClient() && window->isNormalWindow() && !window->skipSwitcher() && !window->skipTaskbar()) {
        const QPointer<Window> guard(window);
        if (!m_order.contains(guard)) {
            m_order.prepend(guard);
        }
    }
    if (m_tablet && m_fullScreen) {
        manage(window, true);
    }
    if (isRunning() && (window->isDialog() || window->isTransient()) && window->isClient()) {
        Window *parent = window->transientFor();
        if (parent && parent->isMinimized()) {
            parent->setMinimized(false);
        }
        resetGestureState();
        resetMultiTouch();
        setPhase(QStringLiteral("idle"));
        setTarget(-1);
        setRunning(false);
        workspace()->activateWindow(window, true);
    }
    if (isRunning()) {
        rebuildOrder();
    }
    updateHomeBar();
}

void TabletEffect::windowRemoved(Window *window)
{
    bool removedManaged = false;
    auto it = m_saved.find(window);
    if (it != m_saved.end()) {
        for (const QMetaObject::Connection &connection : std::as_const(it->connections)) {
            disconnect(connection);
        }
        m_saved.erase(it);
        removedManaged = true;
    }
    m_order.removeAll(QPointer<Window>(window));
    m_order.removeAll(QPointer<Window>());
    if (m_homeBarWindow == window) {
        updateHomeBar();
    } else if (removedManaged) {
        updateNeedsPaint();
    }
    if (isRunning()) {
        rebuildOrder();
        if (m_phase == QLatin1String("switcher") && m_visible == 0) {
            home();
        }
    }
}

void TabletEffect::windowActivated(Window *window)
{
    if (window && !isShellOrHome(window) && window->isClient() && window->isNormalWindow() && !window->skipSwitcher() && !window->skipTaskbar() && !isRunning()) {
        const QPointer<Window> guard(window);
        const int at = m_order.indexOf(guard);
        if (!m_session.isActive()) {
            if (at > 0) {
                m_order.move(at, 0);
            } else if (at < 0) {
                m_order.prepend(guard);
            }
        } else if (at < 0) {
            m_order.prepend(guard);
        }
    }
    updateHomeBar();
}

void TabletEffect::rebuildOrder()
{
    QList<QPointer<Window>> order;
    for (const QPointer<Window> &window : std::as_const(m_order)) {
        if (switchable(window) && !order.contains(window)) {
            order.append(window);
        }
    }
    const QList<Window *> stack = workspace()->stackingOrder();
    for (auto it = stack.crbegin(); it != stack.crend(); ++it) {
        const QPointer<Window> guard(*it);
        if (switchable(*it) && !order.contains(guard)) {
            order.append(guard);
        }
    }
    QList<QPointer<Window>> rest;
    for (const QPointer<Window> &window : std::as_const(m_order)) {
        if (window && !order.contains(window)) {
            rest.append(window);
        }
    }
    m_order = order;
    m_visible = order.size();
    m_order.append(rest);
    Q_EMIT windowsChanged();
}

void TabletEffect::commitOrder()
{
    Window *window = activeApp();
    if (!window) {
        return;
    }
    const int at = m_order.indexOf(QPointer<Window>(window));
    if (at > 0) {
        m_order.move(at, 0);
    }
}

Window *TabletEffect::activeApp() const
{
    Window *window = workspace()->activeWindow();
    while (window && window->transientFor()) {
        window = window->transientFor();
    }
    if (!switchable(window) || window->isMinimized()) {
        return nullptr;
    }
    return window;
}

QVariantList TabletEffect::windows() const
{
    QVariantList list;
    for (int i = 0; i < std::min<int>(m_visible, m_order.size()); ++i) {
        if (Window *window = m_order.at(i).data()) {
            list.append(QVariant::fromValue(window));
        }
    }
    return list;
}

int TabletEffect::cursor() const
{
    return m_cursor;
}

int TabletEffect::target() const
{
    return m_target;
}

QString TabletEffect::phase() const
{
    return m_phase;
}

qreal TabletEffect::dragX() const
{
    return m_drag.x();
}

qreal TabletEffect::dragY() const
{
    return m_drag.y();
}

qreal TabletEffect::velocityX() const
{
    return m_velocity.x();
}

qreal TabletEffect::velocityY() const
{
    return m_velocity.y();
}

bool TabletEffect::touching() const
{
    return m_touching;
}

bool TabletEffect::lean() const
{
    return m_lean;
}

bool TabletEffect::dark() const
{
    return m_dark;
}

bool TabletEffect::reduceMotion() const
{
    return m_reduceMotion;
}

int TabletEffect::radius() const
{
    return m_radius;
}

QString TabletEffect::layout() const
{
    return m_layout;
}

int TabletEffect::duration() const
{
    return m_duration;
}

int TabletEffect::transitionDuration() const
{
    return m_transitionDuration;
}

void TabletEffect::setTransitionDuration(int ms)
{
    const int clamped = m_reduceMotion ? 1 : std::max(1, ms);
    if (m_transitionDuration != clamped) {
        m_transitionDuration = clamped;
        Q_EMIT transitionDurationChanged();
    }
}

qreal TabletEffect::effectiveSlideX(qreal rawX, qreal screenW) const
{
    const bool overscroll = m_cursor < 0
        ? (m_visible <= 0 || (m_homeSlideSign > 0 && rawX < 0.0) || (m_homeSlideSign < 0 && rawX > 0.0))
        : ((m_cursor == 0 && rawX < 0.0) || (m_cursor >= m_visible - 1 && rawX > 0.0));
    if (!overscroll) {
        return rawX;
    }
    return rawX * 0.22 / (1.0 + std::abs(rawX) / std::max<qreal>(1.0, screenW));
}

int TabletEffect::computeTransitionDuration(qreal remainingDist, qreal velocityToward, int minMs, int maxMs) const
{
    if (m_reduceMotion) {
        return 1;
    }
    const int hi = std::max(1, maxMs);
    const int lo = std::clamp(minMs, 1, hi);
    const qreal dist = std::max<qreal>(0.0, remainingDist);
    if (velocityToward > 280.0 && dist > 1.0) {
        const qreal kinematic = (dist / velocityToward) * 1000.0 * 1.35;
        return int(std::round(std::clamp(kinematic, qreal(lo), qreal(hi))));
    }
    const qreal base = qreal(lo) + qreal(hi - lo) * std::clamp(dist / 320.0, 0.25, 1.0);
    return int(std::round(std::clamp(base, qreal(lo), qreal(hi))));
}

void TabletEffect::setPhase(const QString &phase)
{
    if (m_phase != phase) {
        m_phase = phase;
        Q_EMIT phaseChanged();
    }
}

void TabletEffect::setTarget(int index)
{
    if (m_target != index) {
        m_target = index;
        Q_EMIT targetChanged();
    }
}

void TabletEffect::setTouching(bool touching)
{
    if (m_touching != touching) {
        m_touching = touching;
        Q_EMIT touchingChanged();
    }
}

void TabletEffect::preload()
{
    if (delegate() || isRunning()) {
        return;
    }
    auto component = new QQmlComponent(effects->qmlEngine(), source(), QQmlComponent::PreferSynchronous, this);
    if (component->isError()) {
        qWarning() << "kwick_tablet:" << component->errors();
        delete component;
        return;
    }
    if (component->isReady()) {
        setDelegate(component);
    } else {
        connect(component, &QQmlComponent::statusChanged, this, [this, component](QQmlComponent::Status status) {
            if (status == QQmlComponent::Ready && !delegate() && !isRunning()) {
                setDelegate(component);
            } else if (status == QQmlComponent::Error) {
                qWarning() << "kwick_tablet:" << component->errors();
            }
        });
    }
}

void TabletEffect::startScene()
{
    if (isRunning()) {
        return;
    }
    setRunning(true);
    if (!isRunning()) {
        m_source = Source::None;
        setTouching(false);
        setPhase(QStringLiteral("idle"));
    }
    updateHomeBar();
}

void TabletEffect::begin(Source source)
{
    if (effects->isScreenLocked() || !m_tablet) {
        return;
    }
    if (!isRunning() && effects->hasActiveFullScreenEffect()) {
        return;
    }
    const bool running = isRunning();
    const bool interruptingSettle = running
        && (m_phase == QLatin1String("settle") || m_phase == QLatin1String("back") || m_phase == QLatin1String("open"));
    if (running && m_phase != QLatin1String("switcher") && !interruptingSettle) {
        return;
    }
    clearTopTracking();
    m_source = source;
    m_fromScene = running && !interruptingSettle;
    m_drag = QPointF();
    m_lastDrag = QPointF();
    m_velocity = QPointF();
    m_holdAnchor = QPointF();
    m_lastTime = m_clock.elapsed();
    m_samples.clear();
    m_samples.append({QPointF(), m_lastTime});
    m_axis.clear();
    m_homeSlideSign = 1;
    if (source != Source::Multi) {
        resetMultiTouch();
    }
    if (source == Source::Edge || source == Source::Zone) {
        if (m_homeBarPainted.isValid()) {
            m_trackBar = m_homeBarPainted;
        } else {
            Output *output = effects->activeScreen();
            m_trackBar = output ? homeBarRect(output, output->geometry().bottom()) : QRectF();
        }
    } else {
        m_trackBar = QRectF();
    }
    setTouching(true);
    if (interruptingSettle) {
        if (m_target >= 0 && m_target < m_visible) {
            m_cursor = m_target;
            Q_EMIT cursorChanged();
        }
        setTarget(-1);
        setPhase(QStringLiteral("drag"));
        Q_EMIT dragChanged();
    } else if (!m_fromScene) {
        rebuildOrder();
        Window *app = activeApp();
        m_cursor = app ? m_order.indexOf(QPointer<Window>(app)) : -1;
        if (m_cursor >= m_visible) {
            m_cursor = -1;
        }
        Q_EMIT cursorChanged();
        setTarget(-1);
        setPhase(QStringLiteral("drag"));
        Q_EMIT dragChanged();
        startScene();
    }
    m_hold.start();
}

void TabletEffect::seedDrag(const QPointF &delta)
{
    m_lastTime = m_clock.elapsed();
    m_drag = delta;
    m_lastDrag = delta;
    m_holdAnchor = delta;
    m_velocity = QPointF();
    m_samples.clear();
    m_samples.append({delta, m_lastTime});
    Q_EMIT dragChanged();
}

void TabletEffect::track(const QPointF &delta)
{
    const qint64 now = m_clock.elapsed();
    m_samples.append({delta, now});
    while (m_samples.size() > 2 && now - m_samples.first().time > 85) {
        m_samples.removeFirst();
    }
    const qint64 span = now - m_samples.first().time;
    if (span >= 8) {
        m_velocity = (delta - m_samples.first().pos) * 1000.0 / qreal(span);
    } else {
        const qreal dt = std::max<qint64>(1, now - m_lastTime);
        const QPointF instant = (delta - m_lastDrag) * 1000.0 / dt;
        m_velocity = dt > 80 ? instant : m_velocity * 0.45 + instant * 0.55;
    }
    m_lastDrag = delta;
    m_lastTime = now;
    m_drag = delta;
    const bool edgeOrZone = m_source == Source::Edge || m_source == Source::Zone;
    const bool canSlide = edgeOrZone && (m_cursor >= 0 || m_visible > 0);
    if (!m_fromScene && m_axis.isEmpty() && std::hypot(delta.x(), delta.y()) > 14.0) {
        const bool sideways = canSlide && std::abs(delta.x()) > std::abs(delta.y()) * 1.15;
        m_axis = sideways ? QStringLiteral("x") : QStringLiteral("y");
        if (sideways && m_phase == QLatin1String("drag")) {
            m_hold.stop();
            if (m_cursor < 0) {
                m_homeSlideSign = delta.x() < 0.0 ? -1 : 1;
            }
            setPhase(QStringLiteral("slide"));
        }
    } else if (!m_fromScene && canSlide && m_phase == QLatin1String("drag")
               && delta.y() <= -12.0 && delta.y() >= -140.0
               && std::abs(delta.x()) > std::abs(delta.y()) * 1.05
               && std::abs(delta.x()) > 36.0) {
        m_axis = QStringLiteral("x");
        m_hold.stop();
        if (m_cursor < 0) {
            m_homeSlideSign = delta.x() < 0.0 ? -1 : 1;
        }
        setPhase(QStringLiteral("slide"));
    }
    const qreal moved = std::hypot(m_drag.x() - m_holdAnchor.x(), m_drag.y() - m_holdAnchor.y());
    const qreal speed = std::hypot(m_velocity.x(), m_velocity.y());
    if (moved > 18.0 && speed > 120.0) {
        m_holdAnchor = m_drag;
        if (m_phase == QLatin1String("drag")) {
            m_hold.start();
        }
    }
    Q_EMIT dragChanged();
}

void TabletEffect::held()
{
    if (m_source == Source::None || m_fromScene || m_phase != QLatin1String("drag")) {
        return;
    }
    Output *output = effects->activeScreen();
    const qreal height = output ? output->geometry().height() : 800.0;
    const qreal holdLift = std::clamp(height * 0.06, 44.0, 72.0);
    if (-m_drag.y() > holdLift && m_visible > 0) {
        setTransitionDuration(m_lean ? std::min(m_duration, 160) : std::min(m_duration, 205));
        setPhase(QStringLiteral("switcher"));
    }
}

void TabletEffect::release()
{
    const Source source = m_source;
    if (source == Source::None || (source == Source::Touchpad && sender() != m_padAction.get()) || (source == Source::Edge && sender() != m_bottomAction.get())
        || (source == Source::Zone && sender()) || (source == Source::Multi && sender())) {
        return;
    }
    const MultiMode multiMode = m_multiMode;
    const qreal pinchRatio = m_multiLastRatio;
    m_multiMode = MultiMode::None;
    m_multiLastRatio = 1.0;
    m_hold.stop();
    m_source = Source::None;
    m_zoneId = -1;
    m_trackBar = QRectF();
    setTouching(false);
    const qint64 now = m_clock.elapsed();
    if (m_lastTime && now - m_lastTime > 65) {
        m_velocity = QPointF();
        Q_EMIT dragChanged();
    } else if (m_samples.size() >= 2) {
        int recent = m_samples.size() - 1;
        while (recent > 0 && now - m_samples.at(recent - 1).time <= 75) {
            --recent;
        }
        const qint64 span = now - m_samples.at(recent).time;
        if (span >= 35 && std::hypot(m_drag.x() - m_samples.at(recent).pos.x(), m_drag.y() - m_samples.at(recent).pos.y()) < 10.0) {
            m_velocity = QPointF();
            Q_EMIT dragChanged();
        }
    }
    m_samples.clear();
    if (!isRunning()) {
        setPhase(QStringLiteral("idle"));
        return;
    }
    Output *output = effects->activeScreen();
    const QRectF screen = output ? output->geometry() : QRectF(0, 0, 1280, 800);
    const qreal up = -m_drag.y();
    const qreal vy = m_velocity.y();
    const qreal switcherDist = std::clamp(screen.height() * 0.12, 84.0, 150.0);
    const int minMs = m_lean ? 95 : 115;
    const int maxMs = m_lean ? std::min(m_duration, 165) : std::min(m_duration, 225);
    if (m_fromScene) {
        if (m_phase == QLatin1String("switcher") && (up > 48.0 || (up > 24.0 && vy < -380.0))) {
            goHome(computeTransitionDuration(screen.height() * 0.45, std::max<qreal>(0.0, -vy), minMs, maxMs));
        }
        return;
    }
    if (m_phase == QLatin1String("switcher")) {
        return;
    }
    if (m_phase == QLatin1String("slide")) {
        const qreal slideDist = std::clamp(screen.width() * 0.16, 68.0, 180.0);
        const qreal flickDist = 28.0;
        const qreal flickSpeed = 460.0;
        const qreal away = screen.width() + 48.0;
        const qreal curX = effectiveSlideX(m_drag.x(), screen.width());
        if (m_cursor < 0) {
            int next = -1;
            if (m_visible > 0) {
                const bool forward = m_homeSlideSign > 0
                    ? (m_drag.x() > slideDist || (m_drag.x() > flickDist && m_velocity.x() > flickSpeed))
                    : (m_drag.x() < -slideDist || (m_drag.x() < -flickDist && m_velocity.x() < -flickSpeed));
                if (forward) {
                    next = 0;
                }
            }
            const qreal targetX = next >= 0 ? m_homeSlideSign * away : 0.0;
            const qreal rem = std::abs(targetX - curX);
            const qreal vToward = targetX >= curX ? m_velocity.x() : -m_velocity.x();
            setTransitionDuration(computeTransitionDuration(rem, vToward, minMs, maxMs));
            setTarget(next);
            setPhase(QStringLiteral("settle"));
            if (next >= 0) {
                m_session.start();
            }
            return;
        }
        int next = m_cursor;
        if (m_drag.x() > slideDist || (m_drag.x() > flickDist && m_velocity.x() > flickSpeed)) {
            next = m_cursor + 1;
        } else if (m_drag.x() < -slideDist || (m_drag.x() < -flickDist && m_velocity.x() < -flickSpeed)) {
            next = m_cursor - 1;
        }
        next = std::clamp(next, 0, std::max(0, m_visible - 1));
        const qreal targetX = (next - m_cursor) * away;
        const qreal rem = std::abs(targetX - curX);
        const qreal vToward = targetX >= curX ? m_velocity.x() : -m_velocity.x();
        setTransitionDuration(computeTransitionDuration(rem, vToward, minMs, maxMs));
        setTarget(next);
        setPhase(QStringLiteral("settle"));
        if (next != m_cursor) {
            m_session.start();
        }
        return;
    }
    if (source == Source::Multi && multiMode == MultiMode::Pinch) {
        if (pinchRatio < 0.62) {
            goHome(m_lean ? std::min(m_duration, 155) : std::min(m_duration, 200));
            return;
        }
        setTransitionDuration(m_lean ? std::min(m_duration, 155) : std::min(m_duration, 200));
        setTarget(m_cursor);
        setPhase(QStringLiteral("back"));
        return;
    }
    if (m_cursor < 0) {
        const bool openSwitcher = (up > switcherDist || (up > 32.0 && vy < -380.0)) && m_visible > 0;
        setTransitionDuration(computeTransitionDuration(std::max<qreal>(40.0, screen.height() * 0.35 - up * 0.4), std::max<qreal>(0.0, openSwitcher ? -vy : vy), minMs, maxMs));
        setPhase(openSwitcher ? QStringLiteral("switcher") : QStringLiteral("back"));
        return;
    }
    const qreal homeFlickDist = std::clamp(screen.height() * 0.08, 56.0, 96.0);
    const qreal homeHeightRatio = source == Source::Multi ? 0.30 : 0.48;
    if ((up > homeFlickDist && vy < -420.0) || (up > screen.height() * homeHeightRatio && vy <= 40.0)) {
        const qreal lift = std::clamp(up / std::max<qreal>(1.0, screen.height() * 0.55), 0.0, 1.0);
        const qreal rem = (1.0 - lift * 0.7) * screen.height() * 0.55;
        goHome(computeTransitionDuration(rem, std::max<qreal>(0.0, -vy), minMs, maxMs));
        return;
    }
    if (up > switcherDist && vy < 240.0 && m_visible > 0) {
        const qreal rem = std::max<qreal>(40.0, screen.height() * 0.35 - up * 0.5);
        setTransitionDuration(computeTransitionDuration(rem, std::max<qreal>(0.0, -vy), m_lean ? 115 : 135, m_lean ? 165 : 215));
        setPhase(QStringLiteral("switcher"));
        return;
    }
    setTransitionDuration(computeTransitionDuration(std::max<qreal>(40.0, up), std::max<qreal>(0.0, vy), minMs, maxMs));
    setTarget(m_cursor);
    setPhase(QStringLiteral("back"));
}

qreal TabletEffect::topThreshold() const
{
    return 40.0;
}

bool TabletEffect::topIsRight(Output *output) const
{
    const QRectF screen = output ? output->geometry() : QRectF();
    return screen.isValid() && m_topStart.x() > screen.x() + screen.width() * (2.0 / 3.0);
}

QRectF TabletEffect::topPreviewRect(Output *output) const
{
    if (!output || !m_topTracking) {
        return QRectF();
    }
    const QRectF screen = output->geometry();
    if (!screen.isValid()) {
        return QRectF();
    }
    const qreal rawY = std::max<qreal>(0.0, m_topDelta.y());
    const qreal thresh = topThreshold();
    const qreal progress = std::clamp(rawY / thresh, 0.0, 1.0);
    const qreal ease = progress * (2.0 - progress);
    const qreal over = std::max<qreal>(0.0, rawY - thresh);
    const qreal extra = m_reduceMotion ? 0.0 : (26.0 * (1.0 - std::exp(-over / 56.0)));
    const bool right = topIsRight(output);
    const bool armed = rawY >= thresh;
    const qreal baseW = screen.width() < 600.0
        ? std::clamp(screen.width() * 0.56, 176.0, 224.0)
        : std::clamp(screen.width() * 0.22, 196.0, 236.0);
    const qreal scaleW = m_reduceMotion ? 1.0 : (0.90 + 0.10 * ease + (armed ? 0.03 : 0.0));
    const qreal pillW = std::round(baseW * scaleW);
    const qreal pillH = std::round((m_reduceMotion ? 42.0 : (30.0 + 14.0 * ease)) + (armed ? 2.0 : 0.0));
    const qreal margin = 16.0;
    qreal x = screen.center().x() - pillW / 2.0;
    if (right) {
        x = screen.right() - pillW - margin;
    } else if (screen.width() >= 600.0) {
        x = std::clamp(m_topStart.x() - pillW / 2.0, screen.left() + margin, screen.left() + screen.width() * (2.0 / 3.0) - pillW - 8.0);
    }
    x = std::round(std::clamp(x, screen.left() + 12.0, screen.right() - pillW - 12.0));
    const qreal y = std::round(screen.y() + 6.0 + (m_reduceMotion ? 16.0 : (progress * 22.0 + extra * 0.65)));
    return QRectF(x, y, pillW, pillH);
}

QRectF TabletEffect::topScrimRect(Output *output) const
{
    if (!output || !m_topTracking || m_lean) {
        return QRectF();
    }
    const QRectF screen = output->geometry();
    if (!screen.isValid()) {
        return QRectF();
    }
    const qreal rawY = std::max<qreal>(0.0, m_topDelta.y());
    const qreal progress = std::clamp(rawY / topThreshold(), 0.0, 1.0);
    const qreal over = std::max<qreal>(0.0, rawY - topThreshold());
    const qreal extra = m_reduceMotion ? 0.0 : (18.0 * (1.0 - std::exp(-over / 56.0)));
    const qreal h = std::round(std::min<qreal>(96.0, 32.0 + progress * 44.0 + extra));
    return QRectF(screen.x(), screen.y(), screen.width(), h);
}

QRect TabletEffect::topPreviewDamageRect(Output *output) const
{
    const QRectF pill = topPreviewRect(output);
    if (!pill.isValid()) {
        return QRect();
    }
    QRect dmg = pill.adjusted(-8, -8, 8, 8).toAlignedRect();
    const QRectF scrim = topScrimRect(output);
    if (scrim.isValid()) {
        dmg |= scrim.toAlignedRect();
    }
    return dmg;
}

void TabletEffect::clearTopTracking()
{
    const bool had = m_topTracking || m_topDamage.isValid();
    m_topTracking = false;
    m_topDelta = QPointF();
    m_topOutput = nullptr;
    if (m_topDamage.isValid()) {
        effects->addRepaint(m_topDamage);
        m_topDamage = QRect();
    }
    if (had) {
        updateNeedsPaint();
    }
}

void TabletEffect::topRelease()
{
    if (!m_topTracking) {
        return;
    }
    const qreal dy = m_topDelta.y();
    Output *output = m_topOutput ? m_topOutput.data() : effects->activeScreen();
    const bool right = topIsRight(output);
    clearTopTracking();
    if (dy < topThreshold() || effects->isScreenLocked()) {
        return;
    }
    run(right ? QStringLiteral("quicksettings") : QStringLiteral("notifications"));
}

void TabletEffect::run(const QString &action)
{
    QProcess::startDetached(QStringLiteral("kwick-touch"), {QStringLiteral("do"), action});
}

void TabletEffect::activate(Window *window)
{
    const int at = m_order.indexOf(QPointer<Window>(window));
    if (!window || at < 0 || at >= m_visible) {
        return;
    }
    m_session.stop();
    setTransitionDuration(m_lean ? std::min(m_duration, 160) : std::min(m_duration, 215));
    setTarget(at);
    setPhase(QStringLiteral("open"));
}

void TabletEffect::close(Window *window)
{
    if (window && !window->isDeleted() && window->isCloseable()) {
        window->closeWindow();
    }
}

void TabletEffect::closeAll()
{
    const QList<QPointer<Window>> order = m_order.mid(0, m_visible);
    for (const QPointer<Window> &window : order) {
        close(window);
    }
    home();
}

void TabletEffect::goHome(int durationMs)
{
    if (!isRunning()) {
        return;
    }
    m_session.stop();
    setTransitionDuration(durationMs);
    setTarget(-1);
    setPhase(QStringLiteral("home"));
}

void TabletEffect::home()
{
    goHome(m_lean ? std::min(m_duration, 155) : std::min(m_duration, 210));
}

void TabletEffect::dismiss()
{
    if (!isRunning()) {
        return;
    }
    if (m_cursor >= 0 && m_cursor < m_visible) {
        setTransitionDuration(m_lean ? std::min(m_duration, 155) : std::min(m_duration, 205));
        setTarget(m_cursor);
        setPhase(QStringLiteral("open"));
    } else {
        home();
    }
}

void TabletEffect::finish()
{
    QMetaObject::invokeMethod(this, &TabletEffect::complete, Qt::QueuedConnection);
}

void TabletEffect::complete()
{
    if (!isRunning() || m_touching || m_phase == QLatin1String("idle") || m_phase == QLatin1String("switcher") || m_phase == QLatin1String("drag") || m_phase == QLatin1String("slide")) {
        return;
    }
    const QString phase = m_phase;
    Window *chosen = m_target >= 0 && m_target < m_order.size() ? m_order.at(m_target).data() : nullptr;
    if (phase == QLatin1String("home")) {
        const QList<QPointer<Window>> order = m_order.mid(0, m_visible);
        for (const QPointer<Window> &window : order) {
            if (window && !window->isDeleted() && !window->isMinimized() && window->isMinimizable()) {
                window->setMinimized(true);
            }
        }
    } else if (chosen && !chosen->isDeleted()) {
        if (chosen->isMinimized()) {
            chosen->setMinimized(false);
        }
        workspace()->activateWindow(chosen, true);
        if (!m_session.isActive()) {
            const int at = m_order.indexOf(QPointer<Window>(chosen));
            if (at > 0) {
                m_order.move(at, 0);
            }
        }
    }
    resetGestureState();
    setTarget(-1);
    setPhase(QStringLiteral("idle"));
    setRunning(false);
    if (phase == QLatin1String("home") && m_homeApps) {
        run(QStringLiteral("home"));
    }
    updateHomeBar();
}

QString TabletEffect::appName(Window *window)
{
    if (!window) {
        return QString();
    }
    QString id = window->desktopFileName();
    if (id.isEmpty()) {
        id = window->resourceClass();
    }
    if (!id.isEmpty()) {
        auto cached = m_names.constFind(id);
        if (cached != m_names.constEnd()) {
            return cached.value();
        }
        QString file = id.endsWith(QLatin1String(".desktop")) ? id : id + QStringLiteral(".desktop");
        QString path = QStandardPaths::locate(QStandardPaths::ApplicationsLocation, file);
        if (path.isEmpty()) {
            path = QStandardPaths::locate(QStandardPaths::ApplicationsLocation, file.toLower());
        }
        QString name;
        if (!path.isEmpty()) {
            const KDesktopFile desktop(path);
            name = desktop.readName();
        }
        if (name.isEmpty()) {
            name = window->caption().section(QStringLiteral(" — "), -1).section(QStringLiteral(" - "), -1).trimmed();
        }
        if (name.isEmpty()) {
            name = id.section(QLatin1Char('.'), -1);
            if (!name.isEmpty()) {
                name[0] = name[0].toUpper();
            }
        }
        m_names.insert(id, name);
        return name;
    }
    return window->caption();
}

QRectF TabletEffect::homeBarRect(Output *output, qreal bottom) const
{
    if (!output) {
        return QRectF();
    }
    const QRectF screen = output->geometry();
    const qreal ratio = screen.width() < 600.0 ? 0.34 : 0.13;
    const qreal width = std::round(std::clamp(screen.width() * ratio, 100.0, 156.0));
    const qreal height = 5.0;
    return QRectF(std::round(screen.center().x() - width / 2.0), std::round(bottom - 8.0 - height), width, height);
}

QRectF TabletEffect::homeBarRect(Window *window) const
{
    Output *output = window ? window->output() : nullptr;
    if (!output) {
        return QRectF();
    }
    const QRectF screen = output->geometry();
    const QRectF frame = window->frameGeometry();
    const qreal bottom = frame.bottom() < screen.bottom() - 24.0 ? frame.bottom() : screen.bottom();
    return homeBarRect(output, bottom);
}

QRect TabletEffect::homeBarRepaintRect(const QRectF &bar, bool tracking) const
{
    if (!bar.isValid()) {
        return QRect();
    }
    if (tracking) {
        return bar.adjusted(-56, -16, 56, 12).toAlignedRect();
    }
    return bar.adjusted(-6, -6, 6, 6).toAlignedRect();
}

QRectF TabletEffect::homeBarZone() const
{
    return m_homeBarZoneCached;
}

bool TabletEffect::homeBarTracking() const
{
    return m_tablet && m_gestures && m_touching
        && (m_source == Source::Edge || m_source == Source::Zone)
        && (m_phase == QLatin1String("drag") || m_phase == QLatin1String("slide"))
        && !effects->isScreenLocked();
}

void TabletEffect::resetGestureState()
{
    m_hold.stop();
    m_source = Source::None;
    m_fromScene = false;
    m_zoneId = -1;
    m_trackBar = QRectF();
    m_samples.clear();
    m_axis.clear();
    setTouching(false);
}

void TabletEffect::resetMultiTouch()
{
    m_touchStart.clear();
    m_touchCurrent.clear();
    m_multiMode = MultiMode::None;
    m_multiPrimed = false;
    m_multiDrain = false;
    m_multiStartCentroid = QPointF();
    m_multiStartSpread = 0.0;
    m_multiLastRatio = 1.0;
}

QPointF TabletEffect::touchCentroid(const QHash<qint32, QPointF> &points)
{
    if (points.isEmpty()) {
        return QPointF();
    }
    QPointF sum;
    for (auto it = points.cbegin(); it != points.cend(); ++it) {
        sum += it.value();
    }
    return sum / qreal(points.size());
}

qreal TabletEffect::touchSpread(const QHash<qint32, QPointF> &points, const QPointF &centroid)
{
    if (points.isEmpty()) {
        return 0.0;
    }
    qreal total = 0.0;
    for (auto it = points.cbegin(); it != points.cend(); ++it) {
        const QPointF d = it.value() - centroid;
        total += std::hypot(d.x(), d.y());
    }
    return total / qreal(points.size());
}

QPointF TabletEffect::pinchDrag(const QPointF &centroid, qreal ratio) const
{
    Output *output = effects->activeScreen();
    const qreal height = output ? output->geometry().height() : 800.0;
    const qreal progress = std::clamp((0.88 - ratio) / 0.50, 0.0, 1.0);
    const qreal dx = (centroid.x() - m_multiStartCentroid.x()) * 0.25;
    return QPointF(dx, -progress * height * 0.55);
}

bool TabletEffect::touchDown(qint32 id, const QPointF &pos, std::chrono::microseconds time)
{
    if (m_source == Source::Multi) {
        const QPointF oldCentroid = touchCentroid(m_touchCurrent);
        const qreal oldSpread = touchSpread(m_touchCurrent, oldCentroid);
        m_touchStart.insert(id, pos);
        m_touchCurrent.insert(id, pos);
        const QPointF newCentroid = touchCentroid(m_touchCurrent);
        const qreal newSpread = touchSpread(m_touchCurrent, newCentroid);
        m_multiStartCentroid += newCentroid - oldCentroid;
        if (oldSpread > 1.0 && newSpread > 1.0) {
            m_multiStartSpread *= newSpread / oldSpread;
        }
        return true;
    }
    if (m_multiDrain && m_touchCurrent.isEmpty()) {
        m_multiDrain = false;
    }
    if (isRunning() && m_source != Source::Zone) {
        return QuickSceneEffect::touchDown(id, pos, time);
    }
    if (m_source != Source::None || !m_bordersOn) {
        return false;
    }
    if (m_touchCurrent.isEmpty() && homeBarZone().contains(pos)) {
        m_zoneId = id;
        m_zoneStart = pos;
        begin(Source::Zone);
        if (m_source != Source::Zone) {
            m_zoneId = -1;
            return false;
        }
        return true;
    }
    if (!effects->isScreenLocked() && !effects->hasActiveFullScreenEffect()) {
        m_touchStart.insert(id, pos);
        m_touchCurrent.insert(id, pos);
        if (m_touchCurrent.size() >= 4) {
            m_multiStartCentroid = touchCentroid(m_touchCurrent);
            m_multiStartSpread = touchSpread(m_touchCurrent, m_multiStartCentroid);
            m_multiLastRatio = 1.0;
            m_multiPrimed = true;
        }
    }
    return false;
}

bool TabletEffect::touchMotion(qint32 id, const QPointF &pos, std::chrono::microseconds time)
{
    if (m_source == Source::Zone && id == m_zoneId) {
        track(pos - m_zoneStart);
        return true;
    }
    if (m_source == Source::Multi) {
        m_touchCurrent.insert(id, pos);
        const QPointF centroid = touchCentroid(m_touchCurrent);
        if (m_multiMode == MultiMode::Pinch) {
            const qreal spread = touchSpread(m_touchCurrent, centroid);
            const qreal ratio = m_multiStartSpread > 1.0 ? (spread / m_multiStartSpread) : 1.0;
            m_multiLastRatio = ratio;
            track(pinchDrag(centroid, ratio));
        } else {
            track(centroid - m_multiStartCentroid);
        }
        return true;
    }
    if (m_multiDrain && m_touchCurrent.contains(id)) {
        m_touchCurrent.insert(id, pos);
        return true;
    }
    if (isRunning()) {
        return QuickSceneEffect::touchMotion(id, pos, time);
    }
    if (m_source == Source::None && m_bordersOn && m_touchCurrent.contains(id)) {
        m_touchCurrent.insert(id, pos);
        if (m_multiPrimed && m_touchCurrent.size() >= 4 && !effects->isScreenLocked() && !effects->hasActiveFullScreenEffect()) {
            const QPointF centroid = touchCentroid(m_touchCurrent);
            const qreal spread = touchSpread(m_touchCurrent, centroid);
            const QPointF delta = centroid - m_multiStartCentroid;
            if (m_multiStartSpread > 60.0 && spread < 0.68 * m_multiStartSpread && activeApp()) {
                m_multiMode = MultiMode::Pinch;
                m_multiLastRatio = spread / m_multiStartSpread;
                begin(Source::Multi);
                if (m_source == Source::Multi) {
                    m_axis = QStringLiteral("y");
                    seedDrag(pinchDrag(centroid, m_multiLastRatio));
                    return true;
                }
                m_multiMode = MultiMode::None;
                m_multiLastRatio = 1.0;
            } else if (delta.y() < -36.0 && std::abs(delta.y()) > std::abs(delta.x()) * 1.15 && hasSwitchable()) {
                m_multiMode = MultiMode::SwipeUp;
                begin(Source::Multi);
                if (m_source == Source::Multi) {
                    m_axis = QStringLiteral("y");
                    seedDrag(delta);
                    return true;
                }
                m_multiMode = MultiMode::None;
            } else if (std::abs(delta.x()) > 36.0 && std::abs(delta.x()) > std::abs(delta.y()) * 1.15 && hasSwitchable()) {
                m_multiMode = MultiMode::SwipeHorizontal;
                begin(Source::Multi);
                if (m_source == Source::Multi) {
                    m_axis = QStringLiteral("x");
                    m_hold.stop();
                    if (m_cursor < 0) {
                        m_homeSlideSign = delta.x() < 0.0 ? -1 : 1;
                    }
                    seedDrag(delta);
                    setPhase(QStringLiteral("slide"));
                    return true;
                }
                m_multiMode = MultiMode::None;
            }
        }
    }
    return false;
}

bool TabletEffect::touchUp(qint32 id, std::chrono::microseconds time)
{
    if (m_source == Source::Zone && id == m_zoneId) {
        release();
        return true;
    }
    if (m_source == Source::Multi) {
        const QPointF oldCentroid = touchCentroid(m_touchCurrent);
        const qreal oldSpread = touchSpread(m_touchCurrent, oldCentroid);
        m_touchCurrent.remove(id);
        m_touchStart.remove(id);
        if (m_touchCurrent.size() < 4) {
            m_multiPrimed = false;
            m_multiDrain = !m_touchCurrent.isEmpty();
            release();
        } else {
            const QPointF newCentroid = touchCentroid(m_touchCurrent);
            const qreal newSpread = touchSpread(m_touchCurrent, newCentroid);
            m_multiStartCentroid += newCentroid - oldCentroid;
            if (oldSpread > 1.0 && newSpread > 1.0) {
                m_multiStartSpread *= newSpread / oldSpread;
            }
        }
        return true;
    }
    if (m_multiDrain && m_touchCurrent.remove(id) > 0) {
        m_touchStart.remove(id);
        if (m_touchCurrent.isEmpty()) {
            m_multiDrain = false;
            m_multiPrimed = false;
            m_multiMode = MultiMode::None;
        }
        return true;
    }
    if (m_touchCurrent.remove(id) > 0) {
        m_touchStart.remove(id);
        if (m_touchCurrent.size() < 4) {
            m_multiPrimed = false;
        }
        if (m_touchCurrent.isEmpty()) {
            m_multiMode = MultiMode::None;
            m_multiDrain = false;
        }
    }
    if (isRunning()) {
        return QuickSceneEffect::touchUp(id, time);
    }
    return false;
}

void TabletEffect::touchCancel()
{
    clearTopTracking();
    if (m_source == Source::Multi) {
        resetMultiTouch();
        m_drag = QPointF();
        release();
        return;
    }
    resetMultiTouch();
    if (m_source == Source::Zone) {
        m_drag = QPointF();
        release();
        return;
    }
    QuickSceneEffect::touchCancel();
}

void TabletEffect::updateHomeBar()
{
    Window *window = nullptr;
    if (m_tablet && m_gestures && !isRunning() && !effects->isScreenLocked() && !effects->hasActiveFullScreenEffect()) {
        Window *active = workspace()->activeWindow();
        while (active && active->transientFor()) {
            active = active->transientFor();
        }
        if (active) {
            auto it = m_saved.constFind(active);
            if (it != m_saved.constEnd() && !it->pending && !active->isMinimized() && !active->isDeleted() && !active->isFullScreen()) {
                window = active;
            }
        }
    }
    QRectF next;
    if (window) {
        next = homeBarRect(window);
    }
    if (window != m_homeBarWindow.data() || next != m_homeBarPainted) {
        if (m_homeBarDamage.isValid()) {
            effects->addRepaint(m_homeBarDamage);
        }
        const QRect nextDamage = homeBarRepaintRect(next, false);
        if (nextDamage.isValid()) {
            effects->addRepaint(nextDamage);
        }
        m_homeBarWindow = window;
        m_homeBarPainted = next;
        m_homeBarDamage = nextDamage;
        if (window && next.isValid()) {
            Output *output = window->output();
            const qreal screenW = output ? output->geometry().width() : 1280.0;
            const qreal zoneW = std::min(screenW * 0.72, std::clamp(std::max(next.width() + 96.0, screenW * 0.24), 240.0, 380.0));
            m_homeBarZoneCached = QRectF(next.center().x() - zoneW / 2.0, next.top() - 22.0, zoneW, next.height() + 30.0);
        } else {
            m_homeBarZoneCached = QRectF();
        }
    }
    updateNeedsPaint();
}

bool TabletEffect::ensureShader()
{
    if (m_shader) {
        return true;
    }
    if (m_shaderFailed) {
        return false;
    }
    const QByteArray vertex = readResource(QStringLiteral(":/effects/kwick_tablet/shaders/frame.vert"));
    const QByteArray fragment = readResource(QStringLiteral(":/effects/kwick_tablet/shaders/frame.frag"));
    if (!vertex.isEmpty() && !fragment.isEmpty()) {
        m_shader = ShaderManager::instance()->generateCustomShader(ShaderTrait::MapTexture, vertex, fragment);
    }
    if (!m_shader || !m_shader->isValid()) {
        m_shader.reset();
        m_shaderFailed = true;
        qWarning("kwick_tablet: shader compilation failed");
        return false;
    }
    m_uMvp = m_shader->uniformLocation("uMvp");
    m_uMode = m_shader->uniformLocation("uMode");
    m_uRect = m_shader->uniformLocation("uRect");
    m_uRadius = m_shader->uniformLocation("uRadius");
    m_uScale = m_shader->uniformLocation("uScale");
    m_uTex = m_shader->uniformLocation("uTex");
    m_uColor = m_shader->uniformLocation("uColor");
    m_uEdge = m_shader->uniformLocation("uEdge");
    return true;
}

bool TabletEffect::ensureCornerTexture(int size, uint format)
{
    const QSize want(size * 4, size);
    if (m_cornerTexture && m_cornerFramebuffer && m_cornerTexture->size() == want && m_cornerTexture->internalFormat() == GLenum(format)) {
        return true;
    }
    m_cornerFramebuffer.reset();
    m_cornerTexture = GLTexture::allocate(GLenum(format), want);
    if (!m_cornerTexture) {
        return false;
    }
    m_cornerTexture->setFilter(GL_NEAREST);
    m_cornerTexture->setWrapMode(GL_CLAMP_TO_EDGE);
    m_cornerFramebuffer = std::make_unique<GLFramebuffer>(m_cornerTexture.get());
    if (!m_cornerFramebuffer->valid()) {
        m_cornerFramebuffer.reset();
        m_cornerTexture.reset();
        return false;
    }
    return true;
}

void TabletEffect::prePaintScreen(ScreenPrePaintData &data, std::chrono::milliseconds presentTime)
{
    if (isRunning()) {
        QuickSceneEffect::prePaintScreen(data, presentTime);
        return;
    }
    effects->prePaintScreen(data, presentTime);
}

void TabletEffect::paintScreen(const RenderTarget &renderTarget, const RenderViewport &viewport, int mask, const QRegion &region, Output *screen)
{
    if (isRunning()) {
        QuickSceneEffect::paintScreen(renderTarget, viewport, mask, region, screen);
        if (homeBarTracking() && screen) {
            const QRectF base = m_trackBar.isValid() ? m_trackBar : homeBarRect(screen, screen->geometry().bottom());
            const QRect trackDamage = homeBarRepaintRect(base, true);
            if (trackDamage.isValid() && screen->geometry().intersects(trackDamage) && (region == infiniteRegion() || region.intersects(trackDamage))) {
                drawHomeBar(renderTarget, viewport, screen, base);
            }
        }
        return;
    }
    effects->paintScreen(renderTarget, viewport, mask, region, screen);
    if (m_homeBarWindow && m_homeBarDamage.isValid() && screen && screen->geometry().intersects(m_homeBarDamage) && (region == infiniteRegion() || region.intersects(m_homeBarDamage))) {
        drawHomeBar(renderTarget, viewport, screen, m_homeBarPainted);
    }
    if (m_topTracking && m_topDamage.isValid() && screen && screen->geometry().intersects(m_topDamage) && (region == infiniteRegion() || region.intersects(m_topDamage))) {
        drawTopPreview(renderTarget, viewport, screen);
    }
}

void TabletEffect::prePaintWindow(EffectWindow *w, WindowPrePaintData &data, std::chrono::milliseconds presentTime)
{
    effects->prePaintWindow(w, data, presentTime);
    if (isRunning() || !m_tablet || !m_fullScreen) {
        return;
    }
    Window *window = w->window();
    auto it = m_saved.constFind(window);
    if (it == m_saved.constEnd()) {
        return;
    }
    if (it->pending) {
        data.opaque = QRegion();
        return;
    }
    if (m_radius > 0 && window->maximizeMode() == MaximizeFull && !window->isFullScreen() && !window->isMinimized() && !data.opaque.isEmpty()) {
        const QRect f = w->frameGeometry().toAlignedRect();
        if (f != it->cachedFrame || m_radius != it->cachedRadius) {
            const int r = m_radius + 1;
            QRegion corners;
            corners += QRect(f.left(), f.top(), r, r);
            corners += QRect(f.right() - r + 1, f.top(), r, r);
            corners += QRect(f.left(), f.bottom() - r + 1, r, r);
            corners += QRect(f.right() - r + 1, f.bottom() - r + 1, r, r);
            it->cachedFrame = f;
            it->cachedRadius = m_radius;
            it->cachedCorners = corners;
        }
        data.opaque -= it->cachedCorners;
    }
}

void TabletEffect::paintWindow(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, int mask, QRegion region, WindowPaintData &data)
{
    if (isRunning() || !m_tablet || !m_fullScreen) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    Window *window = w->window();
    auto it = m_saved.constFind(window);
    if (it == m_saved.constEnd()) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    if (it->pending) {
        return;
    }
    const bool plain = m_radius <= 0 || window->maximizeMode() != MaximizeFull || window->isFullScreen() || window->isMinimized()
        || (mask & PAINT_WINDOW_TRANSFORMED)
        || !qFuzzyCompare(data.xScale(), 1.0) || !qFuzzyCompare(data.yScale(), 1.0) || data.xTranslation() != 0.0 || data.yTranslation() != 0.0
        || data.opacity() < 1.0 || !effects->isOpenGLCompositing();
    if (plain) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    const QRect frame = w->frameGeometry().toAlignedRect();
    const int r = std::min(m_radius, std::min(frame.width(), frame.height()) / 2);
    if (r <= 0) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    const QRect view = viewport.renderRect().toAlignedRect();
    const bool fullRegion = (region == infiniteRegion());
    const std::array<QRect, 4> all = {
        QRect(frame.left(), frame.top(), r, r),
        QRect(frame.left() + frame.width() - r, frame.top(), r, r),
        QRect(frame.left(), frame.top() + frame.height() - r, r, r),
        QRect(frame.left() + frame.width() - r, frame.top() + frame.height() - r, r, r),
    };
    std::array<QRect, 4> corners;
    int count = 0;
    for (int i = 0; i < 4; ++i) {
        if (view.contains(all[i]) && (fullRegion || region.intersects(all[i]))) {
            corners[i] = all[i];
            ++count;
        }
    }
    if (count == 0 || !ensureShader()) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    const int texel = int(std::ceil(r * viewport.scale()));
    const GLenum format = renderTarget.texture() ? renderTarget.texture()->internalFormat() : GL_RGBA8;
    if (texel <= 0 || !ensureCornerTexture(texel, format)) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    for (int i = 0; i < 4; ++i) {
        if (corners[i].isValid()) {
            m_cornerFramebuffer->blitFromRenderTarget(renderTarget, viewport, corners[i], QRect(i * texel, 0, texel, texel));
        }
    }
    effects->paintWindow(renderTarget, viewport, w, mask, region, data);
    drawCorners(renderTarget, viewport, w, corners, count, texel);
}

void TabletEffect::drawCorners(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, const std::array<QRect, 4> &corners, int count, int texel)
{
    Q_UNUSED(renderTarget)
    const double scale = viewport.scale();
    const QRectF frame = w->frameGeometry();
    GLVertexBuffer *vbo = GLVertexBuffer::streamingBuffer();
    vbo->reset();
    vbo->setAttribLayout(std::span(GLVertexBuffer::GLVertex2DLayout), sizeof(GLVertex2D));
    const auto result = vbo->map<GLVertex2D>(count * 6);
    if (!result) {
        return;
    }
    auto map = *result;
    size_t at = 0;
    const float width = float(texel * 4);
    for (int i = 0; i < 4; ++i) {
        const QRect &corner = corners[i];
        if (!corner.isValid()) {
            continue;
        }
        const float x0 = float(corner.left() * scale);
        const float y0 = float(corner.top() * scale);
        const float x1 = float((corner.left() + corner.width()) * scale);
        const float y1 = float((corner.top() + corner.height()) * scale);
        const float u0 = float(i * texel) / width;
        const float u1 = float(i * texel + texel) / width;
        const float v0 = 1.0f;
        const float v1 = 0.0f;
        map[at++] = GLVertex2D{.position = QVector2D(x0, y0), .texcoord = QVector2D(u0, v0)};
        map[at++] = GLVertex2D{.position = QVector2D(x1, y1), .texcoord = QVector2D(u1, v1)};
        map[at++] = GLVertex2D{.position = QVector2D(x0, y1), .texcoord = QVector2D(u0, v1)};
        map[at++] = GLVertex2D{.position = QVector2D(x0, y0), .texcoord = QVector2D(u0, v0)};
        map[at++] = GLVertex2D{.position = QVector2D(x1, y0), .texcoord = QVector2D(u1, v0)};
        map[at++] = GLVertex2D{.position = QVector2D(x1, y1), .texcoord = QVector2D(u1, v1)};
    }
    vbo->unmap();
    vbo->setVertexCount(count * 6);

    ShaderBinder binder(m_shader.get());
    GLShader *shader = binder.shader();
    shader->setUniform(m_uMvp, viewport.projectionMatrix());
    shader->setUniform(m_uMode, 0);
    shader->setUniform(m_uRect, QVector4D(float(frame.center().x() * scale), float(frame.center().y() * scale), float(frame.width() * scale / 2.0), float(frame.height() * scale / 2.0)));
    shader->setUniform(m_uRadius, float(std::min<double>(m_radius, std::min(frame.width(), frame.height()) / 2.0) * scale));
    shader->setUniform(m_uScale, float(scale));
    shader->setUniform(m_uTex, 0);
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    m_cornerTexture->bind();
    vbo->render(GL_TRIANGLES);
    m_cornerTexture->unbind();
    glDisable(GL_BLEND);
}

void TabletEffect::drawHomeBar(const RenderTarget &renderTarget, const RenderViewport &viewport, Output *screen, const QRectF &baseBar)
{
    Q_UNUSED(renderTarget)
    if (!ensureShader()) {
        return;
    }
    const double scale = viewport.scale();
    const bool active = homeBarTracking();
    const qreal pull = active ? std::clamp(std::hypot(m_drag.x(), std::min(0.0, m_drag.y())) / 96.0, 0.0, 1.0) : 0.0;
    const qreal ease = pull * (2.0 - pull);
    QRectF bar = baseBar;
    if (active) {
        const qreal widen = m_reduceMotion ? (1.0 + 0.04 * ease) : (1.0 + 0.16 * ease);
        const qreal w = baseBar.width() * widen;
        const qreal h = baseBar.height() + (m_reduceMotion ? 0.25 : 0.75) * ease;
        const qreal maxDx = screen ? std::clamp(screen->geometry().width() * 0.06, 20.0, 36.0) : 28.0;
        const qreal dx = m_reduceMotion ? 0.0 : maxDx * std::tanh(m_drag.x() * 0.18 / maxDx);
        const qreal dy = m_reduceMotion ? 0.0 : (m_drag.y() < 0.0 ? -6.0 * (1.0 - std::exp(m_drag.y() / 72.0)) : std::min(1.5, m_drag.y() * 0.04));
        bar = QRectF(baseBar.center().x() + dx - w / 2.0, baseBar.center().y() + dy - h / 2.0, w, h);
    }
    const QRectF quad = bar.adjusted(-3, -3, 3, 3);
    GLVertexBuffer *vbo = GLVertexBuffer::streamingBuffer();
    vbo->reset();
    vbo->setAttribLayout(std::span(GLVertexBuffer::GLVertex2DLayout), sizeof(GLVertex2D));
    const auto result = vbo->map<GLVertex2D>(6);
    if (!result) {
        return;
    }
    auto map = *result;
    const float x0 = float(quad.left() * scale);
    const float y0 = float(quad.top() * scale);
    const float x1 = float(quad.right() * scale);
    const float y1 = float(quad.bottom() * scale);
    map[0] = GLVertex2D{.position = QVector2D(x0, y0), .texcoord = QVector2D(0, 0)};
    map[1] = GLVertex2D{.position = QVector2D(x1, y1), .texcoord = QVector2D(1, 1)};
    map[2] = GLVertex2D{.position = QVector2D(x0, y1), .texcoord = QVector2D(0, 1)};
    map[3] = GLVertex2D{.position = QVector2D(x0, y0), .texcoord = QVector2D(0, 0)};
    map[4] = GLVertex2D{.position = QVector2D(x1, y0), .texcoord = QVector2D(1, 0)};
    map[5] = GLVertex2D{.position = QVector2D(x1, y1), .texcoord = QVector2D(1, 1)};
    vbo->unmap();
    vbo->setVertexCount(6);

    ShaderBinder binder(m_shader.get());
    GLShader *shader = binder.shader();
    shader->setUniform(m_uMvp, viewport.projectionMatrix());
    shader->setUniform(m_uMode, 1);
    shader->setUniform(m_uRect, QVector4D(float(bar.center().x() * scale), float(bar.center().y() * scale), float(bar.width() * scale / 2.0), float(bar.height() * scale / 2.0)));
    shader->setUniform(m_uRadius, float(bar.height() * scale / 2.0));
    shader->setUniform(m_uScale, float(scale));
    if (m_dark) {
        const float alpha = active ? float(0.94 + 0.06 * pull) : 0.86f;
        const float halo = active ? 0.38f : 0.28f;
        shader->setUniform(m_uColor, QVector4D(1.0f, 1.0f, 1.0f, alpha));
        shader->setUniform(m_uEdge, QVector4D(0.0f, 0.0f, 0.0f, halo));
    } else {
        const float alpha = active ? float(0.90 + 0.08 * pull) : 0.78f;
        const float halo = active ? 0.58f : 0.45f;
        shader->setUniform(m_uColor, QVector4D(0.07f, 0.07f, 0.08f, alpha));
        shader->setUniform(m_uEdge, QVector4D(1.0f, 1.0f, 1.0f, halo));
    }
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    vbo->render(GL_TRIANGLES);
    glDisable(GL_BLEND);
}

bool TabletEffect::ensureTopTexture(bool right, bool armed, qreal dpr)
{
    const qreal clampedScale = std::clamp(dpr, 1.0, 3.0);
    if (m_topTexture && m_topTexRight == right && m_topTexArmed == armed && m_topTexDark == m_dark && m_topTexLean == m_lean && std::abs(m_topTexScale - clampedScale) < 0.01) {
        return true;
    }
    const int logicalW = 224;
    const int logicalH = 44;
    const int pxW = std::max(1, int(std::round(logicalW * clampedScale)));
    const int pxH = std::max(1, int(std::round(logicalH * clampedScale)));
    QImage img(pxW, pxH, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);

    QPainter p(&img);
    p.setRenderHint(QPainter::Antialiasing, true);
    p.setRenderHint(QPainter::TextAntialiasing, true);
    p.scale(clampedScale, clampedScale);

    const QColor accent = m_dark ? QColor(96, 165, 250) : QColor(37, 99, 235);
    const QColor fg = m_dark ? QColor(248, 250, 252) : QColor(20, 22, 26);

    if (m_lean) {
        const QColor bg = m_dark ? QColor(26, 28, 34, armed ? 242 : 224) : QColor(248, 249, 252, armed ? 246 : 234);
        const QColor border = armed ? QColor(accent.red(), accent.green(), accent.blue(), 220)
            : (m_dark ? QColor(255, 255, 255, 52) : QColor(0, 0, 0, 34));
        QPainterPath pill;
        pill.addRoundedRect(QRectF(1.0, 1.0, logicalW - 2.0, logicalH - 2.0), (logicalH - 2.0) / 2.0, (logicalH - 2.0) / 2.0);
        p.fillPath(pill, bg);
        p.setPen(QPen(border, armed ? 1.5 : 1.0));
        p.drawPath(pill);
    }

    const QString label = right ? QStringLiteral("Quick Settings") : QStringLiteral("Notifications");
    QFont font;
    font.setPixelSize(13);
    font.setWeight(QFont::DemiBold);
    p.setFont(font);
    const QFontMetrics fm(font);
    const qreal iconSize = 15.0;
    const qreal gap = 8.0;
    const qreal textW = fm.horizontalAdvance(label);
    const qreal dotSpace = armed ? 14.0 : 0.0;
    const qreal totalW = iconSize + gap + textW + dotSpace;
    const qreal startX = (logicalW - totalW) / 2.0;
    const qreal cy = (logicalH - 4.0) / 2.0;

    const QColor iconColor = armed ? accent : fg;
    p.setPen(QPen(iconColor, 1.6, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    p.setBrush(Qt::NoBrush);
    if (right) {
        const qreal x0 = startX + 1.0;
        const qreal x1 = startX + iconSize - 1.0;
        p.drawLine(QPointF(x0, cy - 3.5), QPointF(x1, cy - 3.5));
        p.drawLine(QPointF(x0, cy + 3.5), QPointF(x1, cy + 3.5));
        p.setBrush(iconColor);
        p.drawEllipse(QPointF(x0 + 4.0, cy - 3.5), 2.3, 2.3);
        p.drawEllipse(QPointF(x1 - 4.0, cy + 3.5), 2.3, 2.3);
    } else {
        const qreal cx = startX + iconSize / 2.0;
        QPainterPath bell;
        bell.moveTo(cx - 5.2, cy + 3.5);
        bell.lineTo(cx - 4.2, cy + 1.5);
        bell.lineTo(cx - 4.2, cy - 1.2);
        bell.arcTo(QRectF(cx - 4.2, cy - 5.4, 8.4, 8.4), 180.0, -180.0);
        bell.lineTo(cx + 4.2, cy + 1.5);
        bell.lineTo(cx + 5.2, cy + 3.5);
        bell.closeSubpath();
        p.drawPath(bell);
        p.drawArc(QRectF(cx - 2.0, cy + 2.8, 4.0, 3.2), 180 * 16, 180 * 16);
    }

    p.setPen(fg);
    p.drawText(QRectF(startX + iconSize + gap, 0.0, textW + 4.0, logicalH - 4.0), Qt::AlignVCenter | Qt::AlignLeft, label);

    if (armed) {
        p.setPen(Qt::NoPen);
        p.setBrush(accent);
        p.drawEllipse(QPointF(startX + iconSize + gap + textW + 9.0, cy), 3.2, 3.2);
    }

    p.end();

    m_topTexture = GLTexture::upload(img);
    if (!m_topTexture) {
        return false;
    }
    m_topTexture->setFilter(GL_LINEAR);
    m_topTexture->setWrapMode(GL_CLAMP_TO_EDGE);
    m_topTexRight = right;
    m_topTexArmed = armed;
    m_topTexDark = m_dark;
    m_topTexLean = m_lean;
    m_topTexScale = clampedScale;
    return true;
}

void TabletEffect::drawTopPreview(const RenderTarget &renderTarget, const RenderViewport &viewport, Output *screen)
{
    Q_UNUSED(renderTarget)
    if (!m_topTracking || !screen) {
        return;
    }
    const qreal rawY = std::max<qreal>(0.0, m_topDelta.y());
    if (rawY < 2.0) {
        return;
    }
    const qreal thresh = topThreshold();
    const qreal progress = std::clamp(rawY / thresh, 0.0, 1.0);
    const float fade = float(std::clamp(rawY / 14.0, 0.0, 1.0));
    const bool right = topIsRight(screen);
    const bool armed = rawY >= thresh;
    const double scale = viewport.scale();
    const QRectF pill = topPreviewRect(screen);
    if (!pill.isValid()) {
        return;
    }

    auto fillQuad = [scale](GLVertexBuffer *vbo, const QRectF &r) -> bool {
        vbo->reset();
        vbo->setAttribLayout(std::span(GLVertexBuffer::GLVertex2DLayout), sizeof(GLVertex2D));
        const auto res = vbo->map<GLVertex2D>(6);
        if (!res) {
            return false;
        }
        auto map = *res;
        const float x0 = float(r.left() * scale);
        const float y0 = float(r.top() * scale);
        const float x1 = float(r.right() * scale);
        const float y1 = float(r.bottom() * scale);
        map[0] = GLVertex2D{.position = QVector2D(x0, y0), .texcoord = QVector2D(0, 0)};
        map[1] = GLVertex2D{.position = QVector2D(x1, y1), .texcoord = QVector2D(1, 1)};
        map[2] = GLVertex2D{.position = QVector2D(x0, y1), .texcoord = QVector2D(0, 1)};
        map[3] = GLVertex2D{.position = QVector2D(x0, y0), .texcoord = QVector2D(0, 0)};
        map[4] = GLVertex2D{.position = QVector2D(x1, y0), .texcoord = QVector2D(1, 0)};
        map[5] = GLVertex2D{.position = QVector2D(x1, y1), .texcoord = QVector2D(1, 1)};
        vbo->unmap();
        vbo->setVertexCount(6);
        return true;
    };

    GLVertexBuffer *vbo = GLVertexBuffer::streamingBuffer();
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);

    if (!m_lean) {
        const QRectF scrim = topScrimRect(screen);
        if (scrim.isValid() && fillQuad(vbo, scrim)) {
            ShaderBinder binder(ShaderTrait::UniformColor);
            if (GLShader *shader = binder.shader()) {
                const float a = float((0.04 + 0.14 * progress) * fade);
                const float c = m_dark ? 0.0f : 0.05f;
                shader->setUniform(GLShader::Mat4Uniform::ModelViewProjectionMatrix, viewport.projectionMatrix());
                shader->setUniform(GLShader::ColorUniform::Color, QVector4D(c * a, c * a, c * a, a));
                vbo->render(GL_TRIANGLES);
            }
        }
        if (ensureShader() && fillQuad(vbo, pill.adjusted(-4, -4, 4, 4))) {
            ShaderBinder binder(m_shader.get());
            GLShader *shader = binder.shader();
            shader->setUniform(m_uMvp, viewport.projectionMatrix());
            shader->setUniform(m_uMode, 1);
            shader->setUniform(m_uRect, QVector4D(float(pill.center().x() * scale), float(pill.center().y() * scale), float(pill.width() * scale / 2.0), float(pill.height() * scale / 2.0)));
            shader->setUniform(m_uRadius, float(pill.height() * scale / 2.0));
            shader->setUniform(m_uScale, float(scale));
            if (m_dark) {
                const float bodyA = (armed ? 0.92f : 0.84f) * fade;
                shader->setUniform(m_uColor, QVector4D(0.11f, 0.12f, 0.14f, bodyA));
                if (armed) {
                    shader->setUniform(m_uEdge, QVector4D(0.38f, 0.65f, 0.98f, 0.85f * fade));
                } else {
                    shader->setUniform(m_uEdge, QVector4D(1.0f, 1.0f, 1.0f, 0.22f * fade));
                }
            } else {
                const float bodyA = (armed ? 0.95f : 0.88f) * fade;
                shader->setUniform(m_uColor, QVector4D(0.96f, 0.97f, 0.98f, bodyA));
                if (armed) {
                    shader->setUniform(m_uEdge, QVector4D(0.15f, 0.39f, 0.92f, 0.78f * fade));
                } else {
                    shader->setUniform(m_uEdge, QVector4D(0.0f, 0.0f, 0.0f, 0.16f * fade));
                }
            }
            vbo->render(GL_TRIANGLES);
        }
    }

    if (ensureTopTexture(right, armed, scale) && fillQuad(vbo, pill)) {
        ShaderBinder binder(ShaderTrait::MapTexture | ShaderTrait::Modulate);
        if (GLShader *shader = binder.shader()) {
            shader->setUniform(GLShader::Mat4Uniform::ModelViewProjectionMatrix, viewport.projectionMatrix());
            shader->setUniform(GLShader::Vec4Uniform::ModulationConstant, QVector4D(fade, fade, fade, fade));
            shader->setUniform(GLShader::IntUniform::Sampler, 0);
            m_topTexture->bind();
            vbo->render(GL_TRIANGLES);
            m_topTexture->unbind();
        }
    }

    const qreal barMaxW = std::max<qreal>(24.0, pill.width() - 48.0);
    const qreal barW = std::max<qreal>(8.0, std::round(barMaxW * progress));
    const QRectF barRect(std::round(pill.center().x() - barW / 2.0), std::round(pill.bottom() - 6.0), barW, 2.5);
    if (fillQuad(vbo, barRect)) {
        ShaderBinder binder(ShaderTrait::UniformColor);
        if (GLShader *shader = binder.shader()) {
            const float a = (armed ? 0.95f : 0.55f) * fade;
            QVector4D col;
            if (armed) {
                col = m_dark ? QVector4D(0.38f * a, 0.65f * a, 0.98f * a, a) : QVector4D(0.15f * a, 0.39f * a, 0.92f * a, a);
            } else {
                col = m_dark ? QVector4D(1.0f * a, 1.0f * a, 1.0f * a, a) : QVector4D(0.12f * a, 0.14f * a, 0.18f * a, a);
            }
            shader->setUniform(GLShader::Mat4Uniform::ModelViewProjectionMatrix, viewport.projectionMatrix());
            shader->setUniform(GLShader::ColorUniform::Color, col);
            vbo->render(GL_TRIANGLES);
        }
    }

    glDisable(GL_BLEND);
}

QString TabletEffect::debug(const QString &parameter) const
{
    Q_UNUSED(parameter)
    QStringList lines;
    lines << QStringLiteral("tablet=%1 fullscreen=%2 gestures=%3 borders=%4 running=%5 phase=%6 radius=%7 layout=%8 lean=%9")
                 .arg(m_tablet)
                 .arg(m_fullScreen)
                 .arg(m_gestures)
                 .arg(m_bordersOn)
                 .arg(isRunning())
                 .arg(m_phase)
                 .arg(m_radius)
                 .arg(m_layout)
                 .arg(m_lean);
    lines << QStringLiteral("active=%1 homebar=%2 shader=%3 failed=%4").arg(isActive()).arg(m_homeBarWindow ? m_homeBarWindow->caption() : QString()).arg(bool(m_shader)).arg(m_shaderFailed);
    for (auto it = m_saved.constBegin(); it != m_saved.constEnd(); ++it) {
        lines << QStringLiteral("managed %1 pending=%2 mode=%3 restore=%4,%5 %6x%7")
                     .arg(it.key()->caption())
                     .arg(it->pending)
                     .arg(it.key()->maximizeMode())
                     .arg(it->restore.x())
                     .arg(it->restore.y())
                     .arg(it->restore.width())
                     .arg(it->restore.height());
    }
    for (int i = 0; i < m_order.size(); ++i) {
        lines << QStringLiteral("order %1 %2%3").arg(i).arg(m_order.at(i) ? m_order.at(i)->caption() : QStringLiteral("-")).arg(i < m_visible ? QString() : QStringLiteral(" (hidden)"));
    }
    return lines.join(QLatin1Char('\n'));
}

void TabletEffect::grabbedKeyboardEvent(QKeyEvent *keyEvent)
{
    if (keyEvent->type() == QEvent::KeyPress && keyEvent->key() == Qt::Key_Escape) {
        dismiss();
        return;
    }
    QuickSceneEffect::grabbedKeyboardEvent(keyEvent);
}

}

#include "moc_tableteffect.cpp"
