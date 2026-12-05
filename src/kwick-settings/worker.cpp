#include "worker.h"

#include <QQmlEngine>

Worker::Worker(QObject *parent)
    : QObject(parent)
{
    m_process.setProcessChannelMode(QProcess::SeparateChannels);
    m_process.setStandardErrorFile(QProcess::nullDevice());
    connect(&m_process, &QProcess::readyReadStandardOutput, this, &Worker::drain);
    connect(&m_process, &QProcess::started, this, &Worker::runningChanged);
    connect(&m_process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
        drain();
        m_buffer.clear();
        m_buffer.squeeze();
        Q_EMIT runningChanged();
        Q_EMIT exited(status == QProcess::NormalExit ? code : -1);
    });
    connect(&m_process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart) {
            Q_EMIT runningChanged();
            Q_EMIT exited(-2);
        }
    });
}

Worker::~Worker()
{
    if (m_process.state() != QProcess::NotRunning) {
        m_process.closeWriteChannel();
        if (!m_process.waitForFinished(300)) {
            m_process.kill();
            m_process.waitForFinished(300);
        }
    }
}

bool Worker::start(const QString &program, const QStringList &arguments)
{
    if (m_process.state() != QProcess::NotRunning) {
        return true;
    }
    m_buffer.clear();
    m_process.start(program, arguments, QIODevice::ReadWrite | QIODevice::Unbuffered);
    return m_process.waitForStarted(3000);
}

bool Worker::send(const QString &line)
{
    if (m_process.state() != QProcess::Running) {
        return false;
    }
    QByteArray data = line.toUtf8();
    data.replace('\n', ' ');
    data.append('\n');
    return m_process.write(data) == data.size();
}

void Worker::stop()
{
    if (m_process.state() == QProcess::NotRunning) {
        return;
    }
    m_process.closeWriteChannel();
    if (!m_process.waitForFinished(500)) {
        m_process.kill();
        m_process.waitForFinished(100);
    }
}

bool Worker::running() const
{
    return m_process.state() == QProcess::Running;
}

void Worker::drain()
{
    m_buffer.append(m_process.readAllStandardOutput());
    QList<QByteArray> lines;
    qsizetype start = 0;
    for (;;) {
        const qsizetype end = m_buffer.indexOf('\n', start);
        if (end < 0) {
            break;
        }
        if (end > start) {
            lines.append(m_buffer.mid(start, end - start));
        }
        start = end + 1;
    }
    if (start >= m_buffer.size()) {
        m_buffer.clear();
        if (m_buffer.capacity() > 65536) {
            m_buffer.squeeze();
        }
    } else if (start > 0) {
        m_buffer.remove(0, start);
    }
    for (const QByteArray &line : std::as_const(lines)) {
        Q_EMIT received(QString::fromUtf8(line));
    }
}

QObject *Workers::create()
{
    auto *worker = new Worker(this);
    QQmlEngine::setObjectOwnership(worker, QQmlEngine::CppOwnership);
    return worker;
}
