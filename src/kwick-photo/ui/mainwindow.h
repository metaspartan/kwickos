#pragma once

#include <QHash>
#include <functional>
#include <QMainWindow>
#include <QPointer>
#include <QTimer>

class QAction;
class QActionGroup;
class QLabel;
class QMenu;
class QPushButton;
class QResizeEvent;
class QStackedWidget;
class QTabBar;
class QToolButton;
class QSplitter;

namespace kp {

class Editor;
class Document;
class DocView;
class Tool;
class Segmented;

namespace io {
struct LoadedImage;
}

class MainWindow : public QMainWindow {
    Q_OBJECT
public:
    explicit MainWindow(QWidget *parent = nullptr);
    ~MainWindow() override;

    void openFiles(const QStringList &paths);
    void openFile(const QString &path);
    DocView *addDocument(Document *doc);
    void newImageDialog();
    void checkRecovery();
    bool snapshot(const QString &path);
    void selectSidebarPage(int page);
    void setRulers(bool on);
    bool triggerAction(const QString &id);

protected:
    void closeEvent(QCloseEvent *event) override;
    void dragEnterEvent(QDragEnterEvent *event) override;
    void dropEvent(QDropEvent *event) override;
    bool eventFilter(QObject *watched, QEvent *event) override;
    void changeEvent(QEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;

private:
    void buildActions();
    void buildMenus();
    void buildToolRail();
    void buildHeader();
    void buildSidebar();
    void buildStatus();
    void buildWelcome();
    void applyTheme();
    void updateResponsiveLayout();
    void updateActions();
    void updateTitle();
    void updateStatus();
    void setCurrentIndex(int index);
    DocView *current() const;
    Document *doc() const;
    bool closeDocument(int index);
    bool saveDocument(Document *doc, bool saveAs);
    bool saveOra(Document *doc, const QString &path);
    void exportDocument(bool quick);
    void finishLoad(const QString &path, io::LoadedImage &&loaded);
    void addRecent(const QString &path);
    void refreshRecent();
    void autosave();
    void removeRecovery(Document *doc);
    void toolChanged(Tool *tool);
    void showToolMenu(const QString &group, QToolButton *button);
    QAction *action(const QString &id) const { return m_actions.value(id); }
    QAction *makeAction(const QString &id, const QString &text, const QString &icon, const QKeySequence &shortcut, std::function<void()> fn);
    void pasteAction(bool newDocument);
    void loadPreferences();

    Editor *m_editor;
    QHash<QString, QAction *> m_actions;
    QTabBar *m_tabs = nullptr;
    QWidget *m_tabStrip = nullptr;
    QStackedWidget *m_stack = nullptr;
    QWidget *m_welcome = nullptr;
    QWidget *m_recentBox = nullptr;
    QWidget *m_rail = nullptr;
    QHash<QString, QToolButton *> m_groupButtons;
    QHash<QString, QString> m_groupCurrent;
    QWidget *m_header = nullptr;
    QStackedWidget *m_options = nullptr;
    QLabel *m_toolLabel = nullptr;
    QToolButton *m_zoomOutBtn = nullptr;
    QToolButton *m_zoomInBtn = nullptr;
    QToolButton *m_sidebarBtn = nullptr;
    QPushButton *m_exportBtn = nullptr;
    QSplitter *m_mainSplit = nullptr;
    QSplitter *m_sideSplit = nullptr;
    QWidget *m_sidebar = nullptr;
    Segmented *m_topSwitch = nullptr;
    Segmented *m_bottomSwitch = nullptr;
    QStackedWidget *m_topStack = nullptr;
    QStackedWidget *m_bottomStack = nullptr;
    QLabel *m_sizeLabel = nullptr;
    QLabel *m_posLabel = nullptr;
    QLabel *m_colorLabel = nullptr;
    QLabel *m_zoomLabel = nullptr;
    QLabel *m_memLabel = nullptr;
    QMenu *m_recentMenu = nullptr;
    QWidget *m_colorWell = nullptr;
    QTimer m_autosave;
    QTimer m_statusTimer;
    bool m_rulers = false;
    int m_untitled = 0;
    bool m_loading = false;
    bool m_autoCollapsed = false;
    bool m_wasNarrow = false;
};

}
