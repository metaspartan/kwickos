#include "app.h"

#include "canvas.h"
#include "destinations.h"
#include "history.h"
#include "images.h"
#include "keyring.h"
#include "naming.h"
#include "portal.h"
#include "recorder.h"
#include "store.h"
#include "tray.h"
#include "uploads.h"

#include <KConfigGroup>
#include <LayerShellQt/Window>

#include <QApplication>
#include <QBuffer>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QClipboard>
#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QCursor>
#include <QIcon>
#include <QImageReader>
#include <QPainter>
#include <QMimeData>
#include <QProcess>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickView>
#include <QRegion>
#include <QRegularExpression>
#include <QSaveFile>
#include <QScreen>
#include <QStandardPaths>
#include <QThreadPool>
#include <QUrl>

#include <array>
#include <memory>

App *App::s_instance = nullptr;

namespace
{
QString configDir()
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
}

QString readKwick(const QString &name)
{
    QFile file(configDir() + QStringLiteral("/kwick/") + name);
    return file.open(QIODevice::ReadOnly) ? QString::fromUtf8(file.readAll()).trimmed() : QString();
}

QString detectDesktop()
{
    const QString current = qEnvironmentVariable("XDG_CURRENT_DESKTOP").toLower();
    if (current.contains(QLatin1String("kde"))) {
        return QStringLiteral("kde");
    }
    if (current.contains(QLatin1String("gnome"))) {
        return QStringLiteral("gnome");
    }
    if (current.contains(QLatin1String("hyprland")) || qEnvironmentVariableIsSet("HYPRLAND_INSTANCE_SIGNATURE")) {
        return QStringLiteral("hyprland");
    }
    if (current.contains(QLatin1String("sway")) || qEnvironmentVariableIsSet("SWAYSOCK")) {
        return QStringLiteral("sway");
    }
    return current.isEmpty() ? QStringLiteral("other") : current;
}

QByteArray encodePng(const QImage &image)
{
    QByteArray bytes;
    QBuffer buffer(&bytes);
    buffer.open(QIODevice::WriteOnly);
    image.save(&buffer, "PNG", 70);
    return bytes;
}

QString cacheDir()
{
    const QString dir = QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation) + QStringLiteral("/kwick-capture");
    QDir().mkpath(dir);
    return dir;
}

QString dataDir()
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + QStringLiteral("/kwick/capture");
}

QString normalLayout(const QString &raw)
{
    const QString value = raw.toLower();
    if (value == QLatin1String("windows") || value == QLatin1String("redmond")) {
        return QStringLiteral("windows");
    }
    if (value == QLatin1String("linux") || value == QLatin1String("helsinki")) {
        return QStringLiteral("linux");
    }
    return QStringLiteral("macos");
}

QString keyValue(const QString &text, const QString &key)
{
    const QString prefix = key + QLatin1Char('=');
    for (const QString &line : text.split(QLatin1Char('\n'))) {
        const QString trimmed = line.trimmed();
        if (trimmed.startsWith(prefix)) {
            return trimmed.mid(prefix.size()).trimmed();
        }
    }
    return {};
}

QString shellQuote(const QString &text)
{
    QString out = text;
    out.replace(QLatin1Char('\''), QStringLiteral("'\\''"));
    return QLatin1Char('\'') + out + QLatin1Char('\'');
}

QString kindOfMode(const QString &mode)
{
    if (mode == QLatin1String("recordScreen") || mode == QLatin1String("recordSelection")) {
        return QStringLiteral("video");
    }
    return mode == QLatin1String("text") ? QStringLiteral("text") : QStringLiteral("image");
}
}

App::App(const QString &desktop, QObject *parent)
    : QObject(parent)
    , m_desktop(desktop.isEmpty() ? detectDesktop() : desktop)
{
    s_instance = this;
    const QString layer = qEnvironmentVariable("KWICK_CAPTURE_LAYER");
    m_layered = QGuiApplication::platformName().startsWith(QLatin1String("wayland")) && (layer.isEmpty() ? m_desktop != QLatin1String("gnome") : layer == QLatin1String("1"));
    QDir().mkpath(configDir() + QStringLiteral("/kwick"));
    m_config = KSharedConfig::openConfig(configDir() + QStringLiteral("/kwick/capturerc"), KConfig::SimpleConfig);
    readOptions();
    refreshTheme();

    m_keyring = new Keyring(this);
    m_history = new History(dataDir(), this);
    m_history->setVideoThumbnailer([this](const QString &path) {
        return videoFrame(path);
    });
    m_destinations = new Destinations(configDir() + QStringLiteral("/kwick/capture-destinations.json"), m_keyring, this);
    m_destinations->load();
    m_uploads = new Uploads(m_destinations, this);
    m_store = new Store(m_config, configDir() + QStringLiteral("/kwick/capture-workflows.json"), this);
    connect(m_history, &History::changed, this, &App::recentChanged);
    connect(m_destinations, &Destinations::message, this, &App::message);
    connect(m_uploads, &Uploads::jobsChanged, this, &App::updateIdle);
    connectUploads();
    const QList<qreal> region = KConfigGroup(m_config, QStringLiteral("Capture")).readEntry("LastRegion", QList<qreal>());
    if (region.size() == 4) {
        m_lastRegion = QRectF(region.at(0), region.at(1), region.at(2), region.at(3));
    }

    m_grabber = new Grabber(m_desktop, this);
    m_recorder = new Recorder(m_desktop, this);
    m_recorder->setRestoreToken(KConfigGroup(m_config, QStringLiteral("Recording")).readEntry("RestoreToken", QString()));
    connect(m_recorder, &Recorder::tokenChanged, this, [this](const QString &token) {
        KConfigGroup(m_config, QStringLiteral("Recording")).writeEntry("RestoreToken", token);
        m_config->sync();
    });
    connect(m_recorder, &Recorder::started, this, [this]() {
        Q_EMIT recordingChanged();
        m_tickTimer.start();
        showPill();
        updateIdle();
    });
    connect(m_recorder, &Recorder::finished, this, [this](const QString &path) {
        m_tickTimer.stop();
        Q_EMIT recordingChanged();
        dismiss(m_pill);
        if (!path.isEmpty()) {
            afterRecording(path);
        }
        updateIdle();
    });
    connect(m_recorder, &Recorder::failed, this, [this](const Failure &failure) {
        m_tickTimer.stop();
        Q_EMIT recordingChanged();
        dismiss(m_pill);
        showFailure(failure);
        updateIdle();
    });

    m_engine = new QQmlEngine(this);
    m_engine->addImageProvider(QStringLiteral("capture"), new Images([this](const QString &id) {
        return provide(id);
    }));

    m_countdownTimer.setInterval(1000);
    connect(&m_countdownTimer, &QTimer::timeout, this, [this]() {
        --m_countdown;
        Q_EMIT countdownChanged();
        if (m_countdown <= 0) {
            m_countdownTimer.stop();
            dismiss(m_pill);
            const QString mode = m_pendingMode;
            QTimer::singleShot(180, this, [this, mode]() {
                run(mode);
            });
        }
    });
    m_tickTimer.setInterval(1000);
    connect(&m_tickTimer, &QTimer::timeout, this, &App::tick);
    m_thumbTimer.setSingleShot(true);
    connect(&m_thumbTimer, &QTimer::timeout, this, [this]() {
        dismiss(m_thumb);
        updateIdle();
    });
    m_toastTimer.setSingleShot(true);
    connect(&m_toastTimer, &QTimer::timeout, this, [this]() {
        if (!m_installer) {
            dismiss(m_toast);
            m_toastCallback = nullptr;
            updateIdle();
        }
    });
    m_idleTimer.setSingleShot(true);
    m_idleTimer.setInterval(qEnvironmentVariableIntValue("KWICK_CAPTURE_IDLE") > 0 ? qEnvironmentVariableIntValue("KWICK_CAPTURE_IDLE") * 1000 : 180000);
    connect(&m_idleTimer, &QTimer::timeout, qApp, &QCoreApplication::quit);
}

App::~App()
{
    delete m_tray;
    s_instance = nullptr;
}

QString App::layout() const
{
    return m_layout;
}

QString App::thumbId() const
{
    return m_lastId;
}

QVariantList App::recentShots() const
{
    if (!m_historyLoaded) {
        return {};
    }
    QVariantList out;
    for (const QVariant &value : m_history->recentList(8, m_lastId)) {
        const QVariantMap map = value.toMap();
        if (map.value(QStringLiteral("kind")).toString() != QLatin1String("text") && !map.value(QStringLiteral("thumb")).toString().isEmpty()) {
            out.append(map);
        }
        if (out.size() >= 4) {
            break;
        }
    }
    return out;
}

History *App::history()
{
    if (!m_historyLoaded) {
        m_historyLoaded = true;
        m_history->load();
        if (m_store->historyEnabled()) {
            pruneHistory();
        }
    }
    return m_history;
}

QObject *App::historyObject()
{
    return history();
}

QObject *App::uploadsObject() const
{
    return m_uploads;
}

QObject *App::destinationsObject() const
{
    return m_destinations;
}

QObject *App::prefsObject() const
{
    return m_store;
}

Store *App::prefs() const
{
    return m_store;
}

bool App::keyringMemory() const
{
    return m_keyring->memoryOnly();
}

bool App::photoAvailable() const
{
    return Grabber::hasTool(QStringLiteral("kwick-photo"));
}

QString App::formatBytes(qreal bytes) const
{
    return QLocale().formattedDataSize(qint64(bytes), 1, QLocale::DataSizeTraditionalFormat);
}

void App::pruneHistory()
{
    const qint64 limit = qint64(m_store->keepGB() * 1024.0 * 1024.0 * 1024.0);
    m_history->prune(m_store->keepDays(), limit, m_store->deleteFiles());
}

App *App::create(QQmlEngine *, QJSEngine *)
{
    QJSEngine::setObjectOwnership(s_instance, QJSEngine::CppOwnership);
    return s_instance;
}

App *App::instance()
{
    return s_instance;
}

bool App::dark() const
{
    return m_dark;
}

QColor App::accent() const
{
    return m_accent.isValid() ? m_accent : (m_dark ? QColor(0xff, 0x9f, 0x0a) : QColor(0xff, 0x95, 0x00));
}

int App::radius() const
{
    return m_radius;
}

bool App::efficient() const
{
    return m_efficient;
}

bool App::reduceMotion() const
{
    return m_reduceMotion;
}

bool App::touchMode() const
{
    return m_touchMode;
}

bool App::layered() const
{
    return m_layered;
}

QString App::desktop() const
{
    return m_desktop;
}

QString App::mode() const
{
    return m_mode;
}

void App::setMode(const QString &mode)
{
    if (mode == m_mode) {
        return;
    }
    m_mode = mode;
    writeOption("Mode", mode);
    Q_EMIT optionsChanged();
}

QString App::saveTo() const
{
    return m_saveTo;
}

void App::setSaveTo(const QString &saveTo)
{
    if (saveTo == m_saveTo) {
        return;
    }
    m_saveTo = saveTo;
    writeOption("SaveTo", saveTo);
    Q_EMIT optionsChanged();
}

int App::timer() const
{
    return m_timer;
}

void App::setTimer(int timer)
{
    if (timer == m_timer) {
        return;
    }
    m_timer = timer;
    writeOption("Timer", timer);
    Q_EMIT optionsChanged();
}

bool App::microphone() const
{
    return m_microphone;
}

void App::setMicrophone(bool on)
{
    if (on == m_microphone) {
        return;
    }
    m_microphone = on;
    writeOption("Microphone", on);
    Q_EMIT optionsChanged();
}

bool App::pointer() const
{
    return m_pointer;
}

void App::setPointer(bool on)
{
    if (on == m_pointer) {
        return;
    }
    m_pointer = on;
    writeOption("ShowPointer", on);
    Q_EMIT optionsChanged();
}

bool App::recording() const
{
    return m_recorder->active();
}

int App::recordSeconds() const
{
    return int(m_recorder->elapsed() / 1000);
}

int App::countdown() const
{
    return m_countdown;
}

QString App::thumbSource() const
{
    return m_lastVideo ? QString() : QStringLiteral("image://capture/thumb/%1").arg(m_serial);
}

QString App::thumbPath() const
{
    return m_lastPath;
}

QSize App::thumbSize() const
{
    return m_lastVideo ? QSize(16, 10) : m_last.size();
}

bool App::thumbVideo() const
{
    return m_lastVideo;
}

