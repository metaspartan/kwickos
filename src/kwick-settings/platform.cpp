#include "platform.h"

#include <KWindowEffects>
#include <KWindowSystem>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QProcess>
#include <QStandardPaths>

#ifdef KWICK_KCM
#include <KPluginMetaData>
#include <KQuickConfigModule>
#include <KQuickConfigModuleLoader>
#endif

namespace
{
const QString QuickSpace = QStringLiteral("plasma/kcms/systemsettings");
const QString WidgetSpace = QStringLiteral("plasma/kcms/systemsettings_qwidgets");
}

Platform::Platform(std::shared_ptr<QQmlEngine> engine, QObject *parent)
    : QObject(parent)
    , m_engine(std::move(engine))
    , m_parentConfigDir(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation))
    , m_configDir(m_parentConfigDir + QStringLiteral("/kwick"))
    , m_watchedNames({
          QStringLiteral("appearance"),
          QStringLiteral("colors.json"),
          QStringLiteral("layout"),
          QStringLiteral("touch"),
          QStringLiteral("performance"),
          QStringLiteral("a11y"),
          QStringLiteral("dock.conf"),
      })
{
    m_efficient = readEfficient();
    m_configDebounce.setSingleShot(true);
    m_configDebounce.setInterval(80);
    connect(&m_configDebounce, &QTimer::timeout, this, [this]() {
        m_configCache.clear();
        syncConfigWatch();
        m_efficient = readEfficient();
        Q_EMIT configChanged();
    });
    connect(&m_configWatcher, &QFileSystemWatcher::directoryChanged, this, [this](const QString &path) {
        if (path != m_configDir && !QDir(m_configDir).exists()) {
            return;
        }
        scheduleConfigReload();
    });
    connect(&m_configWatcher, &QFileSystemWatcher::fileChanged, this, [this](const QString &) {
        scheduleConfigReload();
    });
    syncConfigWatch();
}

Platform::~Platform()
{
    delete m_kcm.data();
}

QString Platform::readConfig(const QString &name) const
{
    if (name.isEmpty() || name.contains(QLatin1String("..")) || name.startsWith(QLatin1Char('/'))) {
        return {};
    }
    const auto it = m_configCache.constFind(name);
    if (it != m_configCache.constEnd()) {
        return it.value();
    }
    const QString fp = m_configDir + QLatin1Char('/') + name;
    QString content;
    QFile file(fp);
    if (file.open(QIODevice::ReadOnly | QIODevice::Text)) {
        content = QString::fromUtf8(file.readAll());
        if (!m_watchedNames.contains(name) && m_watchedNames.size() < 32) {
            m_watchedNames.insert(name);
            if (!m_configWatcher.files().contains(fp)) {
                m_configWatcher.addPath(fp);
            }
        }
    }
    m_configCache.insert(name, content);
    return content;
}

bool Platform::efficient() const
{
    return m_efficient;
}

bool Platform::readEfficient() const
{
    const QString text = readConfig(QStringLiteral("performance"));
    const QStringList lines = text.split(QLatin1Char('\n'));
    for (const QString &line : lines) {
        if (line.trimmed() == QLatin1String("efficient=true")) {
            return true;
        }
    }
    return false;
}

void Platform::scheduleConfigReload()
{
    m_configCache.clear();
    m_configDebounce.start();
}

void Platform::syncConfigWatch()
{
    if (QDir(m_configDir).exists()) {
        if (!m_parentConfigDir.isEmpty() && m_parentConfigDir != m_configDir && m_configWatcher.directories().contains(m_parentConfigDir)) {
            m_configWatcher.removePath(m_parentConfigDir);
        }
        if (!m_configWatcher.directories().contains(m_configDir)) {
            m_configWatcher.addPath(m_configDir);
        }
        const QStringList watched = m_configWatcher.files();
        for (const QString &name : std::as_const(m_watchedNames)) {
            const QString fp = m_configDir + QLatin1Char('/') + name;
            if (QFileInfo::exists(fp) && !watched.contains(fp)) {
                m_configWatcher.addPath(fp);
            }
        }
    } else if (!m_parentConfigDir.isEmpty() && QDir(m_parentConfigDir).exists() && !m_configWatcher.directories().contains(m_parentConfigDir)) {
        m_configWatcher.addPath(m_parentConfigDir);
    }
}

void Platform::setBlur(QWindow *window, bool enable) const
{
    if (window) {
        KWindowEffects::enableBlurBehind(window, enable);
    }
}

void Platform::activate(QWindow *window) const
{
    if (!window) {
        return;
    }
    window->show();
    window->raise();
    window->requestActivate();
    KWindowSystem::activateWindow(window);
}

bool Platform::shown() const
{
    return m_shown;
}

void Platform::markShown()
{
    if (!m_shown) {
        m_shown = true;
        Q_EMIT shownChanged();
    }
}

void Platform::request(const QString &page, const QString &token)
{
    if (!token.isEmpty()) {
        KWindowSystem::setCurrentXdgActivationToken(token);
    }
    Q_EMIT activated(page);
}

bool Platform::kcmSupport() const
{
#ifdef KWICK_KCM
    return true;
#else
    return false;
#endif
}

QObject *Platform::kcm() const
{
    return m_kcm.data();
}

QString Platform::kcmError() const
{
    return m_kcmError;
}

