#include "canvasview.h"
#include "core/document.h"
#include "editor.h"
#include "io/imageio.h"
#include "mainwindow.h"
#include "ops.h"
#include "tool.h"

#include <QApplication>
#include <QElapsedTimer>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPlainTextEdit>
#include <QTemporaryDir>
#include <QTest>

using namespace kp;

namespace {

void send(QWidget *w, QEvent::Type type, const QPointF &pos, Qt::MouseButton button, Qt::MouseButtons buttons, Qt::KeyboardModifiers mods)
{
    QMouseEvent e(type, pos, w->mapToGlobal(pos), button, buttons, mods);
    QApplication::sendEvent(w, &e);
}

void drag(CanvasView *c, const QPointF &fromDoc, const QPointF &toDoc, int steps = 12, Qt::KeyboardModifiers mods = Qt::NoModifier)
{
    const QPointF a = c->mapToView(fromDoc);
    const QPointF b = c->mapToView(toDoc);
    send(c, QEvent::MouseButtonPress, a, Qt::LeftButton, Qt::LeftButton, mods);
    for (int i = 1; i <= steps; ++i) {
        send(c, QEvent::MouseMove, a + (b - a) * (double(i) / steps), Qt::NoButton, Qt::LeftButton, mods);
    }
    send(c, QEvent::MouseButtonRelease, b, Qt::LeftButton, Qt::NoButton, mods);
    QApplication::processEvents();
}

void click(CanvasView *c, const QPointF &doc, Qt::KeyboardModifiers mods = Qt::NoModifier)
{
    const QPointF p = c->mapToView(doc);
    send(c, QEvent::MouseButtonPress, p, Qt::LeftButton, Qt::LeftButton, mods);
    send(c, QEvent::MouseButtonRelease, p, Qt::LeftButton, Qt::NoButton, mods);
    QApplication::processEvents();
}

void key(QWidget *w, int k, Qt::KeyboardModifiers mods = Qt::NoModifier)
{
    QTest::keyClick(w, Qt::Key(k), mods);
    QApplication::processEvents();
}

QRgb px(Document *d, const LayerPtr &l, int x, int y)
{
    Q_UNUSED(d);
    return qUnpremultiply(l->image.pixel(x, y));
}

}

class TestUi : public QObject {
    Q_OBJECT

    MainWindow *m_window = nullptr;

    Document *makeDoc(const QSize &size)
    {
        auto *d = new Document(size);
        LayerPtr bg = Layer::pixel(size, QStringLiteral("Background"));
        bg->image.fill(Qt::white);
        LayerPtr root = Layer::group(QStringLiteral("Root"));
        root->children.push_back(bg);
        d->setRoot(root, size);
        m_window->addDocument(d);
        QTest::qWait(50);
        Editor::instance()->canvas()->fitToWindow();
        QApplication::processEvents();
        return d;
    }

    CanvasView *canvas() { return Editor::instance()->canvas(); }
    Editor *editor() { return Editor::instance(); }

private Q_SLOTS:
    void initTestCase()
    {
        m_window = new MainWindow;
        m_window->resize(1400, 900);
        m_window->show();
        QApplication::processEvents();
    }

    void cleanupTestCase()
    {
        delete m_window;
    }

    void brushStrokeAndUndo()
    {
        Document *d = makeDoc(QSize(800, 600));
        editor()->setTool(QStringLiteral("brush"));
        editor()->setForeground(QColor(255, 0, 0));
        LayerPtr bg = d->active();
        drag(canvas(), QPointF(100, 300), QPointF(700, 300), 40);
        const QRgb mid = px(d, bg, 400, 300);
        QVERIFY2(qRed(mid) > 200 && qGreen(mid) < 80, "brush painted red");
        QCOMPARE(px(d, bg, 400, 100), qRgb(255, 255, 255));
        QCOMPARE(d->history().count(), 1);
        d->history().undo();
        QCOMPARE(px(d, d->active(), 400, 300), qRgb(255, 255, 255));
        d->history().redo();
        QVERIFY(qGreen(px(d, d->active(), 400, 300)) < 80);
    }

