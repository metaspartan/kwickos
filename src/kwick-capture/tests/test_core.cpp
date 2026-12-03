#include "../destinations.h"
#include "../history.h"
#include "../keyring.h"
#include "../naming.h"
#include "../sigv4.h"
#include "../sxcu.h"
#include "../transfer.h"
#include "../uploads.h"
#include "test_core.h"

#include <QFile>
#include <QImage>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSignalSpy>
#include <QTcpServer>
#include <QTcpSocket>
#include <QTemporaryDir>
#include <QTest>
#include <QTimeZone>
#include <QUrlQuery>

namespace
{
QDateTime at(const char *stamp)
{
    return QDateTime::fromString(QString::fromLatin1(stamp), QStringLiteral("yyyyMMdd'T'HHmmss'Z'")).toTimeZone(QTimeZone::UTC);
}

struct Captured {
    QByteArray method;
    QByteArray path;
    QList<QPair<QByteArray, QByteArray>> headers;
    QByteArray body;
    QByteArray header(const QByteArray &name) const
    {
        for (const auto &pair : headers) {
            if (pair.first.compare(name, Qt::CaseInsensitive) == 0) {
                return pair.second;
            }
        }
        return {};
    }
};

class MiniServer : public QTcpServer
{
public:
    struct Reply {
        int status;
        QByteArray body;
        QByteArray type = "application/json";
    };
    QList<Reply> replies;
    QList<Captured> seen;

    MiniServer()
    {
        listen(QHostAddress::LocalHost);
        connect(this, &QTcpServer::newConnection, this, [this]() {
            while (QTcpSocket *socket = nextPendingConnection()) {
                auto buffer = std::make_shared<QByteArray>();
                connect(socket, &QTcpSocket::readyRead, socket, [this, socket, buffer]() {
                    buffer->append(socket->readAll());
                    const int end = buffer->indexOf("\r\n\r\n");
                    if (end < 0) {
                        return;
                    }
                    Captured request;
                    const QList<QByteArray> lines = buffer->left(end).split('\n');
                    const QList<QByteArray> first = lines.value(0).trimmed().split(' ');
                    request.method = first.value(0);
                    request.path = first.value(1);
                    qsizetype length = 0;
                    for (int i = 1; i < lines.size(); ++i) {
                        const int colon = lines.at(i).indexOf(':');
                        if (colon > 0) {
                            const QByteArray name = lines.at(i).left(colon).trimmed();
                            const QByteArray value = lines.at(i).mid(colon + 1).trimmed();
                            request.headers.append({name, value});
                            if (name.compare("content-length", Qt::CaseInsensitive) == 0) {
                                length = value.toLongLong();
                            }
                        }
                    }
                    if (buffer->size() < end + 4 + length) {
                        return;
                    }
                    request.body = buffer->mid(end + 4, length);
                    seen.append(request);
                    const Reply reply = replies.isEmpty() ? Reply{200, "{}"} : replies.takeFirst();
                    QByteArray out = "HTTP/1.1 " + QByteArray::number(reply.status) + " X\r\nContent-Type: " + reply.type + "\r\nX-Link: https://h.example/x\r\nContent-Length: " + QByteArray::number(reply.body.size()) + "\r\nConnection: close\r\n\r\n" + reply.body;
                    socket->write(out);
                    socket->disconnectFromHost();
                });
            }
        });
    }

    QString base() const
    {
        return QStringLiteral("http://127.0.0.1:%1").arg(serverPort());
    }
};
}

void CaptureCoreTest::initTestCase()
{
    qputenv("KWICK_CAPTURE_KEYRING", "memory");
}

void CaptureCoreTest::sigv4Suite_data()
{
    QTest::addColumn<QByteArray>("method");
    QTest::addColumn<QByteArray>("path");
    QTest::addColumn<QByteArray>("query");
    QTest::addColumn<QStringList>("headers");
    QTest::addColumn<QByteArray>("signature");
    QTest::newRow("get-vanilla") << QByteArray("GET") << QByteArray("/") << QByteArray() << QStringList() << QByteArray("5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31");
    QTest::newRow("get-vanilla-query-order-key-case") << QByteArray("GET") << QByteArray("/") << QByteArray("Param2=value2&Param1=value1") << QStringList() << QByteArray("b97d918cfa904a5beff61c982a1b6f458b799221646efd99d3219ec94cdf2500");
    QTest::newRow("post-vanilla") << QByteArray("POST") << QByteArray("/") << QByteArray() << QStringList() << QByteArray("5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b");
    QTest::newRow("get-header-value-trim") << QByteArray("GET") << QByteArray("/") << QByteArray() << QStringList{QStringLiteral("My-Header1: value1"), QStringLiteral("My-Header2: \"a   b   c\"")} << QByteArray("acc3ed3afb60bb290fc8d2dd0098b9911fcaa05412b367055dee359757a9c736");
}

