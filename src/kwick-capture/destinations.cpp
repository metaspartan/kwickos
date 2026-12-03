#include "destinations.h"

#include "keyring.h"
#include "sxcu.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSaveFile>
#include <QSet>
#include <QUrl>
#include <QUuid>

#include <memory>

namespace
{
QVariantMap field(const QString &key, const QString &label, const QString &kind, const QString &placeholder = QString(), const QString &help = QString(), const QVariantList &options = {}, const QVariant &fallback = QVariant())
{
    QVariantMap map{{QStringLiteral("key"), key}, {QStringLiteral("label"), label}, {QStringLiteral("kind"), kind}};
    if (!placeholder.isEmpty()) {
        map.insert(QStringLiteral("placeholder"), placeholder);
    }
    if (!help.isEmpty()) {
        map.insert(QStringLiteral("help"), help);
    }
    if (!options.isEmpty()) {
        map.insert(QStringLiteral("options"), options);
    }
    if (fallback.isValid()) {
        map.insert(QStringLiteral("fallback"), fallback);
    }
    return map;
}

QVariantMap option(const QString &value, const QString &label)
{
    return {{QStringLiteral("value"), value}, {QStringLiteral("label"), label}};
}

QString newId()
{
    return QUuid::createUuid().toString(QUuid::WithoutBraces).left(8);
}
}

Destinations::Destinations(const QString &path, Keyring *keyring, QObject *parent)
    : QObject(parent)
    , m_path(path)
    , m_keyring(keyring)
{
}

QStringList Destinations::secretKeys(const QString &type)
{
    if (type == QLatin1String("imgur")) {
        return {QStringLiteral("clientId")};
    }
    if (type == QLatin1String("s3")) {
        return {QStringLiteral("accessKey"), QStringLiteral("secretKey")};
    }
    if (type == QLatin1String("webdav") || type == QLatin1String("ftp")) {
        return {QStringLiteral("password")};
    }
    if (type == QLatin1String("sftp")) {
        return {QStringLiteral("password"), QStringLiteral("passphrase")};
    }
    if (type == QLatin1String("custom")) {
        return {QStringLiteral("definition")};
    }
    return {};
}

QStringList Destinations::kindsOf(const QVariantMap &destination)
{
    const QString type = destination.value(QStringLiteral("type")).toString();
    if (type == QLatin1String("imgur")) {
        return {QStringLiteral("image"), QStringLiteral("video")};
    }
    if (type == QLatin1String("custom")) {
        return destination.value(QStringLiteral("kinds")).toStringList();
    }
    return {QStringLiteral("image"), QStringLiteral("video"), QStringLiteral("text"), QStringLiteral("file")};
}

QString Destinations::typeName(const QString &type) const
{
    if (type == QLatin1String("imgur")) {
        return QStringLiteral("Imgur");
    }
    if (type == QLatin1String("s3")) {
        return QStringLiteral("S3-Compatible Storage");
    }
    if (type == QLatin1String("webdav")) {
        return QStringLiteral("WebDAV");
    }
    if (type == QLatin1String("sftp")) {
        return QStringLiteral("SFTP");
    }
    if (type == QLatin1String("ftp")) {
        return QStringLiteral("FTP or FTPS");
    }
    if (type == QLatin1String("custom")) {
        return QStringLiteral("Custom Uploader");
    }
    return type;
}