    void eraserAndPencil()
    {
        Document *d = makeDoc(QSize(400, 300));
        editor()->setTool(QStringLiteral("eraser"));
        drag(canvas(), QPointF(50, 150), QPointF(350, 150), 30);
        QVERIFY(qAlpha(d->active()->image.pixel(200, 150)) < 60);
        editor()->setTool(QStringLiteral("pencil"));
        editor()->setForeground(QColor(0, 0, 255));
        drag(canvas(), QPointF(50, 50), QPointF(350, 50), 30);
        QVERIFY(qBlue(px(d, d->active(), 200, 50)) > 200 && qRed(px(d, d->active(), 200, 50)) < 60);
    }

    void marqueeFillAndDelete()
    {
        Document *d = makeDoc(QSize(600, 400));
        editor()->setTool(QStringLiteral("marquee-rect"));
        drag(canvas(), QPointF(100, 100), QPointF(300, 250), 10);
        QVERIFY(d->hasSelection());
        const QRect b = d->selectionBounds();
        QVERIFY2(std::abs(b.left() - 100) <= 2 && std::abs(b.right() - 300) <= 3, qPrintable(QStringLiteral("%1,%2 %3x%4").arg(b.x()).arg(b.y()).arg(b.width()).arg(b.height())));
        ops::fillSelection(d, QColor(0, 200, 0));
        QCOMPARE(px(d, d->active(), 200, 200), qRgb(0, 200, 0));
        QCOMPARE(px(d, d->active(), 50, 50), qRgb(255, 255, 255));
        ops::invertSelection(d);
        ops::clearSelection(d);
        QCOMPARE(qAlpha(d->active()->image.pixel(50, 50)), 0);
        QCOMPARE(px(d, d->active(), 200, 200), qRgb(0, 200, 0));
        ops::deselect(d);
        QVERIFY(!d->hasSelection());
    }

