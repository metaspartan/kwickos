#include "sxcu.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QRandomGenerator>
#include <QRegularExpression>
#include <QUrlQuery>
#include <QVersionNumber>
#include <QXmlStreamReader>

namespace
{
Pairs readPairs(const QJsonValue &value)
{
    Pairs out;
    const QJsonObject object = value.toObject();
    for (auto it = object.begin(); it != object.end(); ++it) {
        const QJsonValue v = it.value();
        out.append({it.key(), v.isString() ? v.toString() : v.isDouble() ? QString::number(v.toDouble(), 'g', 15) : v.isBool() ? (v.toBool() ? QStringLiteral("true") : QStringLiteral("false")) : QString::fromUtf8(QJsonDocument(v.toObject()).toJson(QJsonDocument::Compact))});
    }
    return out;
}

QJsonObject writePairs(const Pairs &pairs)
{
    QJsonObject object;
    for (const auto &pair : pairs) {
        object.insert(pair.first, pair.second);
    }
    return object;
}

QString jsonEscape(const QString &value)
{
    QString out;
    for (const QChar c : value) {
        switch (c.unicode()) {
        case '"':
            out += QStringLiteral("\\\"");
            break;
        case '\\':
            out += QStringLiteral("\\\\");
            break;
        case '\n':
            out += QStringLiteral("\\n");
            break;
        case '\r':
            out += QStringLiteral("\\r");
            break;
        case '\t':
            out += QStringLiteral("\\t");
            break;
        case '\b':
            out += QStringLiteral("\\b");
            break;
        case '\f':
            out += QStringLiteral("\\f");
            break;
        default:
            if (c.unicode() < 0x20) {
                out += QStringLiteral("\\u%1").arg(c.unicode(), 4, 16, QLatin1Char('0'));
            } else {
                out += c;
            }
        }
    }
    return out;
}

QString xmlEscape(const QString &value)
{
    QString out = value;
    out.replace(QLatin1Char('&'), QStringLiteral("&amp;"));
    out.replace(QLatin1Char('<'), QStringLiteral("&lt;"));
    out.replace(QLatin1Char('>'), QStringLiteral("&gt;"));
    out.replace(QLatin1Char('"'), QStringLiteral("&quot;"));
    out.replace(QLatin1Char('\''), QStringLiteral("&apos;"));
    return out;
}

bool special(QChar c)
{
    return c == QLatin1Char('{') || c == QLatin1Char('}') || c == QLatin1Char('|') || c == QLatin1Char('\\');
}

int closing(const QString &text, int open)
{
    int depth = 0;
    for (int i = open; i < text.size(); ++i) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('\\') && i + 1 < text.size() && special(text.at(i + 1))) {
            ++i;
        } else if (c == QLatin1Char('{')) {
            ++depth;
        } else if (c == QLatin1Char('}')) {
            if (--depth == 0) {
                return i;
            }
        }
    }
    return -1;
}

QStringList splitArgs(const QString &text)
{
    QStringList out;
    QString current;
    int depth = 0;
    for (int i = 0; i < text.size(); ++i) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('\\') && i + 1 < text.size() && special(text.at(i + 1))) {
            current += c;
            current += text.at(++i);
            continue;
        }
        if (c == QLatin1Char('{')) {
            ++depth;
        } else if (c == QLatin1Char('}')) {
            --depth;
        } else if (c == QLatin1Char('|') && depth == 0) {
            out.append(current);
            current.clear();
            continue;
        }
        current += c;
    }
    out.append(current);
    return out;
}

QString unescape(const QString &text)
{
    QString out;
    for (int i = 0; i < text.size(); ++i) {
        if (text.at(i) == QLatin1Char('\\') && i + 1 < text.size() && special(text.at(i + 1))) {
            out += text.at(++i);
        } else {
            out += text.at(i);
        }
    }
    return out;
}

QString headerValue(const RawPairs &headers, const QString &name)
{
    for (const auto &pair : headers) {
        if (QString::fromLatin1(pair.first).compare(name, Qt::CaseInsensitive) == 0) {
            return QString::fromUtf8(pair.second);
        }
    }
    return {};
}

QString valueText(const QJsonValue &value)
{
    if (value.isString()) {
        return value.toString();
    }
    if (value.isDouble()) {
        const double d = value.toDouble();
        if (d == double(qint64(d))) {
            return QString::number(qint64(d));
        }
        return QString::number(d, 'g', 15);
    }
    if (value.isBool()) {
        return value.toBool() ? QStringLiteral("true") : QStringLiteral("false");
    }
    if (value.isObject()) {
        return QString::fromUtf8(QJsonDocument(value.toObject()).toJson(QJsonDocument::Compact));
    }
    if (value.isArray()) {
        return QString::fromUtf8(QJsonDocument(value.toArray()).toJson(QJsonDocument::Compact));
    }
    return {};
}

