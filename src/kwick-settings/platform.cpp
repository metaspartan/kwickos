#include "platform.h"

#include <KWindowEffects>
#include <KWindowSystem>

#include <QCoreApplication>
#include <QDir>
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
{
}

Platform::~Platform()
{
    delete m_kcm.data();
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
    const QStringList dirs = QCoreApplication::libraryPaths();
    for (const QString &dir : dirs) {
        const QString path = dir + QLatin1Char('/') + space + QLatin1Char('/') + id + QStringLiteral(".so");
        if (QFileInfo::exists(path)) {
            return path;
        }
    }
    return {};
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
