#include "test_integration.h"

#include "../destinations.h"
#include "../keyring.h"
#include "../sigv4.h"
#include "../uploads.h"

#include <curl/curl.h>

#include <QBuffer>
#include <QImage>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>

namespace
{
QByteArray samplePng()
{
    QImage image(320, 200, QImage::Format_RGB32);
    for (int y = 0; y < image.height(); ++y) {
        for (int x = 0; x < image.width(); ++x) {
            image.setPixel(x, y, qRgb(x % 256, y % 256, (x * y) % 256));
        }
    }
    QByteArray bytes;
    QBuffer buffer(&bytes);
    buffer.open(QIODevice::WriteOnly);
    image.save(&buffer, "PNG");
    return bytes;
}

QString env(const char *name)
{
    return qEnvironmentVariable(name);
}

size_t sink(char *data, size_t size, size_t count, void *user)
{
    static_cast<QByteArray *>(user)->append(data, qsizetype(size * count));
    return size * count;
}

QByteArray curlGet(const QString &url, const QString &user, const QString &password)
{
    CURL *curl = curl_easy_init();
    QByteArray out;
    const QByteArray address = url.toUtf8();
    const QByteArray name = user.toUtf8();
    const QByteArray secret = password.toUtf8();
    curl_easy_setopt(curl, CURLOPT_URL, address.constData());
    curl_easy_setopt(curl, CURLOPT_USERNAME, name.constData());
    curl_easy_setopt(curl, CURLOPT_PASSWORD, secret.constData());
    curl_easy_setopt(curl, CURLOPT_WRITEFUNCTION, sink);
    curl_easy_setopt(curl, CURLOPT_WRITEDATA, &out);
    curl_easy_setopt(curl, CURLOPT_SSH_AUTH_TYPES, long(CURLSSH_AUTH_PASSWORD));
    curl_easy_setopt(curl, CURLOPT_SSH_KNOWNHOSTS, (qgetenv("HOME") + "/.ssh/known_hosts").constData());
    curl_easy_setopt(curl, CURLOPT_SSH_KEYFUNCTION, +[](CURL *, const struct curl_khkey *, const struct curl_khkey *, enum curl_khmatch match, void *) -> int {
        return match == CURLKHMATCH_OK ? CURLKHSTAT_FINE : CURLKHSTAT_REJECT;
    });
    const CURLcode code = curl_easy_perform(curl);
    curl_easy_cleanup(curl);
    return code == CURLE_OK ? out : QByteArray();
}

QByteArray httpGet(const QString &url, const QByteArray &authorization = QByteArray())
{
    QNetworkAccessManager network;
    QNetworkRequest request{QUrl(url)};
    if (!authorization.isEmpty()) {
        request.setRawHeader("Authorization", authorization);
    }
    QNetworkReply *reply = network.get(request);
    QSignalSpy done(reply, &QNetworkReply::finished);
    done.wait(20000);
    const QByteArray body = reply->error() == QNetworkReply::NoError ? reply->readAll() : QByteArray();
    reply->deleteLater();
    return body;
}

QByteArray s3Get(const QString &address)
{
    const QUrl url = QUrl::fromEncoded(address.toLatin1(), QUrl::StrictMode);
    const QDateTime now = QDateTime::currentDateTimeUtc();
    const QByteArray empty = SigV4::hashHex(QByteArray());
    QByteArray host = url.host().toUtf8();
    if (url.port() > 0) {
        host += ':' + QByteArray::number(url.port());
    }
    SigV4::Request request;
    request.method = "GET";
    request.path = address.mid(address.indexOf(QLatin1Char('/'), address.indexOf(QLatin1String("://")) + 3)).toLatin1();
    request.payloadHash = empty;
    request.headers = {{"host", host}, {"x-amz-content-sha256", empty}, {"x-amz-date", SigV4::amzDate(now)}};
    const SigV4::Signed signedRequest = SigV4::sign(request, {env("KC_S3_ACCESS").toUtf8(), env("KC_S3_SECRET").toUtf8(), {}}, "us-east-1", "s3", now);
    QNetworkAccessManager network;
    QNetworkRequest get(url);
    get.setRawHeader("x-amz-content-sha256", empty);
    get.setRawHeader("x-amz-date", SigV4::amzDate(now));
    get.setRawHeader("Authorization", signedRequest.authorization);
    QNetworkReply *reply = network.get(get);
    QSignalSpy done(reply, &QNetworkReply::finished);
    done.wait(20000);
    const QByteArray body = reply->error() == QNetworkReply::NoError ? reply->readAll() : QByteArray();
    reply->deleteLater();
    return body;
}

struct Outcome {
    bool ok = false;
    QString url;
    QString error;
};

Outcome upload(const QVariantMap &values, const QByteArray &data, const QString &fileName)
{
    QTemporaryDir dir;
    Keyring keyring;
    Destinations destinations(dir.filePath(QStringLiteral("d.json")), &keyring);
    const QString id = destinations.store(values);
    Uploads uploads(&destinations);
    uploads.setRetryDelay(50);
    QSignalSpy done(&uploads, &Uploads::succeeded);
    QSignalSpy failed(&uploads, &Uploads::failed);
    UploadInput input;
    input.data = data;
    input.fileName = fileName;
    uploads.enqueue(id, input, QStringLiteral("image"));
    for (int i = 0; i < 300 && done.isEmpty() && failed.isEmpty(); ++i) {
        QTest::qWait(100);
    }
    Outcome outcome;
    if (!done.isEmpty()) {
        outcome.ok = true;
        outcome.url = done.first().at(1).toString();
    } else if (!failed.isEmpty()) {
        outcome.error = failed.first().at(1).toString();
    } else {
        outcome.error = QStringLiteral("timed out");
    }
    return outcome;
}
}

