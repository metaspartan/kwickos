#include "mainwindow.h"

#include "canvasview.h"
#include "core/document.h"
#include "dialogs.h"
#include "docview.h"
#include "editor.h"
#include "io/imageio.h"
#include "ops.h"
#include "panels.h"
#include "theme.h"
#include "tools.h"
#include "widgets.h"

#include <QAbstractScrollArea>
#include <QAction>
#include <QActionGroup>
#include <QApplication>
#include <QClipboard>
#include <QCloseEvent>
#include <QColorDialog>
#include <QDateTime>
#include <QDialog>
#include <QDir>
#include <QDragEnterEvent>
#include <QElapsedTimer>
#include <QFileDialog>
#include <QFileInfo>
#include <QFutureWatcher>
#include <QGridLayout>
#include <QHBoxLayout>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLabel>
#include <QMenu>
#include <QMenuBar>
#include <QMessageBox>
#include <QMimeData>
#include <QPainter>
#include <QPushButton>
#include <QResizeEvent>
#include <QScreen>
#include <QScrollArea>
#include <QScroller>
#include <QSettings>
#include <QShortcut>
#include <QSplitter>
#include <QStackedWidget>
#include <QStandardPaths>
#include <QStatusBar>
#include <QTabBar>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWindow>
#include <QtConcurrent/QtConcurrentRun>
#include <cmath>

namespace kp {

namespace {

QSettings appSettings()
{
    return QSettings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
}

QString recoveryDir()
{
    const QString dir = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation) + QStringLiteral("/recovery");
    QDir().mkpath(dir);
    return dir;
}

bool trace()
{
    static const bool on = qEnvironmentVariableIsSet("KWICK_PHOTO_TRACE");
    return on;
}

QString humanBytes(qint64 bytes)
{
    if (bytes >= qint64(1024) * 1024 * 1024) {
        return QStringLiteral("%1 GB").arg(bytes / (1024.0 * 1024.0 * 1024.0), 0, 'f', 1);
    }
    return QStringLiteral("%1 MB").arg(std::max<qint64>(1, bytes / (1024 * 1024)));
}

class RailButton : public QToolButton {
public:
    RailButton(QWidget *parent, bool multi)
        : QToolButton(parent)
        , m_multi(multi)
    {
    }

protected:
    void paintEvent(QPaintEvent *event) override
    {
        QToolButton::paintEvent(event);
        if (!m_multi) {
            return;
        }
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        QColor c = isChecked() && Theme::instance()->layout() == Layout::Cupertino ? Theme::instance()->accentText() : Theme::instance()->secondaryText();
        p.setPen(Qt::NoPen);
        p.setBrush(c);
        const qreal s = 4.0;
        const QPointF br(width() - 4.0, height() - 4.0);
        QPolygonF tri;
        tri << br << QPointF(br.x() - s, br.y()) << QPointF(br.x(), br.y() - s);
        p.drawPolygon(tri);
    }

private:
    bool m_multi;
};

class ColorWell : public QWidget {
public:
    explicit ColorWell(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        const int s = Theme::instance()->touch() ? 52 : 40;
        setFixedSize(s, s + 14);
        setToolTip(tr("Foreground and background colors (X swaps, D resets)"));
        connect(editor, &Editor::colorsChanged, this, qOverload<>(&QWidget::update));
        setCursor(Qt::PointingHandCursor);
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        Theme *t = Theme::instance();
        const qreal s = width() * 0.62;
        const qreal r = 4.0;
        const QRectF bg(width() - s - 1.5, s * 0.62 + 1.5, s, s);
        const QRectF fg(1.5, 1.5, s, s);
        QColor edge = t->dark() ? QColor(255, 255, 255, 70) : QColor(0, 0, 0, 60);
        p.setPen(QPen(edge, 1.0));
        p.setBrush(m_editor->background());
        p.drawRoundedRect(bg, r, r);
        p.setPen(QPen(t->panel(), 2.5));
        p.setBrush(m_editor->foreground());
        p.drawRoundedRect(fg, r, r);
        p.setPen(QPen(edge, 1.0));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(fg, r, r);
        const qreal is = 12;
        p.drawPixmap(QPointF(width() - is - 1, 0), t->pixmap(QStringLiteral("swap"), int(is), t->secondaryText()));
        p.drawPixmap(QPointF(1, height() - is - 1), t->pixmap(QStringLiteral("reset-colors"), int(is), t->secondaryText()));
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        const QPointF pos = e->position();
        const qreal s = width() * 0.62;
        if (pos.x() > width() - 15 && pos.y() < 15) {
            m_editor->swapColors();
            return;
        }
        if (pos.x() < 15 && pos.y() > height() - 15) {
            m_editor->resetColors();
            return;
        }
        const bool fg = QRectF(0, 0, s + 2, s + 2).contains(pos);
        const QColor c = QColorDialog::getColor(fg ? m_editor->foreground() : m_editor->background(), window(), fg ? tr("Foreground Color") : tr("Background Color"));
        if (c.isValid()) {
            if (fg) {
                m_editor->setForeground(c);
            } else {
                m_editor->setBackground(c);
            }
            m_editor->addRecentColor(c);
        }
    }

private:
    Editor *m_editor;
};

class RecentTile : public QToolButton {
public:
    RecentTile(const QString &path, QWidget *parent)
        : QToolButton(parent)
        , m_path(path)
    {
        setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
        setAutoRaise(true);
        setFixedSize(168, 148);
        setIconSize(QSize(150, 104));
        setText(QFontMetrics(font()).elidedText(QFileInfo(path).fileName(), Qt::ElideMiddle, 150));
        setToolTip(path);
        auto *watcher = new QFutureWatcher<QImage>(this);
        connect(watcher, &QFutureWatcher<QImage>::finished, this, [this, watcher] {
            const QImage img = watcher->result();
            if (!img.isNull()) {
                QPixmap pm(iconSize() * devicePixelRatioF());
                pm.setDevicePixelRatio(devicePixelRatioF());
                pm.fill(Qt::transparent);
                QPainter p(&pm);
                p.setRenderHint(QPainter::SmoothPixmapTransform);
                const QSizeF fit = QSizeF(img.size()).scaled(QSizeF(iconSize()), Qt::KeepAspectRatio);
                const QRectF r(QPointF((iconSize().width() - fit.width()) / 2, (iconSize().height() - fit.height()) / 2), fit);
                p.drawImage(r, img);
                p.end();
                setIcon(QIcon(pm));
            }
        });
        watcher->setFuture(QtConcurrent::run([path] { return io::readThumbnailOrMerged(path, QSize(300, 208)); }));
    }

private:
    QString m_path;
};

}

MainWindow::MainWindow(QWidget *parent)
    : QMainWindow(parent)
    , m_editor(new Editor(this))
{
    setObjectName(QStringLiteral("KwickPhoto"));
    setWindowTitle(QStringLiteral("KwickPhoto"));
    setAcceptDrops(true);
    m_editor->setWindow(this);
    registerNavigationTools(m_editor);
    registerSelectionTools(m_editor);
    registerPaintTools(m_editor);
    registerEditTools(m_editor);

    auto *central = new QWidget(this);
    auto *outer = new QVBoxLayout(central);
    outer->setContentsMargins(0, 0, 0, 0);
    outer->setSpacing(0);
    buildHeader();
    outer->addWidget(m_header);

    auto *body = new QHBoxLayout;
    body->setContentsMargins(0, 0, 0, 0);
    body->setSpacing(0);
    buildToolRail();
    body->addWidget(m_rail);

    auto *split = new QSplitter(Qt::Horizontal, central);
    m_mainSplit = split;
    split->setChildrenCollapsible(false);
    split->setHandleWidth(1);
    auto *docArea = new QWidget(split);
    docArea->setMinimumWidth(200);
    auto *docLayout = new QVBoxLayout(docArea);
    docLayout->setContentsMargins(0, 0, 0, 0);
    docLayout->setSpacing(0);
    m_tabs = new QTabBar(docArea);
    m_tabs->setObjectName(QStringLiteral("DocTabs"));
    m_tabs->setDocumentMode(true);
    m_tabs->setTabsClosable(true);
    m_tabs->setMovable(true);
    m_tabs->setExpanding(false);
    m_tabs->setElideMode(Qt::ElideMiddle);
    m_tabs->setDrawBase(false);
    auto *tabRow = new QHBoxLayout;
    tabRow->setContentsMargins(0, 0, 0, 0);
    tabRow->setSpacing(0);
    tabRow->addWidget(m_tabs);
    tabRow->addStretch(1);
    m_tabStrip = new QWidget(docArea);
    m_tabStrip->setObjectName(QStringLiteral("DocStrip"));
    m_tabStrip->setAttribute(Qt::WA_StyledBackground);
    m_tabStrip->setLayout(tabRow);
    docLayout->addWidget(m_tabStrip);
    m_stack = new QStackedWidget(docArea);
    docLayout->addWidget(m_stack, 1);
    buildWelcome();
    m_stack->addWidget(m_welcome);
    split->addWidget(docArea);
    buildSidebar();
    split->addWidget(m_sidebar);
    split->setCollapsible(0, false);
    split->setCollapsible(1, true);
    split->setStretchFactor(0, 1);
    split->setStretchFactor(1, 0);
    body->addWidget(split, 1);
    outer->addLayout(body, 1);
    setCentralWidget(central);
    setMinimumSize(360, 400);

    buildActions();
    buildMenus();
    buildStatus();

    connect(m_tabs, &QTabBar::currentChanged, this, [this](int i) { setCurrentIndex(i); });
    connect(m_tabs, &QTabBar::tabCloseRequested, this, [this](int i) { closeDocument(i); });
    connect(m_tabs, &QTabBar::tabMoved, this, [this](int from, int to) {
        QWidget *w = m_stack->widget(from + 1);
        m_stack->removeWidget(w);
        m_stack->insertWidget(to + 1, w);
        m_stack->setCurrentIndex(m_tabs->currentIndex() + 1);
    });
    connect(m_editor, &Editor::toolChanged, this, &MainWindow::toolChanged);
    connect(m_editor, &Editor::statusMessage, this, [this](const QString &msg, int timeout) { statusBar()->showMessage(msg, timeout); });
    connect(Theme::instance(), &Theme::changed, this, &MainWindow::applyTheme);
    m_tabStrip->hide();
    m_editor->setTool(QStringLiteral("brush"));
    if (!m_editor->tool()) {
        m_editor->setTool(QStringLiteral("move"));
    }
    applyTheme();
    loadPreferences();
    connect(&m_autosave, &QTimer::timeout, this, &MainWindow::autosave);
    m_statusTimer.setSingleShot(true);
    m_statusTimer.setInterval(60);
    connect(&m_statusTimer, &QTimer::timeout, this, &MainWindow::updateStatus);

    QSettings s = appSettings();
    if (!restoreGeometry(s.value(QStringLiteral("window/geometry")).toByteArray())) {
        QSize initial(1440, 900);
        if (QScreen *scr = QGuiApplication::primaryScreen()) {
            const QSize avail = scr->availableSize();
            if (avail.isValid()) {
                initial = initial.boundedTo(avail);
            }
        }
        resize(initial);
    }
    m_sideSplit->restoreState(s.value(QStringLiteral("window/sidebar")).toByteArray());
    m_rulers = s.value(QStringLiteral("view/rulers"), false).toBool();
    action(QStringLiteral("view.rulers"))->setChecked(m_rulers);
    updateActions();
    updateTitle();
    updateResponsiveLayout();
}

