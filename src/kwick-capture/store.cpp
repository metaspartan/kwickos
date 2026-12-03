#include "store.h"

#include "naming.h"

#include <KConfigGroup>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QStandardPaths>
#include <QUuid>

namespace
{
QVariantMap item(const QString &id, const QString &title, const QString &detail, const QString &icon)
{
    return {{QStringLiteral("id"), id}, {QStringLiteral("title"), title}, {QStringLiteral("detail"), detail}, {QStringLiteral("icon"), icon}};
}

QVariantMap preset(const QString &id, const QString &name, const QString &mode, const QStringList &actions)
{
    return {{QStringLiteral("id"), id}, {QStringLiteral("name"), name}, {QStringLiteral("mode"), mode}, {QStringLiteral("actions"), actions}, {QStringLiteral("destination"), QString()}, {QStringLiteral("command"), QString()}};
}
}

Store::Store(KSharedConfig::Ptr config, const QString &workflowPath, QObject *parent)
    : QObject(parent)
    , m_config(std::move(config))
    , m_workflowPath(workflowPath)
{
    loadWorkflows();
}

QString Store::groupFor(const QString &type)
{
    if (type == QLatin1String("video")) {
        return QStringLiteral("After Recording");
    }
    if (type == QLatin1String("text")) {
        return QStringLiteral("After Text");
    }
    return QStringLiteral("After Screenshot");
}

QString Store::read(const QString &group, const char *key, const QString &fallback) const
{
    return KConfigGroup(m_config, group).readEntry(key, fallback);
}

void Store::write(const QString &group, const char *key, const QVariant &value)
{
    KConfigGroup(m_config, group).writeEntry(key, value);
    m_config->sync();
    Q_EMIT changed();
}

QString Store::imagePattern() const
{
    const QString value = read(QStringLiteral("Naming"), "ImagePattern", Naming::imagePattern());
    return value.trimmed().isEmpty() ? Naming::imagePattern() : value;
}

void Store::setImagePattern(const QString &pattern)
{
    write(QStringLiteral("Naming"), "ImagePattern", pattern.trimmed());
}

QString Store::videoPattern() const
{
    const QString value = read(QStringLiteral("Naming"), "VideoPattern", Naming::videoPattern());
    return value.trimmed().isEmpty() ? Naming::videoPattern() : value;
}

void Store::setVideoPattern(const QString &pattern)
{
    write(QStringLiteral("Naming"), "VideoPattern", pattern.trimmed());
}

QString Store::imageFolder() const
{
    const QString value = read(QStringLiteral("Naming"), "ImageFolder", QString());
    return value.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::PicturesLocation) + QStringLiteral("/Screenshots") : QDir::cleanPath(value.startsWith(QLatin1Char('~')) ? QDir::homePath() + value.mid(1) : value);
}

void Store::setImageFolder(const QString &folder)
{
    write(QStringLiteral("Naming"), "ImageFolder", folder);
}

QString Store::videoFolder() const
{
    const QString value = read(QStringLiteral("Naming"), "VideoFolder", QString());
    return value.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::MoviesLocation) + QStringLiteral("/Screen Recordings") : QDir::cleanPath(value.startsWith(QLatin1Char('~')) ? QDir::homePath() + value.mid(1) : value);
}

void Store::setVideoFolder(const QString &folder)
{
    write(QStringLiteral("Naming"), "VideoFolder", folder);
}

int Store::keepDays() const
{
    return KConfigGroup(m_config, QStringLiteral("History")).readEntry("KeepDays", 90);
}

void Store::setKeepDays(int days)
{
    write(QStringLiteral("History"), "KeepDays", qMax(0, days));
}

qreal Store::keepGB() const
{
    return KConfigGroup(m_config, QStringLiteral("History")).readEntry("KeepGB", 2.0);
}

void Store::setKeepGB(qreal gigabytes)
{
    write(QStringLiteral("History"), "KeepGB", qMax(0.0, gigabytes));
}

bool Store::deleteFiles() const
{
    return KConfigGroup(m_config, QStringLiteral("History")).readEntry("DeleteFiles", false);
}

void Store::setDeleteFiles(bool on)
{
    write(QStringLiteral("History"), "DeleteFiles", on);
}

bool Store::historyEnabled() const
{
    return KConfigGroup(m_config, QStringLiteral("History")).readEntry("Enabled", true);
}

void Store::setHistoryEnabled(bool on)
{
    write(QStringLiteral("History"), "Enabled", on);
}

bool Store::tray() const
{
    return KConfigGroup(m_config, QStringLiteral("Tray")).readEntry("Enabled", false);
}

void Store::setTray(bool on)
{
    write(QStringLiteral("Tray"), "Enabled", on);
}

bool Store::copyLink() const
{
    return KConfigGroup(m_config, QStringLiteral("Upload")).readEntry("CopyLink", true);
}

void Store::setCopyLink(bool on)
{
    write(QStringLiteral("Upload"), "CopyLink", on);
}

QStringList Store::tokens() const
{
    return Naming::tokens();
}

