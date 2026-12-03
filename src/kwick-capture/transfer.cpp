#include "transfer.h"

#include "naming.h"
#include "sigv4.h"

#include <curl/curl.h>

#include <QBuffer>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMimeDatabase>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QRandomGenerator>
#include <QRegularExpression>
#include <QStandardPaths>
#include <QThreadPool>
#include <QTimeZone>
#include <QUrlQuery>

#include <cstdio>

namespace
{
bool truthy(const QVariant &value)
{
    if (value.typeId() == QMetaType::Bool) {
        return value.toBool();
    }
    const QString text = value.toString().toLower();
    return text == QLatin1String("true") || text == QLatin1String("1") || text == QLatin1String("yes") || text == QLatin1String("on");
}

QString text(const QVariantMap &map, const char *key)
{
    return map.value(QLatin1String(key)).toString().trimmed();
}

QString joinUrl(QString base, const QString &tail)
{
    while (base.endsWith(QLatin1Char('/'))) {
        base.chop(1);
    }
    return base + QLatin1Char('/') + tail;
}

QString encodeSegments(const QString &path)
{
    QStringList out;
    for (const QString &part : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
        out.append(QString::fromLatin1(QUrl::toPercentEncoding(part)));
    }
    return out.join(QLatin1Char('/'));
}

QString httpError(QNetworkReply *reply, const QByteArray &body)
{
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    QString detail;
    const QJsonDocument json = QJsonDocument::fromJson(body);
    if (json.isObject()) {
        const QJsonObject o = json.object();
        const QJsonValue data = o.value(QStringLiteral("data"));
        detail = data.toObject().value(QStringLiteral("error")).toString();
        if (detail.isEmpty()) {
            detail = o.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString();
        }
        if (detail.isEmpty()) {
            detail = o.value(QStringLiteral("error")).toString();
        }
        if (detail.isEmpty()) {
            detail = o.value(QStringLiteral("message")).toString();
        }
    } else if (body.contains("<Message>")) {
        const int a = body.indexOf("<Message>") + 9;
        detail = QString::fromUtf8(body.mid(a, body.indexOf("</Message>") - a));
    } else if (body.contains("<s:message>")) {
        const int a = body.indexOf("<s:message>") + 11;
        detail = QString::fromUtf8(body.mid(a, body.indexOf("</s:message>") - a));
    }
    if (status == 401 || status == 403) {
        return detail.isEmpty() ? QStringLiteral("The server refused the sign-in (HTTP %1). Check the user name, password or keys.").arg(status) : QStringLiteral("Access denied: %1").arg(detail);
    }
    if (status == 404) {
        return detail.isEmpty() ? QStringLiteral("The address was not found (HTTP 404). Check the URL, bucket or folder.") : QStringLiteral("Not found: %1").arg(detail);
    }
    if (status == 413) {
        return QStringLiteral("The file is too large for this destination.");
    }
    if (status == 429) {
        return QStringLiteral("The service is rate limiting uploads. Try again in a minute.");
    }
    if (status > 0) {
        return detail.isEmpty() ? QStringLiteral("The server answered HTTP %1.").arg(status) : QStringLiteral("HTTP %1: %2").arg(status).arg(detail.left(200));
    }
    return reply->errorString();
}

bool retryableReply(QNetworkReply *reply)
{
    const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
    if (status == 429 || status >= 500) {
        return true;
    }
    switch (reply->error()) {
    case QNetworkReply::ConnectionRefusedError:
    case QNetworkReply::RemoteHostClosedError:
    case QNetworkReply::TimeoutError:
    case QNetworkReply::TemporaryNetworkFailureError:
    case QNetworkReply::NetworkSessionFailedError:
    case QNetworkReply::UnknownNetworkError:
    case QNetworkReply::ProxyConnectionClosedError:
    case QNetworkReply::ProxyTimeoutError:
        return true;
    default:
        return false;
    }
}

QByteArray boundary()
{
    return "----KwickCapture" + QByteArray::number(QRandomGenerator::global()->generate64(), 36);
}

struct CurlState {
    QIODevice *file = nullptr;
    std::shared_ptr<std::atomic_bool> abort;
    QPointer<Transfer> owner;
    qint64 last = 0;
    bool trustNew = true;
    bool rejectedKey = false;
};

size_t curlRead(char *buffer, size_t size, size_t count, void *user)
{
    auto *state = static_cast<CurlState *>(user);
    const qint64 got = state->file->read(buffer, qint64(size * count));
    return got < 0 ? CURL_READFUNC_ABORT : size_t(got);
}

size_t curlSink(char *, size_t size, size_t count, void *)
{
    return size * count;
}

int curlProgress(void *user, curl_off_t, curl_off_t, curl_off_t total, curl_off_t now)
{
    auto *state = static_cast<CurlState *>(user);
    if (state->abort->load()) {
        return 1;
    }
    if (total > 0 && (now - state->last > 65536 || now == total)) {
        state->last = now;
        QPointer<Transfer> owner = state->owner;
        const qint64 done = now;
        const qint64 all = total;
        QMetaObject::invokeMethod(owner.data(), [owner, done, all]() {
            if (owner) {
                Q_EMIT owner->progress(done, all);
            }
        }, Qt::QueuedConnection);
    }
    return 0;
}

int curlHostKey(CURL *, const struct curl_khkey *, const struct curl_khkey *, enum curl_khmatch match, void *user)
{
    auto *state = static_cast<CurlState *>(user);
    if (match == CURLKHMATCH_OK) {
        return CURLKHSTAT_FINE;
    }
    if (match == CURLKHMATCH_MISSING && state->trustNew) {
        return CURLKHSTAT_FINE_ADD_TO_FILE;
    }
    state->rejectedKey = true;
    return CURLKHSTAT_REJECT;
}
}

