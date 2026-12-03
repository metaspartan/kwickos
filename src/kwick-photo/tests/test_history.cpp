#include "core/document.h"

#include <QSignalSpy>
#include <QTest>

using namespace kp;

namespace {

Document *makeDoc(QObject *parent)
{
    const QSize size(64, 48);
    auto *doc = new Document(size, parent);
    LayerPtr bg = Layer::pixel(size, QStringLiteral("Background"));
    bg->image.fill(Qt::white);
    LayerPtr root = Layer::group(QStringLiteral("Root"));
    root->children.push_back(bg);
    doc->setRoot(root, size);
    return doc;
}

}

class TestHistory : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void patchUndoRedo()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        LayerPtr bg = doc->active();
        const QRect r(10, 10, 8, 8);
        const QImage before = bg->image.copy(r);
        for (int y = r.top(); y <= r.bottom(); ++y) {
            for (int x = r.left(); x <= r.right(); ++x) {
                bg->image.setPixel(x, y, qRgb(255, 0, 0));
            }
        }
        doc->commitPatch(bg, false, r, before, QStringLiteral("Brush"));
        QVERIFY(doc->isModified());
        QCOMPARE(doc->history().count(), 1);
        doc->history().undo();
        QCOMPARE(doc->active()->image.pixel(12, 12), qRgb(255, 255, 255));
        QVERIFY(!doc->isModified());
        doc->history().redo();
        QCOMPARE(doc->active()->image.pixel(12, 12), qRgb(255, 0, 0));
    }

    void structuralUndo()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        const DocState before = doc->captureState();
        LayerPtr layer = Layer::pixel(doc->size(), QStringLiteral("Layer 1"));
        layer->image.fill(qRgb(0, 0, 255));
        doc->root()->children.push_back(layer);
        doc->setActive(layer);
        doc->commitState(before, QStringLiteral("New Layer"));
        QCOMPARE(doc->root()->children.size(), size_t(2));
        QCOMPARE(doc->flatten().pixel(0, 0), qRgb(0, 0, 255));
        doc->history().undo();
        QCOMPARE(doc->root()->children.size(), size_t(1));
        QCOMPARE(doc->flatten().pixel(0, 0), qRgb(255, 255, 255));
        QCOMPARE(doc->active()->name, QStringLiteral("Background"));
        doc->history().redo();
        QCOMPARE(doc->root()->children.size(), size_t(2));
        QCOMPARE(doc->active()->name, QStringLiteral("Layer 1"));
        doc->active()->opacity = 0.5f;
        doc->history().undo();
        doc->history().redo();
        QCOMPARE(doc->active()->opacity, 1.0f);
    }

    void snapshotsAreIndependent()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        const DocState before = doc->captureState();
        doc->active()->name = QStringLiteral("Renamed");
        doc->active()->image.fill(qRgb(1, 2, 3));
        doc->commitState(before, QStringLiteral("Rename"));
        doc->history().undo();
        QCOMPARE(doc->active()->name, QStringLiteral("Background"));
        QCOMPARE(doc->active()->image.pixel(0, 0), qRgb(255, 255, 255));
        doc->active()->image.fill(qRgb(9, 9, 9));
        doc->history().redo();
        QCOMPARE(doc->active()->image.pixel(0, 0), qRgb(1, 2, 3));
        doc->history().undo();
        QCOMPARE(doc->active()->image.pixel(0, 0), qRgb(255, 255, 255));
    }

    void branchDiscardsRedo()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        for (int i = 0; i < 3; ++i) {
            const DocState before = doc->captureState();
            doc->root()->children.push_back(Layer::pixel(doc->size(), QStringLiteral("L%1").arg(i)));
            doc->commitState(before, QStringLiteral("Add %1").arg(i));
        }
        doc->history().jumpTo(1);
        QCOMPARE(doc->root()->children.size(), size_t(2));
        QVERIFY(doc->history().canRedo());
        const DocState before = doc->captureState();
        doc->root()->children.push_back(Layer::pixel(doc->size(), QStringLiteral("X")));
        doc->commitState(before, QStringLiteral("Add X"));
        QVERIFY(!doc->history().canRedo());
        QCOMPARE(doc->history().count(), 2);
        doc->history().jumpTo(0);
        QCOMPARE(doc->root()->children.size(), size_t(1));
    }

    void mergeSliderChanges()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        for (int i = 0; i < 5; ++i) {
            const DocState before = doc->captureState();
            doc->active()->opacity = 1.0f - 0.1f * float(i + 1);
            doc->commitState(before, QStringLiteral("Opacity"), QString(), QStringLiteral("opacity:%1").arg(doc->active()->uid));
        }
        QCOMPARE(doc->history().count(), 1);
        doc->history().undo();
        QCOMPARE(doc->active()->opacity, 1.0f);
        doc->history().redo();
        QVERIFY(std::abs(doc->active()->opacity - 0.5f) < 1e-5f);
    }

    void budgetDropsOldest()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        doc->history().setBudget(64 * 1024 * 1024);
        const QSize big(2048, 2048);
        for (int i = 0; i < 12; ++i) {
            const DocState before = doc->captureState();
            LayerPtr l = Layer::pixel(doc->size(), QStringLiteral("L"));
            l->image = QImage(big, QImage::Format_ARGB32_Premultiplied);
            l->image.fill(qRgb(i, i, i));
            const QImage pre = l->image.copy(0, 0, 2048, 2048);
            doc->root()->children.push_back(l);
            doc->commitState(before, QStringLiteral("Add"));
            LayerPtr live = doc->root()->children.back();
            live->image.fill(qRgb(255 - i, 0, 0));
            doc->commitPatch(live, false, QRect(0, 0, 2048, 2048), pre, QStringLiteral("Fill"));
        }
        QVERIFY(doc->history().usage() <= doc->history().budget());
        QVERIFY(doc->history().dropped() > 0);
        while (doc->history().canUndo()) {
            doc->history().undo();
        }
        QVERIFY(doc->root()->children.size() >= 1);
    }

    void selectionUndo()
    {
        QObject owner;
        Document *doc = makeDoc(&owner);
        QImage mask(doc->size(), QImage::Format_Grayscale8);
        mask.fill(0);
        for (int y = 5; y < 15; ++y) {
            for (int x = 5; x < 25; ++x) {
                mask.scanLine(y)[x] = 255;
            }
        }
        doc->changeSelection(mask, QStringLiteral("Rectangle Select"));
        QVERIFY(doc->hasSelection());
        QCOMPARE(doc->selectionBounds(), QRect(5, 5, 20, 10));
        doc->history().undo();
        QVERIFY(!doc->hasSelection());
        doc->history().redo();
        QCOMPARE(doc->selectionBounds(), QRect(5, 5, 20, 10));
    }
};

QTEST_GUILESS_MAIN(TestHistory)
#include "test_history.moc"