QString App::toastTitle() const
{
    return m_toastTitle;
}

QString App::toastBody() const
{
    return m_toastBody;
}

QString App::toastAction() const
{
    return m_toastAction;
}

QString App::toastIcon() const
{
    return m_toastIcon;
}

qreal App::toastProgress() const
{
    return m_toastProgress;
}

QColor App::picked() const
{
    return m_picked;
}

QStringList App::recent() const
{
    return m_recent;
}

void App::readOptions()
{
    const KConfigGroup group(m_config, QStringLiteral("Capture"));
    m_mode = group.readEntry("Mode", QStringLiteral("selection"));
    static const QStringList modes{QStringLiteral("screen"), QStringLiteral("window"), QStringLiteral("selection"), QStringLiteral("recordScreen"), QStringLiteral("recordSelection"), QStringLiteral("text"), QStringLiteral("color")};
    if (!modes.contains(m_mode)) {
        m_mode = QStringLiteral("selection");
    }
    m_saveTo = group.readEntry("SaveTo", QStringLiteral("pictures"));
    if (m_saveTo != QLatin1String("desktop") && m_saveTo != QLatin1String("clipboard")) {
        m_saveTo = QStringLiteral("pictures");
    }
    m_timer = group.readEntry("Timer", 0);
    m_microphone = group.readEntry("Microphone", false);
    m_pointer = group.readEntry("ShowPointer", false);
    m_recent = KConfigGroup(m_config, QStringLiteral("Colors")).readEntry("Recent", QStringList());
}

void App::writeOption(const char *key, const QVariant &value)
{
    KConfigGroup group(m_config, QStringLiteral("Capture"));
    group.writeEntry(key, value);
    m_config->sync();
}

void App::refreshTheme()
{
    const bool dark = readKwick(QStringLiteral("appearance")) != QLatin1String("light");
    int radius = 10;
    bool numeric = false;
    const int fileRadius = readKwick(QStringLiteral("radius")).toInt(&numeric);
    if (numeric) {
        radius = fileRadius;
    }
    KSharedConfig::Ptr globals = KSharedConfig::openConfig(QStringLiteral("kdeglobals"));
    globals->reparseConfiguration();
    const QString raw = KConfigGroup(globals, QStringLiteral("General")).readEntry("AccentColor", QString()).trimmed();
    const QStringList channels = raw.split(QLatin1Char(','));
    QColor accent;
    if (channels.size() >= 3) {
        accent = QColor(channels.at(0).trimmed().toInt(), channels.at(1).trimmed().toInt(), channels.at(2).trimmed().toInt());
    } else if (QColor::isValidColorName(raw)) {
        accent = QColor::fromString(raw);
    }
    const QString forced = qEnvironmentVariable("KWICK_CAPTURE_LAYOUT");
    const QString layout = normalLayout(forced.isEmpty() ? readKwick(QStringLiteral("layout")) : forced);
    const bool efficient = keyValue(readKwick(QStringLiteral("performance")), QStringLiteral("efficient")) == QLatin1String("true");
    const QString touchText = readKwick(QStringLiteral("touch"));
    const QString targets = keyValue(touchText, QStringLiteral("targets"));
    const bool touchMode = targets == QLatin1String("on") || ((targets.isEmpty() || targets == QLatin1String("auto")) && keyValue(touchText, QStringLiteral("tabletnow")) == QLatin1String("yes"));
    const QString factor = KConfigGroup(globals, QStringLiteral("KDE")).readEntry("AnimationDurationFactor", QString()).trimmed();
    bool factorNum = false;
    const double animFactor = factor.toDouble(&factorNum);
    const bool reduceMotion = keyValue(readKwick(QStringLiteral("a11y")), QStringLiteral("motion")) == QLatin1String("reduced") || (factorNum && animFactor <= 0.0);
    if (dark != m_dark || radius != m_radius || accent != m_accent || layout != m_layout || efficient != m_efficient || reduceMotion != m_reduceMotion || touchMode != m_touchMode) {
        m_dark = dark;
        m_radius = radius;
        m_accent = accent;
        m_layout = layout;
        m_efficient = efficient;
        m_reduceMotion = reduceMotion;
        m_touchMode = touchMode;
        Q_EMIT themeChanged();
    }
}

QImage App::provide(const QString &id) const
{
    const QStringList parts = id.split(QLatin1Char('/'));
    if (parts.value(0) == QLatin1String("last") || parts.value(0) == QLatin1String("thumb")) {
        return m_last;
    }
    if (parts.value(0) == QLatin1String("pin")) {
        return m_pinImages.value(parts.value(1).toInt());
    }
    if (parts.value(0) == QLatin1String("frozen")) {
        const QList<QScreen *> screens = QGuiApplication::screens();
        const int index = parts.value(1).toInt();
        if (index < 0 || index >= screens.size() || m_frozen.image.isNull()) {
            return {};
        }
        return m_frozen.image.copy(pixelRect(screens.at(index)->geometry()));
    }
    return {};
}

QRect App::pixelRect(const QRectF &global) const
{
    if (m_frozen.geometry.isEmpty()) {
        return {};
    }
    const qreal sx = qreal(m_frozen.image.width()) / m_frozen.geometry.width();
    const qreal sy = qreal(m_frozen.image.height()) / m_frozen.geometry.height();
    const QRectF local = global.translated(-m_frozen.geometry.topLeft());
    const int x = qRound(local.x() * sx);
    const int y = qRound(local.y() * sy);
    return QRect(x, y, qMax(1, qRound((local.x() + local.width()) * sx) - x), qMax(1, qRound((local.y() + local.height()) * sy) - y)).intersected(m_frozen.image.rect());
}

QQuickView *App::makeView(const QString &type, const QVariantMap &properties)
{
    auto *view = new QQuickView(m_engine, nullptr);
    view->setColor(Qt::transparent);
    view->setResizeMode(QQuickView::SizeRootObjectToView);
    view->setInitialProperties(properties);
    view->loadFromModule(QStringLiteral("KwickCapture"), type);
    if (view->status() == QQuickView::Error) {
        for (const QQmlError &error : view->errors()) {
            qWarning("kwick-capture: %s", qPrintable(error.toString()));
        }
    }
    return view;
}

void App::present(QQuickView *view, const Surface &surface)
{
    if (surface.screen) {
        view->setScreen(surface.screen);
    }
    if (m_layered) {
        view->setFlags(Qt::FramelessWindowHint);
        auto *layer = LayerShellQt::Window::get(view);
        layer->setScope(surface.scope);
        layer->setLayer(surface.overlay ? LayerShellQt::Window::LayerOverlay : LayerShellQt::Window::LayerTop);
        layer->setAnchors(LayerShellQt::Window::Anchors(surface.anchors));
        layer->setMargins(surface.margins);
        layer->setExclusiveZone(-1);
        layer->setKeyboardInteractivity(!surface.keyboard ? LayerShellQt::Window::KeyboardInteractivityNone
                                            : surface.exclusive ? LayerShellQt::Window::KeyboardInteractivityExclusive
                                                                : LayerShellQt::Window::KeyboardInteractivityOnDemand);
        layer->setScreenConfiguration(surface.screen ? LayerShellQt::Window::ScreenFromQWindow : LayerShellQt::Window::ScreenFromCompositor);
        if (surface.fill && surface.screen) {
            view->resize(surface.screen->geometry().size());
        } else {
            QScreen *scr = surface.screen ? surface.screen : QGuiApplication::primaryScreen();
            QSize sz = surface.size;
            if (scr) {
                sz = sz.boundedTo(scr->geometry().size());
            }
            view->resize(sz);
        }
        view->show();
    } else {
        view->setFlags(Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint);
        if (surface.fill) {
            view->showFullScreen();
        } else {
            view->showMaximized();
        }
    }
    if (surface.keyboard) {
        view->requestActivate();
    }
    m_idleTimer.stop();
}

void App::dismiss(QPointer<QQuickView> &view)
{
    if (view) {
        view->hide();
        view->deleteLater();
    }
    view = nullptr;
}

void App::setMask(QWindow *window, const QVariantList &rects)
{
    if (!window) {
        return;
    }
    QRegion region;
    for (const QVariant &value : rects) {
        region += value.toRectF().toAlignedRect();
    }
    window->setMask(region);
}

void App::updateIdle()
{
    const bool visible = m_bar || m_thumb || m_toast || m_pill || m_color || m_historyWindow || m_settingsWindow || !m_overlays.isEmpty();
    bool markups = false;
    for (const auto &view : std::as_const(m_markups)) {
        markups = markups || view;
    }
    for (const auto &view : std::as_const(m_pins)) {
        markups = markups || view;
    }
    if (visible || markups || recording() || m_countdown > 0 || m_installer || m_busy || m_tray || (m_uploads && m_uploads->active() > 0)) {
        m_idleTimer.stop();
    } else {
        m_idleTimer.start();
    }
}

void App::handle(const QStringList &arguments, const QString &workingDirectory)
{
    const QStringList args = arguments.mid(1);
    auto value = [&args](const QString &flag) {
        const int i = args.indexOf(flag);
        return i >= 0 && i + 1 < args.size() && !args.at(i + 1).startsWith(QLatin1String("--")) ? args.at(i + 1) : QString();
    };
    refreshTheme();
    auto absolute = [&workingDirectory](QString file) {
        if (file.startsWith(QLatin1String("file:"))) {
            file = QUrl(file).toLocalFile();
        }
        if (!file.isEmpty() && QFileInfo(file).isRelative()) {
            file = QDir(workingDirectory).absoluteFilePath(file);
        }
        return file;
    };
    if (args.contains(QStringLiteral("--tray")) || m_store->tray()) {
        ensureTray();
    }
    if (args.contains(QStringLiteral("--stop"))) {
        stopRecording();
    } else if (args.contains(QStringLiteral("--history"))) {
        openHistory();
    } else if (args.contains(QStringLiteral("--settings"))) {
        openSettings(value(QStringLiteral("--settings")));
    } else if (args.contains(QStringLiteral("--last-region"))) {
        captureLastRegion();
    } else if (args.contains(QStringLiteral("--workflow"))) {
        runWorkflow(value(QStringLiteral("--workflow")));
    } else if (args.contains(QStringLiteral("--upload-last"))) {
        uploadLast();
    } else if (args.contains(QStringLiteral("--upload"))) {
        uploadFile(absolute(value(QStringLiteral("--upload"))), value(QStringLiteral("--to")));
    } else if (args.contains(QStringLiteral("--pin"))) {
        pinFile(absolute(value(QStringLiteral("--pin"))));
    } else if (args.contains(QStringLiteral("--tray"))) {
    } else if (args.contains(QStringLiteral("--markup"))) {
        QString file = value(QStringLiteral("--markup"));
        if (!file.isEmpty() && QFileInfo(file).isRelative()) {
            file = QDir(workingDirectory).absoluteFilePath(file);
        }
        if (file.startsWith(QLatin1String("file:"))) {
            file = QUrl(file).toLocalFile();
        }
        if (file.isEmpty() || !QFileInfo::exists(file)) {
            showToast(QStringLiteral("Markup"), QStringLiteral("The image could not be found."), QStringLiteral("markup"));
        } else {
            openMarkup(file, QImage());
        }
    } else if (args.contains(QStringLiteral("--record"))) {
        if (recording()) {
            stopRecording();
        } else {
            const QString what = value(QStringLiteral("--record"));
            trigger(what == QLatin1String("screen") ? QStringLiteral("recordScreen") : QStringLiteral("recordSelection"));
        }
    } else if (args.contains(QStringLiteral("--area"))) {
        trigger(QStringLiteral("selection"));
    } else if (args.contains(QStringLiteral("--window"))) {
        trigger(QStringLiteral("window"));
    } else if (args.contains(QStringLiteral("--screen"))) {
        trigger(QStringLiteral("screen"));
    } else if (args.contains(QStringLiteral("--text"))) {
        trigger(QStringLiteral("text"));
    } else if (args.contains(QStringLiteral("--color"))) {
        trigger(QStringLiteral("color"));
    } else if (recording()) {
        stopRecording();
    } else if (m_bar) {
        closeBar();
    } else {
        showBar();
    }
    updateIdle();
}

