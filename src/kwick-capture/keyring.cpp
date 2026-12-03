#include "keyring.h"

#include <qt6keychain/keychain.h>

namespace
{
const QString service = QStringLiteral("kwick-capture");
}

Keyring::Keyring(QObject *parent)
    : QObject(parent)
    , m_memory(qEnvironmentVariable("KWICK_CAPTURE_KEYRING") == QLatin1String("memory"))
{
}

bool Keyring::memoryOnly() const
{
    return m_memory;
}

void Keyring::read(const QString &key, Read done)
{
    if (m_memory || m_session.contains(key)) {
        const bool found = m_session.contains(key);
        done(found, m_session.value(key), found ? QString() : QStringLiteral("Not found"));
        return;
    }
    auto *job = new QKeychain::ReadPasswordJob(service, this);
    job->setAutoDelete(true);
    job->setKey(key);
    connect(job, &QKeychain::Job::finished, this, [done, job]() {
        if (job->error() == QKeychain::NoError) {
            done(true, job->textData(), QString());
        } else {
            done(false, QString(), job->error() == QKeychain::EntryNotFound ? QStringLiteral("Not found") : job->errorString());
        }
    });
    job->start();
}

void Keyring::write(const QString &key, const QString &value, Done done)
{
    if (m_memory) {
        m_session.insert(key, value);
        if (done) {
            done(true, QString());
        }
        return;
    }
    auto *job = new QKeychain::WritePasswordJob(service, this);
    job->setAutoDelete(true);
    job->setKey(key);
    job->setTextData(value);
    connect(job, &QKeychain::Job::finished, this, [this, done, job, key, value]() {
        if (job->error() == QKeychain::NoError) {
            m_session.remove(key);
            if (done) {
                done(true, QString());
            }
        } else {
            m_session.insert(key, value);
            if (done) {
                done(false, job->errorString());
            }
        }
    });
    job->start();
}

void Keyring::remove(const QString &key, Done done)
{
    m_session.remove(key);
    if (m_memory) {
        if (done) {
            done(true, QString());
        }
        return;
    }
    auto *job = new QKeychain::DeletePasswordJob(service, this);
    job->setAutoDelete(true);
    job->setKey(key);
    connect(job, &QKeychain::Job::finished, this, [done, job]() {
        if (done) {
            done(job->error() == QKeychain::NoError || job->error() == QKeychain::EntryNotFound, job->errorString());
        }
    });
    job->start();
}
