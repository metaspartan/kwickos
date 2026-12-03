#include "uploads.h"

#include "destinations.h"

#include <QFileInfo>
#include <QNetworkAccessManager>

Uploads::Uploads(Destinations *destinations, QObject *parent)
    : QObject(parent)
    , m_destinations(destinations)
    , m_network(new QNetworkAccessManager(this))
{
    m_network->setAutoDeleteReplies(false);
    qRegisterMetaType<TransferResult>();
}

QNetworkAccessManager *Uploads::network() const
{
    return m_network;
}

void Uploads::setMaxAttempts(int attempts)
{
    m_maxAttempts = qMax(1, attempts);
}

void Uploads::setRetryDelay(int milliseconds)
{
    m_retryDelay = qMax(0, milliseconds);
}

int Uploads::enqueue(const QString &destination, const UploadInput &input, const QString &kind, const QString &historyId, const QString &tag)
{
    Job job;
    job.id = m_next++;
    job.destination = destination;
    job.destinationName = m_destinations->get(destination).value(QStringLiteral("name")).toString();
    job.historyId = historyId;
    job.kind = kind;
    job.tag = tag;
    job.input = input;
    if (job.input.fileName.isEmpty() && !job.input.path.isEmpty()) {
        job.input.fileName = QFileInfo(job.input.path).fileName();
    }
    if (kind == QLatin1String("text") && job.input.data.isEmpty() && job.input.path.isEmpty()) {
        job.input.data = job.input.text.toUtf8();
        if (job.input.fileName.isEmpty()) {
            job.input.fileName = QStringLiteral("text.txt");
        }
        job.input.mime = QStringLiteral("text/plain; charset=utf-8");
    }
    if (kind == QLatin1String("url") && job.input.fileName.isEmpty()) {
        job.input.fileName = QStringLiteral("link.txt");
    }
    job.state = QStringLiteral("queued");
    m_jobs.append(job);
    Q_EMIT jobsChanged();
    pump();
    return job.id;
}

Uploads::Job *Uploads::find(int id)
{
    for (Job &job : m_jobs) {
        if (job.id == id) {
            return &job;
        }
    }
    return nullptr;
}

Uploads::Job Uploads::job(int id) const
{
    for (const Job &job : m_jobs) {
        if (job.id == id) {
            return job;
        }
    }
    return {};
}

int Uploads::active() const
{
    int count = 0;
    for (const Job &job : m_jobs) {
        if (job.state == QLatin1String("queued") || job.state == QLatin1String("running") || job.state == QLatin1String("waiting") || job.state == QLatin1String("retrying")) {
            ++count;
        }
    }
    return count;
}

QVariantList Uploads::jobs() const
{
    QVariantList out;
    for (const Job &job : m_jobs) {
        out.append(QVariantMap{
            {QStringLiteral("id"), job.id},
            {QStringLiteral("destination"), job.destination},
            {QStringLiteral("destinationName"), job.destinationName},
            {QStringLiteral("historyId"), job.historyId},
            {QStringLiteral("kind"), job.kind},
            {QStringLiteral("name"), job.input.fileName},
            {QStringLiteral("state"), job.state},
            {QStringLiteral("progress"), job.progress},
            {QStringLiteral("error"), job.error},
            {QStringLiteral("url"), job.url},
            {QStringLiteral("attempts"), job.attempts},
        });
    }
    return out;
}

void Uploads::pump()
{
    int running = 0;
    for (const Job &job : std::as_const(m_jobs)) {
        if (job.state == QLatin1String("running") || job.state == QLatin1String("waiting")) {
            ++running;
        }
    }
    for (Job &job : m_jobs) {
        if (running >= m_parallel) {
            break;
        }
        if (job.state == QLatin1String("queued")) {
            ++running;
            begin(job);
        }
    }
}

void Uploads::begin(Job &job)
{
    job.state = QStringLiteral("waiting");
    job.attempts += 1;
    job.started = QDateTime::currentDateTime();
    const int id = job.id;
    Q_EMIT started(id);
    Q_EMIT jobsChanged();
    QPointer<Uploads> self(this);
    m_destinations->resolve(job.destination, [self, id](const QVariantMap &destination, const QString &error) {
        if (!self) {
            return;
        }
        Job *job = self->find(id);
        if (!job || job->state != QLatin1String("waiting")) {
            return;
        }
        if (destination.isEmpty()) {
            job->state = QStringLiteral("failed");
            job->error = error;
            Q_EMIT self->jobsChanged();
            Q_EMIT self->failed(id, error);
            self->pump();
            return;
        }
        job->state = QStringLiteral("running");
        auto *transfer = new Transfer(self->m_network, destination, job->input, self);
        job->transfer = transfer;
        connect(transfer, &Transfer::progress, self, [self, id](qint64 done, qint64 total) {
            Job *job = self->find(id);
            if (!job || total <= 0) {
                return;
            }
            job->progress = qBound(0.0, qreal(done) / qreal(total), 1.0);
            Q_EMIT self->progressed(id, job->progress);
            Q_EMIT self->jobsChanged();
        });
        connect(transfer, &Transfer::finished, self, [self, id, transfer](const TransferResult &result) {
            transfer->deleteLater();
            Job *job = self->find(id);
            if (!job || job->state == QLatin1String("cancelled")) {
                self->pump();
                return;
            }
            if (result.ok) {
                job->state = QStringLiteral("done");
                job->progress = 1;
                job->url = result.url;
                job->error.clear();
                job->input.data.clear();
                Q_EMIT self->jobsChanged();
                Q_EMIT self->succeeded(id, result.url, result.deleteUrl);
            } else if (result.retryable && job->attempts < self->m_maxAttempts) {
                job->state = QStringLiteral("retrying");
                job->error = result.error;
                Q_EMIT self->retrying(id, job->attempts + 1, result.error);
                Q_EMIT self->jobsChanged();
                const int delay = self->m_retryDelay * job->attempts * job->attempts;
                QTimer::singleShot(delay, self, [self, id]() {
                    if (!self) {
                        return;
                    }
                    Job *job = self->find(id);
                    if (job && job->state == QLatin1String("retrying")) {
                        job->state = QStringLiteral("queued");
                        self->pump();
                    }
                });
            } else {
                job->state = QStringLiteral("failed");
                job->error = result.error;
                Q_EMIT self->jobsChanged();
                Q_EMIT self->failed(id, result.error);
            }
            self->pump();
        });
        transfer->start();
    });
}

void Uploads::cancel(int id)
{
    Job *job = find(id);
    if (!job || job->state == QLatin1String("done") || job->state == QLatin1String("failed")) {
        return;
    }
    job->state = QStringLiteral("cancelled");
    if (job->transfer) {
        job->transfer->abort();
    }
    Q_EMIT jobsChanged();
    pump();
}

void Uploads::retry(int id)
{
    Job *job = find(id);
    if (!job || (job->state != QLatin1String("failed") && job->state != QLatin1String("cancelled"))) {
        return;
    }
    job->state = QStringLiteral("queued");
    job->attempts = 0;
    job->progress = 0;
    job->error.clear();
    Q_EMIT jobsChanged();
    pump();
}

void Uploads::clearFinished()
{
    m_jobs.removeIf([](const Job &job) {
        return job.state == QLatin1String("done") || job.state == QLatin1String("failed") || job.state == QLatin1String("cancelled");
    });
    Q_EMIT jobsChanged();
}