QString Platform::kcmFile(const QString &id, const QString &space) const
{
    if (id.isEmpty() || id.contains(QLatin1Char('/'))) {
        return {};
    }
    const QString key = space + QLatin1Char('/') + id;
    const auto it = m_kcmFileCache.constFind(key);
    if (it != m_kcmFileCache.constEnd()) {
        return it.value();
    }
    QString found;
    const QStringList dirs = QCoreApplication::libraryPaths();
    for (const QString &dir : dirs) {
        const QString path = dir + QLatin1Char('/') + space + QLatin1Char('/') + id + QStringLiteral(".so");
        if (QFileInfo::exists(path)) {
            found = path;
            break;
        }
    }
    m_kcmFileCache.insert(key, found);
    return found;
}

bool Platform::hasKcm(const QString &id) const
{
    return !kcmFile(id, QuickSpace).isEmpty() || !kcmFile(id, WidgetSpace).isEmpty();
}

bool Platform::isQuickKcm(const QString &id) const
{
#ifdef KWICK_KCM
    return !kcmFile(id, QuickSpace).isEmpty();
#else
    Q_UNUSED(id)
    return false;
#endif
}

QVariantList Platform::kcms()
{
#ifdef KWICK_KCM
    if (!m_kcmsLoaded) {
        m_kcmsLoaded = true;
        for (const QString &space : {QuickSpace, WidgetSpace}) {
            const auto found = KPluginMetaData::findPlugins(space);
            for (const KPluginMetaData &md : found) {
                if (!md.isValid() || md.name().isEmpty()) {
                    continue;
                }
                m_kcms.append(QVariantMap{
                    {QStringLiteral("id"), md.pluginId()},
                    {QStringLiteral("name"), md.name()},
                    {QStringLiteral("description"), md.description()},
                    {QStringLiteral("icon"), md.iconName()},
                    {QStringLiteral("keywords"), md.value(QStringLiteral("X-KDE-Keywords"), QString())},
                    {QStringLiteral("category"), md.value(QStringLiteral("X-KDE-System-Settings-Parent-Category"), QString())},
                    {QStringLiteral("quick"), space == QuickSpace},
                });
            }
        }
    }
#endif
    return m_kcms;
}

QVariantMap Platform::kcmInfo(const QString &id)
{
#ifdef KWICK_KCM
    for (const QString &space : {QuickSpace, WidgetSpace}) {
        if (kcmFile(id, space).isEmpty()) {
            continue;
        }
        const KPluginMetaData md = KPluginMetaData::findPluginById(space, id);
        if (md.isValid()) {
            return QVariantMap{
                {QStringLiteral("id"), md.pluginId()},
                {QStringLiteral("name"), md.name()},
                {QStringLiteral("description"), md.description()},
                {QStringLiteral("icon"), md.iconName()},
                {QStringLiteral("quick"), space == QuickSpace},
            };
        }
    }
#else
    Q_UNUSED(id)
#endif
    return {};
}

QObject *Platform::loadKcm(const QString &id)
{
    unloadKcm();
#ifdef KWICK_KCM
    if (kcmFile(id, QuickSpace).isEmpty()) {
        m_kcmError = QStringLiteral("not a QML module");
        Q_EMIT kcmChanged();
        return nullptr;
    }
    const KPluginMetaData md = KPluginMetaData::findPluginById(QuickSpace, id);
    auto result = KQuickConfigModuleLoader::loadModule(md, nullptr, {}, m_engine);
    if (!result.plugin) {
        m_kcmError = result.errorString;
        Q_EMIT kcmChanged();
        return nullptr;
    }
    KQuickConfigModule *module = result.plugin;
    if (!module->mainUi()) {
        m_kcmError = module->errorString();
        delete module;
        Q_EMIT kcmChanged();
        return nullptr;
    }
    module->load();
    m_kcm = module;
    Q_EMIT kcmChanged();
    return module;
#else
    Q_UNUSED(id)
    return nullptr;
#endif
}

void Platform::unloadKcm()
{
    QObject *old = m_kcm.data();
    m_kcm.clear();
    m_kcmError.clear();
    if (old) {
        Q_EMIT kcmChanged();
        old->deleteLater();
    }
}

void Platform::kcmSave()
{
#ifdef KWICK_KCM
    if (auto *module = qobject_cast<KQuickConfigModule *>(m_kcm.data())) {
        module->save();
    }
#endif
}

void Platform::kcmLoad()
{
#ifdef KWICK_KCM
    if (auto *module = qobject_cast<KQuickConfigModule *>(m_kcm.data())) {
        module->load();
    }
#endif
}

void Platform::kcmDefaults()
{
#ifdef KWICK_KCM
    if (auto *module = qobject_cast<KQuickConfigModule *>(m_kcm.data())) {
        module->defaults();
    }
#endif
}

bool Platform::openKcmWindow(const QString &id) const
{
    if (!hasKcm(id)) {
        return false;
    }
    const QString shell = QStandardPaths::findExecutable(QStringLiteral("kcmshell6"));
    if (!shell.isEmpty()) {
        return QProcess::startDetached(shell, {id});
    }
    const QString real = QStringLiteral("/usr/bin/systemsettings");
    if (QFileInfo::exists(real)) {
        return QProcess::startDetached(real, {id});
    }
    return false;
}

void Platform::releaseKcm()
{
    delete m_kcm.data();
    m_kcm.clear();
}
