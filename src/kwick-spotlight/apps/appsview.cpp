#include "appsview.h"

#include <KConfig>
#include <KGlobalAccel>
#include <KWindowEffects>
#include <KConfigGroup>
#include <KIO/ApplicationLauncherJob>
#include <KIO/OpenFileManagerWindowJob>
#include <KSharedConfig>
#include <KSycoca>
#include <KWaylandExtras>
#include <KWindowSystem>
#include <LayerShellQt/Window>

#include <QAction>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCall>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeySequence>
#include <QPainterPath>
#include <QGuiApplication>
#include <QImageReader>
#include <QMutexLocker>
#include <QProcess>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickView>
#include <QRegularExpression>
#include <QScreen>
#include <QStandardPaths>
#include <QThreadPool>
#include <QUrl>
#include <qpa/qplatformnativeinterface.h>

#include <wayland-client.h>

#include <climits>
#include <cstring>

namespace
{
const QString SelfId = QStringLiteral("kwick-apps");

QString configDir()
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation);
}

QString readFile(const QString &path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? QString::fromUtf8(file.readAll()) : QString();
}

QString readKwick(const QString &name)
{
    return readFile(configDir() + QStringLiteral("/kwick/") + name).trimmed();
}

QString keyValue(const QString &text, const QString &key)
{
    QString value;
    const QStringList lines = text.split(QLatin1Char('\n'));
    for (const QString &line : lines) {
        if (line.startsWith(key + QLatin1Char('='))) {
            value = line.mid(key.size() + 1).trimmed();
        }
    }
    return value;
}

bool hasLayerShell()
{
    if (!QGuiApplication::platformName().startsWith(QLatin1String("wayland"))) {
        return false;
    }
    auto *display = static_cast<wl_display *>(QGuiApplication::platformNativeInterface()->nativeResourceForIntegration("wl_display"));
    if (!display) {
        return false;
    }
    wl_event_queue *queue = wl_display_create_queue(display);
    auto *wrapper = static_cast<wl_display *>(wl_proxy_create_wrapper(display));
    wl_proxy_set_queue(reinterpret_cast<wl_proxy *>(wrapper), queue);
    wl_registry *registry = wl_display_get_registry(wrapper);
    bool found = false;
    static const wl_registry_listener listener = {
        [](void *data, wl_registry *, uint32_t, const char *interface, uint32_t) {
            if (std::strcmp(interface, "zwlr_layer_shell_v1") == 0) {
                *static_cast<bool *>(data) = true;
            }
        },
        [](void *, wl_registry *, uint32_t) {},
    };
    wl_registry_add_listener(registry, &listener, &found);
    wl_display_roundtrip_queue(display, queue);
    wl_registry_destroy(registry);
    wl_proxy_wrapper_destroy(wrapper);
    wl_event_queue_destroy(queue);
    return found;
}

QString pickImage(const QString &dir, int width)
{
    const QFileInfoList files = QDir(dir).entryInfoList({QStringLiteral("*.png"), QStringLiteral("*.jpg"), QStringLiteral("*.jpeg"), QStringLiteral("*.webp")}, QDir::Files);
    static const QRegularExpression size(QStringLiteral("^(\\d+)x(\\d+)"));
    QString best;
    int bestWidth = 0;
    QString largest;
    int largestWidth = -1;
    for (const QFileInfo &f : files) {
        const QRegularExpressionMatch m = size.match(f.fileName());
        const int w = m.hasMatch() ? m.captured(1).toInt() : 0;
        if (w > largestWidth) {
            largestWidth = w;
            largest = f.absoluteFilePath();
        }
        if (w >= width && (best.isEmpty() || w < bestWidth)) {
            best = f.absoluteFilePath();
            bestWidth = w;
        }
    }
    return best.isEmpty() ? largest : best;
}