Transfer::Transfer(QNetworkAccessManager *network, const QVariantMap &destination, const UploadInput &input, QObject *parent)
    : QObject(parent)
    , m_network(network)
    , m_dest(destination)
    , m_input(input)
    , m_abort(std::make_shared<std::atomic_bool>(false))
{
    if (m_input.mime.isEmpty() && !m_input.fileName.isEmpty()) {
        m_input.mime = mimeFor(m_input.fileName);
    }
}

Transfer::~Transfer()
{
    m_abort->store(true);
    if (m_reply) {
        m_reply->abort();
    }
}

QString Transfer::mimeFor(const QString &fileName)
{
    const QMimeType type = QMimeDatabase().mimeTypeForFile(fileName, QMimeDatabase::MatchExtension);
    return type.isValid() && !type.isDefault() ? type.name() : QStringLiteral("application/octet-stream");
}

QString Transfer::remoteFolder(const QVariantMap &destination)
{
    const QString folder = text(destination, "folder");
    if (folder.isEmpty()) {
        return {};
    }
    NameContext context;
    context.time = QDateTime::currentDateTime();
    const bool absolute = folder.startsWith(QLatin1Char('/'));
    const QString expanded = Naming::expand(folder, context);
    return absolute ? QLatin1Char('/') + expanded : expanded;
}

void Transfer::start()
{
    const QString type = text(m_dest, "type");
    if (type == QLatin1String("imgur")) {
        startImgur();
    } else if (type == QLatin1String("s3")) {
        startS3();
    } else if (type == QLatin1String("webdav")) {
        startWebDav();
    } else if (type == QLatin1String("sftp") || type == QLatin1String("ftp")) {
        startCurl();
    } else if (type == QLatin1String("custom")) {
        startCustom();
    } else {
        fail(QStringLiteral("This destination type is not supported."), false);
    }
}

void Transfer::abort()
{
    m_abort->store(true);
    if (m_reply) {
        m_reply->abort();
    }
    fail(QStringLiteral("Cancelled"), false);
}

