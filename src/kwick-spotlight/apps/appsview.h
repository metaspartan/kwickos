#pragma once

#include "appindex.h"

#include <QColor>
#include <QElapsedTimer>
#include <QHash>
#include <QImage>
#include <QMutex>
#include <QObject>
#include <QSizeF>
#include <QPointer>
#include <QQuickImageProvider>
#include <QTimer>
#include <QVariantList>

class QAction;
class QFileSystemWatcher;
class QQuickView;

namespace LayerShellQt
{
class Window;
}

class Backdrop : public QQuickImageProvider
{
public:
    Backdrop();
    QImage requestImage(const QString &id, QSize *size, const QSize &requestedSize) override;
    void setImage(const QImage &image);

private:
    QMutex m_lock;
    QImage m_image;
};

class AppsView : public QObject
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kwickos.Apps")
    Q_PROPERTY(bool shown READ shown NOTIFY shownChanged)
    Q_PROPERTY(bool dark READ dark NOTIFY lookChanged)
    Q_PROPERTY(bool reduceMotion READ reduceMotion NOTIFY lookChanged)
    Q_PROPERTY(bool efficient READ efficient NOTIFY lookChanged)
    Q_PROPERTY(QString layout READ layout NOTIFY lookChanged)
    Q_PROPERTY(QString style READ style NOTIFY lookChanged)
    Q_PROPERTY(QColor accent READ accent NOTIFY lookChanged)
    Q_PROPERTY(QString wallpaper READ wallpaper NOTIFY wallpaperChanged)
    Q_PROPERTY(QString query READ query WRITE setQuery NOTIFY queryChanged)
    Q_PROPERTY(QString group READ group WRITE setGroup NOTIFY groupChanged)
    Q_PROPERTY(QVariantList items READ items NOTIFY itemsChanged)
    Q_PROPERTY(QVariantList groups READ groups NOTIFY groupsChanged)
    Q_PROPERTY(bool loaded READ loaded NOTIFY itemsChanged)
    Q_PROPERTY(QSizeF stage READ stage NOTIFY stageChanged)

public:
    explicit AppsView(bool warm, QObject *parent = nullptr);
    ~AppsView() override;

    bool shown() const;
    bool dark() const;
    bool reduceMotion() const;
    bool efficient() const;
    QString layout() const;
    QString style() const;
    QColor accent() const;
    QString wallpaper() const;
    QString query() const;
    void setQuery(const QString &query);
    QString group() const;
    void setGroup(const QString &group);
    QVariantList items() const;
    QVariantList groups() const;
    bool loaded() const;
    QSizeF stage() const;

    Q_INVOKABLE void show();
    Q_INVOKABLE void hide();
    Q_INVOKABLE void toggle();
    Q_INVOKABLE void finishHide();
    Q_INVOKABLE void launch(const QString &id);
    Q_INVOKABLE bool pinned(const QString &id);
    Q_INVOKABLE void setPinned(const QString &id, bool pin);
    Q_INVOKABLE void reveal(const QString &id);
    Q_INVOKABLE void uninstall(const QString &id);
    Q_INVOKABLE void setPanel(qreal x, qreal y, qreal width, qreal height, qreal radius);

public Q_SLOTS:
    Q_SCRIPTABLE void Toggle();
    Q_SCRIPTABLE void Show();
    Q_SCRIPTABLE void Hide();

Q_SIGNALS:
    void shownChanged();
    void lookChanged();
    void wallpaperChanged();
    void queryChanged();
    void groupChanged();
    void itemsChanged();
    void groupsChanged();
    void stageChanged();

private:
    void createView();
    void unmap();
    void commit();
    void reload();
    void rebuild();
    void checkSources();
    void refreshLook();
    void refreshWallpaper();
    void openStartMenu();
    void applyShortcut();
    void watchConfig();
    void placeLayer();
    void startLaunch(const QString &token);
    const AppEntry *find(const QString &id) const;
    void trace(const char *what) const;

    QList<AppEntry> m_entries;
    QVariantList m_items;
    QVariantList m_groups;
    QHash<QString, bool> m_pinOverride;
    QPointer<QQuickView> m_view;
    LayerShellQt::Window *m_layer = nullptr;
    Backdrop *m_backdrop = nullptr;
    QAction *m_action = nullptr;
    QFileSystemWatcher *m_watcher = nullptr;
    QTimer m_unmapTimer;
    QTimer m_reloadTimer;
    QTimer m_tokenTimer;
    QElapsedTimer m_clock;
    KService::Ptr m_pending;
    QString m_query;
    QString m_group = QStringLiteral("all");
    QString m_layout = QStringLiteral("macos");
    QString m_style = QStringLiteral("window");
    QString m_shortcutLayout;
    QString m_wallpaper;
    QString m_wallpaperKey;
    QString m_wallpaperProbe;
    QString m_fingerprint;
    QColor m_accent;
    QSizeF m_stage;
    int m_wallpaperGeneration = 0;
    bool m_layered = false;
    bool m_kde = false;
    bool m_shown = false;
    bool m_dark = true;
    bool m_reduceMotion = false;
    bool m_efficient = false;
    bool m_loaded = false;
    bool m_wasActive = false;
    bool m_tracing = false;
    bool m_traceFrame = false;
};