void App::showBar()
{
    if (!m_overlays.isEmpty() || m_countdown > 0) {
        return;
    }
    if (m_bar) {
        m_bar->requestActivate();
        return;
    }
    const int edge = m_layered ? 0 : 56;
    m_bar = makeView(QStringLiteral("Bar"), {{QStringLiteral("edge"), edge}});
    m_bar->setTitle(QStringLiteral("Capture"));
    Surface surface;
    surface.scope = QStringLiteral("kwick-capture-bar");
    surface.anchors = LayerShellQt::Window::AnchorBottom;
    QScreen *scr = QGuiApplication::primaryScreen();
    surface.margins = QMargins(0, 0, 0, scr && scr->geometry().width() < 600 ? 24 : 84);
    surface.size = QSize(980, 540);
    surface.keyboard = true;
    surface.exclusive = true;
    if (qEnvironmentVariableIsSet("KWICK_CAPTURE_TRACE")) {
        auto *once = new QObject(m_bar);
        connect(m_bar, &QQuickWindow::frameSwapped, once, [this, once]() {
            qInfo("kwick-capture: bar frame after %lld ms in main, at %lld", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() - QCoreApplication::instance()->property("started").toLongLong()), static_cast<long long>(QDateTime::currentMSecsSinceEpoch()));
            once->deleteLater();
        });
    }
    if (qEnvironmentVariableIsSet("KWICK_CAPTURE_TRACE")) {
        qInfo("kwick-capture: bar loaded at %lld ms", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() - QCoreApplication::instance()->property("started").toLongLong()));
    }
    present(m_bar, surface);
    if (qEnvironmentVariableIsSet("KWICK_CAPTURE_TRACE")) {
        qInfo("kwick-capture: bar presented at %lld ms", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() - QCoreApplication::instance()->property("started").toLongLong()));
    }
    Q_EMIT barShown();
}

void App::closeBar()
{
    dismiss(m_bar);
    updateIdle();
}

void App::capture()
{
    const QString mode = m_mode;
    dismiss(m_bar);
    const bool timed = m_timer > 0 && mode != QLatin1String("text") && mode != QLatin1String("color");
    if (timed) {
        m_pendingMode = mode;
        m_countdown = m_timer;
        Q_EMIT countdownChanged();
        showPill();
        m_countdownTimer.start();
        return;
    }
    QTimer::singleShot(m_layered ? 120 : 260, this, [this, mode]() {
        run(mode);
    });
}

void App::trigger(const QString &mode)
{
    const bool hadBar = m_bar;
    dismiss(m_bar);
    if (!m_overlays.isEmpty() || m_countdown > 0) {
        return;
    }
    QTimer::singleShot(hadBar ? 140 : 0, this, [this, mode]() {
        run(mode);
    });
}

void App::cancelCountdown()
{
    m_countdownTimer.stop();
    m_countdown = 0;
    Q_EMIT countdownChanged();
    dismiss(m_pill);
    updateIdle();
}

void App::withDesktop(std::function<void(const Shot &)> next)
{
    m_busy = true;
    m_grabber->desktop(m_pointer, [this, next](const Shot &shot) {
        m_busy = false;
        next(shot);
        updateIdle();
    }, [this](const Failure &failure) {
        m_busy = false;
        showFailure(failure);
        updateIdle();
    });
}

void App::run(const QString &mode)
{
    m_idleTimer.stop();
    if (mode != QLatin1String("color")) {
        m_source = Source();
        m_grabber->activeWindow([this](const Source &source) {
            m_source = source;
        });
    }
    if (mode == QLatin1String("screen")) {
        withDesktop([this](const Shot &shot) {
            finishShot(shot.image);
        });
    } else if (mode == QLatin1String("window")) {
        if (m_grabber->ownWindowPicker()) {
            withDesktop([this](const Shot &shot) {
                m_frozen = shot;
                showOverlay(QStringLiteral("window"));
            });
        } else {
            m_busy = true;
            m_grabber->window(m_pointer, [this](const Shot &shot) {
                m_busy = false;
                finishShot(shot.image);
            }, [this](const Failure &failure) {
                m_busy = false;
                showFailure(failure);
                updateIdle();
            });
        }
    } else if (mode == QLatin1String("selection") || mode == QLatin1String("text") || mode == QLatin1String("recordSelection")) {
        const QString purpose = mode == QLatin1String("selection") ? QStringLiteral("select") : mode == QLatin1String("text") ? QStringLiteral("text") : QStringLiteral("record");
        withDesktop([this, purpose](const Shot &shot) {
            m_frozen = shot;
            showOverlay(purpose);
        });
    } else if (mode == QLatin1String("recordScreen")) {
        QScreen *screen = QGuiApplication::primaryScreen();
        startRecording(false, screen ? screen->geometry() : QRect());
    } else if (mode == QLatin1String("color")) {
        pickColor();
    }
}

void App::pickColor()
{
    const bool portal = m_desktop == QLatin1String("kde") || m_desktop == QLatin1String("gnome");
    if (!portal) {
        withDesktop([this](const Shot &shot) {
            m_frozen = shot;
            showOverlay(QStringLiteral("color"));
        });
        return;
    }
    m_busy = true;
    Portal::call(QStringLiteral("org.freedesktop.portal.Screenshot"), QStringLiteral("PickColor"), {QString()}, {}, [this](uint code, const QVariantMap &results) {
        m_busy = false;
        if (code == 0) {
            const QDBusArgument argument = results.value(QStringLiteral("color")).value<QDBusArgument>();
            double r = 0;
            double g = 0;
            double b = 0;
            argument.beginStructure();
            argument >> r >> g >> b;
            argument.endStructure();
            showColor(QColor::fromRgbF(float(r), float(g), float(b)));
        } else if (results.contains(QStringLiteral("error"))) {
            withDesktop([this](const Shot &shot) {
                m_frozen = shot;
                showOverlay(QStringLiteral("color"));
            });
        }
        updateIdle();
    }, this);
}

void App::showOverlay(const QString &purpose)
{
    closeOverlays();
    m_purpose = purpose;
    ++m_serial;
    const QList<QScreen *> screens = QGuiApplication::screens();
    const QVariantList windows = purpose == QLatin1String("window") ? m_grabber->windows(m_frozen.geometry) : QVariantList();
    for (int i = 0; i < screens.size(); ++i) {
        QScreen *screen = screens.at(i);
        QVariantList local;
        for (const QVariant &value : windows) {
            QVariantMap window = value.toMap();
            const QRect rect(window.value(QStringLiteral("x")).toInt() + m_frozen.geometry.x() - screen->geometry().x(), window.value(QStringLiteral("y")).toInt() + m_frozen.geometry.y() - screen->geometry().y(), window.value(QStringLiteral("w")).toInt(), window.value(QStringLiteral("h")).toInt());
            if (!rect.intersects(QRect(QPoint(0, 0), screen->geometry().size()))) {
                continue;
            }
            window[QStringLiteral("x")] = rect.x();
            window[QStringLiteral("y")] = rect.y();
            local.append(window);
        }
        const QRect pixels = pixelRect(screen->geometry());
        const QVariantMap properties{
            {QStringLiteral("screenIndex"), i},
            {QStringLiteral("purpose"), purpose},
            {QStringLiteral("source"), QStringLiteral("image://capture/frozen/%1/%2").arg(i).arg(m_serial)},
            {QStringLiteral("pixelRatio"), screen->geometry().width() > 0 ? qreal(pixels.width()) / screen->geometry().width() : 1.0},
            {QStringLiteral("windows"), local},
        };
        QPointer<QQuickView> view = makeView(QStringLiteral("Overlay"), properties);
        view->setTitle(QStringLiteral("Capture Selection"));
        Surface surface;
        surface.scope = QStringLiteral("kwick-capture-overlay");
        surface.anchors = LayerShellQt::Window::AnchorTop | LayerShellQt::Window::AnchorBottom | LayerShellQt::Window::AnchorLeft | LayerShellQt::Window::AnchorRight;
        surface.keyboard = true;
        surface.exclusive = true;
        surface.fill = true;
        surface.screen = screen;
        present(view, surface);
        m_overlays.append(view);
    }
}

void App::releaseFrozen()
{
    QTimer::singleShot(1500, this, [this]() {
        if (m_overlays.isEmpty()) {
            m_frozen = Shot();
        }
    });
}

void App::closeOverlays()
{
    for (QPointer<QQuickView> &view : m_overlays) {
        dismiss(view);
    }
    m_overlays.clear();
}

void App::overlayCancel()
{
    closeOverlays();
    releaseFrozen();
    updateIdle();
}

void App::overlayDone(int screenIndex, qreal x, qreal y, qreal w, qreal h)
{
    const QList<QScreen *> screens = QGuiApplication::screens();
    if (screenIndex < 0 || screenIndex >= screens.size()) {
        overlayCancel();
        return;
    }
    const QRectF global = QRectF(x, y, w, h).translated(screens.at(screenIndex)->geometry().topLeft());
    const QRect pixels = pixelRect(global);
    const QString purpose = m_purpose;
    const QImage image = pixels.isEmpty() ? QImage() : m_frozen.image.copy(pixels);
    if (purpose == QLatin1String("select") && !pixels.isEmpty()) {
        m_lastRegion = global;
        KConfigGroup(m_config, QStringLiteral("Capture")).writeEntry("LastRegion", QList<qreal>{global.x(), global.y(), global.width(), global.height()});
        m_config->sync();
    }
    closeOverlays();
    releaseFrozen();
    if (purpose == QLatin1String("record")) {
        QTimer::singleShot(m_layered ? 60 : 200, this, [this, global]() {
            startRecording(true, global.toAlignedRect());
        });
    } else if (!image.isNull() && purpose == QLatin1String("text")) {
        recognize(image);
    } else if (!image.isNull()) {
        finishShot(image);
    }
    updateIdle();
}

QColor App::colorAt(int screenIndex, qreal x, qreal y) const
{
    const QList<QScreen *> screens = QGuiApplication::screens();
    if (screenIndex < 0 || screenIndex >= screens.size() || m_frozen.image.isNull()) {
        return {};
    }
    const QRect pixel = pixelRect(QRectF(QPointF(x, y) + screens.at(screenIndex)->geometry().topLeft(), QSizeF(0.01, 0.01)));
    if (!m_frozen.image.rect().contains(pixel.topLeft())) {
        return {};
    }
    return m_frozen.image.pixelColor(pixel.topLeft());
}

void App::overlayPoint(int screenIndex, qreal x, qreal y)
{
    const QColor color = colorAt(screenIndex, x, y);
    closeOverlays();
    releaseFrozen();
    if (color.isValid()) {
        showColor(color);
    }
    updateIdle();
}

QString App::folder(bool video) const
{
    QString path;
    if (m_saveTo == QLatin1String("desktop")) {
        path = QStandardPaths::writableLocation(QStandardPaths::DesktopLocation);
    } else if (video) {
        path = m_store->videoFolder();
    } else {
        path = m_store->imageFolder();
    }
    QDir().mkpath(path);
    return path;
}

bool App::isTemporary(const QString &path) const
{
    return path.startsWith(cacheDir()) || path.startsWith(dataDir() + QStringLiteral("/files/"));
}

QStringList App::actionsFor(const QString &type, const QVariantMap &flow) const
{
    if (!flow.isEmpty()) {
        return flow.value(QStringLiteral("actions")).toStringList();
    }
    return m_store->actions(type);
}

QString App::recordHistory(HistoryEntry entry, const QImage &preview)
{
    if (!m_store->historyEnabled() && !entry.temporary) {
        return {};
    }
    if (entry.app.isEmpty() && entry.title.isEmpty()) {
        entry.app = m_source.app;
        entry.title = m_source.title;
    }
    const QString id = history()->add(entry, preview);
    pruneHistory();
    return id;
}

QString App::stamp(const QString &kind) const
{
    const QDateTime now = QDateTime::currentDateTime();
    return QStringLiteral("%1 %2 at %3").arg(kind, now.toString(QStringLiteral("yyyy-MM-dd")), now.toString(QStringLiteral("HH.mm.ss")));
}

QString App::uniquePath(const QString &directory, const QString &stem, const QString &extension) const
{
    QString path = QStringLiteral("%1/%2.%3").arg(directory, stem, extension);
    for (int i = 2; QFileInfo::exists(path); ++i) {
        path = QStringLiteral("%1/%2 (%3).%4").arg(directory, stem).arg(i).arg(extension);
    }
    return path;
}

