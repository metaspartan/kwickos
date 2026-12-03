#pragma once

#include "sxcu.h"
#include "transfer.h"

#include <QDateTime>
#include <QObject>
#include <QPointer>
#include <QTimer>
#include <QVariantList>

class QNetworkAccessManager;
class Destinations;

class Uploads : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QVariantList jobs READ jobs NOTIFY jobsChanged)
    Q_PROPERTY(int active READ active NOTIFY jobsChanged)

public:
    struct Job {
        int id = 0;
        QString destination;
        QString destinationName;
        QString historyId;
        QString kind;
        QString tag;
        UploadInput input;
        int attempts = 0;
        QString state;
        qreal progress = 0;
        QString error;
        QString url;
        QPointer<Transfer> transfer;
        QDateTime started;
    };

    Uploads(Destinations *destinations, QObject *parent = nullptr);

    int enqueue(const QString &destination, const UploadInput &input, const QString &kind, const QString &historyId = QString(), const QString &tag = QString());
    QVariantList jobs() const;
    int active() const;
    Job job(int id) const;
    void setMaxAttempts(int attempts);
    void setRetryDelay(int milliseconds);
    QNetworkAccessManager *network() const;

    Q_INVOKABLE void cancel(int id);
    Q_INVOKABLE void retry(int id);
    Q_INVOKABLE void clearFinished();

Q_SIGNALS:
    void jobsChanged();
    void progressed(int id, qreal fraction);
    void started(int id);
    void retrying(int id, int attempt, const QString &error);
    void succeeded(int id, const QString &url, const QString &deleteUrl);
    void failed(int id, const QString &error);

private:
    void pump();
    void begin(Job &job);
    Job *find(int id);

    Destinations *m_destinations;
    QNetworkAccessManager *m_network;
    QList<Job> m_jobs;
    int m_next = 1;
    int m_parallel = 2;
    int m_maxAttempts = 3;
    int m_retryDelay = 2000;
};
