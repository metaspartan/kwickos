#pragma once

#include "sxcu.h"

#include <QObject>
#include <QPointer>
#include <QVariantMap>

#include <atomic>
#include <memory>

class QNetworkAccessManager;
class QNetworkReply;
class QNetworkRequest;

struct TransferResult {
    bool ok = false;
    QString url;
    QString deleteUrl;
    QString thumbnailUrl;
    QString error;
    bool retryable = false;
};

class Transfer : public QObject
{
    Q_OBJECT

public:
    Transfer(QNetworkAccessManager *network, const QVariantMap &destination, const UploadInput &input, QObject *parent = nullptr);
    ~Transfer() override;

    void start();
    void abort();

    static QString remoteFolder(const QVariantMap &destination);
    static QString mimeFor(const QString &fileName);
    static QString s3Url(const QVariantMap &destination, const QString &key, bool forPublic);
    static QString curlUrl(const QVariantMap &destination, const QString &fileName);

Q_SIGNALS:
    void progress(qint64 done, qint64 total);
    void finished(const TransferResult &result);

private:
    void finish(const TransferResult &result);
    void fail(const QString &error, bool retryable);
    void watch(QNetworkReply *reply, std::function<void(QNetworkReply *)> done);
    void startImgur();
    void startS3();
    void startWebDav();
    void startCurl();
    void startCustom();
    void webDavFolders(const QStringList &missing, int index, std::function<void()> next);
    void webDavShare(const QString &relative, const QString &fallback);
    QByteArray basicAuth() const;
    bool loadData();

    QNetworkAccessManager *m_network;
    QVariantMap m_dest;
    UploadInput m_input;
    QPointer<QNetworkReply> m_reply;
    std::shared_ptr<std::atomic_bool> m_abort;
    bool m_done = false;
};

Q_DECLARE_METATYPE(TransferResult)
