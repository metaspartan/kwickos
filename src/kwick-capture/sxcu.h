#pragma once

#include <QByteArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QUrl>

using Pairs = QList<QPair<QString, QString>>;
using RawPairs = QList<QPair<QByteArray, QByteArray>>;

struct CustomUploader {
    QString name;
    QStringList destinations;
    QString method = QStringLiteral("POST");
    QString requestUrl;
    Pairs parameters;
    Pairs headers;
    QString body = QStringLiteral("MultipartFormData");
    Pairs arguments;
    QString fileFormName;
    QString data;
    QString url;
    QString thumbnailUrl;
    QString deletionUrl;
    QString errorMessage;
    QStringList regexList;

    static CustomUploader fromJson(const QByteArray &json, QString *error = nullptr);
    QJsonObject toJson() const;
    bool accepts(const QString &kind) const;
    QString host() const;
};

struct UploadInput {
    QString path;
    QByteArray data;
    QString fileName;
    QString mime;
    QString text;
};

struct BuiltRequest {
    QByteArray method;
    QUrl url;
    RawPairs headers;
    QByteArray body;
    bool hasBody = false;
};

struct HttpResponse {
    int status = 0;
    QByteArray body;
    QUrl url;
    RawPairs headers;
};

namespace Sxcu
{
QString modernize(const QString &text);
BuiltRequest build(const CustomUploader &uploader, const UploadInput &input, const QByteArray &boundary);
QString evaluate(const QString &text, const UploadInput &input, const HttpResponse *response, const QStringList &regexList, int escape = 0);
QString jsonPath(const QByteArray &json, const QString &path);
QString xmlPath(const QByteArray &xml, const QString &path);
QString resultUrl(const CustomUploader &uploader, const UploadInput &input, const HttpResponse &response);
}
