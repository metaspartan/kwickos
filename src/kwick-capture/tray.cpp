#include "tray.h"

#include "app.h"
#include "history.h"
#include "store.h"

#include <KStatusNotifierItem>

#include <QAction>
#include <QFileInfo>
#include <QIcon>
#include <QMenu>
#include <QPixmap>
#include <QUrl>

Tray::Tray(App *app)
    : QObject(app)
    , m_app(app)
{
    m_item = new KStatusNotifierItem(QStringLiteral("kwick-capture"), this);
    m_item->setCategory(KStatusNotifierItem::ApplicationStatus);
    m_item->setStatus(KStatusNotifierItem::Active);
    m_item->setTitle(QStringLiteral("Capture"));
    m_item->setIconByName(QStringLiteral("kwick-capture"));
    m_item->setToolTip(QStringLiteral("kwick-capture"), QStringLiteral("Capture"), QStringLiteral("Screenshots, recordings and uploads"));
    m_item->setStandardActionsEnabled(false);
    connect(m_item, &KStatusNotifierItem::activateRequested, this, [this](bool, const QPoint &) {
        m_app->showBar();
    });
    rebuild();
    connect(m_app, &App::recentChanged, this, &Tray::rebuildRecent);
    connect(m_app->prefs(), &Store::workflowsChanged, this, &Tray::rebuild);
}

Tray::~Tray()
{
    delete m_menu;
}

void Tray::rebuild()
{
    QMenu *old = m_menu;
    auto *menu = new QMenu;
    auto add = [menu](const QString &text, const QString &icon, std::function<void()> slot) {
        QAction *action = menu->addAction(QIcon::fromTheme(icon), text);
        QObject::connect(action, &QAction::triggered, menu, std::move(slot));
        return action;
    };
    add(QStringLiteral("Capture an Area"), QStringLiteral("transform-crop"), [this]() {
        m_app->trigger(QStringLiteral("selection"));
    });
    add(QStringLiteral("Capture a Window"), QStringLiteral("window"), [this]() {
        m_app->trigger(QStringLiteral("window"));
    });
    add(QStringLiteral("Capture the Entire Screen"), QStringLiteral("view-fullscreen"), [this]() {
        m_app->trigger(QStringLiteral("screen"));
    });
    add(QStringLiteral("Capture the Last Area"), QStringLiteral("edit-redo"), [this]() {
        m_app->captureLastRegion();
    });
    add(QStringLiteral("Record the Screen"), QStringLiteral("media-record"), [this]() {
        m_app->trigger(QStringLiteral("recordSelection"));
    });
    add(QStringLiteral("Copy Text from the Screen"), QStringLiteral("edit-select-text"), [this]() {
        m_app->trigger(QStringLiteral("text"));
    });
    menu->addSeparator();
    m_workflows = menu->addMenu(QIcon::fromTheme(QStringLiteral("run-build")), QStringLiteral("Workflows"));
    for (const QVariant &value : m_app->prefs()->workflows()) {
        const QVariantMap flow = value.toMap();
        const QString id = flow.value(QStringLiteral("id")).toString();
        QAction *action = m_workflows->addAction(flow.value(QStringLiteral("name")).toString());
        connect(action, &QAction::triggered, this, [this, id]() {
            m_app->runWorkflow(id);
        });
    }
    m_recent = menu->addMenu(QIcon::fromTheme(QStringLiteral("document-open-recent")), QStringLiteral("Recent Captures"));
    add(QStringLiteral("Upload the Last Capture"), QStringLiteral("cloud-upload"), [this]() {
        m_app->uploadLast();
    });
    menu->addSeparator();
    add(QStringLiteral("Open History"), QStringLiteral("view-history"), [this]() {
        m_app->openHistory();
    });
    add(QStringLiteral("Capture Settings"), QStringLiteral("configure"), [this]() {
        m_app->openSettings();
    });
    add(QStringLiteral("Hide This Menu"), QStringLiteral("window-close"), [this]() {
        m_app->setTray(false);
    });
    m_item->setContextMenu(menu);
    m_menu = menu;
    if (old && old != menu) {
        old->deleteLater();
    }
    rebuildRecent();
}

void Tray::rebuildRecent()
{
    if (!m_recent) {
        return;
    }
    m_recent->clear();
    const QList<HistoryEntry> entries = m_app->history()->recent(8);
    if (entries.isEmpty()) {
        m_recent->addAction(QStringLiteral("No Captures Yet"))->setEnabled(false);
        return;
    }
    for (const HistoryEntry &entry : entries) {
        QIcon icon;
        const QString thumb = m_app->history()->thumbPath(entry.id);
        if (QFileInfo::exists(thumb)) {
            icon = QIcon(QPixmap(thumb).scaled(64, 40, Qt::KeepAspectRatio, Qt::SmoothTransformation));
        } else {
            icon = QIcon::fromTheme(entry.kind == QLatin1String("video") ? QStringLiteral("video-x-generic") : entry.kind == QLatin1String("text") ? QStringLiteral("text-plain") : QStringLiteral("image-x-generic"));
        }
        QString label = entry.name();
        if (label.size() > 48) {
            label = label.left(46) + QStringLiteral("…");
        }
        QMenu *sub = m_recent->addMenu(icon, label);
        const QString id = entry.id;
        connect(sub->addAction(QIcon::fromTheme(QStringLiteral("edit-copy")), QStringLiteral("Copy")), &QAction::triggered, this, [this, id]() {
            m_app->copyEntry(id);
        });
        if (entry.kind != QLatin1String("text")) {
            connect(sub->addAction(QIcon::fromTheme(QStringLiteral("document-open")), QStringLiteral("Open")), &QAction::triggered, this, [this, id]() {
                m_app->openEntry(id);
            });
            connect(sub->addAction(QIcon::fromTheme(QStringLiteral("folder-open")), QStringLiteral("Show in Files")), &QAction::triggered, this, [this, id]() {
                m_app->revealEntry(id);
            });
        }
        connect(sub->addAction(QIcon::fromTheme(QStringLiteral("cloud-upload")), QStringLiteral("Upload")), &QAction::triggered, this, [this, id]() {
            m_app->uploadEntry(id);
        });
        const QString url = entry.lastUrl();
        if (!url.isEmpty()) {
            connect(sub->addAction(QIcon::fromTheme(QStringLiteral("edit-link")), QStringLiteral("Copy Link")), &QAction::triggered, this, [this, url]() {
                m_app->copyLink(url);
            });
        }
    }
    m_recent->addSeparator();
    connect(m_recent->addAction(QStringLiteral("Show All…")), &QAction::triggered, this, [this]() {
        m_app->openHistory();
    });
}