MainWindow::~MainWindow() = default;

QAction *MainWindow::makeAction(const QString &id, const QString &text, const QString &icon, const QKeySequence &shortcut, std::function<void()> fn)
{
    auto *a = new QAction(text, this);
    if (!icon.isEmpty()) {
        a->setIcon(Theme::instance()->icon(icon));
        a->setProperty("kpIcon", icon);
    }
    if (!shortcut.isEmpty()) {
        a->setShortcut(shortcut);
    }
    connect(a, &QAction::triggered, this, [fn] { fn(); });
    addAction(a);
    m_actions.insert(id, a);
    return a;
}

void MainWindow::buildActions()
{
    auto D = [this] { return doc(); };
    makeAction(QStringLiteral("file.new"), tr("New Image…"), QStringLiteral("new"), QKeySequence::New, [this] { newImageDialog(); });
    makeAction(QStringLiteral("file.newClipboard"), tr("New from Clipboard"), QStringLiteral("image"), QKeySequence(QStringLiteral("Ctrl+Alt+V")), [this] { pasteAction(true); });
    makeAction(QStringLiteral("file.open"), tr("Open…"), QStringLiteral("open"), QKeySequence::Open, [this] {
        QSettings s = appSettings();
        const QString dir = s.value(QStringLiteral("dirs/open"), QStandardPaths::writableLocation(QStandardPaths::PicturesLocation)).toString();
        const QStringList files = QFileDialog::getOpenFileNames(this, tr("Open Images"), dir, io::openDialogFilter());
        if (!files.isEmpty()) {
            s.setValue(QStringLiteral("dirs/open"), QFileInfo(files.first()).absolutePath());
            openFiles(files);
        }
    });
    makeAction(QStringLiteral("file.save"), tr("Save"), QStringLiteral("save"), QKeySequence::Save, [this] { if (doc()) { saveDocument(doc(), false); } });
    makeAction(QStringLiteral("file.saveAs"), tr("Save As…"), QString(), QKeySequence::SaveAs, [this] { if (doc()) { saveDocument(doc(), true); } });
    makeAction(QStringLiteral("file.export"), tr("Export…"), QStringLiteral("export"), QKeySequence(QStringLiteral("Ctrl+Shift+E")), [this] { exportDocument(false); });
    makeAction(QStringLiteral("file.close"), tr("Close"), QStringLiteral("close"), QKeySequence::Close, [this] { if (m_tabs->currentIndex() >= 0) { closeDocument(m_tabs->currentIndex()); } });
    makeAction(QStringLiteral("file.prefs"), tr("Settings…"), QString(), QKeySequence::Preferences, [this] {
        dialogs::preferences(this);
        loadPreferences();
    });
    makeAction(QStringLiteral("file.quit"), tr("Quit"), QString(), QKeySequence::Quit, [this] { close(); });

    makeAction(QStringLiteral("edit.undo"), tr("Undo"), QStringLiteral("undo"), QKeySequence::Undo, [this] {
        if (Tool *t = m_editor->tool(); t && t->hasPendingEdit()) {
            t->cancel();
            return;
        }
        if (doc()) {
            doc()->history().undo();
        }
    });
    QAction *redo = makeAction(QStringLiteral("edit.redo"), tr("Redo"), QStringLiteral("redo"), QKeySequence(), [this] { if (doc()) { doc()->history().redo(); } });
    redo->setShortcuts({QKeySequence(QStringLiteral("Ctrl+Shift+Z")), QKeySequence(QStringLiteral("Ctrl+Y"))});
    makeAction(QStringLiteral("edit.cut"), tr("Cut"), QString(), QKeySequence::Cut, [D] { ops::cut(D()); });
    makeAction(QStringLiteral("edit.copy"), tr("Copy"), QString(), QKeySequence::Copy, [D] { ops::copy(D(), false); });
    makeAction(QStringLiteral("edit.copyMerged"), tr("Copy Merged"), QString(), QKeySequence(QStringLiteral("Ctrl+Shift+C")), [D] { ops::copy(D(), true); });
    makeAction(QStringLiteral("edit.paste"), tr("Paste"), QString(), QKeySequence::Paste, [this] { pasteAction(false); });
    makeAction(QStringLiteral("edit.fillFg"), tr("Fill with Foreground"), QStringLiteral("bucket"), QKeySequence(QStringLiteral("Alt+Backspace")), [this, D] { ops::fillSelection(D(), m_editor->foreground()); });
    makeAction(QStringLiteral("edit.fillBg"), tr("Fill with Background"), QString(), QKeySequence(QStringLiteral("Ctrl+Backspace")), [this, D] { ops::fillSelection(D(), m_editor->background()); });
    makeAction(QStringLiteral("edit.delete"), tr("Delete Pixels"), QStringLiteral("delete"), QKeySequence(Qt::Key_Delete), [D] { ops::clearSelection(D()); });
    makeAction(QStringLiteral("edit.transform"), tr("Transform"), QStringLiteral("transform"), QKeySequence(QStringLiteral("Ctrl+T")), [this] { m_editor->setTool(QStringLiteral("transform")); });
    makeAction(QStringLiteral("edit.swap"), tr("Swap Colors"), QStringLiteral("swap"), QKeySequence(Qt::Key_X), [this] { m_editor->swapColors(); });
    makeAction(QStringLiteral("edit.resetColors"), tr("Default Colors"), QStringLiteral("reset-colors"), QKeySequence(Qt::Key_D), [this] { m_editor->resetColors(); });

    makeAction(QStringLiteral("image.resize"), tr("Image Size…"), QStringLiteral("image"), QKeySequence(QStringLiteral("Ctrl+Alt+I")), [this, D] { if (D()) { dialogs::resizeImage(this, D()); } });
    makeAction(QStringLiteral("image.canvas"), tr("Canvas Size…"), QStringLiteral("canvas-size"), QKeySequence(QStringLiteral("Ctrl+Alt+C")), [this, D] { if (D()) { dialogs::canvasSize(this, D()); } });
    makeAction(QStringLiteral("image.rotCw"), tr("Rotate 90° Clockwise"), QStringLiteral("rotate-right"), QKeySequence(), [D] { ops::rotateImage(D(), 90); });
    makeAction(QStringLiteral("image.rotCcw"), tr("Rotate 90° Counterclockwise"), QStringLiteral("rotate-left"), QKeySequence(), [D] { ops::rotateImage(D(), 270); });
    makeAction(QStringLiteral("image.rot180"), tr("Rotate 180°"), QString(), QKeySequence(), [D] { ops::rotateImage(D(), 180); });
    makeAction(QStringLiteral("image.flipH"), tr("Flip Horizontal"), QStringLiteral("flip-h"), QKeySequence(), [D] { ops::flipImage(D(), Qt::Horizontal); });
    makeAction(QStringLiteral("image.flipV"), tr("Flip Vertical"), QStringLiteral("flip-v"), QKeySequence(), [D] { ops::flipImage(D(), Qt::Vertical); });
    makeAction(QStringLiteral("image.cropSel"), tr("Crop to Selection"), QStringLiteral("crop"), QKeySequence(), [D] { ops::cropToSelection(D()); });
    makeAction(QStringLiteral("image.trim"), tr("Trim Transparent Edges"), QString(), QKeySequence(), [D] { ops::trim(D()); });
    makeAction(QStringLiteral("image.flatten"), tr("Flatten Image"), QString(), QKeySequence(), [D] { ops::flatten(D()); });

    makeAction(QStringLiteral("layer.new"), tr("New Layer"), QStringLiteral("add"), QKeySequence(QStringLiteral("Ctrl+Shift+N")), [D] { ops::newLayer(D()); });
    makeAction(QStringLiteral("layer.newGroup"), tr("New Group"), QStringLiteral("folder"), QKeySequence(), [D] { ops::newGroup(D()); });
    makeAction(QStringLiteral("layer.group"), tr("Group Layer"), QStringLiteral("folder"), QKeySequence(QStringLiteral("Ctrl+G")), [D] { ops::groupActive(D()); });
    makeAction(QStringLiteral("layer.ungroup"), tr("Ungroup"), QString(), QKeySequence(QStringLiteral("Ctrl+Shift+G")), [D] { ops::ungroup(D()); });
    makeAction(QStringLiteral("layer.duplicate"), tr("Duplicate Layer"), QStringLiteral("duplicate"), QKeySequence(QStringLiteral("Ctrl+J")), [D] { ops::duplicate(D()); });
    makeAction(QStringLiteral("layer.delete"), tr("Delete Layer"), QStringLiteral("delete"), QKeySequence(), [D] { ops::remove(D()); });
    makeAction(QStringLiteral("layer.addMask"), tr("Add Layer Mask"), QStringLiteral("mask"), QKeySequence(), [D] { ops::addMask(D(), false, false); });
    makeAction(QStringLiteral("layer.maskSel"), tr("Mask from Selection"), QStringLiteral("mask"), QKeySequence(), [D] { ops::addMask(D(), true, false); });
    makeAction(QStringLiteral("layer.applyMask"), tr("Apply Layer Mask"), QString(), QKeySequence(), [D] { ops::applyMask(D()); });
    makeAction(QStringLiteral("layer.deleteMask"), tr("Delete Layer Mask"), QString(), QKeySequence(), [D] { ops::deleteMask(D()); });
    makeAction(QStringLiteral("layer.invertMask"), tr("Invert Layer Mask"), QStringLiteral("invert"), QKeySequence(), [D] { ops::invertMask(D()); });
    makeAction(QStringLiteral("layer.editMask"), tr("Edit Layer Mask"), QString(), QKeySequence(Qt::Key_Backslash), [D] {
        Document *d = D();
        if (d && d->active()) {
            ops::setEditingMask(d, d->active(), !d->active()->editingMask);
        }
    });
    makeAction(QStringLiteral("layer.mergeDown"), tr("Merge Down"), QStringLiteral("merge-down"), QKeySequence(QStringLiteral("Ctrl+E")), [D] { ops::mergeDown(D()); });
    makeAction(QStringLiteral("layer.mergeVisible"), tr("Merge Visible"), QString(), QKeySequence(), [D] { ops::mergeVisible(D()); });
    makeAction(QStringLiteral("layer.toTop"), tr("Bring to Front"), QString(), QKeySequence(QStringLiteral("Ctrl+Shift+]")), [D] { ops::toTop(D()); });
    makeAction(QStringLiteral("layer.raise"), tr("Bring Forward"), QString(), QKeySequence(QStringLiteral("Ctrl+]")), [D] { ops::raise(D()); });
    makeAction(QStringLiteral("layer.lower"), tr("Send Backward"), QString(), QKeySequence(QStringLiteral("Ctrl+[")), [D] { ops::lower(D()); });
    makeAction(QStringLiteral("layer.toBottom"), tr("Send to Back"), QString(), QKeySequence(QStringLiteral("Ctrl+Shift+[")), [D] { ops::toBottom(D()); });

    makeAction(QStringLiteral("select.all"), tr("Select All"), QStringLiteral("selection-all"), QKeySequence::SelectAll, [D] { ops::selectAll(D()); });
    makeAction(QStringLiteral("select.none"), tr("Deselect"), QStringLiteral("deselect"), QKeySequence(QStringLiteral("Ctrl+D")), [D] { ops::deselect(D()); });
    makeAction(QStringLiteral("select.invert"), tr("Invert Selection"), QStringLiteral("invert-selection"), QKeySequence(QStringLiteral("Ctrl+Shift+I")), [D] { ops::invertSelection(D()); });
    makeAction(QStringLiteral("select.layer"), tr("Select Layer Pixels"), QString(), QKeySequence(), [D] { ops::selectLayerPixels(D()); });
    makeAction(QStringLiteral("select.grow"), tr("Expand…"), QString(), QKeySequence(), [this, D] { if (D()) { dialogs::growSelection(this, D(), false); } });
    makeAction(QStringLiteral("select.shrink"), tr("Shrink…"), QString(), QKeySequence(), [this, D] { if (D()) { dialogs::growSelection(this, D(), true); } });
    makeAction(QStringLiteral("select.feather"), tr("Feather…"), QString(), QKeySequence(QStringLiteral("Shift+F6")), [this, D] { if (D()) { dialogs::featherSelection(this, D()); } });

    makeAction(QStringLiteral("view.zoomIn"), tr("Zoom In"), QStringLiteral("zoom-in"), QKeySequence(), [this] { if (current()) { current()->canvas()->zoomIn(); } });
    action(QStringLiteral("view.zoomIn"))->setShortcuts({QKeySequence::ZoomIn, QKeySequence(QStringLiteral("Ctrl+="))});
    makeAction(QStringLiteral("view.zoomOut"), tr("Zoom Out"), QStringLiteral("zoom-out"), QKeySequence::ZoomOut, [this] { if (current()) { current()->canvas()->zoomOut(); } });
    makeAction(QStringLiteral("view.fit"), tr("Fit on Screen"), QStringLiteral("fit"), QKeySequence(QStringLiteral("Ctrl+0")), [this] { if (current()) { current()->canvas()->fitToWindow(); } });
    makeAction(QStringLiteral("view.actual"), tr("Actual Pixels"), QStringLiteral("actual-size"), QKeySequence(QStringLiteral("Ctrl+1")), [this] { if (current()) { current()->canvas()->actualPixels(); } });
    makeAction(QStringLiteral("view.rotLeft"), tr("Rotate View Left"), QStringLiteral("rotate-left"), QKeySequence(QStringLiteral("Ctrl+Alt+Left")), [this] { if (current()) { current()->canvas()->rotateBy(-15); } });
    makeAction(QStringLiteral("view.rotRight"), tr("Rotate View Right"), QStringLiteral("rotate-right"), QKeySequence(QStringLiteral("Ctrl+Alt+Right")), [this] { if (current()) { current()->canvas()->rotateBy(15); } });
    makeAction(QStringLiteral("view.rotReset"), tr("Reset View Rotation"), QString(), QKeySequence(QStringLiteral("Ctrl+Alt+Up")), [this] { if (current()) { current()->canvas()->setRotation(0); } });
    QAction *rulers = makeAction(QStringLiteral("view.rulers"), tr("Rulers"), QStringLiteral("ruler"), QKeySequence(QStringLiteral("Ctrl+R")), [this] { setRulers(action(QStringLiteral("view.rulers"))->isChecked()); });
    rulers->setCheckable(true);
    QAction *grid = makeAction(QStringLiteral("view.grid"), tr("Grid"), QStringLiteral("grid"), QKeySequence(QStringLiteral("Ctrl+'")), [this] {
        for (int i = 1; i < m_stack->count(); ++i) {
            static_cast<DocView *>(m_stack->widget(i))->canvas()->setShowGrid(action(QStringLiteral("view.grid"))->isChecked());
        }
    });
    grid->setCheckable(true);
    QAction *pixel = makeAction(QStringLiteral("view.pixelGrid"), tr("Pixel Grid"), QString(), QKeySequence(), [this] {
        for (int i = 1; i < m_stack->count(); ++i) {
            static_cast<DocView *>(m_stack->widget(i))->canvas()->setShowPixelGrid(action(QStringLiteral("view.pixelGrid"))->isChecked());
        }
    });
    pixel->setCheckable(true);
    pixel->setChecked(true);
    QAction *guides = makeAction(QStringLiteral("view.guides"), tr("Guides"), QString(), QKeySequence(QStringLiteral("Ctrl+;")), [this] {
        for (int i = 1; i < m_stack->count(); ++i) {
            static_cast<DocView *>(m_stack->widget(i))->canvas()->setShowGuides(action(QStringLiteral("view.guides"))->isChecked());
        }
    });
    guides->setCheckable(true);
    guides->setChecked(true);
    QAction *snap = makeAction(QStringLiteral("view.snap"), tr("Snap"), QString(), QKeySequence(QStringLiteral("Ctrl+Shift+;")), [this] {
        for (int i = 1; i < m_stack->count(); ++i) {
            static_cast<DocView *>(m_stack->widget(i))->canvas()->setSnapping(action(QStringLiteral("view.snap"))->isChecked());
        }
    });
    snap->setCheckable(true);
    snap->setChecked(true);
    makeAction(QStringLiteral("view.clearGuides"), tr("Clear Guides"), QString(), QKeySequence(), [D] {
        if (Document *d = D()) {
            d->horizontalGuides().clear();
            d->verticalGuides().clear();
            Q_EMIT d->guidesChanged();
        }
    });
    QAction *side = makeAction(QStringLiteral("view.sidebar"), tr("Sidebar"), QString(), QKeySequence(QStringLiteral("Ctrl+Shift+H")), [this] {
        const bool on = action(QStringLiteral("view.sidebar"))->isChecked();
        m_autoCollapsed = false;
        m_sidebar->setVisible(on);
        if (m_sidebarBtn) {
            m_sidebarBtn->setChecked(on);
        }
    });
    side->setCheckable(true);
    side->setChecked(true);
    makeAction(QStringLiteral("view.fullscreen"), tr("Full Screen"), QString(), QKeySequence::FullScreen, [this] { setWindowState(windowState() ^ Qt::WindowFullScreen); });
    makeAction(QStringLiteral("help.about"), tr("About KwickPhoto"), QStringLiteral("info"), QKeySequence(), [this] { dialogs::about(this); });

    QHash<QString, QList<Tool *>> byKey;
    for (Tool *t : m_editor->tools()) {
        if (!t->shortcut().isEmpty() && t->shortcut().count() == 1 && !(t->shortcut()[0].keyboardModifiers() & Qt::ControlModifier)) {
            byKey[t->shortcut().toString()].append(t);
        }
    }
    for (auto it = byKey.begin(); it != byKey.end(); ++it) {
        const QList<Tool *> tools = it.value();
        auto *sc = new QShortcut(QKeySequence(it.key()), this);
        sc->setContext(Qt::WindowShortcut);
        connect(sc, &QShortcut::activated, this, [this, tools] {
            Tool *cur = m_editor->tool();
            const int idx = tools.indexOf(cur);
            Tool *next = idx >= 0 ? tools.at((idx + 1) % tools.size()) : nullptr;
            if (!next) {
                const QString group = tools.first()->group();
                next = m_editor->toolById(m_groupCurrent.value(group, tools.first()->id()));
                if (!next || !tools.contains(next)) {
                    next = tools.first();
                }
            }
            m_editor->setTool(next);
        });
    }
}

