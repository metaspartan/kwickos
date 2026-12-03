#pragma once

#include <KSharedConfig>

#include <QObject>
#include <QVariantList>
#include <QVariantMap>

class Store : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QString imagePattern READ imagePattern WRITE setImagePattern NOTIFY changed)
    Q_PROPERTY(QString videoPattern READ videoPattern WRITE setVideoPattern NOTIFY changed)
    Q_PROPERTY(QString imageFolder READ imageFolder WRITE setImageFolder NOTIFY changed)
    Q_PROPERTY(QString videoFolder READ videoFolder WRITE setVideoFolder NOTIFY changed)
    Q_PROPERTY(int keepDays READ keepDays WRITE setKeepDays NOTIFY changed)
    Q_PROPERTY(qreal keepGB READ keepGB WRITE setKeepGB NOTIFY changed)
    Q_PROPERTY(bool deleteFiles READ deleteFiles WRITE setDeleteFiles NOTIFY changed)
    Q_PROPERTY(bool historyEnabled READ historyEnabled WRITE setHistoryEnabled NOTIFY changed)
    Q_PROPERTY(bool tray READ tray WRITE setTray NOTIFY changed)
    Q_PROPERTY(bool copyLink READ copyLink WRITE setCopyLink NOTIFY changed)
    Q_PROPERTY(QVariantList workflows READ workflows NOTIFY workflowsChanged)
    Q_PROPERTY(QStringList tokens READ tokens CONSTANT)

public:
    Store(KSharedConfig::Ptr config, const QString &workflowPath, QObject *parent = nullptr);

    QString imagePattern() const;
    void setImagePattern(const QString &pattern);
    QString videoPattern() const;
    void setVideoPattern(const QString &pattern);
    QString imageFolder() const;
    void setImageFolder(const QString &folder);
    QString videoFolder() const;
    void setVideoFolder(const QString &folder);
    int keepDays() const;
    void setKeepDays(int days);
    qreal keepGB() const;
    void setKeepGB(qreal gigabytes);
    bool deleteFiles() const;
    void setDeleteFiles(bool on);
    bool historyEnabled() const;
    void setHistoryEnabled(bool on);
    bool tray() const;
    void setTray(bool on);
    bool copyLink() const;
    void setCopyLink(bool on);
    QVariantList workflows() const;
    QStringList tokens() const;

    int nextCounter();

    Q_INVOKABLE QStringList actions(const QString &type) const;
    Q_INVOKABLE void setAction(const QString &type, const QString &action, bool on);
    Q_INVOKABLE QString command(const QString &type) const;
    Q_INVOKABLE void setCommand(const QString &type, const QString &command);
    Q_INVOKABLE QString destination(const QString &type) const;
    Q_INVOKABLE void setDestination(const QString &type, const QString &id);
    Q_INVOKABLE QVariantList catalog(const QString &type) const;
    Q_INVOKABLE QString preview(const QString &pattern, const QString &kind) const;
    Q_INVOKABLE QVariantMap workflow(const QString &id) const;
    Q_INVOKABLE QString saveWorkflow(const QVariantMap &workflow);
    Q_INVOKABLE void removeWorkflow(const QString &id);
    Q_INVOKABLE QString homeShort(const QString &path) const;

    static QStringList defaultActions(const QString &type);
    static QByteArray status();

Q_SIGNALS:
    void changed();
    void workflowsChanged();

private:
    QString read(const QString &group, const char *key, const QString &fallback) const;
    void write(const QString &group, const char *key, const QVariant &value);
    void loadWorkflows();
    void saveWorkflows() const;
    static QString groupFor(const QString &type);

    KSharedConfig::Ptr m_config;
    QString m_workflowPath;
    QVariantList m_workflows;
};