QVariantList Destinations::types() const
{
    return {
        QVariantMap{{QStringLiteral("type"), QStringLiteral("imgur")}, {QStringLiteral("name"), QStringLiteral("Imgur")}, {QStringLiteral("detail"), QStringLiteral("Anonymous image hosting with your own client ID")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("s3")}, {QStringLiteral("name"), QStringLiteral("S3-Compatible Storage")}, {QStringLiteral("detail"), QStringLiteral("AWS S3, Cloudflare R2, Backblaze B2, MinIO")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("webdav")}, {QStringLiteral("name"), QStringLiteral("WebDAV")}, {QStringLiteral("detail"), QStringLiteral("Nextcloud, ownCloud and other WebDAV servers")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("sftp")}, {QStringLiteral("name"), QStringLiteral("SFTP")}, {QStringLiteral("detail"), QStringLiteral("Any SSH server, with a password or key")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("ftp")}, {QStringLiteral("name"), QStringLiteral("FTP or FTPS")}, {QStringLiteral("detail"), QStringLiteral("Plain FTP or FTP over TLS")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("custom")}, {QStringLiteral("name"), QStringLiteral("Custom Uploader")}, {QStringLiteral("detail"), QStringLiteral("Any HTTP API: request, headers, body and response parsing")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("sxcu")}, {QStringLiteral("name"), QStringLiteral("ShareX custom uploader (.sxcu)")}, {QStringLiteral("detail"), QStringLiteral("Import an uploader file")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("preset:paste")}, {QStringLiteral("name"), QStringLiteral("Text Paste")}, {QStringLiteral("detail"), QStringLiteral("Upload recognized text to paste.rs")}},
        QVariantMap{{QStringLiteral("type"), QStringLiteral("preset:shortener")}, {QStringLiteral("name"), QStringLiteral("Link Shortener")}, {QStringLiteral("detail"), QStringLiteral("Shorten links with is.gd")}},
    };
}

