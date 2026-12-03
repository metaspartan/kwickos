#include "sigv4.h"

#include <QCryptographicHash>
#include <QMessageAuthenticationCode>
#include <QTimeZone>

#include <algorithm>

namespace SigV4
{
namespace
{
QByteArray hmac(const QByteArray &key, const QByteArray &message)
{
    return QMessageAuthenticationCode::hash(message, key, QCryptographicHash::Sha256);
}

QByteArray trimValue(const QByteArray &value)
{
    QByteArray out;
    out.reserve(value.size());
    bool space = false;
    for (const char c : value.trimmed()) {
        if (c == ' ' || c == '\t') {
            if (!space) {
                out.append(' ');
            }
            space = true;
        } else {
            out.append(c);
            space = false;
        }
    }
    return out;
}
}

QByteArray uriEncode(const QByteArray &bytes, bool keepSlash)
{
    static const char hex[] = "0123456789ABCDEF";
    QByteArray out;
    out.reserve(bytes.size() * 3);
    for (const char ch : bytes) {
        const auto c = static_cast<unsigned char>(ch);
        if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '-' || c == '_' || c == '.' || c == '~' || (keepSlash && c == '/')) {
            out.append(char(c));
        } else {
            out.append('%');
            out.append(hex[c >> 4]);
            out.append(hex[c & 15]);
        }
    }
    return out;
}

QByteArray encodePath(const QString &path)
{
    QByteArray raw = path.toUtf8();
    if (!raw.startsWith('/')) {
        raw.prepend('/');
    }
    return uriEncode(raw, true);
}

QByteArray hashHex(const QByteArray &bytes)
{
    return QCryptographicHash::hash(bytes, QCryptographicHash::Sha256).toHex();
}

QByteArray amzDate(const QDateTime &time)
{
    return time.toTimeZone(QTimeZone::UTC).toString(QStringLiteral("yyyyMMdd'T'HHmmss'Z'")).toLatin1();
}

QByteArray canonicalQuery(const QList<QPair<QByteArray, QByteArray>> &query)
{
    QList<QPair<QByteArray, QByteArray>> encoded;
    encoded.reserve(query.size());
    for (const auto &pair : query) {
        encoded.append({uriEncode(pair.first, false), uriEncode(pair.second, false)});
    }
    std::sort(encoded.begin(), encoded.end());
    QByteArrayList parts;
    for (const auto &pair : std::as_const(encoded)) {
        parts.append(pair.first + '=' + pair.second);
    }
    return parts.join('&');
}

Signed sign(const Request &request, const Credentials &credentials, const QByteArray &region, const QByteArray &service, const QDateTime &time)
{
    Signed out;
    const QByteArray stamp = amzDate(time);
    const QByteArray day = stamp.left(8);

    QList<QPair<QByteArray, QByteArray>> headers;
    for (const auto &header : request.headers) {
        const QByteArray name = header.first.toLower().trimmed();
        const QByteArray value = trimValue(header.second);
        auto existing = std::find_if(headers.begin(), headers.end(), [&name](const auto &pair) {
            return pair.first == name;
        });
        if (existing != headers.end()) {
            existing->second += ',' + value;
        } else {
            headers.append({name, value});
        }
    }
    std::sort(headers.begin(), headers.end(), [](const auto &a, const auto &b) {
        return a.first < b.first;
    });
    QByteArray canonicalHeaders;
    QByteArrayList names;
    for (const auto &header : std::as_const(headers)) {
        canonicalHeaders += header.first + ':' + header.second + '\n';
        names.append(header.first);
    }
    out.signedHeaders = names.join(';');
    const QByteArray payload = request.payloadHash.isEmpty() ? hashHex(QByteArray()) : request.payloadHash;
    out.canonicalRequest = request.method + '\n' + (request.path.isEmpty() ? QByteArray("/") : request.path) + '\n' + canonicalQuery(request.query) + '\n' + canonicalHeaders + '\n' + out.signedHeaders + '\n' + payload;
    const QByteArray scope = day + '/' + region + '/' + service + "/aws4_request";
    out.stringToSign = "AWS4-HMAC-SHA256\n" + stamp + '\n' + scope + '\n' + hashHex(out.canonicalRequest);
    QByteArray key = hmac("AWS4" + credentials.secretKey, day);
    key = hmac(key, region);
    key = hmac(key, service);
    key = hmac(key, "aws4_request");
    out.signature = hmac(key, out.stringToSign).toHex();
    out.authorization = "AWS4-HMAC-SHA256 Credential=" + credentials.accessKey + '/' + scope + ", SignedHeaders=" + out.signedHeaders + ", Signature=" + out.signature;
    return out;
}
}
