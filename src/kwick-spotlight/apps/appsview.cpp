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
#include <QDBusPendingCallWatcher>
#include <QDBusReply>
#include <QDBusVariant>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFileSystemWatcher>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QKeySequence>
#include <QMargins>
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
#include <QSaveFile>
#include <QScreen>
#include <QSet>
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

QByteArray readBytes(const QString &path)
{
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? file.readAll() : QByteArray();
}

QString readFile(const QString &path)
{
    return QString::fromUtf8(readBytes(path));
}

QString fileStamp(const QString &path)
{
    const QFileInfo info(path);
    if (!info.exists()) {
        return QStringLiteral("-");
    }
    return QString::number(info.lastModified().toMSecsSinceEpoch()) + QLatin1Char(':') + QString::number(info.size());
}

QString filesStamp(const QStringList &paths)
{
    QString out;
    for (const QString &path : paths) {
        out += fileStamp(path) + QLatin1Char(';');
    }
    return out;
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
    m_configTimer.setSingleShot(true);
    m_configTimer.setInterval(50);
    connect(&m_configTimer, &QTimer::timeout, this, &AppsView::onConfigChanged);
    m_marginTimer.setSingleShot(true);
    m_marginTimer.setInterval(0);
    connect(&m_marginTimer, &QTimer::timeout, this, &AppsView::syncHomeTopMargin);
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
    const QSize initialSize = screen ? (screen->availableGeometry().isValid() ? screen->availableGeometry().size() : screen->size()) : QSize(1920, 1080);
    m_stage = QSizeF(initialSize);
    loadHomeLayout();
    refreshLook();
    m_watcher = new QFileSystemWatcher(this);
    watchConfig();
    connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, [this]() {
        m_configTimer.start();
    });
    connect(m_watcher, &QFileSystemWatcher::fileChanged, this, [this]() {
        m_configTimer.start();
    });
    if (m_kde) {
        QDBusConnection::sessionBus().connect(
            QStringLiteral("org.kde.KWin"),
            QStringLiteral("/org/kde/KWin"),
            QStringLiteral("org.kde.KWin.TabletModeManager"),
            QStringLiteral("tabletModeChanged"),
            this,
            SLOT(onTabletModeChanged(bool)));
        queryTabletMode();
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
    const bool lowRam = keyValue(readKwick(QStringLiteral("performance")), QStringLiteral("reasons")).split(QLatin1Char(',')).contains(QStringLiteral("ram"));
    if (warm && (m_efficient || lowRam)) {
        warm = false;
    }
    if (warm) {
        QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_APPS_WARM_DELAY") > 0 ? qEnvironmentVariableIntValue("KWICK_APPS_WARM_DELAY") : 2500, this, [this]() {
            if (!m_loaded) {
                reload();
            }
            if (m_homeMode) {
                updateHomeMode();
            } else if (!m_efficient && m_layout != QLatin1String("windows")) {
                refreshWallpaper();
                createView();
            }
            trace("warm");
        });
    }
    updateHomeMode();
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
    if (!QFileInfo::exists(dir)) {
        QDir().mkpath(dir);
    }
    const QStringList paths = {
        dir,
        dir + QStringLiteral("/layout"),
        dir + QStringLiteral("/apps-style"),
        dir + QStringLiteral("/appearance"),
        dir + QStringLiteral("/a11y"),
        dir + QStringLiteral("/performance"),
        dir + QStringLiteral("/touch"),
        dir + QStringLiteral("/dock.conf"),
        dir + QStringLiteral("/homescreen.json"),
    };
    const QStringList watchedFiles = m_watcher->files();
    const QStringList watchedDirs = m_watcher->directories();
    for (const QString &path : paths) {
        if (QFileInfo::exists(path) && !watchedFiles.contains(path) && !watchedDirs.contains(path)) {
            m_watcher->addPath(path);
        }
    }
}

