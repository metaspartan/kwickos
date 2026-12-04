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
#include <QKeyEvent>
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

TabletEffect::TabletEffect()
{
    setSource(QUrl(QStringLiteral("qrc:/effects/kwick_tablet/qml/main.qml")));
    m_clock.start();

    m_hold.setSingleShot(true);
    m_hold.setInterval(280);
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
        if (locked && isRunning()) {
            setPhase(QStringLiteral("idle"));
            setRunning(false);
        }
        updateHomeBar();
    });
    if (TabletModeManager *manager = kwinApp()->tabletModeManager()) {
        connect(manager, &TabletModeManager::tabletModeChanged, this, &TabletEffect::updateTablet);
    }

    const QList<Window *> stack = workspace()->stackingOrder();
    for (auto it = stack.crbegin(); it != stack.crend(); ++it) {
        if ((*it)->isClient() && (*it)->isNormalWindow()) {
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

    const KConfigGroup colors = KSharedConfig::openConfig(QStringLiteral("kdeglobals"))->group(QStringLiteral("Colors:Window"));
    const QColor window = colors.readEntry("BackgroundNormal", QColor(32, 32, 34));
    m_dark = window.lightnessF() < 0.5;

    m_duration = int(std::max(1.0, animationTime(std::chrono::milliseconds(group.readEntry("Duration", 280)))));

    Q_EMIT configChanged();
    updateTablet();
    effects->addRepaintFull();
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
    return m_tablet && (!m_saved.isEmpty() || m_homeBarWindow) && !effects->isScreenLocked();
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
    if (!on && isRunning()) {
        setPhase(QStringLiteral("idle"));
        setRunning(false);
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
            if (!m_topTracking) {
                m_topTracking = true;
                m_topStart = input()->touch()->position() - delta;
                m_topOutput = output;
            }
            m_topDelta = delta;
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
        m_source = Source::None;
        m_topTracking = false;
    }
}

bool TabletEffect::fillable(Window *window) const
{
    if (!window || window->isDeleted() || !window->isClient() || !window->isNormalWindow() || window->isSpecialWindow()) {
        return false;
    }
    if (window->skipTaskbar() || window->keepAbove() || !window->isMaximizable() || !window->isResizable()) {
        return false;
    }
    const QRectF area = workspace()->clientArea(MaximizeArea, window);
    const QSizeF most = window->maxSize();
    const QSizeF least = window->minSize();
    if (most.width() < area.width() - 1.0 || most.height() < area.height() - 1.0) {
        return false;
    }
    return least.width() <= area.width() + 1.0 && least.height() <= area.height() + 1.0;
}

bool TabletEffect::switchable(Window *window) const
{
    return window && !window->isDeleted() && window->isClient() && window->isNormalWindow() && !window->isSpecialWindow()
        && !window->skipSwitcher() && !window->skipTaskbar() && window->isOnCurrentDesktop() && window->isOnCurrentActivity();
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
}

void TabletEffect::unmanage(Window *window)
{
    auto it = m_saved.find(window);
    if (it == m_saved.end()) {
        return;
    }
    const Saved saved = it.value();
    m_saved.erase(it);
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

bool TabletEffect::framed(EffectWindow *w) const
{
    Window *window = w->window();
    if (!window || !m_tablet || !m_fullScreen) {
        return false;
    }
    auto it = m_saved.constFind(window);
    if (it == m_saved.constEnd() || it->pending) {
        return false;
    }
    return window->maximizeMode() == MaximizeFull && !window->isFullScreen() && !window->isMinimized();
}

void TabletEffect::windowAdded(Window *window)
{
    if (window->isClient() && window->isNormalWindow()) {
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
    auto it = m_saved.find(window);
    if (it != m_saved.end()) {
        for (const QMetaObject::Connection &connection : std::as_const(it->connections)) {
            disconnect(connection);
        }
        m_saved.erase(it);
    }
    m_order.removeAll(QPointer<Window>(window));
    m_order.removeAll(QPointer<Window>());
    if (m_homeBarWindow == window) {
        updateHomeBar();
    }
    if (isRunning()) {
        rebuildOrder();
    }
}

void TabletEffect::windowActivated(Window *window)
{
    if (window && window->isClient() && window->isNormalWindow() && !isRunning()) {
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
    m_source = source;
    m_fromScene = isRunning();
    m_drag = QPointF();
    m_lastDrag = QPointF();
    m_velocity = QPointF();
    m_holdAnchor = QPointF();
    m_lastTime = m_clock.elapsed();
    m_axis.clear();
    setTouching(true);
    if (!m_fromScene) {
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

void TabletEffect::track(const QPointF &delta)
{
    const qint64 now = m_clock.elapsed();
    const qreal dt = std::max<qint64>(1, now - m_lastTime);
    const QPointF instant = (delta - m_lastDrag) * 1000.0 / dt;
    m_velocity = dt > 80 ? instant : m_velocity * 0.45 + instant * 0.55;
    m_lastDrag = delta;
    m_lastTime = now;
    m_drag = delta;
    if (!m_fromScene && m_axis.isEmpty() && (std::abs(delta.x()) > 12.0 || std::abs(delta.y()) > 12.0)) {
        const bool sideways = (m_source == Source::Edge || m_source == Source::Zone) && m_cursor >= 0 && std::abs(delta.x()) > std::abs(delta.y()) * 1.2;
        m_axis = sideways ? QStringLiteral("x") : QStringLiteral("y");
        if (sideways && m_phase == QLatin1String("drag")) {
            setPhase(QStringLiteral("slide"));
        }
    }
    if (std::abs(m_drag.x() - m_holdAnchor.x()) + std::abs(m_drag.y() - m_holdAnchor.y()) > 10.0) {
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
    if (-m_drag.y() > 48.0 && m_visible > 0) {
        setPhase(QStringLiteral("switcher"));
    }
}

void TabletEffect::release()
{
    const Source source = m_source;
    if (source == Source::None || (source == Source::Touchpad && sender() != m_padAction.get()) || (source == Source::Edge && sender() != m_bottomAction.get())
        || (source == Source::Zone && sender())) {
        return;
    }
    m_hold.stop();
    m_source = Source::None;
    setTouching(false);
    if (m_lastTime && m_clock.elapsed() - m_lastTime > 90) {
        m_velocity = QPointF();
        Q_EMIT dragChanged();
    }
    if (!isRunning()) {
        setPhase(QStringLiteral("idle"));
        return;
    }
    Output *output = effects->activeScreen();
    const QRectF screen = output ? output->geometry() : QRectF(0, 0, 1280, 800);
    const qreal up = -m_drag.y();
    const qreal vy = m_velocity.y();
    if (m_fromScene) {
        if (m_phase == QLatin1String("switcher") && (up > 40.0 || vy < -400.0)) {
            home();
        }
        return;
    }
    if (m_phase == QLatin1String("switcher")) {
        return;
    }
    if (m_phase == QLatin1String("slide")) {
        int next = m_cursor;
        if (m_drag.x() > screen.width() * 0.2 || m_velocity.x() > 650.0) {
            next = m_cursor + 1;
        } else if (m_drag.x() < -screen.width() * 0.2 || m_velocity.x() < -650.0) {
            next = m_cursor - 1;
        }
        next = std::clamp(next, 0, std::max(0, m_visible - 1));
        setTarget(next);
        setPhase(QStringLiteral("settle"));
        if (next != m_cursor) {
            m_session.start();
        }
        return;
    }
    if (m_cursor < 0) {
        setPhase(up > screen.height() * 0.2 && m_visible > 0 ? QStringLiteral("switcher") : QStringLiteral("back"));
        return;
    }
    if (up > screen.height() * 0.1 && (vy < -350.0 || up > screen.height() * 0.4)) {
        home();
        return;
    }
    if (up > screen.height() * 0.18 && m_visible > 0) {
        setPhase(QStringLiteral("switcher"));
        return;
    }
    setTarget(m_cursor);
    setPhase(QStringLiteral("back"));
}

void TabletEffect::topRelease()
{
    if (!m_topTracking) {
        return;
    }
    m_topTracking = false;
    if (m_topDelta.y() < 40.0 || effects->isScreenLocked()) {
        return;
    }
    Output *output = m_topOutput ? m_topOutput.data() : effects->activeScreen();
    const QRectF screen = output ? output->geometry() : QRectF();
    const bool right = screen.isValid() && m_topStart.x() > screen.x() + screen.width() * 0.6;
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

void TabletEffect::home()
{
    if (!isRunning()) {
        return;
    }
    m_session.stop();
    setTarget(-1);
    setPhase(QStringLiteral("home"));
}

void TabletEffect::dismiss()
{
    if (!isRunning()) {
        return;
    }
    if (m_cursor >= 0 && m_cursor < m_visible) {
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
    if (!isRunning() || m_phase == QLatin1String("idle") || m_phase == QLatin1String("switcher") || m_phase == QLatin1String("drag") || m_phase == QLatin1String("slide")) {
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

QRectF TabletEffect::homeBarRect(Window *window) const
{
    Output *output = window ? window->output() : nullptr;
    if (!output) {
        return QRectF();
    }
    const QRectF screen = output->geometry();
    const QRectF frame = window->frameGeometry();
    const qreal bottom = frame.bottom() < screen.bottom() - 24.0 ? frame.bottom() : screen.bottom();
    const qreal width = std::round(std::clamp(screen.width() * 0.11, 96.0, 150.0));
    const qreal height = 5.0;
    return QRectF(std::round(screen.center().x() - width / 2.0), std::round(bottom - 8.0 - height), width, height);
}

QRectF TabletEffect::homeBarZone() const
{
    if (!m_homeBarWindow || !m_homeBarPainted.isValid()) {
        return QRectF();
    }
    const QRectF bar = m_homeBarPainted;
    const qreal width = std::max(bar.width() + 80.0, 220.0);
    return QRectF(bar.center().x() - width / 2.0, bar.top() - 18.0, width, bar.height() + 26.0);
}

bool TabletEffect::touchDown(qint32 id, const QPointF &pos, std::chrono::microseconds time)
{
    if (isRunning() && m_source != Source::Zone) {
        return QuickSceneEffect::touchDown(id, pos, time);
    }
    if (m_source != Source::None || !m_bordersOn || !homeBarZone().contains(pos)) {
        return false;
    }
    m_zoneId = id;
    m_zoneStart = pos;
    begin(Source::Zone);
    return m_source == Source::Zone;
}

bool TabletEffect::touchMotion(qint32 id, const QPointF &pos, std::chrono::microseconds time)
{
    if (m_source == Source::Zone && id == m_zoneId) {
        track(pos - m_zoneStart);
        return true;
    }
    if (isRunning()) {
        return QuickSceneEffect::touchMotion(id, pos, time);
    }
    return false;
}

bool TabletEffect::touchUp(qint32 id, std::chrono::microseconds time)
{
    if (m_source == Source::Zone && id == m_zoneId) {
        release();
        return true;
    }
    if (isRunning()) {
        return QuickSceneEffect::touchUp(id, time);
    }
    return false;
}

void TabletEffect::touchCancel()
{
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
        if (active && m_saved.contains(active) && !m_saved.value(active).pending && !active->isMinimized() && !active->isDeleted() && !active->isFullScreen()) {
            window = active;
        }
    }
    QRectF next;
    if (window) {
        next = homeBarRect(window);
    }
    if (window != m_homeBarWindow.data() || next != m_homeBarPainted) {
        if (m_homeBarPainted.isValid()) {
            effects->addRepaint(m_homeBarPainted.adjusted(-4, -4, 4, 4).toAlignedRect());
        }
        if (next.isValid()) {
            effects->addRepaint(next.adjusted(-4, -4, 4, 4).toAlignedRect());
        }
        m_homeBarWindow = window;
        m_homeBarPainted = next;
    }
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
        return;
    }
    effects->paintScreen(renderTarget, viewport, mask, region, screen);
    if (m_homeBarWindow && m_homeBarPainted.isValid() && screen && screen->geometry().intersects(m_homeBarPainted.toAlignedRect())) {
        drawHomeBar(renderTarget, viewport, screen);
    }
}

void TabletEffect::prePaintWindow(EffectWindow *w, WindowPrePaintData &data, std::chrono::milliseconds presentTime)
{
    effects->prePaintWindow(w, data, presentTime);
    if (isRunning() || !m_tablet) {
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
    if (m_radius > 0 && framed(w) && !data.opaque.isEmpty()) {
        const QRect f = w->frameGeometry().toAlignedRect();
        const int r = m_radius + 1;
        QRegion corners;
        corners += QRect(f.left(), f.top(), r, r);
        corners += QRect(f.right() - r + 1, f.top(), r, r);
        corners += QRect(f.left(), f.bottom() - r + 1, r, r);
        corners += QRect(f.right() - r + 1, f.bottom() - r + 1, r, r);
        data.opaque -= corners;
    }
}

void TabletEffect::paintWindow(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, int mask, QRegion region, WindowPaintData &data)
{
    if (!isRunning() && m_tablet) {
        auto it = m_saved.constFind(w->window());
        if (it != m_saved.constEnd() && it->pending) {
            return;
        }
    }
    const bool plain = isRunning() || m_radius <= 0 || !framed(w) || (mask & PAINT_WINDOW_TRANSFORMED)
        || !qFuzzyCompare(data.xScale(), 1.0) || !qFuzzyCompare(data.yScale(), 1.0) || data.xTranslation() != 0.0 || data.yTranslation() != 0.0
        || data.opacity() < 1.0 || !effects->isOpenGLCompositing() || !ensureShader();
    if (plain) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    const QRect frame = w->frameGeometry().toAlignedRect();
    const int r = std::min(m_radius, std::min(frame.width(), frame.height()) / 2);
    const QRect view = viewport.renderRect().toAlignedRect();
    const std::array<QRect, 4> all = {
        QRect(frame.left(), frame.top(), r, r),
        QRect(frame.left() + frame.width() - r, frame.top(), r, r),
        QRect(frame.left(), frame.top() + frame.height() - r, r, r),
        QRect(frame.left() + frame.width() - r, frame.top() + frame.height() - r, r, r),
    };
    QList<QRect> corners;
    for (const QRect &corner : all) {
        if (view.contains(corner) && (region == infiniteRegion() || region.intersects(corner))) {
            corners.append(corner);
        } else {
            corners.append(QRect());
        }
    }
    const bool any = std::any_of(corners.cbegin(), corners.cend(), [](const QRect &c) {
        return c.isValid();
    });
    const int texel = int(std::ceil(r * viewport.scale()));
    const GLenum format = renderTarget.texture() ? renderTarget.texture()->internalFormat() : GL_RGBA8;
    if (!any || texel <= 0 || !ensureCornerTexture(texel, format)) {
        effects->paintWindow(renderTarget, viewport, w, mask, region, data);
        return;
    }
    for (int i = 0; i < 4; ++i) {
        if (corners[i].isValid()) {
            m_cornerFramebuffer->blitFromRenderTarget(renderTarget, viewport, corners[i], QRect(i * texel, 0, texel, texel));
        }
    }
    effects->paintWindow(renderTarget, viewport, w, mask, region, data);
    drawCorners(renderTarget, viewport, w, corners, texel);
}

void TabletEffect::drawCorners(const RenderTarget &renderTarget, const RenderViewport &viewport, EffectWindow *w, const QList<QRect> &corners, int texel)
{
    Q_UNUSED(renderTarget)
    const double scale = viewport.scale();
    const QRectF frame = w->frameGeometry();
    GLVertexBuffer *vbo = GLVertexBuffer::streamingBuffer();
    vbo->reset();
    vbo->setAttribLayout(std::span(GLVertexBuffer::GLVertex2DLayout), sizeof(GLVertex2D));
    int count = 0;
    for (const QRect &corner : corners) {
        if (corner.isValid()) {
            ++count;
        }
    }
    const auto result = vbo->map<GLVertex2D>(count * 6);
    if (!result) {
        return;
    }
    auto map = *result;
    size_t at = 0;
    const float width = float(texel * 4);
    for (int i = 0; i < corners.size(); ++i) {
        const QRect &corner = corners.at(i);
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
    shader->setUniform("uMvp", viewport.projectionMatrix());
    shader->setUniform("uMode", 0);
    shader->setUniform("uRect", QVector4D(float(frame.center().x() * scale), float(frame.center().y() * scale), float(frame.width() * scale / 2.0), float(frame.height() * scale / 2.0)));
    shader->setUniform("uRadius", float(std::min<double>(m_radius, std::min(frame.width(), frame.height()) / 2.0) * scale));
    shader->setUniform("uScale", float(scale));
    shader->setUniform("uTex", 0);
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    m_cornerTexture->bind();
    vbo->render(GL_TRIANGLES);
    m_cornerTexture->unbind();
    glDisable(GL_BLEND);
}

void TabletEffect::drawHomeBar(const RenderTarget &renderTarget, const RenderViewport &viewport, Output *screen)
{
    Q_UNUSED(renderTarget)
    Q_UNUSED(screen)
    if (!ensureShader()) {
        return;
    }
    const double scale = viewport.scale();
    const QRectF bar = m_homeBarPainted;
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
    shader->setUniform("uMvp", viewport.projectionMatrix());
    shader->setUniform("uMode", 1);
    shader->setUniform("uRect", QVector4D(float(bar.center().x() * scale), float(bar.center().y() * scale), float(bar.width() * scale / 2.0), float(bar.height() * scale / 2.0)));
    shader->setUniform("uRadius", float(bar.height() * scale / 2.0));
    shader->setUniform("uScale", float(scale));
    if (m_dark) {
        shader->setUniform("uColor", QVector4D(1.0f, 1.0f, 1.0f, 0.86f));
        shader->setUniform("uEdge", QVector4D(0.0f, 0.0f, 0.0f, 0.28f));
    } else {
        shader->setUniform("uColor", QVector4D(0.07f, 0.07f, 0.08f, 0.78f));
        shader->setUniform("uEdge", QVector4D(1.0f, 1.0f, 1.0f, 0.45f));
    }
    glEnable(GL_BLEND);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    vbo->render(GL_TRIANGLES);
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