int Store::nextCounter()
{
    KConfigGroup group(m_config, QStringLiteral("Naming"));
    const int next = group.readEntry("Counter", 0) + 1;
    group.writeEntry("Counter", next);
    m_config->sync();
    return next;
}

QStringList Store::defaultActions(const QString &type)
{
    if (type == QLatin1String("video")) {
        return {QStringLiteral("thumbnail")};
    }
    if (type == QLatin1String("text")) {
        return {QStringLiteral("copy")};
    }
    return {QStringLiteral("thumbnail"), QStringLiteral("copy")};
}

QStringList Store::actions(const QString &type) const
{
    const KConfigGroup group(m_config, groupFor(type));
    if (!group.hasKey("Actions")) {
        return defaultActions(type);
    }
    return group.readEntry("Actions", QStringList());
}

void Store::setAction(const QString &type, const QString &action, bool on)
{
    QStringList list = actions(type);
    list.removeAll(action);
    if (on) {
        list.append(action);
    }
    KConfigGroup(m_config, groupFor(type)).writeEntry("Actions", list);
    m_config->sync();
    Q_EMIT changed();
}

QString Store::command(const QString &type) const
{
    return read(groupFor(type), "Command", QString());
}

void Store::setCommand(const QString &type, const QString &command)
{
    write(groupFor(type), "Command", command);
}

QString Store::destination(const QString &type) const
{
    return read(groupFor(type), "Destination", QString());
}

void Store::setDestination(const QString &type, const QString &id)
{
    write(groupFor(type), "Destination", id);
}

QVariantList Store::catalog(const QString &type) const
{
    if (type == QLatin1String("video")) {
        return {
            item(QStringLiteral("thumbnail"), QStringLiteral("Show the preview"), QStringLiteral("A thumbnail in the corner you can drag, open or share"), QStringLiteral("selection")),
            item(QStringLiteral("copyPath"), QStringLiteral("Copy the file path"), QStringLiteral("Puts the recording's location on the clipboard"), QStringLiteral("folder")),
            item(QStringLiteral("upload"), QStringLiteral("Upload and copy the link"), QStringLiteral("Sends it to your recording destination"), QStringLiteral("upload")),
            item(QStringLiteral("open"), QStringLiteral("Open in the video player"), QString(), QStringLiteral("play")),
            item(QStringLiteral("command"), QStringLiteral("Run a command"), QStringLiteral("{path} is replaced with the file"), QStringLiteral("terminal")),
        };
    }
    if (type == QLatin1String("text")) {
        return {
            item(QStringLiteral("copy"), QStringLiteral("Copy the text"), QString(), QStringLiteral("copy")),
            item(QStringLiteral("upload"), QStringLiteral("Upload and copy the link"), QStringLiteral("Sends the text to your text destination"), QStringLiteral("upload")),
            item(QStringLiteral("command"), QStringLiteral("Run a command"), QStringLiteral("{text} is replaced with the text, also on standard input"), QStringLiteral("terminal")),
        };
    }
    return {
        item(QStringLiteral("thumbnail"), QStringLiteral("Show the preview"), QStringLiteral("A thumbnail in the corner you can drag, mark up or share"), QStringLiteral("selection")),
        item(QStringLiteral("copy"), QStringLiteral("Copy the image"), QString(), QStringLiteral("copy")),
        item(QStringLiteral("copyPath"), QStringLiteral("Copy the file path"), QString(), QStringLiteral("folder")),
        item(QStringLiteral("markup"), QStringLiteral("Open in Markup"), QString(), QStringLiteral("markup")),
        item(QStringLiteral("ocr"), QStringLiteral("Copy the text in it"), QStringLiteral("Recognizes text on this computer"), QStringLiteral("text")),
        item(QStringLiteral("upload"), QStringLiteral("Upload and copy the link"), QStringLiteral("Sends it to your image destination"), QStringLiteral("upload")),
        item(QStringLiteral("photo"), QStringLiteral("Open in KwickPhoto"), QString(), QStringLiteral("photo")),
        item(QStringLiteral("pin"), QStringLiteral("Pin to the screen"), QStringLiteral("Keeps it floating above other windows"), QStringLiteral("pin")),
        item(QStringLiteral("command"), QStringLiteral("Run a command"), QStringLiteral("{path} is replaced with the file"), QStringLiteral("terminal")),
    };
}

QString Store::preview(const QString &pattern, const QString &kind) const
{
    NameContext context;
    context.time = QDateTime::currentDateTime();
    context.kind = kind == QLatin1String("video") ? QStringLiteral("Screen Recording") : QStringLiteral("Screenshot");
    context.app = QStringLiteral("Files");
    context.title = QStringLiteral("Documents");
    context.counter = KConfigGroup(m_config, QStringLiteral("Naming")).readEntry("Counter", 0) + 1;
    context.size = QSize(1920, 1080);
    return Naming::expand(pattern, context) + (kind == QLatin1String("video") ? QStringLiteral(".mp4") : QStringLiteral(".png"));
}

QString Store::homeShort(const QString &path) const
{
    const QString home = QDir::homePath();
    return path.startsWith(home) ? QLatin1Char('~') + path.mid(home.size()) : path;
}