void CaptureCoreTest::sigv4Suite()
{
    QFETCH(QByteArray, method);
    QFETCH(QByteArray, path);
    QFETCH(QByteArray, query);
    QFETCH(QStringList, headers);
    QFETCH(QByteArray, signature);
    SigV4::Request request;
    request.method = method;
    request.path = path;
    for (const QByteArray &pair : query.split('&')) {
        if (!pair.isEmpty()) {
            request.query.append({pair.split('=').value(0), pair.split('=').value(1)});
        }
    }
    request.headers = {{"Host", "example.amazonaws.com"}, {"X-Amz-Date", "20150830T123600Z"}};
    for (const QString &header : headers) {
        request.headers.append({header.section(QLatin1Char(':'), 0, 0).toUtf8(), header.section(QLatin1Char(':'), 1).toUtf8()});
    }
    const SigV4::Signed result = SigV4::sign(request, {"AKIDEXAMPLE", "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", {}}, "us-east-1", "service", at("20150830T123600Z"));
    QCOMPARE(result.signature, signature);
}

void CaptureCoreTest::sigv4CanonicalVanilla()
{
    SigV4::Request request;
    request.method = "GET";
    request.path = "/";
    request.headers = {{"Host", "example.amazonaws.com"}, {"X-Amz-Date", "20150830T123600Z"}};
    const SigV4::Signed result = SigV4::sign(request, {"AKIDEXAMPLE", "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY", {}}, "us-east-1", "service", at("20150830T123600Z"));
    QCOMPARE(result.canonicalRequest, QByteArray("GET\n/\n\nhost:example.amazonaws.com\nx-amz-date:20150830T123600Z\n\nhost;x-amz-date\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"));
    QCOMPARE(result.stringToSign, QByteArray("AWS4-HMAC-SHA256\n20150830T123600Z\n20150830/us-east-1/service/aws4_request\nbb579772317eb040ac9ed261061d46c1f17a8133879d6129b6e1c25292927e63"));
    QCOMPARE(result.authorization, QByteArray("AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"));
}

void CaptureCoreTest::sigv4S3Examples()
{
    const SigV4::Credentials credentials{"AKIAIOSFODNN7EXAMPLE", "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY", {}};
    const QByteArray empty = SigV4::hashHex(QByteArray());
    SigV4::Request get;
    get.method = "GET";
    get.path = SigV4::encodePath(QStringLiteral("test.txt"));
    get.payloadHash = empty;
    get.headers = {{"host", "examplebucket.s3.amazonaws.com"}, {"range", "bytes=0-9"}, {"x-amz-content-sha256", empty}, {"x-amz-date", "20130524T000000Z"}};
    QCOMPARE(SigV4::sign(get, credentials, "us-east-1", "s3", at("20130524T000000Z")).signature, QByteArray("f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"));

    SigV4::Request put;
    put.method = "PUT";
    put.path = SigV4::encodePath(QStringLiteral("/test$file.text"));
    QCOMPARE(put.path, QByteArray("/test%24file.text"));
    put.payloadHash = SigV4::hashHex("Welcome to Amazon S3.");
    QCOMPARE(put.payloadHash, QByteArray("44ce7dd67c959e0d3524ffac1771dfbba87d2b6b4b4e99e42034a8b803f8b072"));
    put.headers = {{"Host", "examplebucket.s3.amazonaws.com"}, {"Date", "Fri, 24 May 2013 00:00:00 GMT"}, {"x-amz-date", "20130524T000000Z"}, {"x-amz-storage-class", "REDUCED_REDUNDANCY"}, {"x-amz-content-sha256", put.payloadHash}};
    const SigV4::Signed putSigned = SigV4::sign(put, credentials, "us-east-1", "s3", at("20130524T000000Z"));
    QCOMPARE(putSigned.signature, QByteArray("98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"));
    QCOMPARE(putSigned.signedHeaders, QByteArray("date;host;x-amz-content-sha256;x-amz-date;x-amz-storage-class"));

    SigV4::Request list;
    list.method = "GET";
    list.path = "/";
    list.query = {{"prefix", "J"}, {"max-keys", "2"}};
    list.payloadHash = empty;
    list.headers = {{"host", "examplebucket.s3.amazonaws.com"}, {"x-amz-content-sha256", empty}, {"x-amz-date", "20130524T000000Z"}};
    QCOMPARE(SigV4::sign(list, credentials, "us-east-1", "s3", at("20130524T000000Z")).signature, QByteArray("34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"));
}

