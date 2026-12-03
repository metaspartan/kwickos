#pragma once

#include <QByteArray>
#include <QDateTime>
#include <QList>
#include <QPair>
#include <QString>

namespace SigV4
{
struct Request {
    QByteArray method;
    QByteArray path;
    QList<QPair<QByteArray, QByteArray>> query;
    QList<QPair<QByteArray, QByteArray>> headers;
    QByteArray payloadHash;
};

struct Credentials {
    QByteArray accessKey;
    QByteArray secretKey;
    QByteArray sessionToken;
};

struct Signed {
    QByteArray canonicalRequest;
    QByteArray stringToSign;
    QByteArray signature;
    QByteArray authorization;
    QByteArray signedHeaders;
};

QByteArray uriEncode(const QByteArray &bytes, bool keepSlash);
QByteArray encodePath(const QString &path);
QByteArray hashHex(const QByteArray &bytes);
QByteArray amzDate(const QDateTime &time);
QByteArray canonicalQuery(const QList<QPair<QByteArray, QByteArray>> &query);
Signed sign(const Request &request, const Credentials &credentials, const QByteArray &region, const QByteArray &service, const QDateTime &time);
}