void App::finishShot(const QImage &image)
{
    if (image.isNull()) {
        return;
    }
    const QVariantMap flow = std::exchange(m_workflow, {});
    const QStringList actions = actionsFor(QStringLiteral("image"), flow);
    m_last = image;
    m_lastVideo = false;
    m_lastTemporary = m_saveTo == QLatin1String("clipboard");
    const bool copy = actions.contains(QStringLiteral("copy")) || m_lastTemporary;
    NameContext context;
    context.time = QDateTime::currentDateTime();
    context.kind = QStringLiteral("Screenshot");
    context.app = m_source.app;
    context.title = m_source.title;
    context.size = image.size();
    const QString pattern = m_store->imagePattern();
    if (pattern.contains(QLatin1String("{counter"))) {
        context.counter = m_store->nextCounter();
    }
    const QString relative = Naming::expand(pattern, context);
    const QString base = m_lastTemporary ? history()->filesDir() : folder(false);
    const QFileInfo target(base + QLatin1Char('/') + relative);
    QDir().mkpath(target.absolutePath());
    const QString path = Naming::unique(target.absolutePath(), target.fileName(), QStringLiteral("png"));
    m_lastPath = path;
    m_lastId.clear();
    QFile placeholder(path);
    placeholder.open(QIODevice::WriteOnly);
    placeholder.close();
    m_busy = true;
    const int serial = m_serial + 1;
    QPointer<App> self(this);
    QThreadPool::globalInstance()->start([self, image, path, copy, actions, flow, serial]() {
        const QByteArray png = encodePng(image);
        QSaveFile file(path);
        if (file.open(QIODevice::WriteOnly)) {
            file.write(png);
            file.commit();
        }
        QMetaObject::invokeMethod(qApp, [self, png, image, path, copy, actions, flow, serial]() {
            if (!self) {
                return;
            }
            self->m_busy = false;
            if (copy) {
                self->copyImage(png, image);
            }
            HistoryEntry entry;
            entry.kind = QStringLiteral("image");
            entry.path = path;
            entry.size = image.size();
            entry.bytes = png.size();
            entry.temporary = self->isTemporary(path);
            const QString id = self->recordHistory(entry, image);
            if (self->m_serial == serial && path == self->m_lastPath) {
                self->m_lastId = id;
                Q_EMIT self->thumbChanged();
            }
            self->afterShot(actions, flow, path, image, id);
            self->updateIdle();
        }, Qt::QueuedConnection);
    });
    if (actions.contains(QStringLiteral("thumbnail"))) {
        showThumb();
    } else {
        ++m_serial;
        Q_EMIT thumbChanged();
    }
}

void App::afterShot(const QStringList &actions, const QVariantMap &flow, const QString &path, const QImage &image, const QString &id)
{
    if (actions.contains(QStringLiteral("copyPath"))) {
        copyText(path);
    }
    if (actions.contains(QStringLiteral("markup"))) {
        openMarkup(path, image);
    }
    if (actions.contains(QStringLiteral("photo"))) {
        openPhoto(path);
    }
    if (actions.contains(QStringLiteral("pin"))) {
        pinImage(image, path);
    }
    if (actions.contains(QStringLiteral("ocr"))) {
        recognize(image);
    }
    if (actions.contains(QStringLiteral("command"))) {
        const QString command = flow.isEmpty() ? m_store->command(QStringLiteral("image")) : flow.value(QStringLiteral("command")).toString();
        runCommand(command, path, QString(), QString());
    }
    if (actions.contains(QStringLiteral("upload"))) {
        startUpload(id, path, QString(), QStringLiteral("image"), flow.value(QStringLiteral("destination")).toString());
    }
}

void App::afterRecording(const QString &path)
{
    const QVariantMap flow = std::exchange(m_recordFlow, {});
    const QStringList actions = actionsFor(QStringLiteral("video"), flow);
    m_lastPath = path;
    m_lastVideo = true;
    m_lastTemporary = false;
    m_last = QImage();
    HistoryEntry entry;
    entry.kind = QStringLiteral("video");
    entry.path = path;
    m_lastId = recordHistory(entry, QImage());
    if (actions.contains(QStringLiteral("thumbnail"))) {
        showThumb();
    }
    if (actions.contains(QStringLiteral("copyPath"))) {
        copyText(path);
    }
    if (actions.contains(QStringLiteral("open"))) {
        openFile(path);
    }
    if (actions.contains(QStringLiteral("command"))) {
        runCommand(flow.isEmpty() ? m_store->command(QStringLiteral("video")) : flow.value(QStringLiteral("command")).toString(), path, QString(), QString());
    }
    if (actions.contains(QStringLiteral("upload"))) {
        startUpload(m_lastId, path, QString(), QStringLiteral("video"), flow.value(QStringLiteral("destination")).toString());
    }
}

void App::afterText(const QString &text, const QImage &source, int lines)
{
    const QVariantMap flow = std::exchange(m_textFlow, {});
    const QStringList actions = actionsFor(QStringLiteral("text"), flow);
    HistoryEntry entry;
    entry.kind = QStringLiteral("text");
    entry.text = text;
    const QString id = recordHistory(entry, source);
    const bool copy = actions.contains(QStringLiteral("copy"));
    if (copy) {
        copyText(text);
    }
    if (actions.contains(QStringLiteral("command"))) {
        runCommand(flow.isEmpty() ? m_store->command(QStringLiteral("text")) : flow.value(QStringLiteral("command")).toString(), QString(), text, QString());
    }
    if (actions.contains(QStringLiteral("upload"))) {
        startUpload(id, QString(), text, QStringLiteral("text"), flow.value(QStringLiteral("destination")).toString());
        return;
    }
    const QString first = text.section(QLatin1Char('\n'), 0, 0);
    if (copy) {
        showToast(lines == 1 ? QStringLiteral("Copied 1 line of text") : QStringLiteral("Copied %1 lines of text").arg(lines), first, QStringLiteral("text"));
    } else {
        showToast(lines == 1 ? QStringLiteral("Found 1 line of text") : QStringLiteral("Found %1 lines of text").arg(lines), first, QStringLiteral("text"));
    }
}

void App::copyImage(const QByteArray &png, const QImage &image)
{
    if (Grabber::hasTool(QStringLiteral("wl-copy")) && QGuiApplication::platformName().startsWith(QLatin1String("wayland"))) {
        auto *process = new QProcess(this);
        process->setStandardOutputFile(QProcess::nullDevice());
        process->setStandardErrorFile(QProcess::nullDevice());
        connect(process, &QProcess::finished, process, &QObject::deleteLater);
        process->start(QStringLiteral("wl-copy"), {QStringLiteral("-t"), QStringLiteral("image/png")});
        process->write(png);
        process->closeWriteChannel();
    } else {
        QGuiApplication::clipboard()->setImage(image);
    }
}

void App::copyText(const QString &text)
{
    if (Grabber::hasTool(QStringLiteral("wl-copy")) && QGuiApplication::platformName().startsWith(QLatin1String("wayland"))) {
        auto *process = new QProcess(this);
        process->setStandardOutputFile(QProcess::nullDevice());
        process->setStandardErrorFile(QProcess::nullDevice());
        connect(process, &QProcess::finished, process, &QObject::deleteLater);
        process->start(QStringLiteral("wl-copy"), {QStringLiteral("-t"), QStringLiteral("text/plain;charset=utf-8")});
        process->write(text.toUtf8());
        process->closeWriteChannel();
    } else {
        QGuiApplication::clipboard()->setText(text);
    }
}

void App::copyString(const QString &text)
{
    copyText(text);
    Q_EMIT flashCopied(text);
}

void App::showThumb()
{
    ++m_serial;
    Q_EMIT thumbChanged();
    dismiss(m_toast);
    if (!m_thumb) {
        m_thumb = makeView(QStringLiteral("Thumb"), {{QStringLiteral("edge"), m_layered ? 0 : 20}});
        m_thumb->setTitle(QStringLiteral("Capture Thumbnail"));
        Surface surface;
        surface.scope = QStringLiteral("kwick-capture-thumbnail");
        surface.anchors = LayerShellQt::Window::AnchorBottom | LayerShellQt::Window::AnchorRight;
        surface.margins = QMargins(0, 0, 4, 4);
        surface.size = QSize(340, 320);
        surface.overlay = true;
        present(m_thumb, surface);
    }
    m_thumbTimer.start(5000);
}

void App::thumbHold(bool hold)
{
    if (hold) {
        m_thumbTimer.stop();
    } else if (m_thumb) {
        m_thumbTimer.start(2500);
    }
}

void App::thumbDismiss()
{
    m_thumbTimer.stop();
    dismiss(m_thumb);
    updateIdle();
}

void App::thumbShare()
{
    m_thumbTimer.stop();
    dismiss(m_thumb);
    if (!m_lastPath.isEmpty()) {
        QProcess::startDetached(QStringLiteral("kwick-nearby"), {QStringLiteral("--share"), m_lastPath});
    }
    updateIdle();
}

void App::thumbOpen()
{
    m_thumbTimer.stop();
    dismiss(m_thumb);
    if (m_lastVideo) {
        openFile(m_lastPath);
    } else {
        openMarkup(m_lastPath, m_last);
    }
    updateIdle();
}

void App::openFile(const QString &path)
{
    if (Grabber::hasTool(QStringLiteral("xdg-open"))) {
        QProcess::startDetached(QStringLiteral("xdg-open"), {path});
    } else if (Grabber::hasTool(QStringLiteral("kde-open"))) {
        QProcess::startDetached(QStringLiteral("kde-open"), {path});
    } else if (Grabber::hasTool(QStringLiteral("gio"))) {
        QProcess::startDetached(QStringLiteral("gio"), {QStringLiteral("open"), path});
    }
}

void App::showToast(const QString &title, const QString &body, const QString &icon, const QString &action, qreal progress, int timeout)
{
    m_toastTitle = title;
    m_toastBody = body;
    m_toastIcon = icon;
    m_toastAction = action;
    m_toastProgress = progress;
    Q_EMIT toastChanged();
    if (!m_toast) {
        m_toast = makeView(QStringLiteral("Toast"), {{QStringLiteral("edge"), m_layered ? 0 : 20}});
        m_toast->setTitle(QStringLiteral("Capture"));
        Surface surface;
        surface.scope = QStringLiteral("kwick-capture-toast");
        surface.anchors = LayerShellQt::Window::AnchorBottom | LayerShellQt::Window::AnchorRight;
        surface.margins = QMargins(0, 0, 4, 4);
        surface.size = QSize(420, 200);
        surface.keyboard = !action.isEmpty();
        present(m_toast, surface);
    }
    if (timeout > 0) {
        m_toastTimer.start(timeout);
    } else {
        m_toastTimer.stop();
    }
}

void App::toastHold(bool hold)
{
    if (hold) {
        if (m_toastTimer.isActive()) {
            m_toastTimer.stop();
        }
    } else if (m_toast && m_toastAction.isEmpty() && m_toastProgress < 0) {
        m_toastTimer.start(2000);
    }
}

void App::toastAccept()
{
    std::function<void()> callback = std::move(m_toastCallback);
    m_toastCallback = nullptr;
    if (callback) {
        callback();
    } else {
        toastDismiss();
    }
}

void App::toastDismiss()
{
    if (m_installer) {
        return;
    }
    m_toastCallback = nullptr;
    m_toastTimer.stop();
    dismiss(m_toast);
    updateIdle();
}

void App::showFailure(const Failure &failure)
{
    if (failure.cancelled || failure.message.isEmpty()) {
        return;
    }
    QString body = failure.message;
    if (!failure.package.isEmpty()) {
        body += QStringLiteral("\nInstall it with: sudo apt install %1").arg(failure.package);
    }
    showToast(QStringLiteral("Capture"), body, QStringLiteral("close"), QString(), -1, 9000);
}