void CaptureIntegrationTest::initTestCase()
{
    qputenv("KWICK_CAPTURE_KEYRING", "memory");
    curl_global_init(CURL_GLOBAL_DEFAULT);
}

void CaptureIntegrationTest::s3MinIO()
{
    if (env("KC_S3_ENDPOINT").isEmpty()) {
        QSKIP("KC_S3_ENDPOINT is not set");
    }
    const QByteArray png = samplePng();
    const Outcome outcome = upload({
        {QStringLiteral("type"), QStringLiteral("s3")},
        {QStringLiteral("endpoint"), env("KC_S3_ENDPOINT")},
        {QStringLiteral("region"), QStringLiteral("us-east-1")},
        {QStringLiteral("bucket"), env("KC_S3_BUCKET")},
        {QStringLiteral("accessKey"), env("KC_S3_ACCESS")},
        {QStringLiteral("secretKey"), env("KC_S3_SECRET")},
        {QStringLiteral("pathStyle"), true},
    }, png, QStringLiteral("Screenshot 2026-12-02 at 10.00.00 (2).png"));
    QVERIFY2(outcome.ok, qPrintable(outcome.error));
    QCOMPARE(outcome.url, env("KC_S3_ENDPOINT") + QStringLiteral("/") + env("KC_S3_BUCKET") + QStringLiteral("/Screenshot%202026-12-02%20at%2010.00.00%20%282%29.png"));
    QCOMPARE(s3Get(outcome.url), png);
}

void CaptureIntegrationTest::s3Folders()
{
    if (env("KC_S3_ENDPOINT").isEmpty()) {
        QSKIP("KC_S3_ENDPOINT is not set");
    }
    const QByteArray png = samplePng();
    const Outcome outcome = upload({
        {QStringLiteral("type"), QStringLiteral("s3")},
        {QStringLiteral("endpoint"), env("KC_S3_ENDPOINT")},
        {QStringLiteral("bucket"), env("KC_S3_BUCKET")},
        {QStringLiteral("accessKey"), env("KC_S3_ACCESS")},
        {QStringLiteral("secretKey"), env("KC_S3_SECRET")},
        {QStringLiteral("folder"), QStringLiteral("shots/{year}")},
        {QStringLiteral("publicUrl"), env("KC_S3_ENDPOINT") + QStringLiteral("/") + env("KC_S3_BUCKET")},
    }, png, QStringLiteral("a+b&c.png"));
    QVERIFY2(outcome.ok, qPrintable(outcome.error));
    QVERIFY2(outcome.url.contains(QStringLiteral("/shots/%1/a%2Bb%26c.png").arg(QDate::currentDate().year())), qPrintable(outcome.url));
    QCOMPARE(s3Get(outcome.url), png);
}