void Store::loadWorkflows()
{
    QFile file(m_workflowPath);
    if (file.open(QIODevice::ReadOnly)) {
        m_workflows = QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("workflows")).toArray().toVariantList();
        return;
    }
    m_workflows = {
        preset(QStringLiteral("upload"), QStringLiteral("Upload a Selection"), QStringLiteral("selection"), {QStringLiteral("upload"), QStringLiteral("thumbnail")}),
        preset(QStringLiteral("pin"), QStringLiteral("Pin a Selection"), QStringLiteral("selection"), {QStringLiteral("pin")}),
        preset(QStringLiteral("text-link"), QStringLiteral("Share Text as a Link"), QStringLiteral("text"), {QStringLiteral("upload")}),
        preset(QStringLiteral("photo"), QStringLiteral("Edit a Window in KwickPhoto"), QStringLiteral("window"), {QStringLiteral("photo")}),
    };
}

void Store::saveWorkflows() const
{
    QDir().mkpath(QFileInfo(m_workflowPath).absolutePath());
    QSaveFile file(m_workflowPath);
    if (file.open(QIODevice::WriteOnly)) {
        file.write(QJsonDocument(QJsonObject{{QStringLiteral("version"), 1}, {QStringLiteral("workflows"), QJsonArray::fromVariantList(m_workflows)}}).toJson(QJsonDocument::Indented));
        file.commit();
    }
}

QVariantList Store::workflows() const
{
    return m_workflows;
}

QVariantMap Store::workflow(const QString &id) const
{
    for (const QVariant &value : m_workflows) {
        if (value.toMap().value(QStringLiteral("id")).toString() == id) {
            return value.toMap();
        }
    }
    const QString lower = id.toLower();
    for (const QVariant &value : m_workflows) {
        if (value.toMap().value(QStringLiteral("name")).toString().toLower() == lower) {
            return value.toMap();
        }
    }
    return {};
}

QString Store::saveWorkflow(const QVariantMap &workflow)
{
    QVariantMap copy = workflow;
    QString id = copy.value(QStringLiteral("id")).toString();
    if (id.isEmpty()) {
        id = QUuid::createUuid().toString(QUuid::WithoutBraces).left(8);
        copy.insert(QStringLiteral("id"), id);
    }
    if (copy.value(QStringLiteral("name")).toString().trimmed().isEmpty()) {
        copy.insert(QStringLiteral("name"), QStringLiteral("Workflow"));
    }
    bool replaced = false;
    for (QVariant &value : m_workflows) {
        if (value.toMap().value(QStringLiteral("id")).toString() == id) {
            value = copy;
            replaced = true;
        }
    }
    if (!replaced) {
        m_workflows.append(copy);
    }
    saveWorkflows();
    Q_EMIT workflowsChanged();
    return id;
}

void Store::removeWorkflow(const QString &id)
{
    m_workflows.removeIf([&id](const QVariant &value) {
        return value.toMap().value(QStringLiteral("id")).toString() == id;
    });
    saveWorkflows();
    Q_EMIT workflowsChanged();
}

QByteArray Store::status()
{
    const QString config = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick");
    const QString data = QStandardPaths::writableLocation(QStandardPaths::GenericDataLocation) + QStringLiteral("/kwick/capture");
    QJsonObject out;
    QFile history(data + QStringLiteral("/history.json"));
    int count = 0;
    double bytes = 0;
    if (history.open(QIODevice::ReadOnly)) {
        const QJsonArray entries = QJsonDocument::fromJson(history.readAll()).object().value(QStringLiteral("entries")).toArray();
        count = int(entries.size());
        for (const QJsonValue &entry : entries) {
            bytes += entry.toObject().value(QStringLiteral("bytes")).toDouble();
        }
    }
    out.insert(QStringLiteral("history"), count);
    out.insert(QStringLiteral("historyBytes"), bytes);
    QFile destinations(config + QStringLiteral("/capture-destinations.json"));
    QJsonArray names;
    if (destinations.open(QIODevice::ReadOnly)) {
        for (const QJsonValue &value : QJsonDocument::fromJson(destinations.readAll()).object().value(QStringLiteral("destinations")).toArray()) {
            names.append(value.toObject().value(QStringLiteral("name")).toString());
        }
    }
    out.insert(QStringLiteral("destinations"), names);
    KSharedConfig::Ptr rc = KSharedConfig::openConfig(config + QStringLiteral("/capturerc"), KConfig::SimpleConfig);
    Store store(rc, config + QStringLiteral("/capture-workflows.json"));
    out.insert(QStringLiteral("imageFolder"), store.homeShort(store.imageFolder()));
    out.insert(QStringLiteral("videoFolder"), store.homeShort(store.videoFolder()));
    out.insert(QStringLiteral("saveTo"), KConfigGroup(rc, QStringLiteral("Capture")).readEntry("SaveTo", QStringLiteral("pictures")));
    out.insert(QStringLiteral("tray"), store.tray());
    out.insert(QStringLiteral("workflows"), int(store.workflows().size()));
    out.insert(QStringLiteral("keepDays"), store.keepDays());
    return QJsonDocument(out).toJson(QJsonDocument::Compact);
}