void Transfer::finish(const TransferResult &result)
{
    if (m_done) {
        return;
    }
    m_done = true;
    Q_EMIT finished(result);
}

void Transfer::fail(const QString &error, bool retryable)
{
    TransferResult result;
    result.error = error;
    result.retryable = retryable;
    finish(result);
}

bool Transfer::loadData()
{
    if (!m_input.data.isEmpty() || m_input.path.isEmpty()) {
        return true;
    }
    QFile file(m_input.path);
    if (!file.open(QIODevice::ReadOnly)) {
        fail(QStringLiteral("The file could not be read: %1").arg(file.errorString()), false);
        return false;
    }
    m_input.data = file.readAll();
    return true;
}

QByteArray Transfer::basicAuth() const
{
    return "Basic " + (text(m_dest, "username") + QLatin1Char(':') + m_dest.value(QStringLiteral("password")).toString()).toUtf8().toBase64();
}

void Transfer::watch(QNetworkReply *reply, std::function<void(QNetworkReply *)> done)
{
    m_reply = reply;
    connect(reply, &QNetworkReply::uploadProgress, this, [this](qint64 sent, qint64 total) {
        if (total > 0) {
            Q_EMIT progress(sent, total);
        }
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply, done]() {
        reply->deleteLater();
        if (m_done) {
            return;
        }
        done(reply);
    });
}

void Transfer::startImgur()
{
    const QString client = text(m_dest, "clientId");
    if (client.isEmpty()) {
        fail(QStringLiteral("Add your Imgur client ID in Capture Settings."), false);
        return;
    }
    if (!loadData()) {
        return;
    }
    const bool video = m_input.mime.startsWith(QLatin1String("video/"));
    CustomUploader uploader;
    uploader.requestUrl = text(m_dest, "endpoint").isEmpty() ? QStringLiteral("https://api.imgur.com/3/image") : text(m_dest, "endpoint");
    uploader.method = QStringLiteral("POST");
    uploader.body = QStringLiteral("MultipartFormData");
    uploader.fileFormName = video ? QStringLiteral("video") : QStringLiteral("image");
    uploader.arguments = {{QStringLiteral("type"), QStringLiteral("file")}, {QStringLiteral("name"), m_input.fileName}};
    const BuiltRequest built = Sxcu::build(uploader, m_input, boundary());
    QNetworkRequest request(built.url);
    for (const auto &header : built.headers) {
        request.setRawHeader(header.first, header.second);
    }
    request.setRawHeader("Authorization", "Client-ID " + client.toUtf8());
    request.setTransferTimeout(120000);
    watch(m_network->post(request, built.body), [this](QNetworkReply *reply) {
        const QByteArray body = reply->readAll();
        const QJsonObject data = QJsonDocument::fromJson(body).object().value(QStringLiteral("data")).toObject();
        const QString link = data.value(QStringLiteral("link")).toString();
        if (reply->error() != QNetworkReply::NoError || link.isEmpty()) {
            fail(httpError(reply, body), retryableReply(reply));
            return;
        }
        TransferResult result;
        result.ok = true;
        result.url = link;
        const QString hash = data.value(QStringLiteral("deletehash")).toString();
        if (!hash.isEmpty()) {
            result.deleteUrl = QStringLiteral("https://imgur.com/delete/") + hash;
        }
        finish(result);
    });
}