QString wallpaperFile(bool dark, int width)
{
    KConfig cfg(QStringLiteral("plasma-org.kde.plasma.desktop-appletsrc"), KConfig::SimpleConfig);
    const KConfigGroup containments(&cfg, QStringLiteral("Containments"));
    QString image;
    int bestScreen = INT_MAX;
    const QStringList ids = containments.groupList();
    for (const QString &id : ids) {
        const KConfigGroup c = containments.group(id);
        const QString plugin = c.readEntry("wallpaperplugin", QString());
        if (!plugin.isEmpty() && plugin != QLatin1String("org.kde.image")) {
            continue;
        }
        const QString value = c.group(QStringLiteral("Wallpaper")).group(QStringLiteral("org.kde.image")).group(QStringLiteral("General")).readEntry("Image", QString());
        if (value.isEmpty()) {
            continue;
        }
        const int screen = c.readEntry("lastScreen", 999);
        if (screen < bestScreen) {
            bestScreen = screen;
            image = value;
        }
    }
    if (image.startsWith(QLatin1String("file:"))) {
        image = QUrl(image).toLocalFile();
    }
    if (image.isEmpty()) {
        return QString();
    }
    const QFileInfo info(image);
    if (info.isDir()) {
        QString picked;
        if (dark) {
            picked = pickImage(image + QStringLiteral("/contents/images_dark"), width);
        }
        if (picked.isEmpty()) {
            picked = pickImage(image + QStringLiteral("/contents/images"), width);
        }
        return picked;
    }
    return info.isFile() ? info.absoluteFilePath() : QString();
}

void boxBlur(QImage &img, int radius)
{
    const int w = img.width();
    const int h = img.height();
    if (w < 2 || h < 2 || radius < 1) {
        return;
    }
    QList<QRgb> line(std::max(w, h));
    for (int pass = 0; pass < 3; ++pass) {
        for (int y = 0; y < h; ++y) {
            auto *row = reinterpret_cast<QRgb *>(img.scanLine(y));
            std::copy(row, row + w, line.begin());
            int r = 0, g = 0, b = 0;
            for (int i = -radius; i <= radius; ++i) {
                const QRgb p = line[std::clamp(i, 0, w - 1)];
                r += qRed(p), g += qGreen(p), b += qBlue(p);
            }
            const int n = radius * 2 + 1;
            for (int x = 0; x < w; ++x) {
                row[x] = qRgb(r / n, g / n, b / n);
                const QRgb out = line[std::clamp(x - radius, 0, w - 1)];
                const QRgb in = line[std::clamp(x + radius + 1, 0, w - 1)];
                r += qRed(in) - qRed(out), g += qGreen(in) - qGreen(out), b += qBlue(in) - qBlue(out);
            }
        }
        for (int x = 0; x < w; ++x) {
            for (int y = 0; y < h; ++y) {
                line[y] = reinterpret_cast<const QRgb *>(img.constScanLine(y))[x];
            }
            int r = 0, g = 0, b = 0;
            for (int i = -radius; i <= radius; ++i) {
                const QRgb p = line[std::clamp(i, 0, h - 1)];
                r += qRed(p), g += qGreen(p), b += qBlue(p);
            }
            const int n = radius * 2 + 1;
            for (int y = 0; y < h; ++y) {
                reinterpret_cast<QRgb *>(img.scanLine(y))[x] = qRgb(r / n, g / n, b / n);
                const QRgb out = line[std::clamp(y - radius, 0, h - 1)];
                const QRgb in = line[std::clamp(y + radius + 1, 0, h - 1)];
                r += qRed(in) - qRed(out), g += qGreen(in) - qGreen(out), b += qBlue(in) - qBlue(out);
            }
        }
    }
}