void CaptureCoreTest::sigv4Encoding()
{
    QCOMPARE(SigV4::uriEncode("a b/c~d_e.f-g", false), QByteArray("a%20b%2Fc~d_e.f-g"));
    QCOMPARE(SigV4::encodePath(QStringLiteral("2026/12/Screenshot 1+1.png")), QByteArray("/2026/12/Screenshot%201%2B1.png"));
    QCOMPARE(SigV4::canonicalQuery({{"b", "2"}, {"a", "x y"}, {"a", "1"}}), QByteArray("a=1&a=x%20y&b=2"));
}

void CaptureCoreTest::sxcuModernImport()
{
    const QByteArray json = R"({
        "Version": "15.0.0",
        "Name": "Example host",
        "DestinationType": "ImageUploader, FileUploader",
        "RequestMethod": "POST",
        "RequestURL": "https://up.example.com/api/upload",
        "Parameters": {"album": "shots"},
        "Headers": {"Authorization": "Bearer abc"},
        "Body": "MultipartFormData",
        "Arguments": {"name": "{filename}", "visibility": "public"},
        "FileFormName": "file",
        "URL": "{json:data.files[0].url}",
        "DeletionURL": "https://up.example.com/delete/{json:data.files[0].delete}",
        "ErrorMessage": "{json:error.message}"
    })";
    QString error;
    const CustomUploader uploader = CustomUploader::fromJson(json, &error);
    QVERIFY2(error.isEmpty(), qPrintable(error));
    QCOMPARE(uploader.name, QStringLiteral("Example host"));
    QCOMPARE(uploader.destinations, (QStringList{QStringLiteral("ImageUploader"), QStringLiteral("FileUploader")}));
    QVERIFY(uploader.accepts(QStringLiteral("image")));
    QVERIFY(uploader.accepts(QStringLiteral("video")));
    QVERIFY(!uploader.accepts(QStringLiteral("text")));
    QCOMPARE(uploader.headers.value(0).second, QStringLiteral("Bearer abc"));
    QCOMPARE(uploader.fileFormName, QStringLiteral("file"));
    QCOMPARE(uploader.host(), QStringLiteral("up.example.com"));
    const CustomUploader again = CustomUploader::fromJson(QJsonDocument(uploader.toJson()).toJson());
    QCOMPARE(again.url, uploader.url);
    QCOMPARE(again.arguments, uploader.arguments);
    QCOMPARE(again.destinations, uploader.destinations);
}

void CaptureCoreTest::sxcuLegacyImport()
{
    QFile fixture(QStringLiteral(CAPTURE_FIXTURES "/legacy.sxcu"));
    QVERIFY(fixture.open(QIODevice::ReadOnly));
    const QByteArray json = fixture.readAll();
    QVERIFY(json.startsWith("\xEF\xBB\xBF"));
    QString error;
    const CustomUploader uploader = CustomUploader::fromJson(json, &error);
    QVERIFY2(error.isEmpty(), qPrintable(error));
    QCOMPARE(uploader.method, QStringLiteral("POST"));
    QCOMPARE(uploader.body, QStringLiteral("MultipartFormData"));
    QCOMPARE(uploader.url, QStringLiteral("{regex:1|1}"));
    QCOMPARE(uploader.thumbnailUrl, QStringLiteral("{json:data.thumb}"));
    QCOMPARE(uploader.arguments.value(0).second, QStringLiteral("{input}"));
    QVERIFY(uploader.accepts(QStringLiteral("text")));
    HttpResponse response;
    response.body = "<a href=\"https://paste.example.com/p/abc\">x</a>";
    QCOMPARE(Sxcu::resultUrl(uploader, UploadInput(), response), QStringLiteral("https://paste.example.com/p/abc"));
}

void CaptureCoreTest::sxcuErrors()
{
    QString error;
    CustomUploader::fromJson("not json", &error);
    QVERIFY(error.contains(QStringLiteral("not valid JSON")));
    CustomUploader::fromJson(R"({"Name": "x"})", &error);
    QCOMPARE(error, QStringLiteral("The uploader has no request URL."));
}