QString regexValue(const QString &source, const QString &pattern, const QString &group)
{
    const QRegularExpression expression(pattern);
    if (!expression.isValid()) {
        return {};
    }
    const QRegularExpressionMatch match = expression.match(source);
    if (!match.hasMatch()) {
        return {};
    }
    if (group.isEmpty()) {
        return match.captured(0);
    }
    bool numeric = false;
    const int index = group.toInt(&numeric);
    return numeric ? match.captured(index) : match.captured(group);
}
}

CustomUploader CustomUploader::fromJson(const QByteArray &json, QString *error)
{
    CustomUploader uploader;
    QJsonParseError parseError;
    const QJsonDocument document = QJsonDocument::fromJson(json.startsWith("\xEF\xBB\xBF") ? json.mid(3) : json, &parseError);
    if (!document.isObject()) {
        if (error) {
            *error = parseError.error != QJsonParseError::NoError ? QStringLiteral("This file is not valid JSON: %1").arg(parseError.errorString()) : QStringLiteral("This file does not describe an uploader.");
        }
        return uploader;
    }
    const QJsonObject o = document.object();
    const QString version = o.value(QStringLiteral("Version")).toString();
    const bool legacy = version.isEmpty() || QVersionNumber::fromString(version) < QVersionNumber(13);
    auto text = [&o, legacy](const char *key) {
        const QString value = o.value(QLatin1String(key)).toString();
        return legacy ? Sxcu::modernize(value) : value;
    };
    auto pairs = [&o, legacy](const char *key) {
        Pairs list = readPairs(o.value(QLatin1String(key)));
        if (legacy) {
            for (auto &pair : list) {
                pair.second = Sxcu::modernize(pair.second);
            }
        }
        return list;
    };
    uploader.name = o.value(QStringLiteral("Name")).toString();
    const QString types = o.value(QStringLiteral("DestinationType")).toString();
    for (const QString &type : types.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
        const QString trimmed = type.trimmed();
        if (!trimmed.isEmpty() && trimmed != QLatin1String("None")) {
            uploader.destinations.append(trimmed);
        }
    }
    QString method = o.value(QStringLiteral("RequestMethod")).toString();
    if (method.isEmpty()) {
        method = o.value(QStringLiteral("RequestType")).toString();
    }
    uploader.method = method.isEmpty() ? QStringLiteral("POST") : method.toUpper();
    uploader.requestUrl = text("RequestURL");
    uploader.parameters = pairs("Parameters");
    uploader.headers = pairs("Headers");
    uploader.arguments = pairs("Arguments");
    const QString body = o.value(QStringLiteral("Body")).toString();
    uploader.fileFormName = o.value(QStringLiteral("FileFormName")).toString();
    if (body.isEmpty()) {
        uploader.body = uploader.fileFormName.isEmpty() && uploader.arguments.isEmpty() ? QStringLiteral("None") : QStringLiteral("MultipartFormData");
    } else {
        uploader.body = body;
    }
    uploader.data = text("Data");
    uploader.url = text("URL");
    uploader.thumbnailUrl = text("ThumbnailURL");
    uploader.deletionUrl = text("DeletionURL");
    uploader.errorMessage = text("ErrorMessage");
    for (const QJsonValue &value : o.value(QStringLiteral("RegexList")).toArray()) {
        uploader.regexList.append(value.toString());
    }
    if (uploader.requestUrl.trimmed().isEmpty()) {
        if (error) {
            *error = QStringLiteral("The uploader has no request URL.");
        }
        return uploader;
    }
    if (uploader.name.isEmpty()) {
        uploader.name = uploader.host();
    }
    if (error) {
        error->clear();
    }
    return uploader;
}