void App::recognize(const QImage &image)
{
    if (!Grabber::hasTool(QStringLiteral("tesseract"))) {
        m_pendingOcr = image;
        m_toastCallback = [this]() {
            installOcr();
        };
        showToast(QStringLiteral("Copy Text needs Tesseract"), QStringLiteral("Install the on-device text recognizer? It is about 10 MB and runs offline."), QStringLiteral("text"), QStringLiteral("Install"), -1, 0);
        return;
    }
    QImage prepared = image.convertToFormat(QImage::Format_Grayscale8);
    qint64 sum = 0;
    for (int y = 0; y < prepared.height(); y += 2) {
        const uchar *line = prepared.constScanLine(y);
        for (int x = 0; x < prepared.width(); x += 2) {
            sum += line[x];
        }
    }
    const qint64 samples = qMax<qint64>(1, qint64((prepared.height() + 1) / 2) * ((prepared.width() + 1) / 2));
    if (sum / samples < 110) {
        prepared.invertPixels();
    }
    if (prepared.width() < 2400 && prepared.height() < 2400) {
        prepared = prepared.scaled(prepared.size() * 2, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
    }
    QStringList languages{QStringLiteral("eng")};
    const QString extra = qEnvironmentVariable("KWICK_CAPTURE_OCR_LANGS");
    if (!extra.isEmpty()) {
        languages = extra.split(QLatin1Char('+'), Qt::SkipEmptyParts);
    }
    auto *process = new QProcess(this);
    m_busy = true;
    connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) {
            process->deleteLater();
            m_busy = false;
            showToast(QStringLiteral("Copy Text"), QStringLiteral("Tesseract could not be started."), QStringLiteral("close"));
        }
    });
    const QImage source = image;
    connect(process, &QProcess::finished, this, [this, process, source](int code) {
        process->deleteLater();
        m_busy = false;
        const QString raw = QString::fromUtf8(process->readAllStandardOutput());
        QStringList lines;
        for (QString line : raw.split(QLatin1Char('\n'))) {
            line = line.trimmed();
            if (!line.isEmpty() || (!lines.isEmpty() && !lines.last().isEmpty())) {
                lines.append(line);
            }
        }
        while (!lines.isEmpty() && lines.last().isEmpty()) {
            lines.removeLast();
        }
        const QString text = lines.join(QLatin1Char('\n'));
        if (code != 0 && text.isEmpty()) {
            showToast(QStringLiteral("Copy Text"), QString::fromUtf8(process->readAllStandardError()).trimmed().section(QLatin1Char('\n'), 0, 0), QStringLiteral("close"));
        } else if (text.isEmpty()) {
            showToast(QStringLiteral("No text found"), QStringLiteral("Try selecting a larger area around the text."), QStringLiteral("text"));
        } else {
            int count = 0;
            for (const QString &line : std::as_const(lines)) {
                count += line.isEmpty() ? 0 : 1;
            }
            afterText(text, source, count);
        }
        updateIdle();
    });
    process->start(QStringLiteral("tesseract"), {QStringLiteral("stdin"), QStringLiteral("stdout"), QStringLiteral("-l"), languages.join(QLatin1Char('+')), QStringLiteral("--psm"), QStringLiteral("3")});
    process->write(encodePng(prepared));
    process->closeWriteChannel();
}

void App::installOcr()
{
    if (m_installer) {
        return;
    }
    if (!Grabber::hasTool(QStringLiteral("pkexec"))) {
        showFailure({QStringLiteral("Administrator access is needed to install Tesseract."), QStringLiteral("tesseract-ocr tesseract-ocr-eng")});
        return;
    }
    auto *process = new QProcess(this);
    m_installer = process;
    showToast(QStringLiteral("Installing Tesseract"), QStringLiteral("Waiting for permission"), QStringLiteral("text"), QString(), 0.02, 0);
    connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) {
            process->deleteLater();
            m_installer = nullptr;
            m_pendingOcr = QImage();
            showFailure({QStringLiteral("The installer could not be started."), QStringLiteral("tesseract-ocr tesseract-ocr-eng")});
        }
    });
    auto counts = std::make_shared<std::array<int, 4>>(std::array<int, 4>{0, 0, 0, 0});
    connect(process, &QProcess::readyReadStandardOutput, this, [this, process, counts]() {
        static const QRegularExpression totals(QStringLiteral("(Upgrading|Installing): (\\d+)"));
        while (process->canReadLine()) {
            const QString line = QString::fromUtf8(process->readLine()).trimmed();
            if (qEnvironmentVariableIsSet("KWICK_CAPTURE_TRACE")) {
                qInfo("kwick-capture: apt %lld %s", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() % 100000), qPrintable(line.left(80)));
            }
            auto &[total, fetched, unpacked, configured] = *counts;
            if (line.startsWith(QLatin1String("Summary:")) || line.contains(QLatin1String("Upgrading:"))) {
                int sum = 0;
                for (auto match = totals.globalMatch(line); match.hasNext();) {
                    sum += match.next().captured(2).toInt();
                }
                if (sum > 0) {
                    total = sum;
                }
                continue;
            }
            if (line.startsWith(QLatin1String("Get:"))) {
                ++fetched;
                m_toastBody = QStringLiteral("Downloading");
            } else if (line.startsWith(QLatin1String("Unpacking "))) {
                ++unpacked;
                m_toastBody = QStringLiteral("Installing");
            } else if (line.startsWith(QLatin1String("Setting up "))) {
                ++configured;
                m_toastBody = QStringLiteral("Setting up");
            } else if (line.startsWith(QLatin1String("Hit:")) || line.startsWith(QLatin1String("Reading package lists"))) {
                m_toastBody = QStringLiteral("Checking for packages");
            } else {
                continue;
            }
            const qreal all = qMax(1, total > 0 ? total : qMax(fetched, qMax(unpacked, configured)) + 1);
            m_toastProgress = qBound(0.04, 0.5 * fetched / all + 0.25 * unpacked / all + 0.25 * configured / all, 0.98);
            Q_EMIT toastChanged();
        }
    });
    connect(process, &QProcess::finished, this, [this, process](int code) {
        process->deleteLater();
        m_installer = nullptr;
        if (qEnvironmentVariableIsSet("KWICK_CAPTURE_TRACE")) {
            qInfo("kwick-capture: installer exited %d: %s", code, process->readAllStandardError().right(400).constData());
        }
        if (code == 0 && Grabber::hasTool(QStringLiteral("tesseract"))) {
            const QImage pending = m_pendingOcr;
            m_pendingOcr = QImage();
            if (!pending.isNull()) {
                recognize(pending);
            } else {
                showToast(QStringLiteral("Tesseract is installed"), QStringLiteral("Copy Text is ready."), QStringLiteral("text"));
            }
        } else if (code == 126 || code == 127) {
            m_pendingOcr = QImage();
            showToast(QStringLiteral("Installation cancelled"), QStringLiteral("Copy Text needs tesseract-ocr."), QStringLiteral("close"));
        } else {
            m_pendingOcr = QImage();
            showToast(QStringLiteral("Installation failed"), QStringLiteral("Try: sudo apt install tesseract-ocr tesseract-ocr-eng"), QStringLiteral("close"), QString(), -1, 9000);
        }
        updateIdle();
    });
    const QString packages = QStringLiteral("tesseract-ocr tesseract-ocr-eng");
    const QString script = QStringLiteral("export DEBIAN_FRONTEND=noninteractive LC_ALL=C; B=; command -v stdbuf >/dev/null && B='stdbuf -oL'; $B apt-get install -y %1 || { $B apt-get update && $B apt-get install -y %1; }").arg(packages);
    process->start(QStringLiteral("pkexec"), {QStringLiteral("/bin/sh"), QStringLiteral("-c"), script});
}

void App::showColor(const QColor &color)
{
    m_picked = color;
    const QString hex = color.name(QColor::HexRgb).toUpper();
    m_recent.removeAll(hex);
    m_recent.prepend(hex);
    while (m_recent.size() > 8) {
        m_recent.removeLast();
    }
    KConfigGroup(m_config, QStringLiteral("Colors")).writeEntry("Recent", m_recent);
    m_config->sync();
    Q_EMIT pickedChanged();
    copyText(hex);
    if (!m_color) {
        m_color = makeView(QStringLiteral("ColorPanel"), {});
        m_color->setTitle(QStringLiteral("Color"));
        m_color->setColor(m_dark ? QColor(0x1e, 0x1e, 0x1e) : QColor(0xf5, 0xf5, 0xf5));
        m_color->resize(320, 384);
        m_color->setMinimumSize(QSize(300, 360));
        connect(m_color, &QWindow::visibleChanged, this, [this](bool visible) {
            if (!visible) {
                m_color->deleteLater();
                m_color = nullptr;
                updateIdle();
            }
        });
        m_color->show();
    }
    m_color->raise();
    m_color->requestActivate();
}

void App::choose(const QString &hex)
{
    const QColor color = QColor::fromString(hex);
    if (!color.isValid()) {
        return;
    }
    m_picked = color;
    Q_EMIT pickedChanged();
    copyText(color.name(QColor::HexRgb).toUpper());
}

void App::showPill()
{
    if (m_pill) {
        return;
    }
    m_pill = makeView(QStringLiteral("Pill"), {{QStringLiteral("edge"), m_layered ? 0 : 10}});
    m_pill->setTitle(QStringLiteral("Capture"));
    Surface surface;
    surface.scope = QStringLiteral("kwick-capture-status");
    surface.anchors = LayerShellQt::Window::AnchorTop;
    surface.margins = QMargins(0, 6, 0, 0);
    surface.size = QSize(380, 84);
    present(m_pill, surface);
}

void App::startRecording(bool region, const QRect &area)
{
    if (recording()) {
        return;
    }
    Recorder::Request request;
    request.region = region;
    request.area = area;
    QScreen *screen = QGuiApplication::screenAt(area.center());
    if (!screen) {
        screen = QGuiApplication::primaryScreen();
    }
    request.screen = screen ? screen->geometry() : area;
    request.scale = screen ? screen->devicePixelRatio() : 1;
    request.microphone = m_microphone;
    request.pointer = true;
    NameContext context;
    context.time = QDateTime::currentDateTime();
    context.kind = QStringLiteral("Screen Recording");
    context.app = m_source.app;
    context.title = m_source.title;
    context.size = area.size();
    const QString pattern = m_store->videoPattern();
    if (pattern.contains(QLatin1String("{counter"))) {
        context.counter = m_store->nextCounter();
    }
    const QFileInfo target(folder(true) + QLatin1Char('/') + Naming::expand(pattern, context));
    QDir().mkpath(target.absolutePath());
    request.folder = target.absolutePath();
    request.stem = target.fileName();
    m_recorder->start(request);
}

void App::stopRecording()
{
    m_recorder->stop();
}

void App::openMarkup(const QString &path, const QImage &image)
{
    QImage source = image.isNull() ? QImage(path) : image;
    if (source.isNull()) {
        showToast(QStringLiteral("Markup"), QStringLiteral("The image could not be opened."), QStringLiteral("close"));
        return;
    }
    const bool temporary = isTemporary(path);
    const qint64 begin = QDateTime::currentMSecsSinceEpoch();
    const bool trace = qEnvironmentVariableIsSet("KWICK_CAPTURE_TRACE");
    QPointer<QQuickView> view = makeView(QStringLiteral("Markup"), {{QStringLiteral("path"), path}, {QStringLiteral("temporary"), temporary}});
    if (trace) {
        qInfo("kwick-capture: markup loaded in %lld ms", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() - begin));
    }
    view->setTitle(QFileInfo(path).completeBaseName());
    view->setColor(m_dark ? QColor(0x1e, 0x1e, 0x1e) : QColor(0xf5, 0xf5, 0xf5));
    if (auto *canvas = view->rootObject() ? view->rootObject()->findChild<MarkupCanvas *>(QStringLiteral("canvas")) : nullptr) {
        canvas->setImage(source);
    }
    QScreen *screen = QGuiApplication::primaryScreen();
    const QSize room = screen ? screen->availableGeometry().size() * 0.86 : QSize(1200, 800);
    QSize size = source.size() / (screen ? screen->devicePixelRatio() : 1.0);
    size = size.grownBy(QMargins(24, 76, 24, 24));
    const QSize floorSize = QSize(860, 520).boundedTo(room);
    const QSize minSize = QSize(360, 400).boundedTo(room);
    size = size.boundedTo(room).expandedTo(floorSize);
    view->resize(size);
    view->setMinimumSize(minSize);
    m_markups.append(view);
    if (trace) {
        auto *once = new QObject(view);
        connect(view, &QQuickWindow::frameSwapped, once, [once, begin]() {
            qInfo("kwick-capture: markup frame after %lld ms", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() - begin));
            once->deleteLater();
        });
    }
    connect(view, &QWindow::visibleChanged, this, [this, view](bool visible) {
        if (!visible && view) {
            view->deleteLater();
            m_markups.removeAll(view);
            updateIdle();
        }
    });
    view->show();
    if (trace) {
        qInfo("kwick-capture: markup shown in %lld ms", static_cast<long long>(QDateTime::currentMSecsSinceEpoch() - begin));
    }
    view->requestActivate();
}