QImage blurred(const QString &path, const QSize &screen)
{
    QImageReader reader(path);
    reader.setAutoTransform(true);
    const QSize full = reader.size();
    const int width = 384;
    if (full.isValid() && full.width() > width) {
        reader.setScaledSize(QSize(width, std::max(1, full.height() * width / full.width())));
    }
    QImage img = reader.read();
    if (img.isNull()) {
        return QImage();
    }
    if (img.width() > width) {
        img = img.scaledToWidth(width, Qt::SmoothTransformation);
    }
    if (screen.isValid() && screen.height() > 0) {
        const qreal target = qreal(screen.width()) / screen.height();
        const qreal have = qreal(img.width()) / img.height();
        if (have > target) {
            const int w = std::max(1, int(img.height() * target));
            img = img.copy((img.width() - w) / 2, 0, w, img.height());
        } else if (have < target) {
            const int h = std::max(1, int(img.width() / target));
            img = img.copy(0, (img.height() - h) / 2, img.width(), h);
        }
    }
    img = img.convertToFormat(QImage::Format_RGB32);
    boxBlur(img, std::max(4, img.width() / 48));
    return img;
}

QList<QKeySequence> shortcutsFor(const QString &layout)
{
    if (layout == QLatin1String("macos")) {
        return {QKeySequence(Qt::Key_F4)};
    }
    if (layout == QLatin1String("linux")) {
        return {QKeySequence(Qt::META | Qt::Key_A)};
    }
    return {};
}

bool customShortcut()
{
    const QJsonObject keys = QJsonDocument::fromJson(readFile(configDir() + QStringLiteral("/kwick/keys.json")).toUtf8()).object();
    return keys.value(QStringLiteral("bindings")).toObject().contains(QStringLiteral("apps"));
}

QColor parseAccent(const QString &raw)
{
    const QStringList channels = raw.split(QLatin1Char(','));
    if (channels.size() >= 3) {
        return QColor(channels.at(0).trimmed().toInt(), channels.at(1).trimmed().toInt(), channels.at(2).trimmed().toInt());
    }
    return QColor::isValidColorName(raw) ? QColor::fromString(raw) : QColor();
}
}

Backdrop::Backdrop()
    : QQuickImageProvider(QQuickImageProvider::Image)
{
}

QImage Backdrop::requestImage(const QString &, QSize *size, const QSize &)
{
    QMutexLocker lock(&m_lock);
    if (size) {
        *size = m_image.size();
    }
    return m_image;
}

void Backdrop::setImage(const QImage &image)
{
    QMutexLocker lock(&m_lock);
    m_image = image;
}

AppsView::AppsView(bool warm, QObject *parent)
    : QObject(parent)
    , m_tracing(qEnvironmentVariableIsSet("KWICK_APPS_TRACE"))
{
    m_clock.start();
    m_layered = hasLayerShell();
    m_kde = qEnvironmentVariable("XDG_CURRENT_DESKTOP").contains(QLatin1String("KDE"), Qt::CaseInsensitive);
    m_unmapTimer.setSingleShot(true);
    connect(&m_unmapTimer, &QTimer::timeout, this, &AppsView::unmap);
    m_reloadTimer.setSingleShot(true);
    m_reloadTimer.setInterval(400);
    connect(&m_reloadTimer, &QTimer::timeout, this, &AppsView::reload);
    m_tokenTimer.setSingleShot(true);
    m_tokenTimer.setInterval(250);
    connect(&m_tokenTimer, &QTimer::timeout, this, [this]() {
        startLaunch(QString());
    });
    connect(KSycoca::self(), &KSycoca::databaseChanged, this, [this]() {
        m_reloadTimer.start();
    });
    if (m_layered) {
        connect(KWaylandExtras::self(), &KWaylandExtras::xdgActivationTokenArrived, this, [this](int, const QString &token) {
            if (m_pending) {
                m_tokenTimer.stop();
                startLaunch(token);
            }
        });
    }
    QScreen *screen = QGuiApplication::primaryScreen();
    m_stage = screen ? QSizeF(screen->size()) : QSizeF(1920, 1080);
    refreshLook();
    m_watcher = new QFileSystemWatcher(this);
    watchConfig();
    connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, [this]() {
        watchConfig();
        refreshLook();
    });
    connect(m_watcher, &QFileSystemWatcher::fileChanged, this, [this]() {
        watchConfig();
        refreshLook();
    });
    if (m_kde) {
        m_action = new QAction(this);
        m_action->setObjectName(QStringLiteral("toggle"));
        m_action->setText(QStringLiteral("Apps"));
        connect(m_action, &QAction::triggered, this, [this]() {
            m_clock.restart();
            trace("shortcut");
            toggle();
        });
        applyShortcut();
    }
    if (warm && keyValue(readKwick(QStringLiteral("performance")), QStringLiteral("reasons")).split(QLatin1Char(',')).contains(QStringLiteral("ram"))) {
        warm = false;
    }
    if (warm) {
        QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_APPS_WARM_DELAY") > 0 ? qEnvironmentVariableIntValue("KWICK_APPS_WARM_DELAY") : 2500, this, [this]() {
            if (!m_loaded) {
                reload();
            }
            if (m_layout != QLatin1String("windows")) {
                refreshWallpaper();
                createView();
            }
            trace("warm");
        });
    }
}

