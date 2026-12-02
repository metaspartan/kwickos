#pragma once

#include <QByteArray>
#include <QObject>
#include <QProcess>
#include <QStringList>

class Worker : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool running READ running NOTIFY runningChanged)

public:
    explicit Worker(QObject *parent = nullptr);
    ~Worker() override;

    Q_INVOKABLE bool start(const QString &program, const QStringList &arguments);
    Q_INVOKABLE bool send(const QString &line);
    Q_INVOKABLE void stop();
    bool running() const;

Q_SIGNALS:
    void received(const QString &line);
    void exited(int code);
    void runningChanged();

private:
    void drain();

    QProcess m_process;
    QByteArray m_buffer;
};

class Workers : public QObject
{
    Q_OBJECT

public:
    using QObject::QObject;

    Q_INVOKABLE QObject *create();
};