void MainWindow::buildMenus()
{
    QMenuBar *mb = menuBar();
    QMenu *file = mb->addMenu(tr("&File"));
    file->addAction(action(QStringLiteral("file.new")));
    file->addAction(action(QStringLiteral("file.newClipboard")));
    file->addAction(action(QStringLiteral("file.open")));
    m_recentMenu = file->addMenu(tr("Open Recent"));
    file->addSeparator();
    file->addAction(action(QStringLiteral("file.save")));
    file->addAction(action(QStringLiteral("file.saveAs")));
    file->addAction(action(QStringLiteral("file.export")));
    file->addSeparator();
    file->addAction(action(QStringLiteral("file.close")));
    file->addSeparator();
    file->addAction(action(QStringLiteral("file.prefs")));
    file->addAction(action(QStringLiteral("file.quit")));
    refreshRecent();

    QMenu *edit = mb->addMenu(tr("&Edit"));
    for (const char *id : {"edit.undo", "edit.redo", "", "edit.cut", "edit.copy", "edit.copyMerged", "edit.paste", "", "edit.fillFg", "edit.fillBg", "edit.delete", "", "edit.transform", "", "edit.swap", "edit.resetColors"}) {
        if (!*id) {
            edit->addSeparator();
        } else {
            edit->addAction(action(QString::fromLatin1(id)));
        }
    }

    QMenu *image = mb->addMenu(tr("&Image"));
    QMenu *adj = image->addMenu(tr("Adjustments"));
    for (AdjustKind k : adjustmentKinds()) {
        auto *a = adj->addAction(adjustmentName(k) + QStringLiteral("…"));
        m_actions.insert(QStringLiteral("adjust.") + QString::fromLatin1(adjustmentKey(k)), a);
        connect(a, &QAction::triggered, this, [this, k] { dialogs::applyAdjustment(this, m_editor, k); });
    }
    image->addSeparator();
    for (const char *id : {"image.resize", "image.canvas", "", "image.rotCw", "image.rotCcw", "image.rot180", "image.flipH", "image.flipV", "", "image.cropSel", "image.trim", "", "image.flatten"}) {
        if (!*id) {
            image->addSeparator();
        } else {
            image->addAction(action(QString::fromLatin1(id)));
        }
    }

    QMenu *layer = mb->addMenu(tr("&Layer"));
    layer->addAction(action(QStringLiteral("layer.new")));
    layer->addAction(action(QStringLiteral("layer.newGroup")));
    QMenu *newAdj = layer->addMenu(tr("New Adjustment Layer"));
    for (AdjustKind k : adjustmentKinds()) {
        auto *a = newAdj->addAction(adjustmentName(k));
        connect(a, &QAction::triggered, this, [this, k] { ops::addAdjustment(doc(), k); });
    }
    layer->addSeparator();
    for (const char *id : {"layer.duplicate", "layer.delete", "", "layer.group", "layer.ungroup", "", "layer.addMask", "layer.maskSel", "layer.editMask", "layer.invertMask", "layer.applyMask", "layer.deleteMask", "", "layer.mergeDown", "layer.mergeVisible"}) {
        if (!*id) {
            layer->addSeparator();
        } else {
            layer->addAction(action(QString::fromLatin1(id)));
        }
    }
    QMenu *arrange = layer->addMenu(tr("Arrange"));
    for (const char *id : {"layer.toTop", "layer.raise", "layer.lower", "layer.toBottom"}) {
        arrange->addAction(action(QString::fromLatin1(id)));
    }

    QMenu *select = mb->addMenu(tr("&Select"));
    for (const char *id : {"select.all", "select.none", "select.invert", "", "select.layer", "", "select.grow", "select.shrink", "select.feather"}) {
        if (!*id) {
            select->addSeparator();
        } else {
            select->addAction(action(QString::fromLatin1(id)));
        }
    }

    QMenu *filter = mb->addMenu(tr("Fil&ter"));
    const QList<FilterKind> kinds = filterKinds();
    for (int i = 0; i < kinds.size(); ++i) {
        const FilterKind k = kinds.at(i);
        if (k == FilterKind::Sharpen || k == FilterKind::AddNoise || k == FilterKind::Pixelate) {
            filter->addSeparator();
        }
        auto *a = filter->addAction(filterName(k) + QStringLiteral("…"));
        m_actions.insert(QStringLiteral("filter.%1").arg(int(k)), a);
        connect(a, &QAction::triggered, this, [this, k] { dialogs::applyFilter(this, m_editor, k); });
    }

    QMenu *view = mb->addMenu(tr("&View"));
    for (const char *id : {"view.zoomIn", "view.zoomOut", "view.fit", "view.actual", "", "view.rotLeft", "view.rotRight", "view.rotReset", "", "view.rulers", "view.grid", "view.pixelGrid", "view.guides", "view.snap", "view.clearGuides", "", "view.sidebar", "view.fullscreen"}) {
        if (!*id) {
            view->addSeparator();
        } else {
            view->addAction(action(QString::fromLatin1(id)));
        }
    }
    QMenu *help = mb->addMenu(tr("&Help"));
    help->addAction(action(QStringLiteral("help.about")));
}