void CaptureCoreTest::sxcuMultipart()
{
    CustomUploader uploader = CustomUploader::fromJson(R"({"Version":"14.0.0","RequestURL":"https://up.example.com/u?x=1","Parameters":{"key":"a b&c"},"Headers":{"X-Token":"t-{filename}"},"Body":"MultipartFormData","Arguments":{"title":"{filename}"},"FileFormName":"upload"})");
    UploadInput input;
    input.data = "PNGDATA";
    input.fileName = QStringLiteral("shot \"1\".png");
    input.mime = QStringLiteral("image/png");
    const BuiltRequest request = Sxcu::build(uploader, input, "BOUND");
    QCOMPARE(request.method, QByteArray("POST"));
    QCOMPARE(QUrlQuery(request.url).queryItemValue(QStringLiteral("key"), QUrl::FullyDecoded), QStringLiteral("a b&c"));
    QCOMPARE(QUrlQuery(request.url).queryItemValue(QStringLiteral("x")), QStringLiteral("1"));
    QCOMPARE(request.headers.value(0), (QPair<QByteArray, QByteArray>("X-Token", "t-shot \"1\".png")));
    QCOMPARE(request.headers.value(1), (QPair<QByteArray, QByteArray>("Content-Type", "multipart/form-data; boundary=BOUND")));
    const QByteArray expected = "--BOUND\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nshot \"1\".png\r\n"
                                "--BOUND\r\nContent-Disposition: form-data; name=\"upload\"; filename=\"shot %221%22.png\"\r\nContent-Type: image/png\r\n\r\nPNGDATA\r\n"
                                "--BOUND--\r\n";
    QCOMPARE(request.body, expected);
}

void CaptureCoreTest::sxcuBodies()
{
    UploadInput input;
    input.text = QStringLiteral("line \"one\"\nline <two> & three");
    input.data = input.text.toUtf8();
    input.mime = QStringLiteral("text/plain");
    input.fileName = QStringLiteral("text.txt");

    CustomUploader json = CustomUploader::fromJson(R"({"Version":"14.0.0","RequestURL":"api.example.com/paste","Body":"JSON","Data":"{\"content\": \"{input}\", \"lang\": \"text\"}","Headers":{"Content-Type":"application/vnd.example+json"}})");
    BuiltRequest built = Sxcu::build(json, input, "B");
    QCOMPARE(built.url.toString(), QStringLiteral("https://api.example.com/paste"));
    QCOMPARE(built.body, QByteArray(R"({"content": "line \"one\"\nline <two> & three", "lang": "text"})"));
    QCOMPARE(QJsonDocument::fromJson(built.body).object().value(QStringLiteral("content")).toString(), input.text);
    QCOMPARE(built.headers.size(), 1);

    CustomUploader xml = CustomUploader::fromJson(R"({"Version":"14.0.0","RequestURL":"https://x.example/","Body":"XML","Data":"<p>{input}</p>"})");
    QCOMPARE(Sxcu::build(xml, input, "B").body, QByteArray("<p>line &quot;one&quot;\nline &lt;two&gt; &amp; three</p>"));

    CustomUploader form = CustomUploader::fromJson(R"({"Version":"14.0.0","RequestURL":"https://x.example/","Body":"FormURLEncoded","Arguments":{"a b":"{input}","n":"1"}})");
    built = Sxcu::build(form, input, "B");
    QCOMPARE(built.body, QByteArray("a%20b=line%20%22one%22%0Aline%20%3Ctwo%3E%20%26%20three&n=1"));
    QCOMPARE(built.headers.value(0).second, QByteArray("application/x-www-form-urlencoded"));

    CustomUploader binary = CustomUploader::fromJson(R"({"Version":"14.0.0","RequestURL":"https://x.example/{filename}","RequestMethod":"put","Body":"Binary"})");
    built = Sxcu::build(binary, input, "B");
    QCOMPARE(built.method, QByteArray("PUT"));
    QCOMPARE(built.body, input.data);
    QCOMPARE(built.url.path(), QStringLiteral("/text.txt"));
    QCOMPARE(built.headers.value(0).second, QByteArray("text/plain"));

    CustomUploader shortener = CustomUploader::fromJson(R"({"Version":"14.0.0","DestinationType":"URLShortener","RequestMethod":"GET","RequestURL":"https://is.example/create","Parameters":{"url":"{input}","format":"simple"},"Body":"None"})");
    UploadInput link;
    link.text = QStringLiteral("https://example.com/a?b=c&d=e");
    built = Sxcu::build(shortener, link, "B");
    QVERIFY(!built.hasBody);
    QCOMPARE(QUrlQuery(built.url).queryItemValue(QStringLiteral("url"), QUrl::FullyDecoded), link.text);
    QVERIFY(shortener.accepts(QStringLiteral("url")));
}

void CaptureCoreTest::responseParsing()
{
    HttpResponse response;
    response.status = 200;
    response.url = QUrl(QStringLiteral("https://h.example/final"));
    response.headers = {{"Location", "https://h.example/loc"}};
    response.body = R"({"data":{"link":"https://i.example/a.png","files":[{"url":"https://f.example/1"},{"url":"https://f.example/2"}],"n":42,"ok":true,"weird key":"w"},"list":["x","y"]})";
    UploadInput input;
    input.fileName = QStringLiteral("a.png");
    const QStringList none;
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:data.link}"), input, &response, none), QStringLiteral("https://i.example/a.png"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:$.data.files[1].url}"), input, &response, none), QStringLiteral("https://f.example/2"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:data['weird key']}"), input, &response, none), QStringLiteral("w"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:data.n}/{json:data.ok}"), input, &response, none), QStringLiteral("42/true"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:list[1]}"), input, &response, none), QStringLiteral("y"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:missing.path}"), input, &response, none), QString());
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{header:location} {responseurl}"), input, &response, none), QStringLiteral("https://h.example/loc https://h.example/final"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{regex:\"link\":\"([^\"]+)\"|1}"), input, &response, none), QStringLiteral("https://i.example/a.png"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{regex:files.+?(?<id>\\d)\"|id}"), input, &response, none), QStringLiteral("1"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("https://view.example/{filename}\\{x\\}"), input, &response, none), QStringLiteral("https://view.example/a.png{x}"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{json:{response}|data.files[0].url}"), input, &response, none), QStringLiteral("https://f.example/1"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{unknown} {base64:hi}"), input, &response, none), QStringLiteral("{unknown} aGk="));

    HttpResponse xml;
    xml.body = "<?xml version=\"1.0\"?><rsp><image><url>https://x.example/i.png</url><thumb>t</thumb></image></rsp>";
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{xml:/rsp/image/url}"), input, &xml, none), QStringLiteral("https://x.example/i.png"));
    QCOMPARE(Sxcu::evaluate(QStringLiteral("{xml://thumb}"), input, &xml, none), QStringLiteral("t"));

    CustomUploader plain;
    HttpResponse text;
    text.body = "  https://paste.example/abc\n";
    QCOMPARE(Sxcu::resultUrl(plain, input, text), QStringLiteral("https://paste.example/abc"));
    QCOMPARE(Sxcu::modernize(QStringLiteral("$json:a.b$ and $response$")), QStringLiteral("{json:a.b} and {response}"));
}

void CaptureCoreTest::naming()
{
    NameContext context;
    context.time = QDateTime(QDate(2026, 12, 2), QTime(9, 5, 7));
    context.kind = QStringLiteral("Screenshot");
    context.app = QStringLiteral("Files");
    context.counter = 7;
    context.size = QSize(1920, 1080);
    context.random = QStringLiteral("abc123");
    QCOMPARE(Naming::expand(Naming::imagePattern(), context), QStringLiteral("Screenshot 2026-12-02 at 09.05.07"));
    QCOMPARE(Naming::expand(QStringLiteral("{app} - {date} {counter:4} {width}x{height}"), context), QStringLiteral("Files - 2026-12-02 0007 1920x1080"));
    context.app.clear();
    QCOMPARE(Naming::expand(QStringLiteral("{app} - {date}"), context), QStringLiteral("2026-12-02"));
    QCOMPARE(Naming::expand(QStringLiteral("{year}/{month}/{type} {random}"), context), QStringLiteral("2026/12/Screenshot abc123"));
    QCOMPARE(Naming::expand(QStringLiteral("../{nope}/x"), context), QStringLiteral("{nope}/x"));
    context.title = QStringLiteral("a/b: c*d?");
    QCOMPARE(Naming::expand(QStringLiteral("{title}"), context), QStringLiteral("a b c d"));
    QCOMPARE(Naming::expand(QStringLiteral("///"), context), QStringLiteral("Screenshot 2026-12-02 09.05.07"));
    QTemporaryDir dir;
    QFile first(dir.filePath(QStringLiteral("x.png")));
    QVERIFY(first.open(QIODevice::WriteOnly));
    first.close();
    QCOMPARE(Naming::unique(dir.path(), QStringLiteral("x"), QStringLiteral("png")), dir.filePath(QStringLiteral("x (2).png")));
}

void CaptureCoreTest::historyIndex()
{
    QTemporaryDir dir;
    const QString root = dir.filePath(QStringLiteral("capture"));
    QImage image(800, 500, QImage::Format_RGB32);
    image.fill(Qt::darkCyan);
    const QString shot = dir.filePath(QStringLiteral("Screenshot A.png"));
    QVERIFY(image.save(shot));
    const QString old = dir.filePath(QStringLiteral("Old.png"));
    QVERIFY(image.save(old));
    QString shotId;
    QString textId;
    {
        History history(root);
        history.load();
        QCOMPARE(history.total(), 0);
        HistoryEntry oldEntry;
        oldEntry.kind = QStringLiteral("image");
        oldEntry.path = old;
        oldEntry.time = QDateTime::currentDateTime().addDays(-40);
        history.add(oldEntry);
        HistoryEntry entry;
        entry.kind = QStringLiteral("image");
        entry.path = shot;
        entry.size = image.size();
        entry.app = QStringLiteral("Browser");
        entry.title = QStringLiteral("Release notes");
        shotId = history.add(entry);
        HistoryEntry text;
        text.kind = QStringLiteral("text");
        text.text = QStringLiteral("Recognized invoice number 12345");
        textId = history.add(text, image);
        history.waitForThumbnails();
        QTRY_VERIFY(QFile::exists(history.thumbPath(shotId)));
        QVERIFY(QFile::exists(history.thumbPath(textId)));
        const QImage thumb(history.thumbPath(shotId));
        QVERIFY(thumb.width() <= 480 && thumb.height() <= 320);
        history.addUpload(shotId, {QStringLiteral("d1"), QStringLiteral("Host"), QStringLiteral("https://u.example/a"), QStringLiteral("https://u.example/del"), QDateTime::currentDateTime()});
        QCOMPARE(history.rowCount(), 3);
        QCOMPARE(history.idAt(0), textId);
        QCOMPARE(history.data(history.index(1), History::NameRole).toString(), QStringLiteral("Screenshot A.png"));
        QCOMPARE(history.data(history.index(1), History::UrlRole).toString(), QStringLiteral("https://u.example/a"));
    }
    History history(root);
    history.load();
    QCOMPARE(history.total(), 3);
    QCOMPARE(history.entry(shotId).app, QStringLiteral("Browser"));
    QCOMPARE(history.entry(shotId).uploads.size(), 1);
    QCOMPARE(history.entry(shotId).uploads.first().deleteUrl, QStringLiteral("https://u.example/del"));
    QCOMPARE(history.entry(shotId).size, QSize(800, 500));
    QVERIFY(history.entry(shotId).bytes > 0);

    history.setQuery(QStringLiteral("invoice"));
    QCOMPARE(history.count(), 1);
    QCOMPARE(history.idAt(0), textId);
    history.setQuery(QStringLiteral("release browser"));
    QCOMPARE(history.count(), 1);
    history.setQuery(QStringLiteral("u.example"));
    QCOMPARE(history.count(), 1);
    history.setQuery(QString());
    history.setFilter(QStringLiteral("image"));
    QCOMPARE(history.count(), 2);
    history.setFilter(QStringLiteral("uploaded"));
    QCOMPARE(history.count(), 1);
    history.setFilter(QStringLiteral("all"));

    QCOMPARE(history.prune(30, 0, false), 1);
    QCOMPARE(history.total(), 2);
    QVERIFY(QFile::exists(old));

    const qint64 one = history.entry(shotId).bytes;
    QCOMPARE(history.prune(0, one, false), 1);
    QCOMPARE(history.total(), 1);
    QCOMPARE(history.idAt(0), textId);

    QVERIFY(history.remove(textId, false));
    QCOMPARE(history.total(), 0);
    QVERIFY(!QFile::exists(history.thumbPath(textId)));
}

void CaptureCoreTest::historyDropsMissingAndTemporary()
{
    QTemporaryDir dir;
    const QString root = dir.filePath(QStringLiteral("capture"));
    QImage image(40, 30, QImage::Format_ARGB32);
    image.fill(Qt::transparent);
    QString keepId;
    QString gone;
    QString temporaryPath;
    {
        History history(root);
        const QString a = dir.filePath(QStringLiteral("a.png"));
        image.save(a);
        temporaryPath = history.filesDir() + QStringLiteral("/clip.png");
        image.save(temporaryPath);
        HistoryEntry entry;
        entry.kind = QStringLiteral("image");
        entry.path = a;
        gone = history.add(entry);
        HistoryEntry temp;
        temp.kind = QStringLiteral("image");
        temp.path = temporaryPath;
        temp.temporary = true;
        keepId = history.add(temp);
        history.waitForThumbnails();
        QFile::remove(a);
    }
    History history(root);
    history.load();
    QCOMPARE(history.total(), 1);
    QVERIFY(!history.contains(gone));
    QVERIFY(history.remove(keepId, false));
    QVERIFY(!QFile::exists(temporaryPath));
}

void CaptureCoreTest::destinationsKeepSecretsOutOfConfig()
{
    QTemporaryDir dir;
    const QString path = dir.filePath(QStringLiteral("destinations.json"));
    Keyring keyring;
    QVERIFY(keyring.memoryOnly());
    Destinations destinations(path, &keyring);
    destinations.load();
    const QString s3 = destinations.store({
        {QStringLiteral("type"), QStringLiteral("s3")},
        {QStringLiteral("name"), QStringLiteral("Bucket")},
        {QStringLiteral("endpoint"), QStringLiteral("http://minio:9000")},
        {QStringLiteral("bucket"), QStringLiteral("shots")},
        {QStringLiteral("accessKey"), QStringLiteral("AKIA-SECRET-ACCESS")},
        {QStringLiteral("secretKey"), QStringLiteral("VERY-SECRET-KEY")},
    });
    QVERIFY(!s3.isEmpty());
    const QVariantMap imported = destinations.importSxcu(QStringLiteral(R"({"Name":"Paste","DestinationType":"TextUploader","RequestURL":"https://p.example/","Headers":{"Authorization":"Bearer HIDDEN-TOKEN"},"Body":"Binary"})"));
    QVERIFY2(!imported.contains(QStringLiteral("error")), qPrintable(imported.value(QStringLiteral("error")).toString()));
    QFile file(path);
    QVERIFY(file.open(QIODevice::ReadOnly));
    const QByteArray stored = file.readAll();
    QVERIFY(!stored.contains("SECRET"));
    QVERIFY(!stored.contains("HIDDEN-TOKEN"));
    QVERIFY(stored.contains("shots"));
    QCOMPARE(destinations.defaultFor(QStringLiteral("image")), s3);
    QCOMPARE(destinations.defaultFor(QStringLiteral("text")), s3);
    destinations.setDefault(QStringLiteral("text"), imported.value(QStringLiteral("id")).toString());
    QCOMPARE(destinations.defaultFor(QStringLiteral("text")), imported.value(QStringLiteral("id")).toString());
    QCOMPARE(destinations.accepting(QStringLiteral("text")).size(), 2);
    QCOMPARE(destinations.accepting(QStringLiteral("url")).size(), 0);

    QVariantMap resolved;
    destinations.resolve(s3, [&resolved](const QVariantMap &d, const QString &) {
        resolved = d;
    });
    QCOMPARE(resolved.value(QStringLiteral("secretKey")).toString(), QStringLiteral("VERY-SECRET-KEY"));
    destinations.store({{QStringLiteral("id"), s3}, {QStringLiteral("type"), QStringLiteral("s3")}, {QStringLiteral("name"), QStringLiteral("Renamed")}, {QStringLiteral("secretKey"), QString()}});
    destinations.resolve(s3, [&resolved](const QVariantMap &d, const QString &) {
        resolved = d;
    });
    QCOMPARE(resolved.value(QStringLiteral("name")).toString(), QStringLiteral("Renamed"));
    QCOMPARE(resolved.value(QStringLiteral("secretKey")).toString(), QStringLiteral("VERY-SECRET-KEY"));

    Destinations reloaded(path, &keyring);
    reloaded.load();
    QCOMPARE(reloaded.list().size(), 2);
    QCOMPARE(reloaded.defaultFor(QStringLiteral("text")), imported.value(QStringLiteral("id")).toString());
    reloaded.remove(s3);
    QCOMPARE(reloaded.list().size(), 1);
    QCOMPARE(reloaded.defaultFor(QStringLiteral("image")), QString());
}

void CaptureCoreTest::transferUrls()
{
    QVariantMap s3{{QStringLiteral("type"), QStringLiteral("s3")}, {QStringLiteral("endpoint"), QStringLiteral("http://minio:9000")}, {QStringLiteral("bucket"), QStringLiteral("shots")}};
    QCOMPARE(Transfer::s3Url(s3, QStringLiteral("2026/a b.png"), true), QStringLiteral("http://minio:9000/shots/2026/a%20b.png"));
    s3.insert(QStringLiteral("pathStyle"), false);
    s3.insert(QStringLiteral("endpoint"), QStringLiteral("s3.us-east-1.amazonaws.com"));
    QCOMPARE(Transfer::s3Url(s3, QStringLiteral("a.png"), true), QStringLiteral("https://shots.s3.us-east-1.amazonaws.com/a.png"));
    s3.insert(QStringLiteral("publicUrl"), QStringLiteral("https://cdn.example.com/"));
    QCOMPARE(Transfer::s3Url(s3, QStringLiteral("x/a b.png"), true), QStringLiteral("https://cdn.example.com/x/a%20b.png"));
    const QVariantMap sftp{{QStringLiteral("type"), QStringLiteral("sftp")}, {QStringLiteral("host"), QStringLiteral("h.example")}, {QStringLiteral("port"), 2222}, {QStringLiteral("folder"), QStringLiteral("shots/new")}};
    QCOMPARE(Transfer::curlUrl(sftp, QStringLiteral("a b.png")), QStringLiteral("sftp://h.example:2222/~/shots/new/a%20b.png"));
    const QVariantMap ftp{{QStringLiteral("type"), QStringLiteral("ftp")}, {QStringLiteral("host"), QStringLiteral("ftp://f.example/")}, {QStringLiteral("security"), QStringLiteral("implicit")}, {QStringLiteral("folder"), QStringLiteral("/pub")}};
    QCOMPARE(Transfer::curlUrl(ftp, QStringLiteral("a.png")), QStringLiteral("ftps://f.example/pub/a.png"));
}

void CaptureCoreTest::uploadsCustomWithRetry()
{
    MiniServer server;
    server.replies = {{503, "busy"}, {200, R"({"data":{"link":"https://cdn.example/abc.png","del":"k1"}})"}};
    QTemporaryDir dir;
    Keyring keyring;
    Destinations destinations(dir.filePath(QStringLiteral("d.json")), &keyring);
    const QString definition = QStringLiteral(R"({"Version":"14.0.0","Name":"Local","DestinationType":"ImageUploader","RequestURL":"%1/upload","Headers":{"X-Key":"k"},"Body":"MultipartFormData","FileFormName":"file","URL":"{json:data.link}","DeletionURL":"%1/delete/{json:data.del}"})").arg(server.base());
    const QString id = destinations.store({{QStringLiteral("type"), QStringLiteral("custom")}, {QStringLiteral("definition"), definition}});
    Uploads uploads(&destinations);
    uploads.setRetryDelay(10);
    QSignalSpy done(&uploads, &Uploads::succeeded);
    QSignalSpy retried(&uploads, &Uploads::retrying);
    UploadInput input;
    input.data = "IMAGEBYTES";
    input.fileName = QStringLiteral("a.png");
    const int job = uploads.enqueue(id, input, QStringLiteral("image"));
    QVERIFY(done.wait(10000));
    QCOMPARE(retried.count(), 1);
    QCOMPARE(done.first().at(0).toInt(), job);
    QCOMPARE(done.first().at(1).toString(), QStringLiteral("https://cdn.example/abc.png"));
    QCOMPARE(done.first().at(2).toString(), server.base() + QStringLiteral("/delete/k1"));
    QCOMPARE(server.seen.size(), 2);
    QCOMPARE(server.seen.last().header("X-Key"), QByteArray("k"));
    QVERIFY(server.seen.last().body.contains("filename=\"a.png\""));
    QVERIFY(server.seen.last().body.contains("IMAGEBYTES"));
    QCOMPARE(uploads.job(job).attempts, 2);
}

void CaptureCoreTest::uploadsReportErrors()
{
    MiniServer server;
    server.replies = {{400, R"({"error":{"message":"File type not allowed"}})"}};
    QTemporaryDir dir;
    Keyring keyring;
    Destinations destinations(dir.filePath(QStringLiteral("d.json")), &keyring);
    const QString definition = QStringLiteral(R"({"Version":"14.0.0","RequestURL":"%1/upload","FileFormName":"file","URL":"{json:link}","ErrorMessage":"{json:error.message}"})").arg(server.base());
    const QString id = destinations.store({{QStringLiteral("type"), QStringLiteral("custom")}, {QStringLiteral("definition"), definition}});
    Uploads uploads(&destinations);
    QSignalSpy failed(&uploads, &Uploads::failed);
    UploadInput input;
    input.data = "x";
    input.fileName = QStringLiteral("a.exe");
    uploads.enqueue(id, input, QStringLiteral("file"));
    QVERIFY(failed.wait(10000));
    QCOMPARE(failed.first().at(1).toString(), QStringLiteral("HTTP 400: File type not allowed"));
    QCOMPARE(server.seen.size(), 1);
}

void CaptureCoreTest::uploadsImgurAndText()
{
    MiniServer server;
    server.replies = {{200, R"({"data":{"link":"https://i.imgur.example/x.png","deletehash":"DH"},"success":true})"}, {201, "https://paste.example/q1\n", "text/plain"}};
    QTemporaryDir dir;
    Keyring keyring;
    Destinations destinations(dir.filePath(QStringLiteral("d.json")), &keyring);
    const QString imgur = destinations.store({{QStringLiteral("type"), QStringLiteral("imgur")}, {QStringLiteral("clientId"), QStringLiteral("CID")}, {QStringLiteral("endpoint"), server.base() + QStringLiteral("/3/image")}});
    const QString paste = destinations.store({{QStringLiteral("type"), QStringLiteral("custom")}, {QStringLiteral("definition"), QStringLiteral(R"({"Version":"14.0.0","DestinationType":"TextUploader","RequestURL":"%1/","Body":"Binary"})").arg(server.base())}});
    Uploads uploads(&destinations);
    QSignalSpy done(&uploads, &Uploads::succeeded);
    UploadInput image;
    image.data = "PNG";
    image.fileName = QStringLiteral("x.png");
    uploads.enqueue(imgur, image, QStringLiteral("image"));
    QVERIFY(done.wait(10000));
    QCOMPARE(done.first().at(1).toString(), QStringLiteral("https://i.imgur.example/x.png"));
    QCOMPARE(done.first().at(2).toString(), QStringLiteral("https://imgur.com/delete/DH"));
    QCOMPARE(server.seen.first().header("Authorization"), QByteArray("Client-ID CID"));
    QVERIFY(server.seen.first().body.contains("name=\"image\"; filename=\"x.png\""));
    UploadInput text;
    text.text = QStringLiteral("hello text");
    uploads.enqueue(paste, text, QStringLiteral("text"));
    QVERIFY(done.wait(10000));
    QCOMPARE(done.last().at(1).toString(), QStringLiteral("https://paste.example/q1"));
    QCOMPARE(server.seen.last().body, QByteArray("hello text"));
    QVERIFY(server.seen.last().header("Content-Type").startsWith("text/plain"));
}

QTEST_GUILESS_MAIN(CaptureCoreTest)