QVariantList Destinations::fields(const QString &type) const
{
    QVariantList out{field(QStringLiteral("name"), QStringLiteral("Name"), QStringLiteral("text"), typeName(type))};
    if (type == QLatin1String("imgur")) {
        out << field(QStringLiteral("clientId"), QStringLiteral("Client ID"), QStringLiteral("secret"), QStringLiteral("Your Imgur application client ID"),
                     QStringLiteral("Register an application at api.imgur.com/oauth2/addclient with anonymous usage, then paste its client ID here. It is kept in your keyring."));
    } else if (type == QLatin1String("s3")) {
        out << field(QStringLiteral("provider"), QStringLiteral("Service"), QStringLiteral("choice"), QString(), QString(),
                     {option(QStringLiteral("aws"), QStringLiteral("AWS S3")), option(QStringLiteral("r2"), QStringLiteral("Cloudflare R2")), option(QStringLiteral("b2"), QStringLiteral("Backblaze B2")),
                      option(QStringLiteral("minio"), QStringLiteral("MinIO")), option(QStringLiteral("other"), QStringLiteral("Other"))},
                     QStringLiteral("aws"))
            << field(QStringLiteral("endpoint"), QStringLiteral("Endpoint"), QStringLiteral("text"), QStringLiteral("https://s3.us-east-1.amazonaws.com"),
                     QStringLiteral("R2: https://ACCOUNT.r2.cloudflarestorage.com  ·  B2: https://s3.REGION.backblazeb2.com  ·  MinIO: http://server:9000"))
            << field(QStringLiteral("region"), QStringLiteral("Region"), QStringLiteral("text"), QStringLiteral("us-east-1"), QStringLiteral("Use auto for Cloudflare R2."))
            << field(QStringLiteral("bucket"), QStringLiteral("Bucket"), QStringLiteral("text"), QStringLiteral("screenshots"))
            << field(QStringLiteral("accessKey"), QStringLiteral("Access key ID"), QStringLiteral("secret"))
            << field(QStringLiteral("secretKey"), QStringLiteral("Secret access key"), QStringLiteral("secret"))
            << field(QStringLiteral("folder"), QStringLiteral("Folder in bucket"), QStringLiteral("text"), QStringLiteral("{year}/{month}"), QStringLiteral("Optional. Can use {year}, {month}, {day} and {date}."))
            << field(QStringLiteral("pathStyle"), QStringLiteral("Path-style addresses"), QStringLiteral("bool"), QString(), QStringLiteral("Needed for MinIO and most self-hosted storage."), {}, true)
            << field(QStringLiteral("acl"), QStringLiteral("Access"), QStringLiteral("choice"), QString(), QStringLiteral("Public read needs a bucket that allows object ACLs."),
                     {option(QStringLiteral("none"), QStringLiteral("Bucket default")), option(QStringLiteral("public-read"), QStringLiteral("Public read"))}, QStringLiteral("none"))
            << field(QStringLiteral("publicUrl"), QStringLiteral("Public link base"), QStringLiteral("text"), QStringLiteral("https://cdn.example.com"),
                     QStringLiteral("Optional. Links become this address plus the file's key, for a custom domain or R2 public bucket."));
    } else if (type == QLatin1String("webdav")) {
        out << field(QStringLiteral("url"), QStringLiteral("WebDAV address"), QStringLiteral("text"), QStringLiteral("https://cloud.example.com/remote.php/dav/files/USER/"),
                     QStringLiteral("For Nextcloud and ownCloud, find it under Files settings, WebDAV."))
            << field(QStringLiteral("username"), QStringLiteral("User name"), QStringLiteral("text"))
            << field(QStringLiteral("password"), QStringLiteral("Password or app password"), QStringLiteral("secret"))
            << field(QStringLiteral("folder"), QStringLiteral("Folder"), QStringLiteral("text"), QStringLiteral("Screenshots"), QStringLiteral("Created when missing. Can use {year} and {month}."))
            << field(QStringLiteral("share"), QStringLiteral("Create a public share link"), QStringLiteral("bool"), QString(), QStringLiteral("Uses the Nextcloud and ownCloud sharing API."), {}, true)
            << field(QStringLiteral("direct"), QStringLiteral("Link straight to the file"), QStringLiteral("bool"), QString(), QStringLiteral("Adds /download to share links so they open the image itself."), {}, false)
            << field(QStringLiteral("publicUrl"), QStringLiteral("Public link base"), QStringLiteral("text"), QStringLiteral("https://files.example.com/shots"), QStringLiteral("Optional, used when share links are off."));
    } else if (type == QLatin1String("sftp")) {
        out << field(QStringLiteral("host"), QStringLiteral("Server"), QStringLiteral("text"), QStringLiteral("example.com"))
            << field(QStringLiteral("port"), QStringLiteral("Port"), QStringLiteral("number"), QStringLiteral("22"), QString(), {}, 22)
            << field(QStringLiteral("username"), QStringLiteral("User name"), QStringLiteral("text"))
            << field(QStringLiteral("password"), QStringLiteral("Password"), QStringLiteral("secret"), QString(), QStringLiteral("Leave empty when you sign in with a key."))
            << field(QStringLiteral("keyFile"), QStringLiteral("Private key file"), QStringLiteral("path"), QStringLiteral("~/.ssh/id_ed25519"))
            << field(QStringLiteral("passphrase"), QStringLiteral("Key passphrase"), QStringLiteral("secret"))
            << field(QStringLiteral("folder"), QStringLiteral("Folder"), QStringLiteral("text"), QStringLiteral("public_html/shots"), QStringLiteral("Relative to your home folder unless it starts with /."))
            << field(QStringLiteral("publicUrl"), QStringLiteral("Public link base"), QStringLiteral("text"), QStringLiteral("https://example.com/shots"), QStringLiteral("The web address of that folder."))
            << field(QStringLiteral("trustNew"), QStringLiteral("Trust the server's key on first use"), QStringLiteral("bool"), QString(), QStringLiteral("Saves it to ~/.ssh/known_hosts. A changed key is always refused."), {}, true);
    } else if (type == QLatin1String("ftp")) {
        out << field(QStringLiteral("host"), QStringLiteral("Server"), QStringLiteral("text"), QStringLiteral("ftp.example.com"))
            << field(QStringLiteral("port"), QStringLiteral("Port"), QStringLiteral("number"), QStringLiteral("21"), QString(), {}, 21)
            << field(QStringLiteral("security"), QStringLiteral("Encryption"), QStringLiteral("choice"), QString(), QString(),
                     {option(QStringLiteral("explicit"), QStringLiteral("TLS (FTPS)")), option(QStringLiteral("implicit"), QStringLiteral("Implicit TLS")), option(QStringLiteral("none"), QStringLiteral("None"))},
                     QStringLiteral("explicit"))
            << field(QStringLiteral("username"), QStringLiteral("User name"), QStringLiteral("text"))
            << field(QStringLiteral("password"), QStringLiteral("Password"), QStringLiteral("secret"))
            << field(QStringLiteral("folder"), QStringLiteral("Folder"), QStringLiteral("text"), QStringLiteral("/public_html/shots"))
            << field(QStringLiteral("publicUrl"), QStringLiteral("Public link base"), QStringLiteral("text"), QStringLiteral("https://example.com/shots"), QStringLiteral("The web address of that folder."));
    } else if (type == QLatin1String("custom")) {
        out << field(QStringLiteral("definition"), QStringLiteral("Uploader"), QStringLiteral("json"), QStringLiteral("{ \"RequestURL\": \"https://example.com/upload\", \"FileFormName\": \"file\", \"URL\": \"{json:url}\" }"),
                     QStringLiteral("Same format as ShareX custom uploaders: request URL, method, headers, body (MultipartFormData, FormURLEncoded, JSON, XML or Binary), file form name and a URL template with {json:path}, {regex:pattern|1}, {xml:path}, {header:name} or {response}. Stored in your keyring because it may hold API keys."));
    }
    return out;
}

