#pragma once

#include <QHash>
#include <QObject>
#include <QString>

#include <functional>

class Keyring : public QObject
{
    Q_OBJECT

public:
    using Read = std::function<void(bool ok, const QString &value, const QString &error)>;
    using Done = std::function<void(bool ok, const QString &error)>;

    explicit Keyring(QObject *parent = nullptr);

    void read(const QString &key, Read done);
    void write(const QString &key, const QString &value, Done done);
    void remove(const QString &key, Done done = nullptr);
    bool memoryOnly() const;

private:
    bool m_memory = false;
    QHash<QString, QString> m_session;
};