QString Transfer::s3Url(const QVariantMap &destination, const QString &key, bool forPublic)
{
    const QString publicBase = text(destination, "publicUrl");
    if (forPublic && !publicBase.isEmpty()) {
        return joinUrl(publicBase, encodeSegments(key));
    }
    QString endpoint = text(destination, "endpoint");
    if (!endpoint.contains(QLatin1String("://"))) {
        endpoint.prepend(QStringLiteral("https://"));
    }
    const QUrl base(endpoint);
    const QString bucket = text(destination, "bucket");
    const bool pathStyle = !destination.contains(QStringLiteral("pathStyle")) || truthy(destination.value(QStringLiteral("pathStyle")));
    const QString port = base.port() > 0 ? QStringLiteral(":%1").arg(base.port()) : QString();
    if (pathStyle) {
        QString prefix = encodeSegments(base.path());
        prefix = prefix.isEmpty() ? QString() : QLatin1Char('/') + prefix;
        return QStringLiteral("%1://%2%3%4/%5/%6").arg(base.scheme(), base.host(QUrl::FullyEncoded), port, prefix, encodeSegments(bucket), encodeSegments(key));
    }
    return QStringLiteral("%1://%2.%3%4/%5").arg(base.scheme(), bucket, base.host(QUrl::FullyEncoded), port, encodeSegments(key));
}

void Transfer::startS3()
{
    const QString bucket = text(m_dest, "bucket");
    const QString access = text(m_dest, "accessKey");
    const QString secret = m_dest.value(QStringLiteral("secretKey")).toString().trimmed();
    if (text(m_dest, "endpoint").isEmpty() || bucket.isEmpty()) {
        fail(QStringLiteral("Set the endpoint and bucket for this storage."), false);
        return;
    }
    if (access.isEmpty() || secret.isEmpty()) {
        fail(QStringLiteral("Add the access key and secret key in Capture Settings."), false);
        return;
    }
    if (!loadData()) {
        return;
    }
    const QString folder = remoteFolder(m_dest);
    QString key = folder.isEmpty() ? m_input.fileName : folder + QLatin1Char('/') + m_input.fileName;
    while (key.startsWith(QLatin1Char('/'))) {
        key.remove(0, 1);
    }
    const QString address = s3Url(m_dest, key, false);
    const QUrl url = QUrl::fromEncoded(address.toLatin1(), QUrl::StrictMode);
    QString region = text(m_dest, "region");
    if (region.isEmpty()) {
        region = QStringLiteral("us-east-1");
    }
    const QDateTime now = QDateTime::currentDateTimeUtc();
    const QByteArray payloadHash = SigV4::hashHex(m_input.data);
    QByteArray host = url.host().toUtf8();
    if (url.port() != -1 && !((url.scheme() == QLatin1String("https") && url.port() == 443) || (url.scheme() == QLatin1String("http") && url.port() == 80))) {
        host += ':' + QByteArray::number(url.port());
    }
    SigV4::Request request;
    request.method = "PUT";
    request.path = address.mid(address.indexOf(QLatin1Char('/'), address.indexOf(QLatin1String("://")) + 3)).toLatin1();
    request.payloadHash = payloadHash;
    request.headers = {
        {"host", host},
        {"x-amz-content-sha256", payloadHash},
        {"x-amz-date", SigV4::amzDate(now)},
        {"content-type", m_input.mime.toUtf8()},
    };
    const QString acl = text(m_dest, "acl");
    if (!acl.isEmpty() && acl != QLatin1String("none")) {
        request.headers.append({"x-amz-acl", acl.toUtf8()});
    }
    const SigV4::Signed signedRequest = SigV4::sign(request, {access.toUtf8(), secret.toUtf8(), QByteArray()}, region.toUtf8(), "s3", now);
    QNetworkRequest network(url);
    for (const auto &header : std::as_const(request.headers)) {
        if (header.first != "host") {
            network.setRawHeader(header.first, header.second);
        }
    }
    network.setRawHeader("Authorization", signedRequest.authorization);
    network.setTransferTimeout(300000);
    watch(m_network->put(network, m_input.data), [this, key](QNetworkReply *reply) {
        const QByteArray body = reply->readAll();
        if (reply->error() != QNetworkReply::NoError) {
            fail(httpError(reply, body), retryableReply(reply));
            return;
        }
        TransferResult result;
        result.ok = true;
        result.url = s3Url(m_dest, key, true);
        finish(result);
    });
}