AppsView::~AppsView()
{
    delete m_view;
}

void AppsView::trace(const char *what) const
{
    if (m_tracing) {
        qInfo("kwick-apps: %s %lld ms", what, static_cast<long long>(m_clock.elapsed()));
    }
}

bool AppsView::shown() const
{
    return m_shown;
}

bool AppsView::dark() const
{
    return m_dark;
}

bool AppsView::reduceMotion() const
{
    return m_reduceMotion;
}

bool AppsView::efficient() const
{
    return m_efficient;
}

QString AppsView::layout() const
{
    return m_layout;
}

QString AppsView::style() const
{
    return m_style;
}

void AppsView::watchConfig()
{
    const QString dir = configDir() + QStringLiteral("/kwick");
    QDir().mkpath(dir);
    const QStringList paths = {dir, dir + QStringLiteral("/layout"), dir + QStringLiteral("/apps-style"), dir + QStringLiteral("/appearance"), dir + QStringLiteral("/performance")};
    for (const QString &path : paths) {
        if (QFileInfo::exists(path) && !m_watcher->files().contains(path) && !m_watcher->directories().contains(path)) {
            m_watcher->addPath(path);
        }
    }
}

void AppsView::applyShortcut()
{
    if (!m_action || m_shortcutLayout == m_layout) {
        return;
    }
    m_shortcutLayout = m_layout;
    const QList<QKeySequence> keys = shortcutsFor(m_layout);
    KGlobalAccel::self()->setDefaultShortcut(m_action, keys, KGlobalAccel::NoAutoloading);
    if (customShortcut()) {
        KGlobalAccel::self()->setShortcut(m_action, keys, KGlobalAccel::Autoloading);
        return;
    }
    for (const QKeySequence &key : keys) {
        if (!KGlobalAccel::isGlobalShortcutAvailable(key, QCoreApplication::applicationName())) {
            KGlobalAccel::stealShortcutSystemwide(key);
        }
    }
    KGlobalAccel::self()->setShortcut(m_action, keys, KGlobalAccel::NoAutoloading);
}

QColor AppsView::accent() const
{
    return m_accent;
}

QString AppsView::wallpaper() const
{
    return m_wallpaper;
}

QString AppsView::query() const
{
    return m_query;
}

void AppsView::setQuery(const QString &query)
{
    if (query == m_query) {
        return;
    }
    m_query = query;
    Q_EMIT queryChanged();
    rebuild();
}

QString AppsView::group() const
{
    return m_group;
}

void AppsView::setGroup(const QString &group)
{
    const QString g = group.isEmpty() ? QStringLiteral("all") : group;
    if (g == m_group) {
        return;
    }
    m_group = g;
    Q_EMIT groupChanged();
    rebuild();
}

QVariantList AppsView::items() const
{
    return m_items;
}

QVariantList AppsView::groups() const
{
    return m_groups;
}

bool AppsView::loaded() const
{
    return m_loaded;
}

QSizeF AppsView::stage() const
{
    return m_stage;
}