void MainWindow::buildHeader()
{
    m_header = new QWidget(this);
    m_header->setObjectName(QStringLiteral("OptionsBar"));
    m_header->setAttribute(Qt::WA_StyledBackground);
    Theme *t = Theme::instance();
    m_header->setFixedHeight(t->touch() ? t->target() + 16 : 46);
    auto *l = new QHBoxLayout(m_header);
    l->setContentsMargins(10, 0, 10, 0);
    l->setSpacing(6);
    auto *undo = new IconButton(QStringLiteral("undo"), tr("Undo"), m_header);
    auto *redo = new IconButton(QStringLiteral("redo"), tr("Redo"), m_header);
    connect(undo, &QToolButton::clicked, this, [this] { action(QStringLiteral("edit.undo"))->trigger(); });
    connect(redo, &QToolButton::clicked, this, [this] { action(QStringLiteral("edit.redo"))->trigger(); });
    undo->setObjectName(QStringLiteral("FlatButton"));
    undo->setProperty("kpAction", QStringLiteral("edit.undo"));
    redo->setProperty("kpAction", QStringLiteral("edit.redo"));
    l->addWidget(undo);
    l->addWidget(redo);
    l->addWidget(separatorLine(m_header));
    m_toolLabel = new QLabel(m_header);
    m_toolLabel->setObjectName(QStringLiteral("PanelTitle"));
    m_toolLabel->setMinimumWidth(0);
    l->addWidget(m_toolLabel);
    m_options = new QStackedWidget(m_header);
    m_options->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    m_options->setMinimumWidth(0);
    l->addWidget(m_options, 1);
    l->addWidget(separatorLine(m_header));
    auto *zoomOut = new IconButton(QStringLiteral("zoom-out"), tr("Zoom Out"), m_header);
    auto *zoomIn = new IconButton(QStringLiteral("zoom-in"), tr("Zoom In"), m_header);
    auto *fit = new IconButton(QStringLiteral("fit"), tr("Fit on Screen"), m_header);
    m_zoomOutBtn = zoomOut;
    m_zoomInBtn = zoomIn;
    connect(zoomOut, &QToolButton::clicked, this, [this] { action(QStringLiteral("view.zoomOut"))->trigger(); });
    connect(zoomIn, &QToolButton::clicked, this, [this] { action(QStringLiteral("view.zoomIn"))->trigger(); });
    connect(fit, &QToolButton::clicked, this, [this] { action(QStringLiteral("view.fit"))->trigger(); });
    m_zoomLabel = new QLabel(QStringLiteral("100%"), m_header);
    m_zoomLabel->setAlignment(Qt::AlignCenter);
    m_zoomLabel->setMinimumWidth(m_zoomLabel->fontMetrics().horizontalAdvance(QStringLiteral("6400%")) + 8);
    m_zoomLabel->setToolTip(tr("Click for 100%"));
    m_zoomLabel->installEventFilter(this);
    l->addWidget(zoomOut);
    l->addWidget(m_zoomLabel);
    l->addWidget(zoomIn);
    l->addWidget(fit);
    m_sidebarBtn = new IconButton(QStringLiteral("layers"), tr("Toggle Panels (Ctrl+Shift+H)"), m_header);
    m_sidebarBtn->setCheckable(true);
    m_sidebarBtn->setChecked(true);
    connect(m_sidebarBtn, &QToolButton::clicked, this, [this](bool on) {
        if (QAction *a = action(QStringLiteral("view.sidebar"))) {
            if (a->isChecked() != on) {
                a->trigger();
            }
        }
    });
    l->addWidget(m_sidebarBtn);
    m_exportBtn = new QPushButton(Theme::instance()->icon(QStringLiteral("export")), tr("Export"), m_header);
    m_exportBtn->setToolTip(tr("Export a flattened copy (Ctrl+Shift+E)"));
    connect(m_exportBtn, &QPushButton::clicked, this, [this] { exportDocument(false); });
    m_exportBtn->setProperty("kpNeedsDoc", true);
    l->addSpacing(4);
    l->addWidget(m_exportBtn);
}

void MainWindow::buildToolRail()
{
    m_rail = new QWidget(this);
    m_rail->setObjectName(QStringLiteral("ToolRail"));
    m_rail->setAttribute(Qt::WA_StyledBackground);
    Theme *t = Theme::instance();
    const int bs = t->toolButton();
    auto *railOuter = new QVBoxLayout(m_rail);
    railOuter->setContentsMargins(0, 0, 0, 8);
    railOuter->setSpacing(4);
    auto *railScroll = new QScrollArea(m_rail);
    railScroll->setFrameShape(QFrame::NoFrame);
    railScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    railScroll->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    railScroll->setWidgetResizable(true);
    railScroll->setMinimumHeight(0);
    railScroll->viewport()->setAutoFillBackground(false);
    QScroller::grabGesture(railScroll->viewport(), QScroller::TouchGesture);
    auto *railInner = new QWidget(railScroll);
    railInner->setAutoFillBackground(false);
    auto *l = new QGridLayout(railInner);
    l->setContentsMargins(6, 8, 6, 4);
    l->setSpacing(t->touch() ? 4 : 2);
    QScreen *scr = QGuiApplication::primaryScreen();
    const int cols = (t->touch() && (!scr || scr->availableSize().width() >= 600)) ? 2 : 1;
    int row = 0;
    int col = 0;
    const QList<QStringList> sections = {
        {QStringLiteral("move")},
        {QStringLiteral("marquee"), QStringLiteral("lasso"), QStringLiteral("wand"), QStringLiteral("crop")},
        {QStringLiteral("eyedropper"), QStringLiteral("brush"), QStringLiteral("eraser"), QStringLiteral("clone"), QStringLiteral("retouch"), QStringLiteral("fill")},
        {QStringLiteral("text"), QStringLiteral("shape"), QStringLiteral("transform")},
        {QStringLiteral("hand"), QStringLiteral("zoom")},
    };
    QHash<QString, QList<Tool *>> groups;
    for (Tool *tool : m_editor->tools()) {
        groups[tool->group()].append(tool);
    }
    bool first = true;
    for (const QStringList &section : sections) {
        if (!first) {
            auto *sep = new QFrame(railInner);
            sep->setFixedHeight(t->touch() ? 13 : 9);
            sep->setFrameShape(QFrame::NoFrame);
            sep->setObjectName(QStringLiteral("RailSeparator"));
            if (col != 0) {
                ++row;
                col = 0;
            }
            l->addWidget(sep, row++, 0, 1, cols);
        }
        first = false;
        for (const QString &g : section) {
            const QList<Tool *> tools = groups.value(g);
            if (tools.isEmpty()) {
                continue;
            }
            auto *b = new RailButton(railInner, tools.size() > 1);
            b->setCheckable(true);
            b->setFixedSize(bs, bs);
            b->setIconSize(QSize(t->iconSize() + 2, t->iconSize() + 2));
            b->setIcon(t->icon(tools.first()->iconName()));
            b->setToolTip(tools.first()->tip());
            b->setFocusPolicy(Qt::NoFocus);
            m_groupButtons.insert(g, b);
            m_groupCurrent.insert(g, tools.first()->id());
            connect(b, &QToolButton::clicked, this, [this, g, b] {
                m_editor->setTool(m_groupCurrent.value(g));
                b->setChecked(m_editor->tool() && m_editor->tool()->group() == g);
            });
            if (tools.size() > 1) {
                b->setContextMenuPolicy(Qt::CustomContextMenu);
                connect(b, &QWidget::customContextMenuRequested, this, [this, g, b] { showToolMenu(g, b); });
                auto *hold = new QTimer(b);
                hold->setSingleShot(true);
                hold->setInterval(420);
                connect(hold, &QTimer::timeout, this, [this, g, b] {
                    b->setDown(false);
                    showToolMenu(g, b);
                });
                connect(b, &QToolButton::pressed, hold, qOverload<>(&QTimer::start));
                connect(b, &QToolButton::released, hold, &QTimer::stop);
            }
            l->addWidget(b, row, col, Qt::AlignHCenter);
            if (++col >= cols) {
                col = 0;
                ++row;
            }
        }
    }
    if (col != 0) {
        ++row;
    }
    l->setRowStretch(row, 1);
    railScroll->setWidget(railInner);
    railOuter->addWidget(railScroll, 1);
    m_colorWell = new ColorWell(m_editor, m_rail);
    railOuter->addWidget(m_colorWell, 0, Qt::AlignHCenter);
    m_rail->setFixedWidth(cols * bs + (cols - 1) * l->spacing() + 12);
}

void MainWindow::showToolMenu(const QString &group, QToolButton *button)
{
    QMenu menu(this);
    for (Tool *tool : m_editor->tools()) {
        if (tool->group() != group) {
            continue;
        }
        QAction *a = menu.addAction(Theme::instance()->icon(tool->iconName()), tool->name());
        a->setShortcut(tool->shortcut());
        a->setCheckable(true);
        a->setChecked(m_editor->tool() == tool);
        connect(a, &QAction::triggered, this, [this, tool] { m_editor->setTool(tool); });
    }
    menu.exec(button->mapToGlobal(QPoint(button->width() + 2, 0)));
}