void Transfer::startWebDav()
{
    QString base = text(m_dest, "url");
    if (base.isEmpty()) {
        fail(QStringLiteral("Set the WebDAV address for this destination."), false);
        return;
    }
    if (!base.contains(QLatin1String("://"))) {
        base.prepend(QStringLiteral("https://"));
    }
    if (!loadData()) {
        return;
    }
    const QString folder = remoteFolder(m_dest);
    const QStringList parts = folder.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    m_dest.insert(QStringLiteral("_base"), base);
    webDavFolders(parts, 0, [this, base, folder]() {
        const QString relative = folder.isEmpty() ? m_input.fileName : folder + QLatin1Char('/') + m_input.fileName;
        const QUrl target(joinUrl(base, encodeSegments(relative)));
        QNetworkRequest request(target);
        request.setRawHeader("Authorization", basicAuth());
        request.setHeader(QNetworkRequest::ContentTypeHeader, m_input.mime);
        request.setTransferTimeout(300000);
        watch(m_network->put(request, m_input.data), [this, target, relative](QNetworkReply *reply) {
            const QByteArray body = reply->readAll();
            if (reply->error() != QNetworkReply::NoError) {
                fail(httpError(reply, body), retryableReply(reply));
                return;
            }
            const QString publicBase = text(m_dest, "publicUrl");
            const QString fallback = publicBase.isEmpty() ? target.toString(QUrl::FullyEncoded) : joinUrl(publicBase, encodeSegments(relative));
            if (truthy(m_dest.value(QStringLiteral("share")))) {
                webDavShare(relative, fallback);
                return;
            }
            TransferResult result;
            result.ok = true;
            result.url = fallback;
            finish(result);
        });
    });
}

void Transfer::webDavFolders(const QStringList &missing, int index, std::function<void()> next)
{
    if (index >= missing.size()) {
        next();
        return;
    }
    const QString base = m_dest.value(QStringLiteral("_base")).toString();
    const QUrl url(joinUrl(base, encodeSegments(missing.mid(0, index + 1).join(QLatin1Char('/')))) + QLatin1Char('/'));
    QNetworkRequest request(url);
    request.setRawHeader("Authorization", basicAuth());
    request.setTransferTimeout(60000);
    watch(m_network->sendCustomRequest(request, "MKCOL"), [this, missing, index, next](QNetworkReply *reply) {
        const int status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        if (status == 201 || status == 405 || status == 301 || status == 200) {
            webDavFolders(missing, index + 1, next);
            return;
        }
        fail(httpError(reply, reply->readAll()), retryableReply(reply));
    });
}

void Transfer::webDavShare(const QString &relative, const QString &fallback)
{
    const QString base = m_dest.value(QStringLiteral("_base")).toString();
    const int marker = base.indexOf(QLatin1String("/remote.php/"));
    if (marker < 0) {
        TransferResult result;
        result.ok = true;
        result.url = fallback;
        finish(result);
        return;
    }
    const QString server = base.left(marker);
    QString root = QUrl::fromPercentEncoding(base.mid(marker).toUtf8());
    static const QStringList prefixes{QStringLiteral("/remote.php/webdav"), QStringLiteral("/remote.php/dav/files/")};
    QString inside;
    if (root.startsWith(prefixes.at(0))) {
        inside = root.mid(prefixes.at(0).size());
    } else if (root.startsWith(prefixes.at(1))) {
        inside = root.mid(prefixes.at(1).size());
        const int slash = inside.indexOf(QLatin1Char('/'));
        inside = slash >= 0 ? inside.mid(slash) : QString();
    }
    while (inside.endsWith(QLatin1Char('/'))) {
        inside.chop(1);
    }
    const QString sharePath = inside + QLatin1Char('/') + relative;
    QNetworkRequest request(QUrl(server + QStringLiteral("/ocs/v2.php/apps/files_sharing/api/v1/shares?format=json")));
    request.setRawHeader("Authorization", basicAuth());
    request.setRawHeader("OCS-APIRequest", "true");
    request.setHeader(QNetworkRequest::ContentTypeHeader, QStringLiteral("application/x-www-form-urlencoded"));
    request.setTransferTimeout(60000);
    const QByteArray form = "path=" + QUrl::toPercentEncoding(sharePath) + "&shareType=3&permissions=1";
    watch(m_network->post(request, form), [this](QNetworkReply *reply) {
        const QByteArray body = reply->readAll();
        const QString link = QJsonDocument::fromJson(body).object().value(QStringLiteral("ocs")).toObject().value(QStringLiteral("data")).toObject().value(QStringLiteral("url")).toString();
        if (link.isEmpty()) {
            fail(QStringLiteral("The file was uploaded, but a share link could not be created: %1").arg(httpError(reply, body)), false);
            return;
        }
        TransferResult result;
        result.ok = true;
        result.url = truthy(m_dest.value(QStringLiteral("direct"))) ? link + QStringLiteral("/download") : link;
        finish(result);
    });
}

