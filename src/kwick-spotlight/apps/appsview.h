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

struct HomeItem {
    bool isFolder = false;
    QString id;
    QString name;
    QStringList apps;
};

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
    Q_PROPERTY(QVariantList favorites READ favorites NOTIFY favoritesChanged)
    Q_PROPERTY(QVariantList folders READ folders NOTIFY foldersChanged)
    Q_PROPERTY(bool homeLayoutActive READ homeLayoutActive NOTIFY itemsChanged)
    Q_PROPERTY(bool homeMode READ homeMode NOTIFY homeModeChanged)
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
    QVariantList favorites() const;
    QVariantList folders() const;
    bool homeLayoutActive() const;
    bool homeMode() const;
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
    Q_INVOKABLE void moveItem(const QString &id, int delta);
    Q_INVOKABLE void moveItemTo(const QString &id, int toIndex);
    Q_INVOKABLE QString createFolder(const QString &name, const QString &firstAppId);
    Q_INVOKABLE QString createFolderWith(const QString &name, const QString &firstAppId, const QString &secondAppId);
    Q_INVOKABLE void addToFolder(const QString &appId, const QString &folderId);
    Q_INVOKABLE void removeFromFolder(const QString &appId, const QString &folderId);
    Q_INVOKABLE void moveInFolder(const QString &folderId, const QString &appId, int delta);
    Q_INVOKABLE void renameFolder(const QString &folderId, const QString &name);
    Q_INVOKABLE void dissolveFolder(const QString &folderId);

public Q_SLOTS:
    Q_SCRIPTABLE void Toggle();
    Q_SCRIPTABLE void Show();
    Q_SCRIPTABLE void Hide();
    Q_SCRIPTABLE void Home();
    void onTabletModeChanged(bool tablet);

Q_SIGNALS:
    void shownChanged();
    void lookChanged();
    void wallpaperChanged();
    void queryChanged();
    void groupChanged();
    void itemsChanged();
    void groupsChanged();
    void favoritesChanged();
    void foldersChanged();
    void homeModeChanged();
    void stageChanged();

private:
    void createView();
    void unmap();
    void commit();
    void reload();
    void rebuild();
    void rebuildFavorites();
    void rebuildFolders();
    QString homeLayoutPath() const;
    void loadHomeLayout();
    void parseHomeLayout(const QByteArray &raw);
    void saveHomeLayout();
    void onConfigChanged();
    void reconcileHomeLayout();
    int homeItemIndex(const QString &id) const;
    QString nextFolderId() const;
    void updateHomeMode();
    void queryTabletMode();
    void checkSources();
    void refreshLook();
    void refreshWallpaper();
    void openStartMenu();
    void applyShortcut();
    void watchConfig();
    void placeLayer();
    int homeTopReserve() const;
    void syncHomeTopMargin();
    void startLaunch(const QString &token);
    const AppEntry *find(const QString &id) const;
    void trace(const char *what) const;

    QList<AppEntry> m_entries;
    QHash<QString, int> m_entryIndex;
    QList<HomeItem> m_homeLayout;
    QVariantList m_items;
    QVariantList m_groups;
    QVariantList m_favorites;
    QVariantList m_folders;
    QByteArray m_lastHomeJson;
    QHash<QString, bool> m_pinOverride;
    QPointer<QQuickView> m_view;
    LayerShellQt::Window *m_layer = nullptr;
    Backdrop *m_backdrop = nullptr;
    QAction *m_action = nullptr;
    QFileSystemWatcher *m_watcher = nullptr;
    QTimer m_unmapTimer;
    QTimer m_reloadTimer;
    QTimer m_tokenTimer;
    QTimer m_configTimer;
    QTimer m_marginTimer;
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
    QString m_lookStamp;
    QString m_dockStamp;
    QString m_homeStamp;
    QColor m_accent;
    QSizeF m_stage;
    int m_wallpaperGeneration = 0;
    int m_homeTopMargin = 0;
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
    bool m_tabletMode = false;
    bool m_tabletFile = false;
    bool m_homeEnabled = true;
    bool m_homeMode = false;
};