void Destinations::load()
{
    m_items.clear();
    m_defaults.clear();
    QFile file(m_path);
    if (file.open(QIODevice::ReadOnly)) {
        const QJsonObject root = QJsonDocument::fromJson(file.readAll()).object();
        for (const QJsonValue &value : root.value(QStringLiteral("destinations")).toArray()) {
            QVariantMap map = value.toObject().toVariantMap();
            if (!map.value(QStringLiteral("id")).toString().isEmpty()) {
                for (const QString &key : secretKeys(map.value(QStringLiteral("type")).toString())) {
                    map.remove(key);
                }
                m_items.append(map);
            }
        }
        m_defaults = root.value(QStringLiteral("defaults")).toObject().toVariantMap();
        m_shorten = root.value(QStringLiteral("shorten")).toBool();
    }
    Q_EMIT changed();
}

bool Destinations::saveFile() const
{
    QJsonArray list;
    for (QVariantMap map : m_items) {
        for (const QString &key : secretKeys(map.value(QStringLiteral("type")).toString())) {
            map.remove(key);
        }
        list.append(QJsonObject::fromVariantMap(map));
    }
    QDir().mkpath(QFileInfo(m_path).absolutePath());
    QSaveFile file(m_path);
    if (!file.open(QIODevice::WriteOnly)) {
        return false;
    }
    file.write(QJsonDocument(QJsonObject{{QStringLiteral("version"), 1}, {QStringLiteral("destinations"), list}, {QStringLiteral("defaults"), QJsonObject::fromVariantMap(m_defaults)}, {QStringLiteral("shorten"), m_shorten}}).toJson(QJsonDocument::Indented));
    return file.commit();
}