QString Transfer::curlUrl(const QVariantMap &destination, const QString &fileName)
{
    const QString type = text(destination, "type");
    QString scheme = type;
    if (type == QLatin1String("ftp") && text(destination, "security") == QLatin1String("implicit")) {
        scheme = QStringLiteral("ftps");
    }
    QString host = text(destination, "host");
    host.remove(QRegularExpression(QStringLiteral("^[a-z]+://"))).remove(QRegularExpression(QStringLiteral("/.*$")));
    const int port = destination.value(QStringLiteral("port")).toInt();
    QString folder = remoteFolder(destination);
    QString path;
    if (type == QLatin1String("sftp") && !folder.startsWith(QLatin1Char('/'))) {
        path = QStringLiteral("/~/") + encodeSegments(folder);
    } else {
        path = QLatin1Char('/') + encodeSegments(folder);
    }
    if (!path.endsWith(QLatin1Char('/'))) {
        path += QLatin1Char('/');
    }
    path += QString::fromLatin1(QUrl::toPercentEncoding(fileName));
    const bool ipv6 = host.contains(QLatin1Char(':'));
    return QStringLiteral("%1://%2%3%4").arg(scheme, ipv6 ? QLatin1Char('[') + host + QLatin1Char(']') : host, port > 0 ? QStringLiteral(":%1").arg(port) : QString(), path);
}