void AppsView::reload()
{
    const QStringList extra = AppIndex::extraDirs();
    m_fingerprint = AppIndex::fingerprint(extra);
    m_entries = AppIndex::load(extra, {SelfId});
    m_loaded = true;
    QHash<QString, int> counts;
    for (const AppEntry &e : std::as_const(m_entries)) {
        counts[e.group] += 1;
    }
    QVariantList groups;
    const QList<AppGroup> all = AppIndex::groups();
    for (const AppGroup &g : all) {
        const int n = g.id == QLatin1String("all") ? int(m_entries.size()) : counts.value(g.id);
        if (n > 0 || g.id == QLatin1String("all")) {
            groups << QVariantMap{{QStringLiteral("id"), g.id}, {QStringLiteral("title"), g.title}, {QStringLiteral("count"), n}};
        }
    }
    if (groups != m_groups) {
        m_groups = groups;
        Q_EMIT groupsChanged();
    }
    if (m_group != QLatin1String("all") && !counts.contains(m_group)) {
        m_group = QStringLiteral("all");
        Q_EMIT groupChanged();
    }
    rebuild();
    trace("index loaded");
}

void AppsView::rebuild()
{
    QVariantList items;
    const QList<int> hits = AppIndex::filter(m_entries, m_query, m_group);
    items.reserve(hits.size());
    for (int i : hits) {
        const AppEntry &e = m_entries.at(i);
        items << QVariantMap{
            {QStringLiteral("id"), e.id},
            {QStringLiteral("name"), e.name},
            {QStringLiteral("icon"), e.icon},
            {QStringLiteral("comment"), e.comment.isEmpty() ? e.genericName : e.comment},
            {QStringLiteral("group"), e.group},
        };
    }
    if (items != m_items || !m_loaded) {
        m_items = items;
        Q_EMIT itemsChanged();
    }
}

void AppsView::checkSources()
{
    KSycoca::self()->ensureCacheValid();
    if (AppIndex::fingerprint(AppIndex::extraDirs()) != m_fingerprint) {
        m_reloadTimer.start();
    }
}

void AppsView::refreshLook()
{
    QString layout = readKwick(QStringLiteral("layout"));
    if (layout != QLatin1String("windows") && layout != QLatin1String("linux")) {
        layout = QStringLiteral("macos");
    }
    const bool dark = readKwick(QStringLiteral("appearance")) != QLatin1String("light");
    KSharedConfig::Ptr globals = KSharedConfig::openConfig(QStringLiteral("kdeglobals"));
    globals->reparseConfiguration();
    const QString factor = KConfigGroup(globals, QStringLiteral("KDE")).readEntry("AnimationDurationFactor", QString()).trimmed();
    bool numeric = false;
    const double f = factor.toDouble(&numeric);
    const bool reduce = keyValue(readKwick(QStringLiteral("a11y")), QStringLiteral("motion")) == QLatin1String("reduced") || (numeric && f <= 0.0);
    QString style = readKwick(QStringLiteral("apps-style"));
    if (style != QLatin1String("window") && style != QLatin1String("fullscreen")) {
        style = layout == QLatin1String("macos") ? QStringLiteral("window") : QStringLiteral("fullscreen");
    }
    const bool efficient = keyValue(readKwick(QStringLiteral("performance")), QStringLiteral("efficient")) == QLatin1String("true");
    const QColor accent = parseAccent(KConfigGroup(globals, QStringLiteral("General")).readEntry("AccentColor", QString()).trimmed());
    if (layout != m_layout || style != m_style || dark != m_dark || reduce != m_reduceMotion || accent != m_accent || efficient != m_efficient) {
        m_efficient = efficient;
        m_layout = layout;
        m_style = style;
        m_dark = dark;
        m_reduceMotion = reduce;
        m_accent = accent;
        Q_EMIT lookChanged();
    }
    applyShortcut();
}