    void lassoAndWand()
    {
        Document *d = makeDoc(QSize(600, 400));
        d->active()->image.fill(Qt::white);
        for (int y = 100; y < 200; ++y) {
            for (int x = 100; x < 300; ++x) {
                d->active()->image.setPixel(x, y, qRgb(10, 20, 200));
            }
        }
        d->notifyPixels(d->bounds());
        editor()->setTool(QStringLiteral("wand"));
        click(canvas(), QPointF(150, 150));
        QVERIFY(d->hasSelection());
        QVERIFY(std::abs(d->selectionBounds().width() - 200) <= 2);
        ops::deselect(d);
        editor()->setTool(QStringLiteral("lasso"));
        const QPointF a = canvas()->mapToView(QPointF(50, 50));
        const QPointF b = canvas()->mapToView(QPointF(250, 50));
        const QPointF c = canvas()->mapToView(QPointF(250, 250));
        const QPointF e = canvas()->mapToView(QPointF(50, 250));
        send(canvas(), QEvent::MouseButtonPress, a, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
        for (const QPointF &p : {b, c, e}) {
            for (int i = 1; i <= 10; ++i) {
                send(canvas(), QEvent::MouseMove, p, Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
            }
        }
        send(canvas(), QEvent::MouseButtonRelease, e, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
        QApplication::processEvents();
        QVERIFY(d->hasSelection());
        QVERIFY(d->selection().pixelIndex(150, 150) > 128 || qGray(d->selection().pixel(150, 150)) > 128);
    }

    void cropTool()
    {
        Document *d = makeDoc(QSize(800, 600));
        editor()->setTool(QStringLiteral("crop"));
        Tool *t = editor()->tool();
        QVERIFY(t);
        drag(canvas(), QPointF(-60, -60), QPointF(400, 300), 10);
        if (!t->hasPendingEdit()) {
            drag(canvas(), QPointF(800, 600), QPointF(400, 300), 10);
        }
        QVERIFY(t->hasPendingEdit());
        key(canvas(), Qt::Key_Return);
        QVERIFY2(d->size().width() < 800 && d->size().height() < 600, qPrintable(QStringLiteral("%1x%2").arg(d->size().width()).arg(d->size().height())));
        d->history().undo();
        QCOMPARE(d->size(), QSize(800, 600));
    }

    void moveTool()
    {
        Document *d = makeDoc(QSize(400, 300));
        LayerPtr l = ops::newLayer(d);
        for (int y = 10; y < 20; ++y) {
            for (int x = 10; x < 20; ++x) {
                l->image.setPixel(x, y, qRgb(255, 0, 0));
            }
        }
        d->notifyPixels(d->bounds());
        editor()->setTool(QStringLiteral("move"));
        drag(canvas(), QPointF(15, 15), QPointF(115, 65), 10);
        QCOMPARE(qAlpha(d->active()->image.pixel(15, 15)), 0);
        QCOMPARE(d->active()->image.pixel(115, 65), qRgb(255, 0, 0));
        d->history().undo();
        QCOMPARE(d->active()->image.pixel(15, 15), qRgb(255, 0, 0));
    }

    void transformTool()
    {
        Document *d = makeDoc(QSize(400, 300));
        LayerPtr l = ops::newLayer(d);
        for (int y = 100; y < 200; ++y) {
            for (int x = 100; x < 200; ++x) {
                l->image.setPixel(x, y, qRgb(0, 0, 255));
            }
        }
        d->notifyPixels(d->bounds());
        editor()->setTool(QStringLiteral("transform"));
        QApplication::processEvents();
        drag(canvas(), QPointF(150, 150), QPointF(200, 150), 10);
        key(canvas(), Qt::Key_Return);
        LayerPtr a = d->active();
        QVERIFY2(qAlpha(a->image.pixel(120, 150)) < 40, "moved away from the old place");
        QVERIFY2(qBlue(qUnpremultiply(a->image.pixel(230, 150))) > 200 && qAlpha(a->image.pixel(230, 150)) > 200, "moved to the new place");
    }

    void textAndShapes()
    {
        Document *d = makeDoc(QSize(600, 400));
        const size_t before = d->root()->children.size();
        editor()->setTool(QStringLiteral("shape-rect"));
        editor()->setForeground(QColor(255, 128, 0));
        drag(canvas(), QPointF(50, 50), QPointF(250, 200), 10);
        QCOMPARE(d->root()->children.size(), before + 1);
        QVERIFY(qAlpha(d->active()->image.pixel(150, 120)) > 200);
        editor()->setTool(QStringLiteral("text"));
        click(canvas(), QPointF(300, 300));
        QApplication::processEvents();
        auto *edit = canvas()->findChild<QPlainTextEdit *>();
        QVERIFY(edit);
        edit->setFocus();
        QTest::keyClicks(edit, QStringLiteral("Hello"));
        editor()->tool()->commit();
        QApplication::processEvents();
        QCOMPARE(d->root()->children.size(), before + 2);
        QVERIFY(d->active()->name.contains(QStringLiteral("Hello")));
        int ink = 0;
        for (int y = 0; y < 400; ++y) {
            for (int x = 0; x < 600; ++x) {
                ink += qAlpha(d->active()->image.pixel(x, y)) > 0;
            }
        }
        QVERIFY(ink > 20);
    }

    void gradientAndBucket()
    {
        Document *d = makeDoc(QSize(400, 200));
        editor()->setForeground(Qt::black);
        editor()->setBackground(Qt::white);
        editor()->setTool(QStringLiteral("gradient"));
        drag(canvas(), QPointF(0, 100), QPointF(400, 100), 10);
        const int l = qGray(px(d, d->active(), 20, 100));
        const int r = qGray(px(d, d->active(), 380, 100));
        QVERIFY2(l < 60 && r > 190, qPrintable(QStringLiteral("%1 %2").arg(l).arg(r)));
        d->active()->image.fill(Qt::white);
        d->notifyPixels(d->bounds());
        editor()->setTool(QStringLiteral("bucket"));
        editor()->setForeground(QColor(20, 160, 90));
        click(canvas(), QPointF(200, 100));
        QCOMPARE(px(d, d->active(), 10, 10), qRgb(20, 160, 90));
    }

    void cloneAndRetouch()
    {
        Document *d = makeDoc(QSize(400, 300));
        for (int y = 0; y < 300; ++y) {
            for (int x = 0; x < 200; ++x) {
                d->active()->image.setPixel(x, y, qRgb(200, 30, 30));
            }
        }
        d->notifyPixels(d->bounds());
        editor()->setTool(QStringLiteral("clone"));
        click(canvas(), QPointF(100, 150), Qt::AltModifier);
        drag(canvas(), QPointF(300, 150), QPointF(320, 150), 6);
        QVERIFY(qGreen(px(d, d->active(), 305, 150)) < 120);
        for (const char *id : {"heal", "smudge", "blur", "sharpen"}) {
            editor()->setTool(QString::fromLatin1(id));
            const int n = d->history().count();
            drag(canvas(), QPointF(180, 150), QPointF(220, 150), 8);
            QVERIFY2(d->history().count() >= n, id);
        }
    }

    void layerOpsAndUndoAll()
    {
        Document *d = makeDoc(QSize(300, 200));
        const int base = d->history().count();
        ops::newLayer(d);
        ops::duplicate(d);
        ops::groupActive(d);
        ops::addAdjustment(d, AdjustKind::Invert);
        QCOMPARE(qRed(d->flatten().pixel(5, 5)), 0);
        ops::addMask(d, false, true);
        QCOMPARE(qRed(d->flatten().pixel(5, 5)), 255);
        ops::flatten(d);
        QCOMPARE(int(d->root()->children.size()), 1);
        while (d->history().count() > base && d->history().canUndo()) {
            d->history().undo();
        }
        QCOMPARE(int(d->root()->children.size()), 1);
        QCOMPARE(d->active()->name, QStringLiteral("Background"));
    }

    void imageOps()
    {
        Document *d = makeDoc(QSize(300, 200));
        ops::rotateImage(d, 90);
        QCOMPARE(d->size(), QSize(200, 300));
        ops::resizeImage(d, QSize(100, 150), Resample::Lanczos);
        QCOMPARE(d->size(), QSize(100, 150));
        ops::resizeCanvas(d, QSize(120, 170), QPoint(10, 10), QColor(Qt::black));
        QCOMPARE(d->size(), QSize(120, 170));
        QCOMPARE(px(d, d->active(), 2, 2), qRgb(0, 0, 0));
        ops::flipImage(d, Qt::Horizontal);
        for (int i = 0; i < 4; ++i) {
            d->history().undo();
        }
        QCOMPARE(d->size(), QSize(300, 200));
    }

    void saveAndReopenOra()
    {
        Document *d = makeDoc(QSize(320, 240));
        LayerPtr l = ops::newLayer(d, QStringLiteral("Paint"));
        l->image.fill(qPremultiply(qRgba(0, 0, 255, 128)));
        l->mode = BlendMode::Multiply;
        ops::addAdjustment(d, AdjustKind::Levels);
        QTemporaryDir dir;
        io::SaveDocument sd;
        sd.size = d->size();
        sd.root = Document::snapshotTree(d->root());
        sd.merged = d->flatten();
        QString error;
        const QString path = dir.filePath(QStringLiteral("t.ora"));
        QVERIFY2(io::saveOra(path, sd, &error), qPrintable(error));
        io::LoadedImage back = io::load(path);
        QVERIFY(back.root);
        QCOMPARE(int(back.root->children.size()), 3);
        QCOMPARE(back.root->children[1]->mode, BlendMode::Multiply);
        QCOMPARE(back.root->children[2]->kind, LayerKind::Adjustment);
    }

    void zoomAndPan()
    {
        makeDoc(QSize(4000, 3000));
        CanvasView *c = canvas();
        c->fitToWindow();
        const qreal fit = c->zoom();
        QVERIFY(fit < 0.5);
        c->setZoom(1.0);
        QCOMPARE(c->zoom(), 1.0);
        QWheelEvent wheel(QPointF(100, 100), c->mapToGlobal(QPointF(100, 100)), QPoint(), QPoint(0, 120), Qt::NoButton, Qt::ControlModifier, Qt::NoScrollPhase, false);
        QApplication::sendEvent(c, &wheel);
        QVERIFY(c->zoom() > 1.0);
        c->setRotation(30);
        QCOMPARE(c->rotation(), 30.0);
        c->setRotation(0);
        QElapsedTimer t;
        t.start();
        for (int i = 0; i < 20; ++i) {
            c->setZoom(0.1 + i * 0.05);
            c->repaint();
        }
        qInfo("20 zoomed repaints of a 12 MP canvas: %lld ms", static_cast<long long>(t.elapsed()));
    }
};

QTEST_MAIN(TestUi)
#include "test_ui.moc"