void MainWindow::buildSidebar()
{
    m_sidebar = new QWidget(this);
    m_sidebar->setObjectName(QStringLiteral("Sidebar"));
    m_sidebar->setAttribute(Qt::WA_StyledBackground);
    Theme *t = Theme::instance();
    m_sidebar->setMinimumWidth(t->touch() ? 260 : 240);
    m_sidebar->setMaximumWidth(520);
    auto *l = new QVBoxLayout(m_sidebar);
    l->setContentsMargins(0, 0, 0, 0);
    l->setSpacing(0);
    m_sideSplit = new QSplitter(Qt::Vertical, m_sidebar);
    m_sideSplit->setChildrenCollapsible(false);
    m_sideSplit->setHandleWidth(1);

    auto section = [&](Segmented *&sw, QStackedWidget *&stack, const QStringList &labels, const QList<QWidget *> &pages) {
        auto *box = new QWidget(m_sideSplit);
        auto *bl = new QVBoxLayout(box);
        bl->setContentsMargins(10, 10, 10, 6);
        bl->setSpacing(8);
        sw = new Segmented(labels, {}, box);
        bl->addWidget(sw);
        stack = new QStackedWidget(box);
        for (QWidget *p : pages) {
            p->setParent(stack);
            stack->addWidget(p);
        }
        bl->addWidget(stack, 1);
        QStackedWidget *st = stack;
        connect(sw, &Segmented::changed, st, &QStackedWidget::setCurrentIndex);
        return box;
    };
    QWidget *top = section(m_topSwitch, m_topStack, {tr("Color"), tr("Adjust"), tr("Navigator")},
                           {createColorPanel(m_editor, m_sidebar), createPropertiesPanel(m_editor, m_sidebar), createNavigatorPanel(m_editor, m_sidebar)});
    m_sideSplit->addWidget(top);

    QWidget *bottom = section(m_bottomSwitch, m_bottomStack, {tr("Layers"), tr("History")}, {createLayersPanel(m_editor, m_sidebar), createHistoryPanel(m_editor, m_sidebar)});
    bottom->setMinimumHeight(140);
    m_sideSplit->addWidget(bottom);
    m_sideSplit->setStretchFactor(0, 0);
    m_sideSplit->setStretchFactor(1, 1);
    m_sideSplit->setSizes({t->touch() ? 360 : 330, 470});
    l->addWidget(m_sideSplit);
    connect(m_editor, &Editor::documentChanged, this, [this](Document *d) {
        if (!d) {
            return;
        }
        if (d->active() && d->active()->isAdjustment()) {
            selectSidebarPage(1);
        }
        if (d->property("kpSideHooked").toBool()) {
            return;
        }
        d->setProperty("kpSideHooked", true);
        connect(d, &Document::activeChanged, this, [this, d] {
            if (d == doc() && d->active() && d->active()->isAdjustment() && m_topSwitch->current() != 1) {
                selectSidebarPage(1);
            }
        });
    });
}

void MainWindow::selectSidebarPage(int page)
{
    if (page < 3) {
        m_topSwitch->setCurrent(page);
        m_topStack->setCurrentIndex(page);
    } else {
        m_bottomSwitch->setCurrent(page - 3);
        m_bottomStack->setCurrentIndex(page - 3);
    }
}

void MainWindow::buildStatus()
{
    QStatusBar *sb = statusBar();
    sb->setSizeGripEnabled(false);
    m_sizeLabel = new QLabel(sb);
    m_posLabel = new QLabel(sb);
    m_colorLabel = new QLabel(sb);
    m_memLabel = new QLabel(sb);
    m_posLabel->setMinimumWidth(m_posLabel->fontMetrics().horizontalAdvance(QStringLiteral("X 00000  Y 00000")) + 12);
    sb->addPermanentWidget(m_sizeLabel);
    sb->addPermanentWidget(m_posLabel);
    sb->addPermanentWidget(m_colorLabel);
    sb->addPermanentWidget(m_memLabel);
}

void MainWindow::buildWelcome()
{
    m_welcome = new QWidget(this);
    m_welcome->setObjectName(QStringLiteral("Welcome"));
    auto *outer = new QVBoxLayout(m_welcome);
    outer->setContentsMargins(20, 24, 20, 24);
    outer->addStretch(2);
    auto *icon = new QLabel(m_welcome);
    const QIcon app = QIcon::fromTheme(QStringLiteral("kwick-photo"));
    icon->setPixmap(app.isNull() ? Theme::instance()->pixmap(QStringLiteral("image"), 72, Theme::instance()->accent()) : app.pixmap(88, 88));
    icon->setAlignment(Qt::AlignCenter);
    outer->addWidget(icon);
    auto *title = new QLabel(QStringLiteral("KwickPhoto"), m_welcome);
    QFont tf = title->font();
    tf.setPointSizeF(tf.pointSizeF() * 2.0);
    tf.setWeight(QFont::DemiBold);
    title->setFont(tf);
    title->setAlignment(Qt::AlignCenter);
    outer->addWidget(title);
    auto *sub = caption(tr("Open a photo or start with a blank canvas. Drop images here to open them."), m_welcome);
    sub->setAlignment(Qt::AlignCenter);
    sub->setWordWrap(true);
    outer->addWidget(sub);
    outer->addSpacing(18);
    auto *buttons = new QHBoxLayout;
    buttons->addStretch(1);
    auto *newBtn = new QPushButton(Theme::instance()->icon(QStringLiteral("new")), tr("New Image…"), m_welcome);
    auto *openBtn = new QPushButton(Theme::instance()->icon(QStringLiteral("open")), tr("Open…"), m_welcome);
    auto *pasteBtn = new QPushButton(Theme::instance()->icon(QStringLiteral("image")), tr("From Clipboard"), m_welcome);
    for (QPushButton *b : {newBtn, openBtn, pasteBtn}) {
        b->setMinimumHeight(Theme::instance()->touch() ? Theme::instance()->target() : 32);
        b->setMinimumWidth(0);
        buttons->addWidget(b);
    }
    openBtn->setDefault(true);
    buttons->addStretch(1);
    outer->addLayout(buttons);
    connect(newBtn, &QPushButton::clicked, this, [this] { newImageDialog(); });
    connect(openBtn, &QPushButton::clicked, this, [this] { action(QStringLiteral("file.open"))->trigger(); });
    connect(pasteBtn, &QPushButton::clicked, this, [this] { pasteAction(true); });
    outer->addSpacing(28);
    auto *recentTitle = caption(tr("Recent"), m_welcome);
    recentTitle->setAlignment(Qt::AlignCenter);
    recentTitle->setObjectName(QStringLiteral("RecentTitle"));
    outer->addWidget(recentTitle);
    auto *recentScroll = new QScrollArea(m_welcome);
    recentScroll->setFrameShape(QFrame::NoFrame);
    recentScroll->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    recentScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    recentScroll->setWidgetResizable(true);
    recentScroll->setFixedHeight(164);
    recentScroll->setMinimumWidth(0);
    recentScroll->viewport()->setAutoFillBackground(false);
    QScroller::grabGesture(recentScroll->viewport(), QScroller::TouchGesture);
    m_recentBox = new QWidget(recentScroll);
    m_recentBox->setAutoFillBackground(false);
    auto *recentLayout = new QHBoxLayout(m_recentBox);
    recentLayout->setContentsMargins(0, 0, 0, 0);
    recentLayout->setAlignment(Qt::AlignHCenter);
    recentScroll->setWidget(m_recentBox);
    outer->addWidget(recentScroll);
    outer->addStretch(3);
}

void MainWindow::refreshRecent()
{
    QSettings s = appSettings();
    QStringList recent = s.value(QStringLiteral("recent")).toStringList();
    QStringList existing;
    for (const QString &p : recent) {
        if (QFileInfo::exists(p)) {
            existing.append(p);
        }
    }
    if (m_recentMenu) {
        m_recentMenu->clear();
        for (const QString &p : existing) {
            QAction *a = m_recentMenu->addAction(QFileInfo(p).fileName());
            a->setToolTip(p);
            connect(a, &QAction::triggered, this, [this, p] { openFile(p); });
        }
        if (!existing.isEmpty()) {
            m_recentMenu->addSeparator();
            connect(m_recentMenu->addAction(tr("Clear Recent")), &QAction::triggered, this, [this] {
                QSettings st = appSettings();
                st.remove(QStringLiteral("recent"));
                refreshRecent();
            });
        }
        m_recentMenu->setEnabled(!existing.isEmpty());
    }
    if (m_recentBox) {
        auto *l = static_cast<QHBoxLayout *>(m_recentBox->layout());
        while (QLayoutItem *item = l->takeAt(0)) {
            delete item->widget();
            delete item;
        }
        for (const QString &p : existing.mid(0, 5)) {
            auto *tile = new RecentTile(p, m_recentBox);
            connect(tile, &QToolButton::clicked, this, [this, p] { openFile(p); });
            l->addWidget(tile);
        }
        if (QWidget *title = m_welcome->findChild<QWidget *>(QStringLiteral("RecentTitle"))) {
            title->setVisible(!existing.isEmpty());
        }
    }
}

void MainWindow::addRecent(const QString &path)
{
    QSettings s = appSettings();
    QStringList recent = s.value(QStringLiteral("recent")).toStringList();
    const QString abs = QFileInfo(path).absoluteFilePath();
    recent.removeAll(abs);
    recent.prepend(abs);
    while (recent.size() > 12) {
        recent.removeLast();
    }
    s.setValue(QStringLiteral("recent"), recent);
    refreshRecent();
}

void MainWindow::applyTheme()
{
    Theme::instance()->applyTo(this);
    for (const char *name : {"LayerList", "HistoryList"}) {
        for (QAbstractScrollArea *area : findChildren<QAbstractScrollArea *>(QString::fromLatin1(name))) {
            area->setFrameShape(QFrame::NoFrame);
            QPalette pal = area->palette();
            pal.setColor(QPalette::Base, palette().color(QPalette::Window));
            area->setPalette(pal);
            area->viewport()->setAutoFillBackground(false);
        }
    }
    for (QAction *a : std::as_const(m_actions)) {
        const QString icon = a->property("kpIcon").toString();
        if (!icon.isEmpty()) {
            a->setIcon(Theme::instance()->icon(icon));
        }
    }
    for (auto it = m_groupButtons.begin(); it != m_groupButtons.end(); ++it) {
        if (Tool *tool = m_editor->toolById(m_groupCurrent.value(it.key()))) {
            it.value()->setIcon(Theme::instance()->icon(tool->iconName()));
        }
    }
    update();
}