void AppsView::refreshWallpaper()
{
    QScreen *screen = m_view && m_view->screen() ? m_view->screen() : QGuiApplication::primaryScreen();
    const QSize size = screen ? screen->size() : QSize(1920, 1080);
    const QFileInfo source(configDir() + QStringLiteral("/plasma-org.kde.plasma.desktop-appletsrc"));
    const QString probe = QString::number(source.lastModified().toMSecsSinceEpoch()) + QLatin1Char('|') + QString::number(m_dark) + QLatin1Char('|') + QString::number(size.width()) + QLatin1Char('x') + QString::number(size.height());
    if (probe == m_wallpaperProbe) {
        return;
    }
    m_wallpaperProbe = probe;
    const QString path = wallpaperFile(m_dark, int(size.width() * (screen ? screen->devicePixelRatio() : 1.0)));
    const QString key = path + QLatin1Char('|') + QString::number(QFileInfo(path).lastModified().toMSecsSinceEpoch()) + QLatin1Char('|') + QString::number(size.width()) + QLatin1Char('x') + QString::number(size.height());
    if (key == m_wallpaperKey) {
        return;
    }
    m_wallpaperKey = key;
    if (path.isEmpty()) {
        if (!m_wallpaper.isEmpty()) {
            m_wallpaper.clear();
            Q_EMIT wallpaperChanged();
        }
        return;
    }
    QPointer<AppsView> self(this);
    QThreadPool::globalInstance()->start([self, path, size, key]() {
        const QImage img = blurred(path, size);
        QMetaObject::invokeMethod(
            qApp,
            [self, img, key]() {
                if (!self || self->m_wallpaperKey != key) {
                    return;
                }
                if (img.isNull()) {
                    if (!self->m_wallpaper.isEmpty()) {
                        self->m_wallpaper.clear();
                        Q_EMIT self->wallpaperChanged();
                    }
                    return;
                }
                if (self->m_backdrop) {
                    self->m_backdrop->setImage(img);
                }
                self->m_wallpaper = QStringLiteral("image://kwickapps/wallpaper/") + QString::number(++self->m_wallpaperGeneration);
                Q_EMIT self->wallpaperChanged();
                self->trace("backdrop ready");
            },
            Qt::QueuedConnection);
    });
}

void AppsView::createView()
{
    if (m_view) {
        return;
    }
    m_view = new QQuickView();
    m_view->setColor(Qt::transparent);
    m_view->setTitle(QStringLiteral("Apps"));
    m_view->setResizeMode(QQuickView::SizeRootObjectToView);
    m_backdrop = new Backdrop();
    m_view->engine()->addImageProvider(QStringLiteral("kwickapps"), m_backdrop);

    if (m_layered) {
        m_view->setFlags(Qt::FramelessWindowHint | Qt::WindowTransparentForInput);
        m_layer = LayerShellQt::Window::get(m_view);
        m_layer->setScope(QStringLiteral("kwick-apps"));
        m_layer->setAnchors(LayerShellQt::Window::AnchorTop);
        m_layer->setExclusiveZone(-1);
        m_layer->setScreenConfiguration(LayerShellQt::Window::ScreenFromCompositor);
        m_layer->setLayer(LayerShellQt::Window::LayerBackground);
        m_layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
    } else {
        m_view->setFlags(Qt::FramelessWindowHint | Qt::WindowStaysOnTopHint | Qt::Tool);
    }
    connect(m_view, &QWindow::activeChanged, this, [this]() {
        if (m_view->isActive()) {
            m_wasActive = true;
        } else if (m_shown && m_wasActive && (!m_layered || m_style == QLatin1String("window"))) {
            hide();
        }
    });

    m_view->rootContext()->setContextProperty(QStringLiteral("apps"), this);
    const QString qml = qEnvironmentVariable("KWICK_APPS_QML", QStringLiteral("/usr/share/kwick/apps/Apps.qml"));
    m_view->setSource(QUrl::fromLocalFile(qml));
    auto fit = [this]() {
        if (m_view->width() > 1 && m_view->height() > 1 && QSizeF(m_view->size()) != m_stage) {
            m_stage = m_view->size();
            Q_EMIT stageChanged();
        }
    };
    connect(m_view, &QWindow::widthChanged, this, fit);
    connect(m_view, &QWindow::heightChanged, this, fit);
    connect(m_view, &QQuickWindow::frameSwapped, this, [this]() {
        if (m_traceFrame && m_shown && m_view->width() > 1) {
            m_traceFrame = false;
            trace("first frame");
        }
    });
    if (m_layered) {
        m_view->resize(1, 1);
        m_view->show();
    }
    trace("view created");
}

