#pragma once

#include <QObject>
#include <QPointer>

class App;
class KStatusNotifierItem;
class QMenu;

class Tray : public QObject
{
    Q_OBJECT

public:
    explicit Tray(App *app);
    ~Tray() override;

private:
    void rebuild();
    void rebuildRecent();

    App *m_app;
    KStatusNotifierItem *m_item = nullptr;
    QPointer<QMenu> m_menu;
    QPointer<QMenu> m_recent;
    QPointer<QMenu> m_workflows;
};