QJsonObject CustomUploader::toJson() const
{
    QJsonObject o;
    o.insert(QStringLiteral("Version"), QStringLiteral("16.0.0"));
    o.insert(QStringLiteral("Name"), name);
    o.insert(QStringLiteral("DestinationType"), destinations.isEmpty() ? QStringLiteral("None") : destinations.join(QStringLiteral(", ")));
    o.insert(QStringLiteral("RequestMethod"), method);
    o.insert(QStringLiteral("RequestURL"), requestUrl);
    if (!parameters.isEmpty()) {
        o.insert(QStringLiteral("Parameters"), writePairs(parameters));
    }
    if (!headers.isEmpty()) {
        o.insert(QStringLiteral("Headers"), writePairs(headers));
    }
    o.insert(QStringLiteral("Body"), body);
    if (!arguments.isEmpty()) {
        o.insert(QStringLiteral("Arguments"), writePairs(arguments));
    }
    if (!fileFormName.isEmpty()) {
        o.insert(QStringLiteral("FileFormName"), fileFormName);
    }
    if (!data.isEmpty()) {
        o.insert(QStringLiteral("Data"), data);
    }
    if (!regexList.isEmpty()) {
        o.insert(QStringLiteral("RegexList"), QJsonArray::fromStringList(regexList));
    }
    if (!url.isEmpty()) {
        o.insert(QStringLiteral("URL"), url);
    }
    if (!thumbnailUrl.isEmpty()) {
        o.insert(QStringLiteral("ThumbnailURL"), thumbnailUrl);
    }
    if (!deletionUrl.isEmpty()) {
        o.insert(QStringLiteral("DeletionURL"), deletionUrl);
    }
    if (!errorMessage.isEmpty()) {
        o.insert(QStringLiteral("ErrorMessage"), errorMessage);
    }
    return o;
}

bool CustomUploader::accepts(const QString &kind) const
{
    if (destinations.isEmpty()) {
        return kind == QLatin1String("image") || kind == QLatin1String("file");
    }
    if (kind == QLatin1String("image")) {
        return destinations.contains(QLatin1String("ImageUploader")) || destinations.contains(QLatin1String("FileUploader"));
    }
    if (kind == QLatin1String("file") || kind == QLatin1String("video")) {
        return destinations.contains(QLatin1String("FileUploader"));
    }
    if (kind == QLatin1String("text")) {
        return destinations.contains(QLatin1String("TextUploader"));
    }
    if (kind == QLatin1String("url")) {
        return destinations.contains(QLatin1String("URLShortener"));
    }
    return false;
}

QString CustomUploader::host() const
{
    QString raw = requestUrl;
    const int brace = raw.indexOf(QLatin1Char('{'));
    if (brace >= 0) {
        raw = raw.left(brace);
    }
    QUrl parsed = QUrl::fromUserInput(raw);
    return parsed.host().isEmpty() ? QStringLiteral("Custom Uploader") : parsed.host();
}