void AppsView::commit()
{
    QPlatformNativeInterface *native = QGuiApplication::platformNativeInterface();
    auto *surface = static_cast<wl_surface *>(native->nativeResourceForWindow("surface", m_view));
    auto *display = static_cast<wl_display *>(native->nativeResourceForIntegration("wl_display"));
    if (surface && display) {
        wl_surface_commit(surface);
        wl_display_flush(display);
    }
}

void AppsView::openStartMenu()
{
    QDBusMessage msg = QDBusMessage::createMethodCall(QStringLiteral("org.kde.plasmashell"), QStringLiteral("/PlasmaShell"), QStringLiteral("org.kde.PlasmaShell"), QStringLiteral("activateLauncherMenu"));
    QDBusConnection::sessionBus().asyncCall(msg);
}

void AppsView::show()
{
    m_clock.restart();
    refreshLook();
    if (m_layout == QLatin1String("windows")) {
        openStartMenu();
        return;
    }
    if (m_shown) {
        return;
    }
    if (!m_loaded) {
        reload();
    }
    createView();
    refreshWallpaper();
    m_pinOverride.clear();
    m_unmapTimer.stop();
    if (!m_query.isEmpty()) {
        m_query.clear();
        Q_EMIT queryChanged();
        rebuild();
    }
    m_shown = true;
    m_traceFrame = m_tracing;
    m_wasActive = false;
    if (m_layered) {
        placeLayer();
        m_view->setFlag(Qt::WindowTransparentForInput, false);
        commit();
        m_view->requestActivate();
    } else {
        m_view->showFullScreen();
        m_view->requestActivate();
    }
    Q_EMIT shownChanged();
    m_view->update();
    for (const int ms : {120, 360}) {
        QTimer::singleShot(ms, m_view, [this]() {
            if (m_shown && m_view) {
                m_view->update();
            }
        });
    }
    trace("shown");
    QTimer::singleShot(600, this, &AppsView::checkSources);
}

void AppsView::placeLayer()
{
    const bool window = m_style == QLatin1String("window");
    m_layer->setLayer(window ? LayerShellQt::Window::LayerTop : LayerShellQt::Window::LayerOverlay);
    m_layer->setExclusiveZone(window ? 0 : -1);
    m_layer->setKeyboardInteractivity(window ? LayerShellQt::Window::KeyboardInteractivityOnDemand : LayerShellQt::Window::KeyboardInteractivityExclusive);
    m_layer->setAnchors({LayerShellQt::Window::AnchorTop, LayerShellQt::Window::AnchorBottom, LayerShellQt::Window::AnchorLeft, LayerShellQt::Window::AnchorRight});
    if (!window && m_kde) {
        KWindowEffects::enableBlurBehind(m_view, false);
    }
}

void AppsView::setPanel(qreal x, qreal y, qreal width, qreal height, qreal radius)
{
    if (!m_view || !m_shown || !m_kde) {
        return;
    }
    if (m_style != QLatin1String("window") || width < 2 || height < 2 || m_efficient) {
        KWindowEffects::enableBlurBehind(m_view, false);
        return;
    }
    QPainterPath path;
    path.addRoundedRect(QRectF(QRectF(x, y, width, height).toAlignedRect()), radius, radius);
    KWindowEffects::enableBlurBehind(m_view, true, QRegion(path.toFillPolygon().toPolygon()));
}