void MainWindow::toolChanged(Tool *tool)
{
    for (auto it = m_groupButtons.begin(); it != m_groupButtons.end(); ++it) {
        it.value()->setChecked(tool && tool->group() == it.key());
    }
    if (!tool) {
        return;
    }
    m_groupCurrent.insert(tool->group(), tool->id());
    if (QToolButton *b = m_groupButtons.value(tool->group())) {
        b->setIcon(Theme::instance()->icon(tool->iconName()));
        b->setToolTip(tool->tip());
    }
    m_toolLabel->setText(tool->name());
    QWidget *opts = tool->options(m_options);
    if (m_options->indexOf(opts) < 0) {
        for (SliderField *f : opts->findChildren<SliderField *>()) {
            f->setCompact(true);
        }
        for (DoubleSliderField *f : opts->findChildren<DoubleSliderField *>()) {
            f->setCompact(true);
        }
        m_options->addWidget(opts);
    }
    m_options->setCurrentWidget(opts);
    if (current()) {
        current()->canvas()->setFocus();
    }
}

DocView *MainWindow::current() const
{
    return qobject_cast<DocView *>(m_stack->currentWidget());
}

Document *MainWindow::doc() const
{
    DocView *v = current();
    return v ? v->document() : nullptr;
}

void MainWindow::setCurrentIndex(int index)
{
    if (index < 0) {
        m_stack->setCurrentIndex(0);
        m_editor->setCurrent(nullptr, nullptr);
        m_tabStrip->hide();
    } else {
        m_stack->setCurrentIndex(index + 1);
        DocView *v = current();
        m_editor->setCurrent(v->document(), v->canvas());
        v->canvas()->setFocus();
        m_tabStrip->show();
    }
    updateActions();
    updateTitle();
    updateStatus();
}

DocView *MainWindow::addDocument(Document *document)
{
    auto *view = new DocView(m_editor, document, m_stack);
    view->setRulersVisible(m_rulers);
    CanvasView *canvas = view->canvas();
    canvas->setShowGrid(action(QStringLiteral("view.grid"))->isChecked());
    canvas->setShowPixelGrid(action(QStringLiteral("view.pixelGrid"))->isChecked());
    canvas->setShowGuides(action(QStringLiteral("view.guides"))->isChecked());
    canvas->setSnapping(action(QStringLiteral("view.snap"))->isChecked());
    m_stack->addWidget(view);
    const int index = m_tabs->addTab(document->title());
    m_tabs->setTabToolTip(index, document->path());
    connect(&document->history(), &History::changed, this, [this, document] {
        for (int i = 1; i < m_stack->count(); ++i) {
            auto *v = static_cast<DocView *>(m_stack->widget(i));
            if (v->document() == document) {
                m_tabs->setTabText(i - 1, document->title() + (document->isModified() ? QStringLiteral(" •") : QString()));
            }
        }
        if (document == doc()) {
            updateActions();
            updateTitle();
        }
    });
    connect(document, &Document::titleChanged, this, [this, document] {
        for (int i = 1; i < m_stack->count(); ++i) {
            auto *v = static_cast<DocView *>(m_stack->widget(i));
            if (v->document() == document) {
                m_tabs->setTabText(i - 1, document->title() + (document->isModified() ? QStringLiteral(" •") : QString()));
                m_tabs->setTabToolTip(i - 1, document->path());
            }
        }
        updateTitle();
    });
    connect(document, &Document::activeChanged, this, [this, document] { if (document == doc()) { updateActions(); } });
    connect(document, &Document::structureChanged, this, [this, document] { if (document == doc()) { updateActions(); } });
    connect(document, &Document::selectionChanged, this, [this, document] { if (document == doc()) { updateActions(); } });
    connect(document, &Document::sizeChanged, this, [this] { m_statusTimer.start(); });
    connect(canvas, &CanvasView::zoomChanged, this, [this](qreal z) {
        const qreal pct = z * 100.0;
        m_zoomLabel->setText(pct >= 10 ? QStringLiteral("%1%").arg(qRound(pct)) : QStringLiteral("%1%").arg(pct, 0, 'f', 1));
    });
    connect(canvas, &CanvasView::cursorMoved, this, [this, canvas](const QPointF &pos, bool inside) {
        if (!inside) {
            m_posLabel->clear();
            m_colorLabel->clear();
            return;
        }
        m_posLabel->setText(QStringLiteral("X %1  Y %2").arg(int(std::floor(pos.x()))).arg(int(std::floor(pos.y()))));
        const QImage &img = canvas->merged();
        const QPoint p(int(std::floor(pos.x())), int(std::floor(pos.y())));
        if (img.rect().contains(p)) {
            const QRgb v = qUnpremultiply(img.pixel(p));
            m_colorLabel->setText(QStringLiteral("<span style=\"color:%1\">■</span> %2").arg(QColor(v).name(), QColor(v).name().toUpper()) + (qAlpha(v) < 255 ? QStringLiteral(" · %1%").arg(qAlpha(v) * 100 / 255) : QString()));
        }
    });
    m_tabs->setCurrentIndex(index);
    setCurrentIndex(index);
    QTimer::singleShot(0, canvas, [canvas] {
        canvas->fitToWindow();
        if (canvas->zoom() > 1.0) {
            canvas->actualPixels();
            canvas->centerOn(QPointF(canvas->document()->size().width() / 2.0, canvas->document()->size().height() / 2.0));
        }
    });
    return view;
}

void MainWindow::newImageDialog()
{
    dialogs::NewImageSpec spec;
    const QImage clip = ops::clipboardImage();
    if (!clip.isNull()) {
        spec.size = clip.size();
    }
    if (!dialogs::newImage(this, spec)) {
        return;
    }
    auto *d = new Document(spec.size);
    LayerPtr bg = Layer::pixel(spec.size, spec.background.alpha() == 0 ? tr("Layer 1") : tr("Background"));
    bg->image.fill(qPremultiply(spec.background.rgba()));
    LayerPtr root = Layer::group(QStringLiteral("Root"));
    root->children.push_back(bg);
    d->setRoot(root, spec.size);
    d->setDpi(spec.dpi);
    d->history().setBaseText(tr("New Image"));
    d->history().setBudget(appSettings().value(QStringLiteral("prefs/historyMB"), 2048).toLongLong() * 1024 * 1024);
    addDocument(d);
    if (!spec.name.isEmpty()) {
        m_tabs->setTabText(m_tabs->currentIndex(), spec.name);
    }
}

void MainWindow::pasteAction(bool newDocument)
{
    const QImage img = ops::clipboardImage();
    if (img.isNull()) {
        statusBar()->showMessage(tr("The clipboard has no image"), 3000);
        return;
    }
    if (newDocument || !doc()) {
        io::LoadedImage loaded = io::loadFromImage(img, tr("Pasted Image"));
        auto *d = new Document(loaded.size);
        d->setRoot(loaded.root, loaded.size);
        d->history().setBaseText(tr("Paste"));
        addDocument(d);
        return;
    }
    ops::pasteInto(doc(), img, tr("Pasted Layer"));
}

void MainWindow::openFiles(const QStringList &paths)
{
    for (const QString &p : paths) {
        openFile(p);
    }
}

void MainWindow::openFile(const QString &path)
{
    const QString abs = QFileInfo(path).absoluteFilePath();
    for (int i = 1; i < m_stack->count(); ++i) {
        auto *v = static_cast<DocView *>(m_stack->widget(i));
        if (v->document()->path() == abs) {
            m_tabs->setCurrentIndex(i - 1);
            return;
        }
    }
    if (!QFileInfo::exists(abs)) {
        QMessageBox::warning(this, tr("Can't Open Image"), tr("“%1” doesn't exist.").arg(path));
        return;
    }
    statusBar()->showMessage(tr("Opening %1…").arg(QFileInfo(abs).fileName()));
    QApplication::setOverrideCursor(Qt::BusyCursor);
    auto *watcher = new QFutureWatcher<io::LoadedImage>(this);
    auto *timer = new QElapsedTimer;
    timer->start();
    connect(watcher, &QFutureWatcher<io::LoadedImage>::finished, this, [this, watcher, abs, timer] {
        QApplication::restoreOverrideCursor();
        io::LoadedImage loaded = watcher->result();
        watcher->deleteLater();
        if (trace()) {
            qInfo("kwick-photo: decoded %s in %lld ms", qPrintable(abs), static_cast<long long>(timer->elapsed()));
        }
        finishLoad(abs, std::move(loaded));
        if (trace()) {
            QTimer::singleShot(0, this, [timer, abs] {
                qInfo("kwick-photo: %s ready in %lld ms", qPrintable(abs), static_cast<long long>(timer->elapsed()));
                delete timer;
            });
        } else {
            delete timer;
        }
    });
    watcher->setFuture(QtConcurrent::run([abs] { return io::load(abs); }));
}

void MainWindow::finishLoad(const QString &path, io::LoadedImage &&loaded)
{
    statusBar()->clearMessage();
    if (!loaded.error.isEmpty() || !loaded.root) {
        QMessageBox::warning(this, tr("Can't Open Image"), tr("“%1” couldn't be opened.\n\n%2").arg(QFileInfo(path).fileName(), loaded.error));
        return;
    }
    auto *d = new Document(loaded.size);
    d->setRoot(loaded.root, loaded.size);
    d->setDpi(loaded.dpi);
    d->horizontalGuides() = loaded.horizontalGuides;
    d->verticalGuides() = loaded.verticalGuides;
    d->setPath(path);
    d->setSourceFormat(loaded.format);
    d->history().setBaseText(tr("Open"));
    d->history().setBudget(appSettings().value(QStringLiteral("prefs/historyMB"), 2048).toLongLong() * 1024 * 1024);
    addDocument(d);
    addRecent(path);
}

bool MainWindow::saveOra(Document *d, const QString &path)
{
    io::SaveDocument sd;
    sd.size = d->size();
    sd.root = Document::snapshotTree(d->root());
    sd.merged = current() && current()->document() == d ? current()->canvas()->merged() : d->flatten();
    sd.dpi = d->dpi();
    sd.horizontalGuides = d->horizontalGuides();
    sd.verticalGuides = d->verticalGuides();
    QString error;
    QApplication::setOverrideCursor(Qt::BusyCursor);
    const bool ok = io::saveOra(path, sd, &error);
    QApplication::restoreOverrideCursor();
    if (!ok) {
        QMessageBox::warning(this, tr("Can't Save Image"), tr("“%1” couldn't be saved.\n\n%2").arg(QFileInfo(path).fileName(), error));
    }
    return ok;
}