QString Destinations::summary(const QVariantMap &d) const
{
    const QString type = d.value(QStringLiteral("type")).toString();
    if (type == QLatin1String("imgur")) {
        return QStringLiteral("imgur.com");
    }
    if (type == QLatin1String("s3")) {
        const QString host = QUrl::fromUserInput(d.value(QStringLiteral("endpoint")).toString()).host();
        return QStringLiteral("%1 · %2").arg(d.value(QStringLiteral("bucket")).toString(), host);
    }
    if (type == QLatin1String("webdav")) {
        return QUrl::fromUserInput(d.value(QStringLiteral("url")).toString()).host();
    }
    if (type == QLatin1String("sftp") || type == QLatin1String("ftp")) {
        const QString user = d.value(QStringLiteral("username")).toString();
        return (user.isEmpty() ? QString() : user + QLatin1Char('@')) + d.value(QStringLiteral("host")).toString();
    }
    if (type == QLatin1String("custom")) {
        return d.value(QStringLiteral("host")).toString();
    }
    return {};
}

QVariantList Destinations::list() const
{
    QVariantList out;
    for (const QVariantMap &item : m_items) {
        QVariantMap map = item;
        map.insert(QStringLiteral("typeName"), typeName(item.value(QStringLiteral("type")).toString()));
        map.insert(QStringLiteral("summary"), summary(item));
        map.insert(QStringLiteral("kinds"), kindsOf(item));
        QStringList defaultsFor;
        for (auto it = m_defaults.begin(); it != m_defaults.end(); ++it) {
            if (it.value().toString() == item.value(QStringLiteral("id")).toString()) {
                defaultsFor.append(it.key());
            }
        }
        map.insert(QStringLiteral("defaultFor"), defaultsFor);
        out.append(map);
    }
    return out;
}

QVariantMap Destinations::defaults() const
{
    QVariantMap out;
    for (const QString &kind : {QStringLiteral("image"), QStringLiteral("video"), QStringLiteral("text"), QStringLiteral("url")}) {
        out.insert(kind, defaultFor(kind));
    }
    return out;
}

bool Destinations::shorten() const
{
    return m_shorten;
}

void Destinations::setShorten(bool on)
{
    if (on == m_shorten) {
        return;
    }
    m_shorten = on;
    saveFile();
    Q_EMIT changed();
}

QVariantMap Destinations::get(const QString &id) const
{
    for (const QVariantMap &item : m_items) {
        if (item.value(QStringLiteral("id")).toString() == id) {
            return item;
        }
    }
    return {};
}

void Destinations::storeSecrets(const QString &id, const QVariantMap &secrets)
{
    for (auto it = secrets.begin(); it != secrets.end(); ++it) {
        const QString key = id + QLatin1Char('/') + it.key();
        const QString value = it.value().toString();
        if (value.isEmpty()) {
            m_keyring->remove(key);
            continue;
        }
        m_keyring->write(key, value, [this](bool ok, const QString &error) {
            if (!ok) {
                Q_EMIT message(QStringLiteral("The keyring could not save this password, so it is only kept until Capture quits. %1").arg(error), true);
            }
        });
    }
}

