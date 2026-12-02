#pragma once

#include <QObject>
#include <QPointer>
#include <QQmlEngine>
#include <QVariantList>
#include <QWindow>

#include <memory>

class Platform : public QObject
{
    Q_OBJECT
    Q_PROPERTY(bool shown READ shown NOTIFY shownChanged)
    Q_PROPERTY(bool kcmSupport READ kcmSupport CONSTANT)
    Q_PROPERTY(QObject *kcm READ kcm NOTIFY kcmChanged)
    Q_PROPERTY(QString kcmError READ kcmError NOTIFY kcmChanged)

public:
    explicit Platform(std::shared_ptr<QQmlEngine> engine, QObject *parent = nullptr);
    ~Platform() override;

    Q_INVOKABLE void setBlur(QWindow *window, bool enable) const;
    Q_INVOKABLE void activate(QWindow *window) const;

    Q_INVOKABLE bool hasKcm(const QString &id) const;
    Q_INVOKABLE bool isQuickKcm(const QString &id) const;
    Q_INVOKABLE QVariantList kcms();
    Q_INVOKABLE QVariantMap kcmInfo(const QString &id);
    Q_INVOKABLE QObject *loadKcm(const QString &id);
    Q_INVOKABLE void unloadKcm();
    void releaseKcm();
    Q_INVOKABLE void kcmSave();
    Q_INVOKABLE void kcmLoad();
    Q_INVOKABLE void kcmDefaults();
    Q_INVOKABLE bool openKcmWindow(const QString &id) const;

    bool shown() const;
    bool kcmSupport() const;
    QObject *kcm() const;
    QString kcmError() const;

    void markShown();
    void request(const QString &page, const QString &token);

Q_SIGNALS:
    void shownChanged();
    void kcmChanged();
    void activated(const QString &page);

private:
    QString kcmFile(const QString &id, const QString &space) const;

    std::shared_ptr<QQmlEngine> m_engine;
    QPointer<QObject> m_kcm;
    QString m_kcmError;
    QVariantList m_kcms;
    bool m_kcmsLoaded = false;
    bool m_shown = false;
};