void AppsView::onConfigChanged()
{
    watchConfig();
    refreshLook();
    if (m_loaded && fileStamp(configDir() + QStringLiteral("/kwick/dock.conf")) != m_dockStamp) {
        rebuildFavorites();
    }
    const QString path = homeLayoutPath();
    const QString stamp = fileStamp(path);
    if (stamp != m_homeStamp) {
        m_homeStamp = stamp;
        const QByteArray raw = readBytes(path);
        if (raw != m_lastHomeJson) {
            parseHomeLayout(raw);
            if (m_loaded) {
                reconcileHomeLayout();
                rebuild();
            }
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

QVariantList AppsView::favorites() const
{
    return m_favorites;
}

QVariantList AppsView::folders() const
{
    return m_folders;
}

bool AppsView::homeLayoutActive() const
{
    return m_homeMode && m_query.trimmed().isEmpty() && (m_group.isEmpty() || m_group == QLatin1String("all"));
}

bool AppsView::homeMode() const
{
    return m_homeMode;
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
    m_fingerprint = AppIndex::fingerprint(AppIndex::sourceDirs(extra));
    m_entries = AppIndex::load(extra, {SelfId});
    m_entryIndex.clear();
    m_entryIndex.reserve(m_entries.size());
    for (int i = 0; i < m_entries.size(); ++i) {
        m_entryIndex.insert(m_entries.at(i).id, i);
    }
    m_loaded = true;
    reconcileHomeLayout();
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
    rebuildFavorites();
    trace("index loaded");
}

QString AppsView::homeLayoutPath() const
{
    return configDir() + QStringLiteral("/kwick/homescreen.json");
}

void AppsView::loadHomeLayout()
{
    const QString path = homeLayoutPath();
    m_homeStamp = fileStamp(path);
    parseHomeLayout(readBytes(path));
}

void AppsView::parseHomeLayout(const QByteArray &raw)
{
    m_lastHomeJson = raw;
    m_homeLayout.clear();
    if (raw.trimmed().isEmpty()) {
        return;
    }
    const QJsonDocument doc = QJsonDocument::fromJson(raw);
    if (!doc.isObject()) {
        return;
    }
    const QJsonArray arr = doc.object().value(QStringLiteral("items")).toArray();
    for (const QJsonValue &v : arr) {
        if (v.isString()) {
            const QString id = v.toString().trimmed();
            if (!id.isEmpty()) {
                m_homeLayout.append(HomeItem{false, id, QString(), {}});
            }
            continue;
        }
        if (!v.isObject()) {
            continue;
        }
        const QJsonObject obj = v.toObject();
        const QString type = obj.value(QStringLiteral("type")).toString();
        const QString id = obj.value(QStringLiteral("id")).toString().trimmed();
        if (id.isEmpty()) {
            continue;
        }
        if (type == QLatin1String("folder")) {
            QString name = obj.value(QStringLiteral("name")).toString().trimmed();
            if (name.isEmpty()) {
                name = QStringLiteral("Folder");
            }
            QStringList apps;
            const QJsonArray appArr = obj.value(QStringLiteral("apps")).toArray();
            for (const QJsonValue &av : appArr) {
                const QString appId = av.toString().trimmed();
                if (!appId.isEmpty() && !apps.contains(appId)) {
                    apps << appId;
                }
            }
            m_homeLayout.append(HomeItem{true, id, name, apps});
        } else {
            m_homeLayout.append(HomeItem{false, id, QString(), {}});
        }
    }
}

void AppsView::saveHomeLayout()
{
    QJsonArray arr;
    for (const HomeItem &item : std::as_const(m_homeLayout)) {
        if (item.isFolder) {
            QJsonArray apps;
            for (const QString &appId : item.apps) {
                apps.append(appId);
            }
            arr.append(QJsonObject{
                {QStringLiteral("type"), QStringLiteral("folder")},
                {QStringLiteral("id"), item.id},
                {QStringLiteral("name"), item.name},
                {QStringLiteral("apps"), apps},
            });
        } else {
            arr.append(QJsonObject{
                {QStringLiteral("type"), QStringLiteral("app")},
                {QStringLiteral("id"), item.id},
            });
        }
    }
    const QJsonObject root{
        {QStringLiteral("version"), 1},
        {QStringLiteral("items"), arr},
    };
    const QByteArray bytes = QJsonDocument(root).toJson(QJsonDocument::Indented);
    const QString path = homeLayoutPath();
    QDir().mkpath(QFileInfo(path).absolutePath());
    m_lastHomeJson = bytes;
    QSaveFile file(path);
    if (file.open(QIODevice::WriteOnly)) {
        file.write(bytes);
        file.commit();
    }
    m_homeStamp = fileStamp(path);
    watchConfig();
}

void AppsView::reconcileHomeLayout()
{
    if (!m_loaded) {
        return;
    }
    QList<HomeItem> next;
    next.reserve(std::max(m_homeLayout.size(), m_entries.size()));
    QSet<QString> placed;
    QSet<QString> seenFolders;
    for (const HomeItem &item : std::as_const(m_homeLayout)) {
        if (item.isFolder) {
            if (item.id.isEmpty() || seenFolders.contains(item.id)) {
                continue;
            }
            QStringList kept;
            for (const QString &appId : item.apps) {
                if (m_entryIndex.contains(appId) && !placed.contains(appId)) {
                    kept << appId;
                    placed.insert(appId);
                }
            }
            if (!kept.isEmpty()) {
                seenFolders.insert(item.id);
                next.append(HomeItem{true, item.id, item.name.isEmpty() ? QStringLiteral("Folder") : item.name, kept});
            }
        } else {
            if (m_entryIndex.contains(item.id) && !placed.contains(item.id)) {
                placed.insert(item.id);
                next.append(HomeItem{false, item.id, QString(), {}});
            }
        }
    }
    for (const AppEntry &e : std::as_const(m_entries)) {
        if (!placed.contains(e.id)) {
            placed.insert(e.id);
            next.append(HomeItem{false, e.id, QString(), {}});
        }
    }
    m_homeLayout = next;
    rebuildFolders();
}

void AppsView::rebuildFolders()
{
    QVariantList out;
    for (const HomeItem &item : std::as_const(m_homeLayout)) {
        if (item.isFolder) {
            out << QVariantMap{
                {QStringLiteral("id"), item.id},
                {QStringLiteral("name"), item.name},
                {QStringLiteral("count"), int(item.apps.size())},
            };
        }
    }
    if (out != m_folders) {
        m_folders = out;
        Q_EMIT foldersChanged();
    }
}

int AppsView::homeItemIndex(const QString &id) const
{
    for (int i = 0; i < m_homeLayout.size(); ++i) {
        if (m_homeLayout.at(i).id == id) {
            return i;
        }
    }
    return -1;
}

QString AppsView::nextFolderId() const
{
    QSet<QString> used;
    for (const HomeItem &item : m_homeLayout) {
        if (item.isFolder) {
            used.insert(item.id);
        }
    }
    for (int n = 1;; ++n) {
        const QString id = QStringLiteral("folder-") + QString::number(n);
        if (!used.contains(id)) {
            return id;
        }
    }
}

void AppsView::moveItem(const QString &id, int delta)
{
    if (!m_loaded || delta == 0) {
        return;
    }
    const int from = homeItemIndex(id);
    if (from < 0) {
        return;
    }
    const int to = std::clamp(from + delta, 0, int(m_homeLayout.size()) - 1);
    if (to == from) {
        return;
    }
    m_homeLayout.move(from, to);
    saveHomeLayout();
    rebuildFolders();
    rebuild();
}

void AppsView::moveItemTo(const QString &id, int toIndex)
{
    if (!m_loaded || m_homeLayout.isEmpty()) {
        return;
    }
    const int from = homeItemIndex(id);
    if (from < 0) {
        return;
    }
    const int to = std::clamp(toIndex, 0, int(m_homeLayout.size()) - 1);
    if (to == from) {
        return;
    }
    m_homeLayout.move(from, to);
    saveHomeLayout();
    rebuildFolders();
    rebuild();
}

QString AppsView::createFolder(const QString &name, const QString &firstAppId)
{
    if (!m_loaded || !m_entryIndex.contains(firstAppId)) {
        return QString();
    }
    QString clean = name.trimmed();
    if (clean.isEmpty()) {
        clean = QStringLiteral("Folder");
    }
    const QString folderId = nextFolderId();
    int insertAt = -1;
    for (int i = 0; i < m_homeLayout.size(); ++i) {
        HomeItem &item = m_homeLayout[i];
        if (!item.isFolder && item.id == firstAppId) {
            item = HomeItem{true, folderId, clean, {firstAppId}};
            insertAt = i;
            break;
        }
        if (item.isFolder && item.apps.removeOne(firstAppId)) {
            if (item.apps.isEmpty()) {
                item = HomeItem{true, folderId, clean, {firstAppId}};
                insertAt = i;
            } else {
                m_homeLayout.insert(i + 1, HomeItem{true, folderId, clean, {firstAppId}});
                insertAt = i + 1;
            }
            break;
        }
    }
    if (insertAt < 0) {
        m_homeLayout.append(HomeItem{true, folderId, clean, {firstAppId}});
    }
    saveHomeLayout();
    rebuildFolders();
    rebuild();
    return folderId;
}

QString AppsView::createFolderWith(const QString &name, const QString &firstAppId, const QString &secondAppId)
{
    if (!m_loaded || !m_entryIndex.contains(firstAppId) || !m_entryIndex.contains(secondAppId) || firstAppId == secondAppId) {
        return QString();
    }
    QString clean = name.trimmed();
    if (clean.isEmpty()) {
        clean = QStringLiteral("Folder");
    }
    for (int i = m_homeLayout.size() - 1; i >= 0; --i) {
        HomeItem &item = m_homeLayout[i];
        if (!item.isFolder && item.id == secondAppId) {
            m_homeLayout.removeAt(i);
        } else if (item.isFolder && item.apps.removeOne(secondAppId)) {
            if (item.apps.isEmpty()) {
                m_homeLayout.removeAt(i);
            }
        }
    }
    const QString folderId = nextFolderId();
    const QStringList members{firstAppId, secondAppId};
    int insertAt = -1;
    for (int i = 0; i < m_homeLayout.size(); ++i) {
        HomeItem &item = m_homeLayout[i];
        if (!item.isFolder && item.id == firstAppId) {
            item = HomeItem{true, folderId, clean, members};
            insertAt = i;
            break;
        }
        if (item.isFolder && item.apps.removeOne(firstAppId)) {
            if (item.apps.isEmpty()) {
                item = HomeItem{true, folderId, clean, members};
                insertAt = i;
            } else {
                m_homeLayout.insert(i + 1, HomeItem{true, folderId, clean, members});
                insertAt = i + 1;
            }
            break;
        }
    }
    if (insertAt < 0) {
        m_homeLayout.append(HomeItem{true, folderId, clean, members});
    }
    saveHomeLayout();
    rebuildFolders();
    rebuild();
    return folderId;
}

void AppsView::addToFolder(const QString &appId, const QString &folderId)
{
    if (!m_loaded || !m_entryIndex.contains(appId)) {
        return;
    }
    int target = homeItemIndex(folderId);
    if (target < 0 || !m_homeLayout.at(target).isFolder) {
        return;
    }
    if (m_homeLayout.at(target).apps.contains(appId)) {
        return;
    }
    for (int i = m_homeLayout.size() - 1; i >= 0; --i) {
        HomeItem &item = m_homeLayout[i];
        if (!item.isFolder && item.id == appId) {
            m_homeLayout.removeAt(i);
        } else if (item.isFolder && item.id != folderId && item.apps.removeOne(appId)) {
            if (item.apps.isEmpty()) {
                m_homeLayout.removeAt(i);
            }
        }
    }
    target = homeItemIndex(folderId);
    if (target < 0) {
        return;
    }
    m_homeLayout[target].apps << appId;
    saveHomeLayout();
    rebuildFolders();
    rebuild();
}

void AppsView::removeFromFolder(const QString &appId, const QString &folderId)
{
    if (!m_loaded) {
        return;
    }
    const int idx = homeItemIndex(folderId);
    if (idx < 0 || !m_homeLayout.at(idx).isFolder) {
        return;
    }
    if (!m_homeLayout[idx].apps.removeOne(appId)) {
        return;
    }
    if (m_homeLayout.at(idx).apps.isEmpty()) {
        m_homeLayout[idx] = HomeItem{false, appId, QString(), {}};
    } else {
        m_homeLayout.insert(idx + 1, HomeItem{false, appId, QString(), {}});
    }
    saveHomeLayout();
    rebuildFolders();
    rebuild();
}

void AppsView::moveInFolder(const QString &folderId, const QString &appId, int delta)
{
    if (!m_loaded || delta == 0) {
        return;
    }
    const int idx = homeItemIndex(folderId);
    if (idx < 0 || !m_homeLayout.at(idx).isFolder) {
        return;
    }
    QStringList &apps = m_homeLayout[idx].apps;
    const int from = apps.indexOf(appId);
    if (from < 0) {
        return;
    }
    const int to = std::clamp(from + delta, 0, int(apps.size()) - 1);
    if (to == from) {
        return;
    }
    apps.move(from, to);
    saveHomeLayout();
    rebuild();
}

void AppsView::renameFolder(const QString &folderId, const QString &name)
{
    if (!m_loaded) {
        return;
    }
    const int idx = homeItemIndex(folderId);
    if (idx < 0 || !m_homeLayout.at(idx).isFolder) {
        return;
    }
    const QString clean = name.trimmed();
    if (clean.isEmpty() || m_homeLayout.at(idx).name == clean) {
        return;
    }
    m_homeLayout[idx].name = clean;
    saveHomeLayout();
    rebuildFolders();
    rebuild();
}

void AppsView::dissolveFolder(const QString &folderId)
{
    if (!m_loaded) {
        return;
    }
    const int idx = homeItemIndex(folderId);
    if (idx < 0 || !m_homeLayout.at(idx).isFolder) {
        return;
    }
    const QStringList apps = m_homeLayout.at(idx).apps;
    m_homeLayout.removeAt(idx);
    for (int i = 0; i < apps.size(); ++i) {
        m_homeLayout.insert(idx + i, HomeItem{false, apps.at(i), QString(), {}});
    }
    saveHomeLayout();
    rebuildFolders();
    rebuild();
}

void AppsView::rebuildFavorites()
{
    m_dockStamp = fileStamp(configDir() + QStringLiteral("/kwick/dock.conf"));
    QStringList ids;
    const QString dockConf = readKwick(QStringLiteral("dock.conf"));
    const QString rawPinned = keyValue(dockConf, QStringLiteral("pinned"));
    const QStringList list = rawPinned.split(QLatin1Char(','), Qt::SkipEmptyParts);
    for (QString item : list) {
        item = item.trimmed();
        if (item.endsWith(QLatin1String(".desktop"))) {
            item.chop(8);
        }
        if (!item.isEmpty() && item != SelfId && !ids.contains(item)) {
            ids << item;
        }
    }
    if (ids.isEmpty()) {
        ids = {
            QStringLiteral("org.kde.dolphin"),
            QStringLiteral("firefox-esr"),
            QStringLiteral("kwick-notes"),
            QStringLiteral("kwick-store"),
            QStringLiteral("kwick-settings"),
        };
    }
    QVariantList favs;
    for (const QString &id : std::as_const(ids)) {
        const AppEntry *e = find(id);
        if (!e) {
            continue;
        }
        if (m_pinOverride.contains(e->id) && !m_pinOverride.value(e->id)) {
            continue;
        }
        favs << QVariantMap{
            {QStringLiteral("id"), e->id},
            {QStringLiteral("name"), e->name},
            {QStringLiteral("icon"), e->icon},
            {QStringLiteral("comment"), e->comment.isEmpty() ? e->genericName : e->comment},
            {QStringLiteral("group"), e->group},
        };
        if (favs.size() >= 6) {
            break;
        }
    }
    if (favs != m_favorites) {
        m_favorites = favs;
        Q_EMIT favoritesChanged();
    }
}

void AppsView::queryTabletMode()
{
    QDBusMessage msg = QDBusMessage::createMethodCall(
        QStringLiteral("org.kde.KWin"),
        QStringLiteral("/org/kde/KWin"),
        QStringLiteral("org.freedesktop.DBus.Properties"),
        QStringLiteral("Get"));
    msg << QStringLiteral("org.kde.KWin.TabletModeManager") << QStringLiteral("tabletMode");
    auto *watcher = new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(msg), this);
    connect(watcher, &QDBusPendingCallWatcher::finished, this, [this](QDBusPendingCallWatcher *w) {
        QDBusPendingReply<QDBusVariant> reply = *w;
        w->deleteLater();
        if (reply.isValid()) {
            onTabletModeChanged(reply.value().variant().toBool());
        }
    });
}

void AppsView::onTabletModeChanged(bool tablet)
{
    if (m_tabletMode == tablet) {
        return;
    }
    m_tabletMode = tablet;
    updateHomeMode();
}

void AppsView::updateHomeMode()
{
    const bool next = m_layered && (m_tabletMode || m_tabletFile) && m_homeEnabled;
    if (next == m_homeMode) {
        if (m_homeMode && m_view && !m_shown) {
            m_shown = true;
            placeLayer();
            m_view->setFlag(Qt::WindowTransparentForInput, false);
            commit();
            Q_EMIT shownChanged();
        }
        return;
    }
    m_homeMode = next;
    Q_EMIT homeModeChanged();
    if (m_homeMode) {
        if (!m_loaded) {
            reload();
        } else {
            reconcileHomeLayout();
            rebuild();
            rebuildFavorites();
        }
        createView();
        m_unmapTimer.stop();
        m_pinOverride.clear();
        m_shown = true;
        placeLayer();
        m_view->setFlag(Qt::WindowTransparentForInput, false);
        commit();
        Q_EMIT shownChanged();
        m_view->update();
    } else {
        if (m_loaded) {
            rebuild();
        }
        if (m_view) {
            m_shown = false;
            m_unmapTimer.stop();
            Q_EMIT shownChanged();
            unmap();
        }
    }
}

void AppsView::rebuild()
{
    QVariantList items;
    if (homeLayoutActive()) {
        items.reserve(m_homeLayout.size());
        for (const HomeItem &item : std::as_const(m_homeLayout)) {
            if (item.isFolder) {
                QVariantList folderApps;
                QStringList previewIcons;
                folderApps.reserve(item.apps.size());
                for (const QString &appId : item.apps) {
                    const AppEntry *e = find(appId);
                    if (!e) {
                        continue;
                    }
                    folderApps << QVariantMap{
                        {QStringLiteral("type"), QStringLiteral("app")},
                        {QStringLiteral("id"), e->id},
                        {QStringLiteral("name"), e->name},
                        {QStringLiteral("icon"), e->icon},
                        {QStringLiteral("comment"), e->comment.isEmpty() ? e->genericName : e->comment},
                        {QStringLiteral("group"), e->group},
                    };
                    if (previewIcons.size() < 4) {
                        previewIcons << e->icon;
                    }
                }
                if (folderApps.isEmpty()) {
                    continue;
                }
                items << QVariantMap{
                    {QStringLiteral("type"), QStringLiteral("folder")},
                    {QStringLiteral("id"), item.id},
                    {QStringLiteral("name"), item.name},
                    {QStringLiteral("icon"), previewIcons.isEmpty() ? QStringLiteral("folder") : previewIcons.first()},
                    {QStringLiteral("apps"), folderApps},
                    {QStringLiteral("previewIcons"), previewIcons},
                    {QStringLiteral("count"), int(folderApps.size())},
                };
            } else {
                const AppEntry *e = find(item.id);
                if (!e) {
                    continue;
                }
                items << QVariantMap{
                    {QStringLiteral("type"), QStringLiteral("app")},
                    {QStringLiteral("id"), e->id},
                    {QStringLiteral("name"), e->name},
                    {QStringLiteral("icon"), e->icon},
                    {QStringLiteral("comment"), e->comment.isEmpty() ? e->genericName : e->comment},
                    {QStringLiteral("group"), e->group},
                };
            }
        }
    } else {
        const QList<int> hits = AppIndex::filter(m_entries, m_query, m_group);
        items.reserve(hits.size());
        for (int i : hits) {
            const AppEntry &e = m_entries.at(i);
            items << QVariantMap{
                {QStringLiteral("type"), QStringLiteral("app")},
                {QStringLiteral("id"), e.id},
                {QStringLiteral("name"), e.name},
                {QStringLiteral("icon"), e.icon},
                {QStringLiteral("comment"), e.comment.isEmpty() ? e.genericName : e.comment},
                {QStringLiteral("group"), e.group},
            };
        }
    }
    if (items != m_items || !m_loaded) {
        m_items = items;
        Q_EMIT itemsChanged();
    }
}

void AppsView::checkSources()
{
    KSycoca::self()->ensureCacheValid();
    if (AppIndex::fingerprint(AppIndex::sourceDirs(AppIndex::extraDirs())) != m_fingerprint) {
        m_reloadTimer.start();
    }
}

void AppsView::refreshLook()
{
    const QString cfg = configDir();
    const QString kwick = cfg + QStringLiteral("/kwick/");
    const QString stamp = filesStamp({
        kwick + QStringLiteral("layout"),
        kwick + QStringLiteral("appearance"),
        kwick + QStringLiteral("a11y"),
        kwick + QStringLiteral("apps-style"),
        kwick + QStringLiteral("performance"),
        kwick + QStringLiteral("touch"),
        cfg + QStringLiteral("/kdeglobals"),
    });
    if (stamp == m_lookStamp) {
        return;
    }
    m_lookStamp = stamp;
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
    const QString touchText = readKwick(QStringLiteral("touch"));
    const bool homeEnabled = keyValue(touchText, QStringLiteral("homescreen")) != QLatin1String("off");
    const bool tabletFile = keyValue(touchText, QStringLiteral("tabletnow")) == QLatin1String("yes");
    const QColor accent = parseAccent(KConfigGroup(globals, QStringLiteral("General")).readEntry("AccentColor", QString()).trimmed());
    const bool layoutChanged = layout != m_layout;
    if (layoutChanged || style != m_style || dark != m_dark || reduce != m_reduceMotion || accent != m_accent || efficient != m_efficient) {
        m_efficient = efficient;
        m_layout = layout;
        m_style = style;
        m_dark = dark;
        m_reduceMotion = reduce;
        m_accent = accent;
        Q_EMIT lookChanged();
    }
    if (homeEnabled != m_homeEnabled || tabletFile != m_tabletFile) {
        m_homeEnabled = homeEnabled;
        m_tabletFile = tabletFile;
        updateHomeMode();
    } else if (layoutChanged && m_homeMode && m_layered) {
        m_marginTimer.start();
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
        } else if (m_shown && m_wasActive && !m_homeMode && (!m_layered || m_style == QLatin1String("window"))) {
            hide();
        }
    });

    m_view->rootContext()->setContextProperty(QStringLiteral("apps"), this);
    const QString qml = qEnvironmentVariable("KWICK_APPS_QML", QStringLiteral("/usr/share/kwick/apps/Apps.qml"));
    m_view->setSource(QUrl::fromLocalFile(qml));
    auto fit = [this]() {
        if (m_view->width() > 1 && m_view->height() > 1) {
            if (m_homeMode && m_layered && m_shown) {
                m_marginTimer.start();
            }
            if (QSizeF(m_view->size()) != m_stage) {
                m_stage = m_view->size();
                Q_EMIT stageChanged();
            }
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
    if (m_homeMode) {
        if (!m_loaded) {
            reload();
        } else if (!m_pinOverride.isEmpty() || fileStamp(configDir() + QStringLiteral("/kwick/dock.conf")) != m_dockStamp) {
            rebuildFavorites();
        }
        createView();
        m_unmapTimer.stop();
        bool filterReset = false;
        if (!m_query.isEmpty()) {
            m_query.clear();
            Q_EMIT queryChanged();
            filterReset = true;
        }
        if (m_group != QLatin1String("all")) {
            m_group = QStringLiteral("all");
            Q_EMIT groupChanged();
            filterReset = true;
        }
        if (filterReset) {
            rebuild();
        }
        if (!m_shown) {
            m_shown = true;
            placeLayer();
            m_view->setFlag(Qt::WindowTransparentForInput, false);
            commit();
            Q_EMIT shownChanged();
        }
        m_view->update();
        QTimer::singleShot(400, this, &AppsView::checkSources);
        return;
    }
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

int AppsView::homeTopReserve() const
{
    const int layoutTop = m_layout == QLatin1String("macos") ? 36 : 30;
    QScreen *screen = m_view && m_view->screen() ? m_view->screen() : QGuiApplication::primaryScreen();
    const int availTop = screen ? std::max(0, screen->availableGeometry().top() - screen->geometry().top()) : 0;
    return std::max(30, std::max(layoutTop, availTop));
}

void AppsView::syncHomeTopMargin()
{
    if (!m_homeMode || !m_layered || !m_view || !m_layer || !m_shown) {
        return;
    }
    if (m_view->width() <= 1 || m_view->height() <= 1) {
        return;
    }
    QScreen *screen = m_view->screen() ? m_view->screen() : QGuiApplication::primaryScreen();
    if (!screen) {
        return;
    }
    const int screenH = screen->size().height();
    if (screenH <= 0) {
        return;
    }
    const int minTop = homeTopReserve();
    const int compositorReserved = std::max(0, screenH - m_view->height() - m_homeTopMargin);
    const int wantMargin = compositorReserved >= minTop ? 0 : (minTop - compositorReserved);
    if (wantMargin != m_homeTopMargin) {
        m_homeTopMargin = wantMargin;
        m_layer->setMargins(QMargins(0, m_homeTopMargin, 0, 0));
        commit();
    }
}

void AppsView::placeLayer()
{
    if (m_homeMode) {
        m_layer->setLayer(LayerShellQt::Window::LayerBottom);
        m_layer->setExclusiveZone(0);
        m_layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityOnDemand);
        m_layer->setAnchors({LayerShellQt::Window::AnchorTop, LayerShellQt::Window::AnchorBottom, LayerShellQt::Window::AnchorLeft, LayerShellQt::Window::AnchorRight});
        m_layer->setMargins(QMargins(0, m_homeTopMargin, 0, 0));
        if (m_kde) {
            KWindowEffects::enableBlurBehind(m_view, false);
        }
        m_marginTimer.start();
        return;
    }
    m_marginTimer.stop();
    m_homeTopMargin = 0;
    const bool window = m_style == QLatin1String("window");
    m_layer->setLayer(window ? LayerShellQt::Window::LayerTop : LayerShellQt::Window::LayerOverlay);
    m_layer->setExclusiveZone(window ? 0 : -1);
    m_layer->setKeyboardInteractivity(window ? LayerShellQt::Window::KeyboardInteractivityOnDemand : LayerShellQt::Window::KeyboardInteractivityExclusive);
    m_layer->setAnchors({LayerShellQt::Window::AnchorTop, LayerShellQt::Window::AnchorBottom, LayerShellQt::Window::AnchorLeft, LayerShellQt::Window::AnchorRight});
    m_layer->setMargins(QMargins(0, 0, 0, 0));
    if (!window && m_kde) {
        KWindowEffects::enableBlurBehind(m_view, false);
    }
}

void AppsView::setPanel(qreal x, qreal y, qreal width, qreal height, qreal radius)
{
    if (!m_view || !m_shown || !m_kde) {
        return;
    }
    if (m_homeMode || m_style != QLatin1String("window") || width < 2 || height < 2 || m_efficient) {
        KWindowEffects::enableBlurBehind(m_view, false);
        return;
    }
    QPainterPath path;
    path.addRoundedRect(QRectF(QRectF(x, y, width, height).toAlignedRect()), radius, radius);
    KWindowEffects::enableBlurBehind(m_view, true, QRegion(path.toFillPolygon().toPolygon()));
}

void AppsView::hide()
{
    if (m_homeMode) {
        if (!m_query.isEmpty()) {
            m_query.clear();
            Q_EMIT queryChanged();
            rebuild();
        }
        return;
    }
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
        m_marginTimer.stop();
        m_homeTopMargin = 0;
        m_layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
        m_layer->setLayer(LayerShellQt::Window::LayerBackground);
        m_layer->setAnchors(LayerShellQt::Window::AnchorTop);
        m_layer->setMargins(QMargins(0, 0, 0, 0));
        m_view->resize(1, 1);
        m_view->setFlag(Qt::WindowTransparentForInput, true);
        commit();
    } else {
        m_view->hide();
    }
}

void AppsView::toggle()
{
    if (m_homeMode) {
        show();
        return;
    }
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

void AppsView::Home()
{
    show();
}

const AppEntry *AppsView::find(const QString &id) const
{
    const auto it = m_entryIndex.constFind(id);
    return it != m_entryIndex.constEnd() ? &m_entries.at(it.value()) : nullptr;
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
    rebuildFavorites();
    QTimer::singleShot(600, this, &AppsView::rebuildFavorites);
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
