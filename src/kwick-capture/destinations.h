#pragma once

#include <QObject>
#include <QVariantList>
#include <QVariantMap>

#include <functional>

class Keyring;

class Destinations : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QVariantList list READ list NOTIFY changed)
    Q_PROPERTY(QVariantMap defaults READ defaults NOTIFY changed)
    Q_PROPERTY(QVariantList types READ types CONSTANT)
    Q_PROPERTY(bool shorten READ shorten WRITE setShorten NOTIFY changed)

public:
    Destinations(const QString &path, Keyring *keyring, QObject *parent = nullptr);

    void load();
    bool saveFile() const;
    QVariantList list() const;
    QVariantMap defaults() const;
    QVariantList types() const;
    bool shorten() const;
    void setShorten(bool on);

    Q_INVOKABLE QVariantList fields(const QString &type) const;
    Q_INVOKABLE QVariantMap get(const QString &id) const;
    Q_INVOKABLE QString store(const QVariantMap &values);
    Q_INVOKABLE void remove(const QString &id);
    Q_INVOKABLE void setDefault(const QString &kind, const QString &id);
    Q_INVOKABLE QString defaultFor(const QString &kind) const;
    Q_INVOKABLE QVariantList accepting(const QString &kind) const;
    Q_INVOKABLE QVariantMap importSxcu(const QString &pathOrJson);
    Q_INVOKABLE QString addPreset(const QString &preset);
    Q_INVOKABLE QString typeName(const QString &type) const;

    void resolve(const QString &id, const std::function<void(const QVariantMap &destination, const QString &error)> &done);
    static QStringList kindsOf(const QVariantMap &destination);
    static QStringList secretKeys(const QString &type);

Q_SIGNALS:
    void changed();
    void message(const QString &text, bool error);

private:
    QString summary(const QVariantMap &destination) const;
    void storeSecrets(const QString &id, const QVariantMap &secrets);

    QString m_path;
    Keyring *m_keyring;
    QList<QVariantMap> m_items;
    QVariantMap m_defaults;
    bool m_shorten = false;
};