void App::markupClose(QWindow *window)
{
    if (window) {
        window->close();
    }
}

void App::markupCopy(QQuickItem *item)
{
    auto *canvas = qobject_cast<MarkupCanvas *>(item);
    if (!canvas) {
        return;
    }
    const QImage image = canvas->render();
    copyImage(encodePng(image), image);
    Q_EMIT flashCopied(QStringLiteral("image"));
}

void App::markupSave(QQuickItem *item, const QString &path)
{
    auto *canvas = qobject_cast<MarkupCanvas *>(item);
    if (!canvas) {
        return;
    }
    if (path.isEmpty() || isTemporary(path)) {
        markupSaveAs(item, path);
        return;
    }
    if (!canvas->saveTo(path)) {
        showToast(QStringLiteral("Markup"), QStringLiteral("The image could not be saved."), QStringLiteral("close"));
    }
}

void App::saveDialog(const QString &suggested, std::function<void(const QString &)> done)
{
    QString directory = folder(false);
    QByteArray folderBytes = directory.toUtf8();
    folderBytes.append('\0');
    const QVariantMap options{
        {QStringLiteral("current_name"), suggested},
        {QStringLiteral("current_folder"), folderBytes},
        {QStringLiteral("modal"), true},
    };
    Portal::call(QStringLiteral("org.freedesktop.portal.FileChooser"), QStringLiteral("SaveFile"), {QString(), QStringLiteral("Save Image")}, options, [this, done, directory, suggested](uint code, const QVariantMap &results) {
        if (code == 0) {
            const QStringList uris = results.value(QStringLiteral("uris")).toStringList();
            if (!uris.isEmpty()) {
                done(QUrl(uris.first()).toLocalFile());
            }
        } else if (results.contains(QStringLiteral("error"))) {
            done(uniquePath(directory, QFileInfo(suggested).completeBaseName(), QStringLiteral("png")));
        }
    }, this);
}

void App::markupSaveAs(QQuickItem *item, const QString &path)
{
    QPointer<MarkupCanvas> canvas = qobject_cast<MarkupCanvas *>(item);
    if (!canvas) {
        return;
    }
    const QString name = path.isEmpty() ? stamp(QStringLiteral("Screenshot")) + QStringLiteral(".png") : QFileInfo(path).fileName();
    saveDialog(name, [this, canvas](const QString &target) {
        if (!canvas || target.isEmpty()) {
            return;
        }
        if (!canvas->saveTo(target)) {
            showToast(QStringLiteral("Markup"), QStringLiteral("The image could not be saved."), QStringLiteral("close"));
            return;
        }
        if (auto *window = canvas->window()) {
            window->setTitle(QFileInfo(target).completeBaseName());
            if (auto *view = qobject_cast<QQuickView *>(window); view && view->rootObject()) {
                view->rootObject()->setProperty("path", target);
                view->rootObject()->setProperty("temporary", false);
            }
        }
    });
}

void App::markupShare(QQuickItem *item, const QString &path)
{
    auto *canvas = qobject_cast<MarkupCanvas *>(item);
    if (canvas && canvas->modified() && !path.isEmpty() && !isTemporary(path)) {
        canvas->saveTo(path);
    } else if (canvas && isTemporary(path)) {
        canvas->saveTo(path);
    }
    revealFile(path);
}

void App::revealFile(const QString &path)
{
    QDBusMessage message = QDBusMessage::createMethodCall(QStringLiteral("org.freedesktop.FileManager1"), QStringLiteral("/org/freedesktop/FileManager1"), QStringLiteral("org.freedesktop.FileManager1"), QStringLiteral("ShowItems"));
    message << QStringList{QUrl::fromLocalFile(path).toString()} << QString();
    const QDBusMessage reply = QDBusConnection::sessionBus().call(message, QDBus::Block, 3000);
    if (reply.type() != QDBusMessage::ReplyMessage) {
        openFile(QFileInfo(path).absolutePath());
    }
}

void App::openUrl(const QString &url)
{
    if (url.isEmpty()) {
        return;
    }
    openFile(url);
}

QImage App::videoFrame(const QString &path) const
{
    QProcess process;
    if (Grabber::hasTool(QStringLiteral("ffmpeg"))) {
        process.start(QStringLiteral("ffmpeg"), {QStringLiteral("-v"), QStringLiteral("error"), QStringLiteral("-ss"), QStringLiteral("0.4"), QStringLiteral("-i"), path, QStringLiteral("-frames:v"), QStringLiteral("1"),
                                                 QStringLiteral("-vf"), QStringLiteral("scale=480:-2"), QStringLiteral("-f"), QStringLiteral("image2pipe"), QStringLiteral("-vcodec"), QStringLiteral("png"), QStringLiteral("-")});
    } else if (Grabber::hasTool(QStringLiteral("ffmpegthumbnailer"))) {
        process.start(QStringLiteral("ffmpegthumbnailer"), {QStringLiteral("-i"), path, QStringLiteral("-o"), QStringLiteral("-"), QStringLiteral("-c"), QStringLiteral("png"), QStringLiteral("-s"), QStringLiteral("480")});
    } else if (Grabber::hasTool(QStringLiteral("gst-launch-1.0"))) {
        process.start(QStringLiteral("gst-launch-1.0"), {QStringLiteral("-q"), QStringLiteral("filesrc"), QStringLiteral("location=") + path, QStringLiteral("!"), QStringLiteral("decodebin"), QStringLiteral("!"), QStringLiteral("videoconvert"), QStringLiteral("!"),
                                                       QStringLiteral("videoscale"), QStringLiteral("!"), QStringLiteral("video/x-raw,width=480,pixel-aspect-ratio=1/1"), QStringLiteral("!"), QStringLiteral("pngenc"), QStringLiteral("snapshot=true"), QStringLiteral("!"), QStringLiteral("fdsink"), QStringLiteral("fd=1")});
    } else {
        return {};
    }
    if (!process.waitForFinished(15000)) {
        process.kill();
        process.waitForFinished(1000);
        return {};
    }
    return QImage::fromData(process.readAllStandardOutput());
}

QQuickView *App::openWindow(QPointer<QQuickView> &slot, const QString &type, const QString &title, const QSize &size, const QSize &minimum, const QVariantMap &properties)
{
    if (slot) {
        for (auto it = properties.begin(); it != properties.end(); ++it) {
            if (slot->rootObject()) {
                slot->rootObject()->setProperty(it.key().toUtf8().constData(), it.value());
            }
        }
        slot->show();
        slot->raise();
        slot->requestActivate();
        return slot;
    }
    QQuickView *view = makeView(type, properties);
    view->setTitle(title);
    view->setColor(m_dark ? QColor(0x1e, 0x1e, 0x1e) : QColor(0xf5, 0xf5, 0xf5));
    QScreen *screen = QGuiApplication::primaryScreen();
    QSize fitted = size;
    if (screen) {
        fitted = fitted.boundedTo(screen->availableGeometry().size() * 0.94);
    }
    view->resize(fitted.expandedTo(minimum.boundedTo(fitted)));
    view->setMinimumSize(minimum.boundedTo(fitted));
    slot = view;
    QPointer<QQuickView> guard(view);
    connect(view, &QWindow::visibleChanged, this, [this, guard](bool visible) {
        if (!visible && guard) {
            guard->deleteLater();
            QTimer::singleShot(0, this, [this]() {
                updateIdle();
            });
        }
    });
    view->show();
    view->requestActivate();
    m_idleTimer.stop();
    const QString snapshot = qEnvironmentVariable("KWICK_SNAPSHOT");
    if (!snapshot.isEmpty()) {
        QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_SNAPSHOT_DELAY") + 600, view, [view, snapshot]() {
            view->grabWindow().save(snapshot);
            QCoreApplication::exit(0);
        });
    }
    return view;
}

void App::openHistory()
{
    history();
    openWindow(m_historyWindow, QStringLiteral("History"), QStringLiteral("Capture History"), QSize(1060, 700), QSize(340, 400), {});
}

void App::openSettings(const QString &page)
{
    QVariantMap properties;
    if (!page.isEmpty()) {
        properties.insert(QStringLiteral("page"), page);
    }
    if (qEnvironmentVariableIsSet("KWICK_CAPTURE_DEMO") && !m_settingsWindow) {
        properties.insert(QStringLiteral("demo"), qEnvironmentVariable("KWICK_CAPTURE_DEMO"));
    }
    openWindow(m_settingsWindow, QStringLiteral("Settings"), QStringLiteral("Capture Settings"), QSize(900, 680), QSize(340, 400), properties);
}

void App::closeWindow(QWindow *window)
{
    if (window) {
        window->close();
    }
}

void App::copyEntry(const QString &id)
{
    const HistoryEntry entry = history()->entry(id);
    if (entry.id.isEmpty()) {
        return;
    }
    if (entry.kind == QLatin1String("text")) {
        copyText(entry.text);
        Q_EMIT flashCopied(QStringLiteral("text"));
    } else if (entry.kind == QLatin1String("image")) {
        const QImage image(entry.path);
        if (image.isNull()) {
            Q_EMIT message(QStringLiteral("The image could not be read."), true);
            return;
        }
        QFile file(entry.path);
        QByteArray png;
        if (entry.path.endsWith(QLatin1String(".png"), Qt::CaseInsensitive) && file.open(QIODevice::ReadOnly)) {
            png = file.readAll();
        } else {
            png = encodePng(image);
        }
        copyImage(png, image);
        Q_EMIT flashCopied(QStringLiteral("image"));
    } else {
        auto *mime = new QMimeData;
        mime->setUrls({QUrl::fromLocalFile(entry.path)});
        QGuiApplication::clipboard()->setMimeData(mime);
        Q_EMIT flashCopied(QStringLiteral("file"));
    }
}

void App::openEntry(const QString &id)
{
    const HistoryEntry entry = history()->entry(id);
    if (entry.kind == QLatin1String("image")) {
        openMarkup(entry.path, QImage());
    } else if (entry.kind == QLatin1String("video")) {
        openFile(entry.path);
    } else if (entry.kind == QLatin1String("text")) {
        copyEntry(id);
    }
}

void App::markupEntry(const QString &id)
{
    const HistoryEntry entry = history()->entry(id);
    if (entry.kind == QLatin1String("image")) {
        openMarkup(entry.path, QImage());
    }
}

void App::photoEntry(const QString &id)
{
    const HistoryEntry entry = history()->entry(id);
    if (!entry.path.isEmpty()) {
        openPhoto(entry.path);
    }
}

void App::pinEntry(const QString &id)
{
    const HistoryEntry entry = history()->entry(id);
    if (entry.kind == QLatin1String("image")) {
        pinFile(entry.path);
    }
}

void App::revealEntry(const QString &id)
{
    const HistoryEntry entry = history()->entry(id);
    if (!entry.path.isEmpty()) {
        revealFile(entry.path);
    }
}

void App::uploadEntry(const QString &id, const QString &destination)
{
    const HistoryEntry entry = history()->entry(id);
    if (entry.id.isEmpty()) {
        return;
    }
    startUpload(entry.id, entry.path, entry.text, entry.kind, destination);
}

void App::deleteEntry(const QString &id, bool deleteFile)
{
    history()->remove(id, deleteFile);
    if (id == m_lastId) {
        m_lastId.clear();
    }
}

void App::copyLink(const QString &url)
{
    copyText(url);
    Q_EMIT flashCopied(url);
}

void App::thumbUpload()
{
    m_thumbTimer.stop();
    dismiss(m_thumb);
    if (!m_lastId.isEmpty()) {
        uploadEntry(m_lastId);
    } else if (!m_lastPath.isEmpty()) {
        startUpload(QString(), m_lastPath, QString(), m_lastVideo ? QStringLiteral("video") : QStringLiteral("image"), QString());
    }
    updateIdle();
}

void App::uploadLast()
{
    const QList<HistoryEntry> recent = history()->recent(1);
    if (recent.isEmpty()) {
        showToast(QStringLiteral("Nothing to upload"), QStringLiteral("Take a screenshot first."), QStringLiteral("upload"));
        return;
    }
    uploadEntry(recent.first().id);
}