namespace Sxcu
{
QString modernize(const QString &text)
{
    if (!text.contains(QLatin1Char('$'))) {
        return text;
    }
    static const QRegularExpression legacy(QStringLiteral("\\$(json|xml|regex|response|responseurl|header|input|filename|random|base64|select|prompt|outputurl|uploadtype):?([^$]*)\\$"));
    QString out;
    int last = 0;
    for (auto it = legacy.globalMatch(text); it.hasNext();) {
        const QRegularExpressionMatch match = it.next();
        out += text.mid(last, match.capturedStart() - last);
        last = match.capturedEnd();
        const QString name = match.captured(1);
        QString arg = match.captured(2);
        arg.replace(QLatin1Char('\\'), QStringLiteral("\\\\")).replace(QLatin1Char('{'), QStringLiteral("\\{")).replace(QLatin1Char('}'), QStringLiteral("\\}"));
        if (name == QLatin1String("regex")) {
            arg.replace(QLatin1Char(','), QLatin1Char('|'));
        }
        out += arg.isEmpty() ? QStringLiteral("{%1}").arg(name) : QStringLiteral("{%1:%2}").arg(name, arg);
    }
    out += text.mid(last);
    return out;
}

QString jsonPath(const QByteArray &json, const QString &path)
{
    const QJsonDocument document = QJsonDocument::fromJson(json);
    if (document.isNull()) {
        return {};
    }
    QJsonValue current = document.isArray() ? QJsonValue(document.array()) : QJsonValue(document.object());
    QString p = path.trimmed();
    if (p.startsWith(QLatin1Char('$'))) {
        p = p.mid(1);
    }
    static const QRegularExpression step(QStringLiteral("\\[\\s*(\\d+)\\s*\\]|\\[\\s*['\"]([^'\"]*)['\"]\\s*\\]|\\.?([^.\\[\\]]+)"));
    int position = 0;
    while (position < p.size()) {
        const QRegularExpressionMatch match = step.match(p, position, QRegularExpression::NormalMatch, QRegularExpression::AnchorAtOffsetMatchOption);
        if (!match.hasMatch() || match.capturedLength() == 0) {
            return {};
        }
        position = match.capturedEnd();
        if (!match.captured(1).isEmpty()) {
            const QJsonArray array = current.toArray();
            const int index = match.captured(1).toInt();
            if (!current.isArray() || index >= array.size()) {
                return {};
            }
            current = array.at(index);
        } else {
            const QString key = !match.captured(2).isNull() && match.capturedStart(2) >= 0 ? match.captured(2) : match.captured(3);
            if (!current.isObject()) {
                return {};
            }
            current = current.toObject().value(key);
            if (current.isUndefined()) {
                return {};
            }
        }
    }
    return valueText(current);
}

QString xmlPath(const QByteArray &xml, const QString &path)
{
    const bool anywhere = path.startsWith(QLatin1String("//"));
    QStringList wanted = path.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    if (wanted.isEmpty()) {
        return {};
    }
    QXmlStreamReader reader(xml);
    QStringList stack;
    QString text;
    bool capturing = false;
    int depth = 0;
    while (!reader.atEnd()) {
        reader.readNext();
        if (reader.isStartElement()) {
            stack.append(reader.name().toString());
            if (!capturing) {
                const bool hit = anywhere ? stack.size() >= wanted.size() && stack.mid(stack.size() - wanted.size()) == wanted : stack == wanted;
                if (hit) {
                    capturing = true;
                    depth = stack.size();
                }
            }
        } else if (reader.isEndElement()) {
            if (capturing && stack.size() == depth) {
                return text.trimmed();
            }
            stack.removeLast();
        } else if (capturing && reader.isCharacters()) {
            text += reader.text();
        }
    }
    return capturing ? text.trimmed() : QString();
}

QString evaluate(const QString &text, const UploadInput &input, const HttpResponse *response, const QStringList &regexList, int escape)
{
    QString out;
    for (int i = 0; i < text.size(); ++i) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('\\') && i + 1 < text.size() && special(text.at(i + 1))) {
            out += text.at(++i);
            continue;
        }
        if (c != QLatin1Char('{')) {
            out += c;
            continue;
        }
        const int end = closing(text, i);
        if (end < 0) {
            out += c;
            continue;
        }
        const QString inner = text.mid(i + 1, end - i - 1);
        const int start = i;
        i = end;
        int colon = -1;
        for (int k = 0; k < inner.size(); ++k) {
            if (inner.at(k) == QLatin1Char(':')) {
                colon = k;
                break;
            }
            if (!inner.at(k).isLetterOrNumber()) {
                break;
            }
        }
        const QString name = (colon >= 0 ? inner.left(colon) : inner).toLower();
        const QString rawArg = colon >= 0 ? inner.mid(colon + 1) : QString();
        const QStringList rawArgs = splitArgs(rawArg);
        auto arg = [&](int index) {
            const QString piece = rawArgs.value(index);
            if (name == QLatin1String("regex")) {
                return unescape(piece);
            }
            return evaluate(piece, input, response, regexList, 0);
        };
        QString value;
        const QString body = response ? QString::fromUtf8(response->body) : QString();
        if (name == QLatin1String("input")) {
            value = input.text;
        } else if (name == QLatin1String("filename")) {
            value = input.fileName;
        } else if (name == QLatin1String("random")) {
            value = rawArgs.isEmpty() || rawArg.isEmpty() ? QString() : arg(int(QRandomGenerator::global()->bounded(rawArgs.size())));
        } else if (name == QLatin1String("select") || name == QLatin1String("prompt") || name == QLatin1String("inputbox")) {
            value = arg(name == QLatin1String("select") ? 0 : 1);
        } else if (name == QLatin1String("base64")) {
            value = QString::fromLatin1(arg(0).toUtf8().toBase64());
        } else if (name == QLatin1String("response")) {
            value = body;
        } else if (name == QLatin1String("responseurl")) {
            value = response ? response->url.toString() : QString();
        } else if (name == QLatin1String("header")) {
            value = response ? headerValue(response->headers, arg(0)) : QString();
        } else if (name == QLatin1String("json")) {
            if (rawArgs.size() > 1) {
                value = jsonPath(arg(0).toUtf8(), arg(1));
            } else if (response) {
                value = jsonPath(response->body, arg(0));
            }
        } else if (name == QLatin1String("xml")) {
            if (rawArgs.size() > 1) {
                value = xmlPath(arg(0).toUtf8(), arg(1));
            } else if (response) {
                value = xmlPath(response->body, arg(0));
            }
        } else if (name == QLatin1String("regex")) {
            const QString first = arg(0);
            bool numeric = false;
            const int index = first.toInt(&numeric);
            const QString pattern = numeric && index >= 1 && index <= regexList.size() ? regexList.at(index - 1) : first;
            value = regexValue(body, pattern, rawArgs.size() > 1 ? arg(1) : QString());
        } else {
            out += c;
            i = start;
            continue;
        }
        if (escape == 1) {
            value = jsonEscape(value);
        } else if (escape == 2) {
            value = xmlEscape(value);
        }
        out += value;
    }
    return out;
}