void Transfer::startCurl()
{
    if (text(m_dest, "host").isEmpty()) {
        fail(QStringLiteral("Set the server address for this destination."), false);
        return;
    }
    const QString url = curlUrl(m_dest, m_input.fileName);
    const QVariantMap dest = m_dest;
    const UploadInput input = m_input;
    const auto abortFlag = m_abort;
    QPointer<Transfer> self(this);
    QThreadPool::globalInstance()->start([self, url, dest, input, abortFlag]() {
        static const bool initialised = curl_global_init(CURL_GLOBAL_DEFAULT) == CURLE_OK;
        Q_UNUSED(initialised)
        TransferResult result;
        QFile file;
        QBuffer memory;
        QIODevice *device = nullptr;
        if (!input.path.isEmpty() && input.data.isEmpty()) {
            file.setFileName(input.path);
            if (file.open(QIODevice::ReadOnly)) {
                device = &file;
            } else {
                result.error = QStringLiteral("The file could not be read: %1").arg(file.errorString());
            }
        } else {
            memory.setData(input.data);
            memory.open(QIODevice::ReadOnly);
            device = &memory;
        }
        if (device) {
            CURL *curl = curl_easy_init();
            CurlState state;
            state.file = device;
            state.abort = abortFlag;
            state.owner = self;
            state.trustNew = !dest.contains(QStringLiteral("trustNew")) || truthy(dest.value(QStringLiteral("trustNew")));
            char error[CURL_ERROR_SIZE] = {0};
            const QByteArray urlBytes = url.toUtf8();
            const QByteArray user = text(dest, "username").toUtf8();
            const QByteArray password = dest.value(QStringLiteral("password")).toString().toUtf8();
            const QByteArray keyFile = QDir::fromNativeSeparators(text(dest, "keyFile")).replace(QRegularExpression(QStringLiteral("^~")), QDir::homePath()).toUtf8();
            const QByteArray passphrase = dest.value(QStringLiteral("passphrase")).toString().toUtf8();
            const QByteArray knownHosts = (QDir::homePath() + QStringLiteral("/.ssh/known_hosts")).toUtf8();
            QDir().mkpath(QDir::homePath() + QStringLiteral("/.ssh"));
            curl_easy_setopt(curl, CURLOPT_URL, urlBytes.constData());
            curl_easy_setopt(curl, CURLOPT_UPLOAD, 1L);
            curl_easy_setopt(curl, CURLOPT_READFUNCTION, curlRead);
            curl_easy_setopt(curl, CURLOPT_READDATA, &state);
            curl_easy_setopt(curl, CURLOPT_INFILESIZE_LARGE, curl_off_t(device->size()));
            curl_easy_setopt(curl, CURLOPT_WRITEFUNCTION, curlSink);
            curl_easy_setopt(curl, CURLOPT_NOPROGRESS, 0L);
            curl_easy_setopt(curl, CURLOPT_XFERINFOFUNCTION, curlProgress);
            curl_easy_setopt(curl, CURLOPT_XFERINFODATA, &state);
            curl_easy_setopt(curl, CURLOPT_ERRORBUFFER, error);
            curl_easy_setopt(curl, CURLOPT_CONNECTTIMEOUT, 20L);
            curl_easy_setopt(curl, CURLOPT_NOSIGNAL, 1L);
            curl_easy_setopt(curl, CURLOPT_FTP_CREATE_MISSING_DIRS, long(CURLFTP_CREATE_DIR_RETRY));
            if (!user.isEmpty()) {
                curl_easy_setopt(curl, CURLOPT_USERNAME, user.constData());
            }
            if (!password.isEmpty()) {
                curl_easy_setopt(curl, CURLOPT_PASSWORD, password.constData());
            }
            if (text(dest, "type") == QLatin1String("sftp")) {
                curl_easy_setopt(curl, CURLOPT_SSH_KNOWNHOSTS, knownHosts.constData());
                curl_easy_setopt(curl, CURLOPT_SSH_KEYFUNCTION, curlHostKey);
                curl_easy_setopt(curl, CURLOPT_SSH_KEYDATA, &state);
                if (!keyFile.isEmpty()) {
                    curl_easy_setopt(curl, CURLOPT_SSH_AUTH_TYPES, long(CURLSSH_AUTH_PUBLICKEY));
                    curl_easy_setopt(curl, CURLOPT_SSH_PRIVATE_KEYFILE, keyFile.constData());
                    if (!passphrase.isEmpty()) {
                        curl_easy_setopt(curl, CURLOPT_KEYPASSWD, passphrase.constData());
                    }
                } else {
                    curl_easy_setopt(curl, CURLOPT_SSH_AUTH_TYPES, long(CURLSSH_AUTH_PASSWORD | CURLSSH_AUTH_KEYBOARD));
                }
            } else {
                const QString security = text(dest, "security");
                if (security == QLatin1String("explicit")) {
                    curl_easy_setopt(curl, CURLOPT_USE_SSL, long(CURLUSESSL_ALL));
                }
                curl_easy_setopt(curl, CURLOPT_FTP_USE_EPSV, 1L);
            }
            const CURLcode code = curl_easy_perform(curl);
            if (code == CURLE_OK) {
                result.ok = true;
                const QString publicBase = text(dest, "publicUrl");
                if (publicBase.isEmpty()) {
                    result.url = url;
                } else {
                    result.url = joinUrl(publicBase, QString::fromLatin1(QUrl::toPercentEncoding(input.fileName)));
                }
            } else if (abortFlag->load()) {
                result.error = QStringLiteral("Cancelled");
            } else if (state.rejectedKey) {
                result.error = QStringLiteral("The server's host key does not match the one saved in ~/.ssh/known_hosts. If the server was reinstalled, remove its old key there.");
            } else if (code == CURLE_LOGIN_DENIED) {
                result.error = QStringLiteral("The server refused the sign-in. Check the user name and password or key.");
            } else if (code == CURLE_UNSUPPORTED_PROTOCOL) {
                result.error = QStringLiteral("This system's curl library has no %1 support.").arg(text(dest, "type").toUpper());
            } else {
                result.error = QString::fromUtf8(error[0] ? error : curl_easy_strerror(code));
                result.retryable = code == CURLE_COULDNT_CONNECT || code == CURLE_OPERATION_TIMEDOUT || code == CURLE_SEND_ERROR || code == CURLE_RECV_ERROR || code == CURLE_COULDNT_RESOLVE_HOST || code == CURLE_GOT_NOTHING;
            }
            curl_easy_cleanup(curl);
        }
        QMetaObject::invokeMethod(self.data(), [self, result]() {
            if (self) {
                self->finish(result);
            }
        }, Qt::QueuedConnection);
    });
}