void App::uploadFile(const QString &path, const QString &destination)
{
    if (path.isEmpty() || !QFileInfo::exists(path)) {
        showToast(QStringLiteral("Upload"), QStringLiteral("The file could not be found."), QStringLiteral("close"));
        return;
    }
    const QString mime = Transfer::mimeFor(path);
    const QString kind = mime.startsWith(QLatin1String("image/")) ? QStringLiteral("image") : mime.startsWith(QLatin1String("video/")) ? QStringLiteral("video") : mime.startsWith(QLatin1String("text/")) ? QStringLiteral("text") : QStringLiteral("file");
    QString chosen = destination;
    if (!chosen.isEmpty() && m_destinations->get(chosen).isEmpty()) {
        for (const QVariant &value : m_destinations->list()) {
            if (value.toMap().value(QStringLiteral("name")).toString().compare(destination, Qt::CaseInsensitive) == 0) {
                chosen = value.toMap().value(QStringLiteral("id")).toString();
            }
        }
    }
    startUpload(QString(), path, QString(), kind, chosen);
}

void App::startUpload(const QString &historyId, const QString &path, const QString &text, const QString &kind, const QString &destination)
{
    QString target = destination;
    if (target.isEmpty()) {
        target = m_store->destination(kind);
    }
    if (target.isEmpty() || m_destinations->get(target).isEmpty()) {
        target = m_destinations->defaultFor(kind);
    }
    if (target.isEmpty() && kind == QLatin1String("video")) {
        target = m_destinations->defaultFor(QStringLiteral("file"));
    }
    if (target.isEmpty()) {
        m_toastCallback = [this]() {
            toastDismiss();
            openSettings(QStringLiteral("destinations"));
        };
        showToast(QStringLiteral("Set up an upload destination"), kind == QLatin1String("text") ? QStringLiteral("Add a text destination in Capture Settings to share text as a link.") : QStringLiteral("Add Imgur, S3-compatible storage, WebDAV, SFTP or a custom uploader in Capture Settings."), QStringLiteral("upload"), QStringLiteral("Open Settings"), -1, 9000);
        return;
    }
    UploadInput input;
    input.path = path;
    input.text = text;
    if (!path.isEmpty()) {
        input.fileName = QFileInfo(path).fileName();
    } else if (kind == QLatin1String("text")) {
        NameContext context;
        context.time = QDateTime::currentDateTime();
        context.kind = QStringLiteral("Text");
        input.fileName = Naming::expand(QStringLiteral("Text {date} at {time}"), context) + QStringLiteral(".txt");
    }
    const int job = m_uploads->enqueue(target, input, kind, historyId);
    m_toastJob = job;
    m_toastCallback = nullptr;
    showToast(QStringLiteral("Uploading to %1").arg(m_destinations->get(target).value(QStringLiteral("name")).toString()), kind == QLatin1String("text") ? text.section(QLatin1Char('\n'), 0, 0).left(80) : input.fileName, QStringLiteral("upload"), QString(), 0.03, 0);
    updateIdle();
}

void App::connectUploads()
{
    connect(m_uploads, &Uploads::progressed, this, [this](int id, qreal fraction) {
        if (id == m_toastJob && m_toast && m_toastProgress >= 0) {
            m_toastProgress = qBound(0.03, fraction * 0.97, 0.97);
            Q_EMIT toastChanged();
        }
    });
    connect(m_uploads, &Uploads::retrying, this, [this](int id, int attempt, const QString &error) {
        if (id == m_toastJob && m_toast) {
            m_toastBody = QStringLiteral("Trying again (attempt %1 of 3): %2").arg(attempt).arg(error);
            m_toastProgress = 0.03;
            Q_EMIT toastChanged();
        }
    });
    connect(m_uploads, &Uploads::succeeded, this, [this](int id, const QString &url, const QString &deleteUrl) {
        const Uploads::Job job = m_uploads->job(id);
        if (job.tag == QLatin1String("test")) {
            Q_EMIT destinationTested(job.destination, true, url);
            return;
        }
        if (!job.historyId.isEmpty()) {
            history()->addUpload(job.historyId, {job.destination, job.tag == QLatin1String("shorten") ? QStringLiteral("Short link") : job.destinationName, url, deleteUrl, QDateTime::currentDateTime()});
        }
        const QString shortener = m_destinations->shorten() ? m_destinations->defaultFor(QStringLiteral("url")) : QString();
        if (job.tag != QLatin1String("shorten") && !shortener.isEmpty() && shortener != job.destination) {
            UploadInput input;
            input.text = url;
            const int next = m_uploads->enqueue(shortener, input, QStringLiteral("url"), job.historyId, QStringLiteral("shorten"));
            if (id == m_toastJob) {
                m_toastJob = next;
                m_toastBody = QStringLiteral("Shortening the link");
                Q_EMIT toastChanged();
            }
            return;
        }
        const bool copy = m_store->copyLink();
        if (copy) {
            copyText(url);
        }
        if (id == m_toastJob || !m_toast) {
            m_toastJob = 0;
            m_toastCallback = [this, url]() {
                toastDismiss();
                openUrl(url);
            };
            showToast(copy ? QStringLiteral("Link copied") : QStringLiteral("Uploaded"), url, QStringLiteral("link"), QStringLiteral("Open"), -1, 6000);
        }
        updateIdle();
    });
    connect(m_uploads, &Uploads::failed, this, [this](int id, const QString &error) {
        const Uploads::Job job = m_uploads->job(id);
        if (job.tag == QLatin1String("test")) {
            Q_EMIT destinationTested(job.destination, false, error);
            return;
        }
        if (id == m_toastJob) {
            m_toastJob = 0;
            m_toastCallback = nullptr;
            m_toastTimer.stop();
            dismiss(m_toast);
        }
        const QString name = job.tag == QLatin1String("shorten") ? QStringLiteral("The link could not be shortened") : QStringLiteral("Upload to %1 failed").arg(job.destinationName);
        notify(name, error, {QStringLiteral("retry"), QStringLiteral("Retry")}, [this, id](const QString &action) {
            if (action == QLatin1String("retry")) {
                m_toastJob = id;
                m_uploads->retry(id);
                showToast(QStringLiteral("Uploading again"), m_uploads->job(id).input.fileName, QStringLiteral("upload"), QString(), 0.03, 0);
            }
        });
        updateIdle();
    });
}

void App::notify(const QString &title, const QString &body, const QStringList &actions, std::function<void(const QString &)> callback)
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!m_notifyConnected) {
        m_notifyConnected = true;
        bus.connect(QStringLiteral("org.freedesktop.Notifications"), QStringLiteral("/org/freedesktop/Notifications"), QStringLiteral("org.freedesktop.Notifications"), QStringLiteral("ActionInvoked"), this, SLOT(notificationAction(uint, QString)));
    }
    QDBusMessage message = QDBusMessage::createMethodCall(QStringLiteral("org.freedesktop.Notifications"), QStringLiteral("/org/freedesktop/Notifications"), QStringLiteral("org.freedesktop.Notifications"), QStringLiteral("Notify"));
    message << QStringLiteral("Capture") << uint(0) << QStringLiteral("kwick-capture") << title << body << actions
            << QVariantMap{{QStringLiteral("desktop-entry"), QStringLiteral("kwick-capture")}, {QStringLiteral("urgency"), QVariant::fromValue(uchar(1))}} << int(-1);
    QPointer<App> self(this);
    auto *watcher = new QDBusPendingCallWatcher(bus.asyncCall(message, 3000), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [self, title, body, callback](QDBusPendingCallWatcher *call) {
        call->deleteLater();
        if (!self) {
            return;
        }
        const QDBusPendingReply<uint> reply = *call;
        if (reply.isError()) {
            self->m_toastCallback = callback ? std::function<void()>([self, callback]() {
                if (self) {
                    self->toastDismiss();
                }
                callback(QStringLiteral("retry"));
            })
                                             : std::function<void()>();
            self->showToast(title, body, QStringLiteral("close"), callback ? QStringLiteral("Retry") : QString(), -1, 12000);
            return;
        }
        if (callback) {
            self->m_notifications.insert(reply.value(), callback);
        }
    });
}

void App::notificationAction(uint id, const QString &action)
{
    const auto callback = m_notifications.take(id);
    if (callback) {
        callback(action);
    }
}

void App::openPhoto(const QString &path)
{
    if (Grabber::hasTool(QStringLiteral("kwick-photo"))) {
        QProcess::startDetached(QStringLiteral("kwick-photo"), {path});
        return;
    }
    showToast(QStringLiteral("KwickPhoto is not installed"), QStringLiteral("Opening Markup instead."), QStringLiteral("photo"));
    openMarkup(path, QImage());
}

void App::runCommand(const QString &command, const QString &path, const QString &text, const QString &url)
{
    if (command.trimmed().isEmpty()) {
        return;
    }
    QString line = command;
    line.replace(QStringLiteral("{path}"), shellQuote(path));
    line.replace(QStringLiteral("{folder}"), shellQuote(path.isEmpty() ? QString() : QFileInfo(path).absolutePath()));
    line.replace(QStringLiteral("{name}"), shellQuote(path.isEmpty() ? QString() : QFileInfo(path).fileName()));
    line.replace(QStringLiteral("{text}"), shellQuote(text));
    line.replace(QStringLiteral("{url}"), shellQuote(url));
    auto *process = new QProcess(this);
    QProcessEnvironment environment = QProcessEnvironment::systemEnvironment();
    environment.insert(QStringLiteral("KWICK_CAPTURE_PATH"), path);
    environment.insert(QStringLiteral("KWICK_CAPTURE_TEXT"), text);
    environment.insert(QStringLiteral("KWICK_CAPTURE_URL"), url);
    process->setProcessEnvironment(environment);
    process->setStandardOutputFile(QProcess::nullDevice());
    process->setWorkingDirectory(QDir::homePath());
    connect(process, &QProcess::finished, this, [this, process](int code, QProcess::ExitStatus status) {
        process->deleteLater();
        if (code != 0 || status != QProcess::NormalExit) {
            const QString error = QString::fromUtf8(process->readAllStandardError()).trimmed().section(QLatin1Char('\n'), -1);
            notify(QStringLiteral("The after-capture command failed"), error.isEmpty() ? QStringLiteral("It exited with code %1.").arg(code) : error, {}, nullptr);
        }
    });
    process->start(QStringLiteral("/bin/sh"), {QStringLiteral("-c"), line});
    if (!text.isEmpty()) {
        process->write(text.toUtf8());
    }
    process->closeWriteChannel();
}

void App::pinFile(const QString &path)
{
    QImageReader reader(path);
    reader.setAutoTransform(true);
    const QImage image = reader.read();
    if (image.isNull()) {
        showToast(QStringLiteral("Pin to Screen"), QStringLiteral("The image could not be opened."), QStringLiteral("close"));
        return;
    }
    pinImage(image, path);
}

void App::pinImage(const QImage &image, const QString &path)
{
    if (image.isNull()) {
        return;
    }
    const int key = ++m_pinSerial;
    m_pinImages.insert(key, image);
    m_pinPaths.insert(key, path);
    QScreen *screen = QGuiApplication::screenAt(QCursor::pos());
    if (!screen) {
        screen = QGuiApplication::primaryScreen();
    }
    const qreal ratio = screen ? screen->devicePixelRatio() : 1.0;
    QSizeF logical = QSizeF(image.size()) / ratio;
    const QSizeF room = screen ? QSizeF(screen->availableGeometry().size()) * 0.6 : QSizeF(900, 600);
    if (logical.width() > room.width() || logical.height() > room.height()) {
        logical.scale(room, Qt::KeepAspectRatio);
    }
    const int margin = 18;
    const QSize size(qRound(logical.width()) + 2 * margin, qRound(logical.height()) + 2 * margin);
    QQuickView *view = makeView(QStringLiteral("Pin"), {
        {QStringLiteral("key"), key},
        {QStringLiteral("source"), QStringLiteral("image://capture/pin/%1").arg(key)},
        {QStringLiteral("imageWidth"), logical.width()},
        {QStringLiteral("imageHeight"), logical.height()},
        {QStringLiteral("margin"), margin},
        {QStringLiteral("path"), path},
    });
    view->setTitle(QStringLiteral("Pinned Capture"));
    const QRect area = screen ? screen->availableGeometry() : QRect(0, 0, 1280, 800);
    const int offset = ((m_pins.size() % 6) * 28);
    const QPoint position(area.x() + (area.width() - size.width()) / 2 + offset, area.y() + (area.height() - size.height()) / 2 + offset);
    if (m_layered) {
        view->setFlags(Qt::FramelessWindowHint);
        auto *layer = LayerShellQt::Window::get(view);
        layer->setScope(QStringLiteral("kwick-capture-pin"));
        layer->setLayer(LayerShellQt::Window::LayerTop);
        layer->setAnchors(LayerShellQt::Window::Anchors(LayerShellQt::Window::AnchorTop | LayerShellQt::Window::AnchorLeft));
        layer->setMargins(QMargins(position.x() - (screen ? screen->geometry().x() : 0), position.y() - (screen ? screen->geometry().y() : 0), 0, 0));
        layer->setExclusiveZone(-1);
        layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityOnDemand);
        layer->setScreenConfiguration(LayerShellQt::Window::ScreenFromQWindow);
        view->setScreen(screen);
    } else {
        view->setFlags(Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint | Qt::Tool);
        view->setPosition(position);
    }
    view->resize(size);
    QPointer<QQuickView> guard(view);
    m_pins.append(guard);
    connect(view, &QWindow::visibleChanged, this, [this, guard, key](bool visible) {
        if (!visible && guard) {
            guard->deleteLater();
            m_pins.removeAll(guard);
            m_pinImages.remove(key);
            m_pinPaths.remove(key);
            QTimer::singleShot(0, this, [this]() {
                updateIdle();
            });
        }
    });
    view->show();
    m_idleTimer.stop();
    const QString snapshot = qEnvironmentVariable("KWICK_SNAPSHOT");
    if (!snapshot.isEmpty()) {
        QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_SNAPSHOT_DELAY") + 600, view, [view, snapshot]() {
            view->grabWindow().save(snapshot);
            QCoreApplication::exit(0);
        });
    }
}