bool MainWindow::saveDocument(Document *d, bool saveAs)
{
    if (Tool *t = m_editor->tool(); t && t->hasPendingEdit()) {
        t->commit();
    }
    QString path = d->path();
    const QByteArray fmt = path.isEmpty() ? QByteArray() : io::formatForPath(path);
    bool simple = d->root()->children.size() == 1 && d->root()->children.front()->isPixel() && !d->root()->children.front()->hasMask() && d->root()->children.front()->opacity >= 1.0f
                  && d->root()->children.front()->mode == BlendMode::Normal;
    const bool flatOk = !fmt.isEmpty() && fmt != "ora" && io::exportFormats().contains(fmt) && simple;
    if (!saveAs && !path.isEmpty() && (fmt == "ora" || flatOk)) {
        bool ok = false;
        if (fmt == "ora") {
            ok = saveOra(d, path);
        } else {
            io::ExportOptions opts;
            opts.format = fmt;
            opts.quality = appSettings().value(QStringLiteral("prefs/quality"), 92).toInt();
            opts.dpi = d->dpi();
            QString error;
            ok = io::exportImage(path, d->flatten(), opts, &error);
            if (!ok) {
                QMessageBox::warning(this, tr("Can't Save Image"), error);
            }
        }
        if (ok) {
            d->history().setClean();
            removeRecovery(d);
            statusBar()->showMessage(tr("Saved %1").arg(QFileInfo(path).fileName()), 3000);
        }
        return ok;
    }
    QSettings s = appSettings();
    QString suggested;
    if (path.isEmpty()) {
        suggested = s.value(QStringLiteral("dirs/save"), QStandardPaths::writableLocation(QStandardPaths::PicturesLocation)).toString() + QLatin1Char('/') + m_tabs->tabText(m_tabs->currentIndex()).remove(QStringLiteral(" •")) + QStringLiteral(".ora");
    } else {
        const QFileInfo fi(path);
        suggested = fi.absolutePath() + QLatin1Char('/') + fi.completeBaseName() + QStringLiteral(".ora");
    }
    QString target = QFileDialog::getSaveFileName(this, tr("Save Image"), suggested, tr("OpenRaster layered image (*.ora)"));
    if (target.isEmpty()) {
        return false;
    }
    if (!target.endsWith(QStringLiteral(".ora"), Qt::CaseInsensitive)) {
        target += QStringLiteral(".ora");
    }
    s.setValue(QStringLiteral("dirs/save"), QFileInfo(target).absolutePath());
    if (!saveOra(d, target)) {
        return false;
    }
    d->setPath(target);
    d->setSourceFormat("ora");
    d->history().setClean();
    removeRecovery(d);
    addRecent(target);
    statusBar()->showMessage(tr("Saved %1").arg(QFileInfo(target).fileName()), 3000);
    return true;
}

void MainWindow::exportDocument(bool quick)
{
    Q_UNUSED(quick);
    Document *d = doc();
    if (!d) {
        return;
    }
    if (Tool *t = m_editor->tool(); t && t->hasPendingEdit()) {
        t->commit();
    }
    QSettings s = appSettings();
    QStringList filters;
    QHash<QString, QByteArray> byFilter;
    QString selected;
    const QByteArray lastFmt = s.value(QStringLiteral("export/format"), QByteArrayLiteral("png")).toByteArray();
    for (const QByteArray &f : io::exportFormats()) {
        QString ext = QString::fromLatin1(f);
        if (f == "jpeg") {
            ext = QStringLiteral("jpg");
        }
        const QString filter = QStringLiteral("%1 (*.%2)").arg(io::formatLabel(f), ext);
        filters.append(filter);
        byFilter.insert(filter, f);
        if (f == lastFmt) {
            selected = filter;
        }
    }
    const QString base = d->path().isEmpty() ? m_tabs->tabText(m_tabs->currentIndex()).remove(QStringLiteral(" •")) : QFileInfo(d->path()).completeBaseName();
    QString ext = QString::fromLatin1(lastFmt == "jpeg" ? QByteArrayLiteral("jpg") : lastFmt);
    const QString dir = s.value(QStringLiteral("dirs/export"), d->path().isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::PicturesLocation) : QFileInfo(d->path()).absolutePath()).toString();
    QString path = QFileDialog::getSaveFileName(this, tr("Export Image"), dir + QLatin1Char('/') + base + QLatin1Char('.') + ext, filters.join(QStringLiteral(";;")), &selected);
    if (path.isEmpty()) {
        return;
    }
    QByteArray fmt = io::formatForPath(path);
    if (fmt.isEmpty() || !io::exportFormats().contains(fmt)) {
        fmt = byFilter.value(selected, QByteArrayLiteral("png"));
        path += QLatin1Char('.') + QString::fromLatin1(fmt == "jpeg" ? QByteArrayLiteral("jpg") : fmt);
    }
    io::ExportOptions opts;
    opts.format = fmt;
    opts.dpi = d->dpi();
    if (!dialogs::exportOptions(this, d, path, opts)) {
        return;
    }
    QApplication::setOverrideCursor(Qt::BusyCursor);
    QString error;
    const bool ok = io::exportImage(path, d->flatten(), opts, &error);
    QApplication::restoreOverrideCursor();
    if (!ok) {
        QMessageBox::warning(this, tr("Can't Export Image"), error);
        return;
    }
    s.setValue(QStringLiteral("export/format"), fmt);
    s.setValue(QStringLiteral("dirs/export"), QFileInfo(path).absolutePath());
    statusBar()->showMessage(tr("Exported %1 (%2)").arg(QFileInfo(path).fileName(), humanBytes(QFileInfo(path).size())), 4000);
}

bool MainWindow::closeDocument(int index)
{
    auto *view = static_cast<DocView *>(m_stack->widget(index + 1));
    if (!view) {
        return true;
    }
    Document *d = view->document();
    if (d->isModified()) {
        m_tabs->setCurrentIndex(index);
        QMessageBox box(QMessageBox::Warning, tr("Save Changes?"), tr("Do you want to save the changes to “%1”?").arg(d->title()), QMessageBox::Save | QMessageBox::Discard | QMessageBox::Cancel, this);
        box.setInformativeText(tr("Your changes will be lost if you don't save them."));
        box.setDefaultButton(QMessageBox::Save);
        const int r = box.exec();
        if (r == QMessageBox::Cancel) {
            return false;
        }
        if (r == QMessageBox::Save && !saveDocument(d, false)) {
            return false;
        }
    }
    if (doc() == d) {
        if (Tool *t = m_editor->tool(); t && t->hasPendingEdit()) {
            t->cancel();
        }
        m_editor->setCurrent(nullptr, nullptr);
    }
    removeRecovery(d);
    m_stack->removeWidget(view);
    m_tabs->removeTab(index);
    view->deleteLater();
    if (m_tabs->count() == 0) {
        setCurrentIndex(-1);
        refreshRecent();
    } else {
        setCurrentIndex(m_tabs->currentIndex());
    }
    return true;
}

void MainWindow::closeEvent(QCloseEvent *event)
{
    while (m_tabs->count() > 0) {
        if (!closeDocument(m_tabs->count() - 1)) {
            event->ignore();
            return;
        }
    }
    QSettings s = appSettings();
    s.setValue(QStringLiteral("window/geometry"), saveGeometry());
    s.setValue(QStringLiteral("window/sidebar"), m_sideSplit->saveState());
    s.setValue(QStringLiteral("view/rulers"), m_rulers);
    event->accept();
}

void MainWindow::dragEnterEvent(QDragEnterEvent *event)
{
    if (event->mimeData()->hasUrls() || event->mimeData()->hasImage()) {
        event->acceptProposedAction();
    }
}

void MainWindow::dropEvent(QDropEvent *event)
{
    const QMimeData *data = event->mimeData();
    if (data->hasUrls()) {
        QStringList files;
        for (const QUrl &u : data->urls()) {
            if (u.isLocalFile()) {
                files.append(u.toLocalFile());
            }
        }
        openFiles(files);
        event->acceptProposedAction();
        return;
    }
    if (data->hasImage()) {
        const QImage img = qvariant_cast<QImage>(data->imageData());
        if (doc()) {
            ops::pasteInto(doc(), img, tr("Dropped Image"));
        }
        event->acceptProposedAction();
    }
}

bool MainWindow::eventFilter(QObject *watched, QEvent *event)
{
    if (watched == m_zoomLabel && event->type() == QEvent::MouseButtonRelease) {
        action(QStringLiteral("view.actual"))->trigger();
        return true;
    }
    return QMainWindow::eventFilter(watched, event);
}

void MainWindow::changeEvent(QEvent *event)
{
    QMainWindow::changeEvent(event);
}

void MainWindow::resizeEvent(QResizeEvent *event)
{
    QMainWindow::resizeEvent(event);
    updateResponsiveLayout();
}

void MainWindow::updateResponsiveLayout()
{
    const int w = width();
    const bool narrow = w < 960;
    QAction *sideAction = action(QStringLiteral("view.sidebar"));
    if (narrow && !m_wasNarrow) {
        if (m_sidebar && !m_sidebar->isHidden()) {
            m_sidebar->setVisible(false);
            m_autoCollapsed = true;
            if (sideAction) {
                sideAction->setChecked(false);
            }
            if (m_sidebarBtn) {
                m_sidebarBtn->setChecked(false);
            }
        }
    } else if (!narrow && m_wasNarrow && m_autoCollapsed) {
        if (m_sidebar) {
            m_sidebar->setVisible(true);
        }
        m_autoCollapsed = false;
        if (sideAction) {
            sideAction->setChecked(true);
        }
        if (m_sidebarBtn) {
            m_sidebarBtn->setChecked(true);
        }
    }
    m_wasNarrow = narrow;
    if (m_toolLabel) {
        m_toolLabel->setVisible(w >= 720);
    }
    if (m_zoomOutBtn) {
        m_zoomOutBtn->setVisible(w >= 540);
    }
    if (m_zoomInBtn) {
        m_zoomInBtn->setVisible(w >= 540);
    }
    if (m_zoomLabel) {
        m_zoomLabel->setVisible(w >= 640);
    }
    if (m_exportBtn) {
        m_exportBtn->setText(w >= 680 ? tr("Export") : QString());
    }
    if (m_posLabel) {
        m_posLabel->setVisible(w >= 760);
    }
    if (m_colorLabel) {
        m_colorLabel->setVisible(w >= 860);
    }
}

void MainWindow::setRulers(bool on)
{
    m_rulers = on;
    action(QStringLiteral("view.rulers"))->setChecked(on);
    for (int i = 1; i < m_stack->count(); ++i) {
        static_cast<DocView *>(m_stack->widget(i))->setRulersVisible(on);
    }
}