QString Destinations::store(const QVariantMap &values)
{
    QString id = values.value(QStringLiteral("id")).toString();
    const QString type = values.value(QStringLiteral("type")).toString();
    if (type.isEmpty()) {
        return {};
    }
    const bool fresh = id.isEmpty() || get(id).isEmpty();
    if (id.isEmpty()) {
        id = newId();
    }
    QVariantMap item = fresh ? QVariantMap() : get(id);
    QVariantMap secrets;
    const QStringList secretList = secretKeys(type);
    const QSet<QString> internal{QStringLiteral("typeName"), QStringLiteral("summary"), QStringLiteral("kinds"), QStringLiteral("defaultFor")};
    for (auto it = values.begin(); it != values.end(); ++it) {
        if (internal.contains(it.key())) {
            continue;
        }
        if (secretList.contains(it.key())) {
            const QString value = it.value().toString();
            if (!value.isEmpty() || values.value(QStringLiteral("clear_") + it.key()).toBool()) {
                secrets.insert(it.key(), value);
            }
            continue;
        }
        if (it.key().startsWith(QLatin1String("clear_"))) {
            continue;
        }
        item.insert(it.key(), it.value());
    }
    item.insert(QStringLiteral("id"), id);
    item.insert(QStringLiteral("type"), type);
    if (type == QLatin1String("custom") && secrets.contains(QStringLiteral("definition"))) {
        const CustomUploader uploader = CustomUploader::fromJson(secrets.value(QStringLiteral("definition")).toString().toUtf8());
        QStringList kinds;
        if (uploader.accepts(QStringLiteral("image"))) {
            kinds << QStringLiteral("image");
        }
        if (uploader.accepts(QStringLiteral("video"))) {
            kinds << QStringLiteral("video") << QStringLiteral("file");
        }
        if (uploader.accepts(QStringLiteral("text"))) {
            kinds << QStringLiteral("text");
        }
        if (uploader.accepts(QStringLiteral("url"))) {
            kinds << QStringLiteral("url");
        }
        item.insert(QStringLiteral("kinds"), kinds);
        item.insert(QStringLiteral("host"), uploader.host());
        if (item.value(QStringLiteral("name")).toString().trimmed().isEmpty()) {
            item.insert(QStringLiteral("name"), uploader.name);
        }
    }
    if (item.value(QStringLiteral("name")).toString().trimmed().isEmpty()) {
        item.insert(QStringLiteral("name"), typeName(type));
    }
    if (fresh) {
        m_items.append(item);
    } else {
        for (QVariantMap &existing : m_items) {
            if (existing.value(QStringLiteral("id")).toString() == id) {
                existing = item;
            }
        }
    }
    storeSecrets(id, secrets);
    for (const QString &kind : kindsOf(item)) {
        if (kind != QLatin1String("url") && kind != QLatin1String("file") && m_defaults.value(kind).toString().isEmpty()) {
            m_defaults.insert(kind, id);
        }
    }
    saveFile();
    Q_EMIT changed();
    return id;
}

void Destinations::remove(const QString &id)
{
    for (int i = 0; i < m_items.size(); ++i) {
        if (m_items.at(i).value(QStringLiteral("id")).toString() != id) {
            continue;
        }
        for (const QString &key : secretKeys(m_items.at(i).value(QStringLiteral("type")).toString())) {
            m_keyring->remove(id + QLatin1Char('/') + key);
        }
        m_items.removeAt(i);
        for (auto it = m_defaults.begin(); it != m_defaults.end();) {
            if (it.value().toString() == id) {
                it = m_defaults.erase(it);
            } else {
                ++it;
            }
        }
        saveFile();
        Q_EMIT changed();
        return;
    }
}

void Destinations::setDefault(const QString &kind, const QString &id)
{
    if (id.isEmpty()) {
        m_defaults.remove(kind);
    } else {
        m_defaults.insert(kind, id);
    }
    saveFile();
    Q_EMIT changed();
}

QString Destinations::defaultFor(const QString &kind) const
{
    const QString chosen = m_defaults.value(kind).toString();
    if (!chosen.isEmpty() && kindsOf(get(chosen)).contains(kind)) {
        return chosen;
    }
    if (kind == QLatin1String("url")) {
        return {};
    }
    for (const QVariantMap &item : m_items) {
        if (kindsOf(item).contains(kind)) {
            return item.value(QStringLiteral("id")).toString();
        }
    }
    return {};
}

QVariantList Destinations::accepting(const QString &kind) const
{
    QVariantList out;
    for (const QVariant &value : list()) {
        if (kind.isEmpty() || value.toMap().value(QStringLiteral("kinds")).toStringList().contains(kind)) {
            out.append(value);
        }
    }
    return out;
}