void AppsView::hide()
{
    if (!m_shown) {
        return;
    }
    m_shown = false;
    Q_EMIT shownChanged();
    m_unmapTimer.start(m_reduceMotion ? 260 : 420);
}

void AppsView::finishHide()
{
    if (!m_shown && m_unmapTimer.isActive()) {
        m_unmapTimer.stop();
        unmap();
    }
}

void AppsView::unmap()
{
    if (m_shown || !m_view) {
        return;
    }
    if (m_kde) {
        KWindowEffects::enableBlurBehind(m_view, false);
    }
    if (m_layered) {
        m_layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
        m_layer->setLayer(LayerShellQt::Window::LayerBackground);
        m_layer->setAnchors(LayerShellQt::Window::AnchorTop);
        m_view->resize(1, 1);
        m_view->setFlag(Qt::WindowTransparentForInput, true);
        commit();
    } else {
        m_view->hide();
    }
}

void AppsView::toggle()
{
    if (m_shown) {
        hide();
    } else {
        show();
    }
}

void AppsView::Toggle()
{
    toggle();
}

void AppsView::Show()
{
    show();
}

void AppsView::Hide()
{
    hide();
}

const AppEntry *AppsView::find(const QString &id) const
{
    for (const AppEntry &e : m_entries) {
        if (e.id == id) {
            return &e;
        }
    }
    return nullptr;
}

void AppsView::launch(const QString &id)
{
    const AppEntry *e = find(id);
    if (!e) {
        return;
    }
    m_pending = e->service;
    if (m_layered && m_view && KWindowSystem::isPlatformWayland()) {
        m_tokenTimer.start();
        KWaylandExtras::requestXdgActivationToken(m_view, KWaylandExtras::lastInputSerial(m_view), e->id);
    } else {
        startLaunch(QString());
    }
    hide();
}

void AppsView::startLaunch(const QString &token)
{
    if (!m_pending) {
        return;
    }
    auto *job = new KIO::ApplicationLauncherJob(m_pending);
    m_pending.reset();
    m_tokenTimer.stop();
    if (!token.isEmpty()) {
        job->setStartupId(token.toUtf8());
    }
    job->start();
}

bool AppsView::pinned(const QString &id)
{
    if (m_pinOverride.contains(id)) {
        return m_pinOverride.value(id);
    }
    const AppEntry *e = find(id);
    if (!e) {
        return false;
    }
    const QString text = readFile(configDir() + QStringLiteral("/plasma-org.kde.plasma.desktop-appletsrc"));
    const QStringList lines = text.split(QLatin1Char('\n'));
    for (const QString &line : lines) {
        if (!line.startsWith(QLatin1String("launchers="))) {
            continue;
        }
        const QStringList list = line.mid(10).split(QLatin1Char(','));
        for (const QString &item : list) {
            const QString t = item.trimmed();
            if (t == QStringLiteral("applications:") + e->storageId || t.endsWith(QLatin1Char('/') + e->storageId)) {
                return true;
            }
        }
    }
    return false;
}

void AppsView::setPinned(const QString &id, bool pin)
{
    const AppEntry *e = find(id);
    if (!e) {
        return;
    }
    m_pinOverride.insert(id, pin);
    QProcess::startDetached(QStringLiteral("kwick-apps"), {pin ? QStringLiteral("pin") : QStringLiteral("unpin"), e->storageId});
}

void AppsView::reveal(const QString &id)
{
    const AppEntry *e = find(id);
    if (!e || e->path.isEmpty()) {
        return;
    }
    hide();
    KIO::highlightInFileManager({QUrl::fromLocalFile(e->path)});
}

void AppsView::uninstall(const QString &id)
{
    const AppEntry *e = find(id);
    if (!e) {
        return;
    }
    hide();
    QProcess::startDetached(QStringLiteral("kwick-apps"), {QStringLiteral("uninstall"), e->path.isEmpty() ? e->storageId : e->path});
}