BuiltRequest build(const CustomUploader &uploader, const UploadInput &input, const QByteArray &boundary)
{
    BuiltRequest request;
    request.method = uploader.method.toUpper().toLatin1();
    if (request.method.isEmpty()) {
        request.method = "POST";
    }
    QString address = evaluate(uploader.requestUrl, input, nullptr, uploader.regexList).trimmed();
    if (!address.contains(QLatin1String("://"))) {
        address.prepend(QStringLiteral("https://"));
    }
    QUrl url(address);
    if (!uploader.parameters.isEmpty()) {
        QUrlQuery query(url);
        for (const auto &pair : uploader.parameters) {
            query.addQueryItem(QString::fromLatin1(QUrl::toPercentEncoding(pair.first)), QString::fromLatin1(QUrl::toPercentEncoding(evaluate(pair.second, input, nullptr, uploader.regexList))));
        }
        url.setQuery(query);
    }
    request.url = url;
    bool hasType = false;
    for (const auto &pair : uploader.headers) {
        const QByteArray name = pair.first.toLatin1();
        hasType = hasType || name.compare("content-type", Qt::CaseInsensitive) == 0;
        request.headers.append({name, evaluate(pair.second, input, nullptr, uploader.regexList).toUtf8()});
    }
    const QString body = uploader.body.toLower();
    QByteArray type;
    if (body == QLatin1String("multipartformdata")) {
        QByteArray payload;
        for (const auto &pair : uploader.arguments) {
            payload += "--" + boundary + "\r\n";
            payload += "Content-Disposition: form-data; name=\"" + pair.first.toUtf8() + "\"\r\n\r\n";
            payload += evaluate(pair.second, input, nullptr, uploader.regexList).toUtf8() + "\r\n";
        }
        if (!uploader.fileFormName.isEmpty()) {
            QByteArray fileName = input.fileName.toUtf8();
            fileName.replace('"', "%22");
            payload += "--" + boundary + "\r\n";
            payload += "Content-Disposition: form-data; name=\"" + uploader.fileFormName.toUtf8() + "\"; filename=\"" + fileName + "\"\r\n";
            payload += "Content-Type: " + (input.mime.isEmpty() ? QByteArray("application/octet-stream") : input.mime.toLatin1()) + "\r\n\r\n";
            payload += input.data + "\r\n";
        }
        payload += "--" + boundary + "--\r\n";
        request.body = payload;
        request.hasBody = true;
        type = "multipart/form-data; boundary=" + boundary;
    } else if (body == QLatin1String("formurlencoded")) {
        QByteArrayList parts;
        for (const auto &pair : uploader.arguments) {
            parts.append(QUrl::toPercentEncoding(pair.first) + '=' + QUrl::toPercentEncoding(evaluate(pair.second, input, nullptr, uploader.regexList)));
        }
        request.body = parts.join('&');
        request.hasBody = true;
        type = "application/x-www-form-urlencoded";
    } else if (body == QLatin1String("json")) {
        request.body = evaluate(uploader.data, input, nullptr, uploader.regexList, 1).toUtf8();
        request.hasBody = true;
        type = "application/json";
    } else if (body == QLatin1String("xml")) {
        request.body = evaluate(uploader.data, input, nullptr, uploader.regexList, 2).toUtf8();
        request.hasBody = true;
        type = "application/xml";
    } else if (body == QLatin1String("binary")) {
        request.body = input.data;
        request.hasBody = true;
        type = input.mime.isEmpty() ? QByteArray("application/octet-stream") : input.mime.toLatin1();
    }
    if (request.hasBody && !hasType && !type.isEmpty()) {
        request.headers.append({"Content-Type", type});
    }
    return request;
}

QString resultUrl(const CustomUploader &uploader, const UploadInput &input, const HttpResponse &response)
{
    if (uploader.url.trimmed().isEmpty()) {
        return QString::fromUtf8(response.body).trimmed();
    }
    return evaluate(uploader.url, input, &response, uploader.regexList).trimmed();
}
}