void Transfer::startCustom()
{
    QString error;
    const CustomUploader uploader = CustomUploader::fromJson(m_dest.value(QStringLiteral("definition")).toString().toUtf8(), &error);
    if (!error.isEmpty()) {
        fail(error, false);
        return;
    }
    if (!uploader.fileFormName.isEmpty() || uploader.body.compare(QLatin1String("Binary"), Qt::CaseInsensitive) == 0) {
        if (!loadData()) {
            return;
        }
    }
    if (m_input.text.isEmpty() && m_input.mime.startsWith(QLatin1String("text/")) && !m_input.data.isEmpty()) {
        m_input.text = QString::fromUtf8(m_input.data);
    }
    const BuiltRequest built = Sxcu::build(uploader, m_input, boundary());
    QNetworkRequest request(built.url);
    for (const auto &header : built.headers) {
        request.setRawHeader(header.first, header.second);
    }
    request.setTransferTimeout(300000);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::NoLessSafeRedirectPolicy);
    QNetworkReply *reply = built.hasBody ? m_network->sendCustomRequest(request, built.method, built.body) : m_network->sendCustomRequest(request, built.method);
    watch(reply, [this, uploader](QNetworkReply *reply) {
        HttpResponse response;
        response.status = reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();
        response.body = reply->readAll();
        response.url = reply->url();
        for (const auto &pair : reply->rawHeaderPairs()) {
            response.headers.append(pair);
        }
        if (reply->error() != QNetworkReply::NoError && reply->error() < QNetworkReply::ContentAccessDenied) {
            fail(reply->errorString(), retryableReply(reply));
            return;
        }
        if (response.status >= 400) {
            QString message = uploader.errorMessage.isEmpty() ? QString() : Sxcu::evaluate(uploader.errorMessage, m_input, &response, uploader.regexList).trimmed();
            fail(message.isEmpty() ? httpError(reply, response.body) : QStringLiteral("HTTP %1: %2").arg(response.status).arg(message.left(200)), retryableReply(reply));
            return;
        }
        const QString url = Sxcu::resultUrl(uploader, m_input, response);
        if (url.isEmpty()) {
            fail(QStringLiteral("The upload finished, but no link was found in the response."), false);
            return;
        }
        TransferResult result;
        result.ok = true;
        result.url = url;
        result.deleteUrl = uploader.deletionUrl.isEmpty() ? QString() : Sxcu::evaluate(uploader.deletionUrl, m_input, &response, uploader.regexList).trimmed();
        result.thumbnailUrl = uploader.thumbnailUrl.isEmpty() ? QString() : Sxcu::evaluate(uploader.thumbnailUrl, m_input, &response, uploader.regexList).trimmed();
        finish(result);
    });
}