void MainWindow::updateActions()
{
    Document *d = doc();
    const bool has = d != nullptr;
    const LayerPtr layer = has ? d->active() : nullptr;
    const bool pixel = layer && layer->isPixel();
    const bool sel = has && d->hasSelection();
    for (auto it = m_actions.begin(); it != m_actions.end(); ++it) {
        const QString &id = it.key();
        if (id.startsWith(QLatin1String("image.")) || id.startsWith(QLatin1String("layer.")) || id.startsWith(QLatin1String("select.")) || id.startsWith(QLatin1String("view."))
            || id == QLatin1String("file.save") || id == QLatin1String("file.saveAs") || id == QLatin1String("file.export") || id == QLatin1String("file.close")
            || id.startsWith(QLatin1String("edit.")) ) {
            it.value()->setEnabled(has);
        }
    }
    if (has) {
        action(QStringLiteral("edit.undo"))->setEnabled(d->history().canUndo());
        action(QStringLiteral("edit.redo"))->setEnabled(d->history().canRedo());
        action(QStringLiteral("edit.undo"))->setText(d->history().canUndo() ? tr("Undo %1").arg(d->history().undoText()) : tr("Undo"));
        action(QStringLiteral("edit.redo"))->setText(d->history().canRedo() ? tr("Redo %1").arg(d->history().redoText()) : tr("Redo"));
        action(QStringLiteral("layer.mergeDown"))->setEnabled(ops::canMergeDown(d));
        action(QStringLiteral("layer.ungroup"))->setEnabled(layer && layer->isGroup());
        action(QStringLiteral("layer.addMask"))->setEnabled(layer && !layer->hasMask());
        action(QStringLiteral("layer.maskSel"))->setEnabled(layer && !layer->hasMask() && sel);
        action(QStringLiteral("layer.applyMask"))->setEnabled(pixel && layer->hasMask());
        action(QStringLiteral("layer.deleteMask"))->setEnabled(layer && layer->hasMask());
        action(QStringLiteral("layer.invertMask"))->setEnabled(layer && layer->hasMask());
        action(QStringLiteral("layer.editMask"))->setEnabled(layer && layer->hasMask());
        action(QStringLiteral("layer.delete"))->setEnabled(layer != nullptr);
        action(QStringLiteral("layer.duplicate"))->setEnabled(layer != nullptr);
        action(QStringLiteral("select.none"))->setEnabled(sel);
        action(QStringLiteral("select.invert"))->setEnabled(sel);
        action(QStringLiteral("select.grow"))->setEnabled(sel);
        action(QStringLiteral("select.shrink"))->setEnabled(sel);
        action(QStringLiteral("select.feather"))->setEnabled(sel);
        action(QStringLiteral("image.cropSel"))->setEnabled(sel);
        const bool paintable = pixel || (layer && layer->editingMask);
        action(QStringLiteral("edit.fillFg"))->setEnabled(paintable);
        action(QStringLiteral("edit.fillBg"))->setEnabled(paintable);
        action(QStringLiteral("edit.delete"))->setEnabled(paintable);
        action(QStringLiteral("edit.cut"))->setEnabled(pixel);
    } else {
        action(QStringLiteral("edit.undo"))->setText(tr("Undo"));
        action(QStringLiteral("edit.redo"))->setText(tr("Redo"));
    }
    action(QStringLiteral("edit.swap"))->setEnabled(true);
    action(QStringLiteral("edit.resetColors"))->setEnabled(true);
    action(QStringLiteral("edit.paste"))->setEnabled(true);
    action(QStringLiteral("view.sidebar"))->setEnabled(true);
    action(QStringLiteral("view.fullscreen"))->setEnabled(true);
    for (QWidget *w : m_header->findChildren<QWidget *>()) {
        const QString id = w->property("kpAction").toString();
        if (!id.isEmpty()) {
            w->setEnabled(action(id)->isEnabled());
        }
        if (w->property("kpNeedsDoc").toBool()) {
            w->setEnabled(has);
        }
    }
    m_statusTimer.start();
}

void MainWindow::updateTitle()
{
    Document *d = doc();
    if (!d) {
        setWindowTitle(QStringLiteral("KwickPhoto"));
        setWindowModified(false);
        return;
    }
    setWindowTitle(QStringLiteral("%1[*] — KwickPhoto").arg(m_tabs->tabText(m_tabs->currentIndex()).remove(QStringLiteral(" •"))));
    setWindowModified(d->isModified());
}

void MainWindow::updateStatus()
{
    Document *d = doc();
    if (!d) {
        m_sizeLabel->clear();
        m_memLabel->clear();
        m_posLabel->clear();
        m_colorLabel->clear();
        return;
    }
    m_sizeLabel->setText(tr("%1 × %2 px · %3 ppi").arg(d->size().width()).arg(d->size().height()).arg(qRound(d->dpi())));
    qint64 bytes = d->root()->byteCost();
    const int n = int(d->layersTopDown().size());
    m_memLabel->setText((n == 1 ? tr("1 layer") : tr("%1 layers").arg(n)) + QStringLiteral(" · ") + humanBytes(bytes + d->history().usage()));
    if (current()) {
        const qreal pct = current()->canvas()->zoom() * 100.0;
        m_zoomLabel->setText(pct >= 10 ? QStringLiteral("%1%").arg(qRound(pct)) : QStringLiteral("%1%").arg(pct, 0, 'f', 1));
    }
}

void MainWindow::loadPreferences()
{
    QSettings s = appSettings();
    const int minutes = s.value(QStringLiteral("prefs/autosaveMinutes"), 2).toInt();
    if (minutes > 0) {
        m_autosave.start(minutes * 60 * 1000);
    } else {
        m_autosave.stop();
    }
    const qint64 budget = s.value(QStringLiteral("prefs/historyMB"), 2048).toLongLong() * 1024 * 1024;
    for (int i = 1; i < m_stack->count(); ++i) {
        static_cast<DocView *>(m_stack->widget(i))->document()->history().setBudget(budget);
    }
    if (s.contains(QStringLiteral("prefs/pixelGrid"))) {
        action(QStringLiteral("view.pixelGrid"))->setChecked(s.value(QStringLiteral("prefs/pixelGrid")).toBool());
        action(QStringLiteral("view.pixelGrid"))->trigger();
        action(QStringLiteral("view.pixelGrid"))->setChecked(s.value(QStringLiteral("prefs/pixelGrid")).toBool());
    }
}

void MainWindow::autosave()
{
    for (int i = 1; i < m_stack->count(); ++i) {
        Document *d = static_cast<DocView *>(m_stack->widget(i))->document();
        if (!d->isModified()) {
            continue;
        }
        const QString base = recoveryDir() + QLatin1Char('/') + d->recoveryId();
        io::SaveDocument sd;
        sd.size = d->size();
        sd.root = Document::snapshotTree(d->root());
        sd.merged = static_cast<DocView *>(m_stack->widget(i))->canvas()->merged();
        sd.dpi = d->dpi();
        sd.horizontalGuides = d->horizontalGuides();
        sd.verticalGuides = d->verticalGuides();
        QJsonObject meta;
        meta.insert(QStringLiteral("path"), d->path());
        meta.insert(QStringLiteral("title"), d->title());
        meta.insert(QStringLiteral("time"), QDateTime::currentDateTime().toString(Qt::ISODate));
        const QByteArray json = QJsonDocument(meta).toJson();
        (void)QtConcurrent::run([sd, base, json] {
            QString error;
            if (io::saveOra(base + QStringLiteral(".ora.part"), sd, &error)) {
                QFile::remove(base + QStringLiteral(".ora"));
                QFile::rename(base + QStringLiteral(".ora.part"), base + QStringLiteral(".ora"));
                QFile f(base + QStringLiteral(".json"));
                if (f.open(QIODevice::WriteOnly)) {
                    f.write(json);
                }
            }
        });
    }
}

void MainWindow::removeRecovery(Document *d)
{
    const QString base = recoveryDir() + QLatin1Char('/') + d->recoveryId();
    QFile::remove(base + QStringLiteral(".ora"));
    QFile::remove(base + QStringLiteral(".json"));
    QFile::remove(base + QStringLiteral(".ora.part"));
}

void MainWindow::checkRecovery()
{
    const QDir dir(recoveryDir());
    const QStringList files = dir.entryList({QStringLiteral("*.ora")}, QDir::Files, QDir::Time);
    if (files.isEmpty()) {
        return;
    }
    QStringList names;
    for (const QString &f : files) {
        QFile meta(dir.filePath(QFileInfo(f).completeBaseName() + QStringLiteral(".json")));
        QString title = f;
        if (meta.open(QIODevice::ReadOnly)) {
            title = QJsonDocument::fromJson(meta.readAll()).object().value(QStringLiteral("title")).toString(f);
        }
        names.append(title);
    }
    QMessageBox box(QMessageBox::Question, tr("Recover Unsaved Images?"),
                    tr("KwickPhoto closed before %n image(s) were saved. Recover them?", nullptr, int(files.size())), QMessageBox::NoButton, this);
    box.setInformativeText(names.join(QStringLiteral("\n")));
    QPushButton *recover = box.addButton(tr("Recover"), QMessageBox::AcceptRole);
    box.addButton(tr("Discard"), QMessageBox::DestructiveRole);
    box.setDefaultButton(recover);
    box.exec();
    const bool doRecover = box.clickedButton() == recover;
    for (const QString &f : files) {
        const QString full = dir.filePath(f);
        const QString metaPath = dir.filePath(QFileInfo(f).completeBaseName() + QStringLiteral(".json"));
        if (doRecover) {
            io::LoadedImage loaded = io::loadOra(full);
            if (loaded.root) {
                auto *d = new Document(loaded.size);
                d->setRoot(loaded.root, loaded.size);
                d->setDpi(loaded.dpi);
                d->horizontalGuides() = loaded.horizontalGuides;
                d->verticalGuides() = loaded.verticalGuides;
                QFile meta(metaPath);
                if (meta.open(QIODevice::ReadOnly)) {
                    const QJsonObject o = QJsonDocument::fromJson(meta.readAll()).object();
                    const QString p = o.value(QStringLiteral("path")).toString();
                    if (!p.isEmpty()) {
                        d->setPath(p);
                        d->setSourceFormat(io::formatForPath(p));
                    }
                }
                d->history().setBaseText(tr("Recovered"));
                const DocState before = d->captureState();
                d->commitState(before, tr("Recovered"), QStringLiteral("history"));
                addDocument(d);
            }
        }
        QFile::remove(full);
        QFile::remove(metaPath);
    }
}

bool MainWindow::snapshot(const QString &path)
{
    QApplication::processEvents();
    QPixmap pm = grab();
    QWidget *modal = QApplication::activeModalWidget();
    if (!modal) {
        for (QWidget *w : QApplication::topLevelWidgets()) {
            if (w != this && w->isVisible() && qobject_cast<QDialog *>(w)) {
                modal = w;
            }
        }
    }
    if (trace()) {
        qInfo("kwick-photo: snapshot dialog %s", modal ? modal->metaObject()->className() : "none");
    }
    if (modal && modal != this) {
        const QPixmap dlg = modal->grab();
        QPainter p(&pm);
        const QPoint at = mapFromGlobal(modal->mapToGlobal(QPoint(0, 0)));
        const QPoint pos = rect().contains(QRect(at, dlg.size())) ? at : QPoint((width() - dlg.width()) / 2, (height() - dlg.height()) / 3);
        p.fillRect(QRect(pos, dlg.size()).adjusted(-1, -1, 1, 1), QColor(0, 0, 0, 60));
        p.drawPixmap(pos, dlg);
    }
    return pm.save(path);
}

bool MainWindow::triggerAction(const QString &id)
{
    if (QAction *a = action(id)) {
        a->trigger();
        return true;
    }
    return false;
}

}