void CaptureIntegrationTest::webDav()
{
    if (env("KC_DAV_URL").isEmpty()) {
        QSKIP("KC_DAV_URL is not set");
    }
    const QByteArray png = samplePng();
    const Outcome outcome = upload({
        {QStringLiteral("type"), QStringLiteral("webdav")},
        {QStringLiteral("url"), env("KC_DAV_URL")},
        {QStringLiteral("username"), env("KC_USER")},
        {QStringLiteral("password"), env("KC_PASS")},
        {QStringLiteral("folder"), QStringLiteral("Screenshots/{year}/{month}")},
        {QStringLiteral("share"), false},
    }, png, QStringLiteral("dav shot.png"));
    QVERIFY2(outcome.ok, qPrintable(outcome.error));
    QVERIFY2(outcome.url.endsWith(QStringLiteral("/dav%20shot.png")), qPrintable(outcome.url));
    QCOMPARE(httpGet(outcome.url, "Basic " + (env("KC_USER") + QLatin1Char(':') + env("KC_PASS")).toUtf8().toBase64()), png);
}

void CaptureIntegrationTest::sftp()
{
    if (env("KC_SFTP_HOST").isEmpty()) {
        QSKIP("KC_SFTP_HOST is not set");
    }
    const QByteArray png = samplePng();
    const Outcome outcome = upload({
        {QStringLiteral("type"), QStringLiteral("sftp")},
        {QStringLiteral("host"), env("KC_SFTP_HOST")},
        {QStringLiteral("port"), env("KC_SFTP_PORT").toInt()},
        {QStringLiteral("username"), env("KC_USER")},
        {QStringLiteral("password"), env("KC_PASS")},
        {QStringLiteral("folder"), QStringLiteral("/sftp/new folder")},
        {QStringLiteral("publicUrl"), QStringLiteral("https://shots.example.com")},
    }, png, QStringLiteral("sftp shot.png"));
    QVERIFY2(outcome.ok, qPrintable(outcome.error));
    QCOMPARE(outcome.url, QStringLiteral("https://shots.example.com/sftp%20shot.png"));
    QCOMPARE(curlGet(QStringLiteral("sftp://%1:%2/sftp/new%20folder/sftp%20shot.png").arg(env("KC_SFTP_HOST"), env("KC_SFTP_PORT")), env("KC_USER"), env("KC_PASS")), png);
}

void CaptureIntegrationTest::ftp()
{
    if (env("KC_FTP_HOST").isEmpty()) {
        QSKIP("KC_FTP_HOST is not set");
    }
    const QByteArray png = samplePng();
    const Outcome outcome = upload({
        {QStringLiteral("type"), QStringLiteral("ftp")},
        {QStringLiteral("host"), env("KC_FTP_HOST")},
        {QStringLiteral("port"), env("KC_FTP_PORT").toInt()},
        {QStringLiteral("security"), QStringLiteral("none")},
        {QStringLiteral("username"), env("KC_USER")},
        {QStringLiteral("password"), env("KC_PASS")},
        {QStringLiteral("folder"), QStringLiteral("/ftp/{year}")},
    }, png, QStringLiteral("ftp shot.png"));
    QVERIFY2(outcome.ok, qPrintable(outcome.error));
    QVERIFY2(outcome.url.startsWith(QStringLiteral("ftp://")), qPrintable(outcome.url));
    QCOMPARE(curlGet(outcome.url, env("KC_USER"), env("KC_PASS")), png);
}

void CaptureIntegrationTest::wrongPassword()
{
    if (env("KC_DAV_URL").isEmpty() || env("KC_S3_ENDPOINT").isEmpty()) {
        QSKIP("servers are not configured");
    }
    const Outcome dav = upload({
        {QStringLiteral("type"), QStringLiteral("webdav")},
        {QStringLiteral("url"), env("KC_DAV_URL")},
        {QStringLiteral("username"), env("KC_USER")},
        {QStringLiteral("password"), QStringLiteral("wrong")},
    }, "x", QStringLiteral("x.png"));
    QVERIFY(!dav.ok);
    QVERIFY2(dav.error.contains(QStringLiteral("refused the sign-in")), qPrintable(dav.error));
    const Outcome s3 = upload({
        {QStringLiteral("type"), QStringLiteral("s3")},
        {QStringLiteral("endpoint"), env("KC_S3_ENDPOINT")},
        {QStringLiteral("bucket"), env("KC_S3_BUCKET")},
        {QStringLiteral("accessKey"), env("KC_S3_ACCESS")},
        {QStringLiteral("secretKey"), QStringLiteral("not-the-secret")},
    }, "x", QStringLiteral("x.png"));
    QVERIFY(!s3.ok);
    QVERIFY2(s3.error.contains(QStringLiteral("signature"), Qt::CaseInsensitive) || s3.error.contains(QStringLiteral("Access denied")), qPrintable(s3.error));
}

QTEST_GUILESS_MAIN(CaptureIntegrationTest)