QVariantMap Destinations::importSxcu(const QString &pathOrJson)
{
    QByteArray json;
    QString source = pathOrJson.trimmed();
    if (source.startsWith(QLatin1String("file:"))) {
        source = QUrl(source).toLocalFile();
    }
    if (source.startsWith(QLatin1Char('{'))) {
        json = source.toUtf8();
    } else {
        QFile file(source);
        if (!file.open(QIODevice::ReadOnly)) {
            return {{QStringLiteral("error"), QStringLiteral("The file could not be opened: %1").arg(file.errorString())}};
        }
        json = file.readAll();
    }
    QString error;
    const CustomUploader uploader = CustomUploader::fromJson(json, &error);
    if (!error.isEmpty()) {
        return {{QStringLiteral("error"), error}};
    }
    const QString id = store({
        {QStringLiteral("type"), QStringLiteral("custom")},
        {QStringLiteral("name"), uploader.name},
        {QStringLiteral("definition"), QString::fromUtf8(QJsonDocument(uploader.toJson()).toJson(QJsonDocument::Indented))},
    });
    return {{QStringLiteral("id"), id}, {QStringLiteral("name"), uploader.name}};
}

QString Destinations::addPreset(const QString &preset)
{
    QJsonObject definition;
    QString name;
    if (preset == QLatin1String("paste")) {
        name = QStringLiteral("paste.rs");
        definition = QJsonObject{
            {QStringLiteral("Version"), QStringLiteral("16.0.0")},
            {QStringLiteral("Name"), name},
            {QStringLiteral("DestinationType"), QStringLiteral("TextUploader")},
            {QStringLiteral("RequestMethod"), QStringLiteral("POST")},
            {QStringLiteral("RequestURL"), QStringLiteral("https://paste.rs/")},
            {QStringLiteral("Body"), QStringLiteral("Binary")},
        };
    } else if (preset == QLatin1String("shortener")) {
        name = QStringLiteral("is.gd");
        definition = QJsonObject{
            {QStringLiteral("Version"), QStringLiteral("16.0.0")},
            {QStringLiteral("Name"), name},
            {QStringLiteral("DestinationType"), QStringLiteral("URLShortener")},
            {QStringLiteral("RequestMethod"), QStringLiteral("GET")},
            {QStringLiteral("RequestURL"), QStringLiteral("https://is.gd/create.php")},
            {QStringLiteral("Parameters"), QJsonObject{{QStringLiteral("format"), QStringLiteral("simple")}, {QStringLiteral("url"), QStringLiteral("{input}")}}},
            {QStringLiteral("Body"), QStringLiteral("None")},
        };
    } else {
        return {};
    }
    const QString id = store({{QStringLiteral("type"), QStringLiteral("custom")}, {QStringLiteral("name"), name}, {QStringLiteral("definition"), QString::fromUtf8(QJsonDocument(definition).toJson(QJsonDocument::Indented))}});
    if (preset == QLatin1String("shortener") && m_defaults.value(QStringLiteral("url")).toString().isEmpty()) {
        m_defaults.insert(QStringLiteral("url"), id);
        saveFile();
        Q_EMIT changed();
    }
    return id;
}

void Destinations::resolve(const QString &id, const std::function<void(const QVariantMap &, const QString &)> &done)
{
    const QVariantMap item = get(id);
    if (item.isEmpty()) {
        done({}, QStringLiteral("This destination no longer exists."));
        return;
    }
    const QStringList keys = secretKeys(item.value(QStringLiteral("type")).toString());
    auto result = std::make_shared<QVariantMap>(item);
    auto remaining = std::make_shared<int>(int(keys.size()));
    auto failure = std::make_shared<QString>();
    if (keys.isEmpty()) {
        done(*result, QString());
        return;
    }
    for (const QString &key : keys) {
        m_keyring->read(id + QLatin1Char('/') + key, [result, remaining, failure, key, done](bool ok, const QString &value, const QString &error) {
            if (ok) {
                result->insert(key, value);
            } else if (error != QLatin1String("Not found") && failure->isEmpty()) {
                *failure = QStringLiteral("The keyring could not be read: %1").arg(error);
            }
            if (--*remaining == 0) {
                done(*result, *failure);
            }
        });
    }
}