void App::pinCopy(int key)
{
    const QImage image = m_pinImages.value(key);
    if (!image.isNull()) {
        copyImage(encodePng(image), image);
        Q_EMIT flashCopied(QStringLiteral("image"));
    }
}

void App::pinSave(int key)
{
    const QImage image = m_pinImages.value(key);
    if (image.isNull()) {
        return;
    }
    const QString path = m_pinPaths.value(key);
    saveDialog(path.isEmpty() || isTemporary(path) ? stamp(QStringLiteral("Screenshot")) + QStringLiteral(".png") : QFileInfo(path).fileName(), [this, image](const QString &target) {
        if (!target.isEmpty() && !image.save(target)) {
            showToast(QStringLiteral("Pin to Screen"), QStringLiteral("The image could not be saved."), QStringLiteral("close"));
        }
    });
}

void App::pinMarkup(int key)
{
    const QImage image = m_pinImages.value(key);
    if (!image.isNull()) {
        openMarkup(m_pinPaths.value(key), image);
    }
}

void App::pinMove(QWindow *window, int dx, int dy)
{
    if (!window) {
        return;
    }
    if (m_layered) {
        if (auto *layer = LayerShellQt::Window::get(window)) {
            const QMargins margins = layer->margins();
            layer->setMargins(QMargins(margins.left() + dx, margins.top() + dy, 0, 0));
        }
    } else {
        window->setPosition(window->position() + QPoint(dx, dy));
    }
}

void App::pinResize(QWindow *window, int width, int height)
{
    if (window) {
        window->resize(qMax(80, width), qMax(60, height));
    }
}

void App::captureLastRegion()
{
    if (m_lastRegion.isEmpty()) {
        trigger(QStringLiteral("selection"));
        return;
    }
    m_idleTimer.stop();
    m_source = Source();
    m_grabber->activeWindow([this](const Source &source) {
        m_source = source;
    });
    withDesktop([this](const Shot &shot) {
        m_frozen = shot;
        const QRect pixels = pixelRect(m_lastRegion);
        const QImage image = pixels.isEmpty() ? QImage() : m_frozen.image.copy(pixels);
        m_frozen = Shot();
        if (image.isNull()) {
            showToast(QStringLiteral("Capture"), QStringLiteral("The last area is no longer on screen."), QStringLiteral("close"));
            return;
        }
        finishShot(image);
    });
}

void App::runWorkflow(const QString &id)
{
    const QVariantMap flow = m_store->workflow(id);
    if (flow.isEmpty()) {
        showToast(QStringLiteral("Capture"), QStringLiteral("There is no workflow called “%1”.").arg(id), QStringLiteral("close"));
        return;
    }
    const QString mode = flow.value(QStringLiteral("mode")).toString();
    const QString kind = kindOfMode(mode);
    if (kind == QLatin1String("video")) {
        m_recordFlow = flow;
    } else if (kind == QLatin1String("text")) {
        m_textFlow = flow;
    } else {
        m_workflow = flow;
    }
    if (mode == QLatin1String("last")) {
        captureLastRegion();
    } else {
        trigger(mode.isEmpty() ? QStringLiteral("selection") : mode);
    }
}

void App::testDestination(const QString &id)
{
    const QVariantMap destination = m_destinations->get(id);
    if (destination.isEmpty()) {
        return;
    }
    const QStringList kinds = Destinations::kindsOf(destination);
    UploadInput input;
    QString kind;
    if (kinds.contains(QStringLiteral("image"))) {
        QImage image(240, 120, QImage::Format_RGB32);
        image.fill(accent());
        QPainter painter(&image);
        painter.setPen(Qt::white);
        QFont font = painter.font();
        font.setPixelSize(22);
        font.setBold(true);
        painter.setFont(font);
        painter.drawText(image.rect(), Qt::AlignCenter, QStringLiteral("KwickOS Capture"));
        painter.end();
        input.data = encodePng(image);
        input.fileName = QStringLiteral("kwick-capture-test.png");
        input.mime = QStringLiteral("image/png");
        kind = QStringLiteral("image");
    } else if (kinds.contains(QStringLiteral("text"))) {
        input.text = QStringLiteral("KwickOS Capture test upload");
        kind = QStringLiteral("text");
    } else if (kinds.contains(QStringLiteral("url"))) {
        input.text = QStringLiteral("https://kwickos.org/");
        kind = QStringLiteral("url");
    } else {
        input.data = "KwickOS Capture test upload\n";
        input.fileName = QStringLiteral("kwick-capture-test.txt");
        input.mime = QStringLiteral("text/plain");
        kind = QStringLiteral("file");
    }
    m_uploads->enqueue(id, input, kind, QString(), QStringLiteral("test"));
}

void App::chooseDialog(const QString &title, bool directory, const QStringList &patterns, std::function<void(const QString &)> done)
{
    QVariantMap options{{QStringLiteral("modal"), true}};
    if (directory) {
        options.insert(QStringLiteral("directory"), true);
    }
    Q_UNUSED(patterns)
    Portal::call(QStringLiteral("org.freedesktop.portal.FileChooser"), QStringLiteral("OpenFile"), {QString(), title}, options, [done](uint code, const QVariantMap &results) {
        if (code == 0) {
            const QStringList uris = results.value(QStringLiteral("uris")).toStringList();
            if (!uris.isEmpty()) {
                done(QUrl(uris.first()).toLocalFile());
            }
        }
    }, this);
}

void App::importSxcu()
{
    chooseDialog(QStringLiteral("Import a ShareX custom uploader (.sxcu)"), false, {QStringLiteral("*.sxcu"), QStringLiteral("*.json")}, [this](const QString &path) {
        const QVariantMap result = m_destinations->importSxcu(path);
        if (result.contains(QStringLiteral("error"))) {
            Q_EMIT message(result.value(QStringLiteral("error")).toString(), true);
        } else {
            Q_EMIT message(QStringLiteral("Added “%1”.").arg(result.value(QStringLiteral("name")).toString()), false);
        }
    });
}

void App::revealSecret(const QString &id, const QString &key)
{
    if (key != QLatin1String("definition") || m_destinations->get(id).value(QStringLiteral("type")).toString() != QLatin1String("custom")) {
        return;
    }
    m_keyring->read(id + QLatin1Char('/') + key, [this, id, key](bool ok, const QString &value, const QString &) {
        if (ok) {
            Q_EMIT secretRevealed(id, key, value);
        }
    });
}

void App::chooseFolder(const QString &kind)
{
    chooseDialog(kind == QLatin1String("video") ? QStringLiteral("Folder for Screen Recordings") : QStringLiteral("Folder for Screenshots"), true, {}, [this, kind](const QString &path) {
        if (path.isEmpty()) {
            return;
        }
        if (kind == QLatin1String("video")) {
            m_store->setVideoFolder(path);
        } else {
            m_store->setImageFolder(path);
        }
    });
}

void App::chooseFile(const QString &purpose)
{
    chooseDialog(QStringLiteral("Choose a File"), false, {}, [this, purpose](const QString &path) {
        Q_EMIT fileChosen(purpose, path);
    });
}

void App::loadShortcuts()
{
    auto *process = new QProcess(this);
    connect(process, &QProcess::finished, this, [this, process](int code) {
        process->deleteLater();
        QVariantList out;
        if (code == 0) {
            const QJsonArray actions = QJsonDocument::fromJson(process->readAllStandardOutput()).object().value(QStringLiteral("actions")).toArray();
            for (const QJsonValue &value : actions) {
                const QJsonObject action = value.toObject();
                if (action.value(QStringLiteral("category")).toString() == QLatin1String("capture") && action.value(QStringLiteral("id")).toString().startsWith(QLatin1String("capture"))) {
                    out.append(action.toVariantMap());
                }
            }
        }
        Q_EMIT shortcutsLoaded(out);
    });
    connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) {
            process->deleteLater();
            Q_EMIT shortcutsLoaded({});
        }
    });
    process->start(QStringLiteral("kwick-keys"), {QStringLiteral("list"), QStringLiteral("--json"), QStringLiteral("--no-conflicts")});
}

void App::setShortcut(const QString &action, const QString &chord, bool force)
{
    auto *process = new QProcess(this);
    connect(process, &QProcess::finished, this, [this, process, action](int code) {
        process->deleteLater();
        const QByteArray out = process->readAllStandardOutput();
        const QJsonObject result = QJsonDocument::fromJson(out).object();
        QString detail = result.value(QStringLiteral("error")).toString();
        if (detail.isEmpty()) {
            detail = QString::fromUtf8(process->readAllStandardError()).trimmed().remove(QStringLiteral("kwick-keys: "));
        }
        Q_EMIT shortcutResult(action, code == 0, code == 0 ? QString() : detail);
        if (code == 0) {
            QProcess::startDetached(QStringLiteral("kwick-keys"), {QStringLiteral("apply")});
            loadShortcuts();
        }
    });
    QStringList arguments{QStringLiteral("set"), action, chord.isEmpty() ? QStringLiteral("none") : chord, QStringLiteral("--json")};
    if (force) {
        arguments << QStringLiteral("--force");
    }
    process->start(QStringLiteral("kwick-keys"), arguments);
}

void App::resetShortcut(const QString &action)
{
    auto *process = new QProcess(this);
    connect(process, &QProcess::finished, this, [this, process, action](int code) {
        process->deleteLater();
        Q_EMIT shortcutResult(action, code == 0, QString::fromUtf8(process->readAllStandardError()).trimmed());
        QProcess::startDetached(QStringLiteral("kwick-keys"), {QStringLiteral("apply")});
        loadShortcuts();
    });
    process->start(QStringLiteral("kwick-keys"), {QStringLiteral("reset"), action});
}

void App::ensureTray()
{
    if (m_tray || !qobject_cast<QApplication *>(QCoreApplication::instance())) {
        return;
    }
    m_tray = new Tray(this);
    updateIdle();
}

void App::setTray(bool on)
{
    m_store->setTray(on);
    const QString autostart = configDir() + QStringLiteral("/autostart/kwick-capture-tray.desktop");
    if (on) {
        QDir().mkpath(QFileInfo(autostart).absolutePath());
        QSaveFile file(autostart);
        if (file.open(QIODevice::WriteOnly)) {
            file.write("[Desktop Entry]\nType=Application\nName=Capture\nComment=Capture menu in the system tray\nExec=kwick-capture --tray\nIcon=kwick-capture\nNoDisplay=true\nX-KDE-autostart-phase=2\n");
            file.commit();
        }
        if (qobject_cast<QApplication *>(QCoreApplication::instance())) {
            ensureTray();
        } else {
            QProcess::startDetached(QStringLiteral("/bin/sh"), {QStringLiteral("-c"), QStringLiteral("sleep 1; exec kwick-capture --settings")});
            QTimer::singleShot(150, qApp, &QCoreApplication::quit);
        }
    } else {
        QFile::remove(autostart);
        if (m_tray) {
            m_tray->deleteLater();
        }
        m_tray = nullptr;
        updateIdle();
    }
}
