#include "io/imageio.h"
#include "io/zip.h"

#include <QBuffer>
#include <QFile>
#include <QPainter>
#include <QTemporaryDir>
#include <QTest>

using namespace kp;

namespace {

QImage solid(const QSize &size, QRect area, QColor color)
{
    QImage img(size, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);
    QPainter p(&img);
    p.setCompositionMode(QPainter::CompositionMode_Source);
    p.fillRect(area, color);
    p.end();
    return img;
}

QByteArray png(const QImage &img)
{
    QByteArray out;
    QBuffer b(&out);
    b.open(QIODevice::WriteOnly);
    img.save(&b, "png");
    return out;
}

bool samePixels(const QImage &a, const QImage &b, int tolerance)
{
    if (a.size() != b.size()) {
        return false;
    }
    for (int y = 0; y < a.height(); ++y) {
        for (int x = 0; x < a.width(); ++x) {
            const QRgb p = a.pixel(x, y);
            const QRgb q = b.pixel(x, y);
            if (qAbs(qAlpha(p) - qAlpha(q)) > tolerance || qAbs(qRed(p) - qRed(q)) > tolerance || qAbs(qGreen(p) - qGreen(q)) > tolerance
                || qAbs(qBlue(p) - qBlue(q)) > tolerance) {
                return false;
            }
        }
    }
    return true;
}

}

class TestOra : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void roundTrip()
    {
        const QSize size(40, 30);
        auto root = Layer::group(QStringLiteral("Root"));
        auto bg = Layer::pixel(size, QStringLiteral("Background"));
        bg->image = solid(size, QRect(0, 0, 40, 30), QColor(12, 34, 56));
        root->children.push_back(bg);

        auto group = Layer::group(QStringLiteral("Stuff"));
        group->opacity = 0.75f;
        group->expanded = false;
        auto inner = Layer::pixel(size, QStringLiteral("Inner"));
        inner->image = solid(size, QRect(10, 5, 7, 9), QColor(200, 100, 50, 128));
        inner->mode = BlendMode::VividLight;
        inner->locked = true;
        inner->mask = QImage(size, QImage::Format_Grayscale8);
        inner->mask.fill(200);
        inner->mask.scanLine(4)[3] = 17;
        inner->maskEnabled = false;
        group->children.push_back(inner);
        auto hidden = Layer::pixel(size, QStringLiteral("Hidden"));
        hidden->visible = false;
        hidden->mode = BlendMode::Multiply;
        hidden->image = solid(size, QRect(30, 20, 10, 10), QColor(1, 2, 3));
        group->children.push_back(hidden);
        root->children.push_back(group);

        auto iso = Layer::group(QStringLiteral("Isolated"));
        iso->mode = BlendMode::Screen;
        root->children.push_back(iso);

        Adjustment adj = Adjustment::defaults(AdjustKind::Levels);
        adj.inBlack = 12;
        adj.inWhite = 240;
        adj.gamma = 1.4;
        auto adjLayer = Layer::adjustmentLayer(adj, QStringLiteral("Levels"));
        adjLayer->opacity = 0.5f;
        root->children.push_back(adjLayer);

        auto empty = Layer::pixel(size, QStringLiteral("Empty"));
        root->children.push_back(empty);

        io::SaveDocument doc;
        doc.size = size;
        doc.root = root;
        doc.merged = bg->image;
        doc.dpi = 300;
        doc.horizontalGuides = {5, 17};
        doc.verticalGuides = {33};
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("doc.ora"));
        QString error;
        QVERIFY2(io::saveOra(path, doc, &error), qPrintable(error));

        io::ZipReader zip;
        QVERIFY(zip.openFile(path));
        QCOMPARE(zip.names().first(), QStringLiteral("mimetype"));
        QCOMPARE(zip.read(QStringLiteral("mimetype")), QByteArray("image/openraster"));
        QFile raw(path);
        raw.open(QIODevice::ReadOnly);
        const QByteArray head = raw.read(60);
        QCOMPARE(head.mid(30, 8), QByteArray("mimetype"));
        QCOMPARE(head.mid(38, 16), QByteArray("image/openraster"));
        QVERIFY(zip.contains(QStringLiteral("mergedimage.png")));
        QVERIFY(zip.contains(QStringLiteral("Thumbnails/thumbnail.png")));
        QImage stored;
        stored.loadFromData(zip.read(QStringLiteral("data/layer3.png")));
        QCOMPARE(stored.size(), QSize(7, 9));

        const io::LoadedImage back = io::load(path);
        QVERIFY2(back.error.isEmpty(), qPrintable(back.error));
        QVERIFY(back.layered);
        QCOMPARE(back.size, size);
        QCOMPARE(back.dpi, 300.0);
        QCOMPARE(back.horizontalGuides, QList<int>({5, 17}));
        QCOMPARE(back.verticalGuides, QList<int>({33}));
        QCOMPARE(int(back.root->children.size()), 5);

        const LayerPtr b0 = back.root->children[0];
        QCOMPARE(b0->name, QStringLiteral("Background"));
        QVERIFY(samePixels(b0->image, bg->image, 0));

        const LayerPtr g = back.root->children[1];
        QVERIFY(g->isGroup());
        QCOMPARE(g->name, QStringLiteral("Stuff"));
        QCOMPARE(g->mode, BlendMode::PassThrough);
        QVERIFY(qAbs(g->opacity - 0.75f) < 1e-4f);
        QVERIFY(!g->expanded);
        QCOMPARE(int(g->children.size()), 2);
        const LayerPtr in = g->children[0];
        QCOMPARE(in->name, QStringLiteral("Inner"));
        QCOMPARE(in->mode, BlendMode::VividLight);
        QVERIFY(in->locked);
        QVERIFY(in->hasMask());
        QVERIFY(!in->maskEnabled);
        QCOMPARE(int(in->mask.constScanLine(4)[3]), 17);
        QCOMPARE(int(in->mask.constScanLine(0)[0]), 200);
        QCOMPARE(in->image.size(), size);
        QVERIFY(samePixels(in->image, inner->image, 2));
        QCOMPARE(qAlpha(in->image.pixel(9, 5)), 0);
        const LayerPtr hid = g->children[1];
        QVERIFY(!hid->visible);
        QCOMPARE(hid->mode, BlendMode::Multiply);
        QVERIFY(samePixels(hid->image, hidden->image, 0));

        const LayerPtr isoBack = back.root->children[2];
        QVERIFY(isoBack->isGroup());
        QCOMPARE(isoBack->mode, BlendMode::Screen);
        QVERIFY(isoBack->children.empty());

        const LayerPtr a = back.root->children[3];
        QVERIFY(a->isAdjustment());
        QCOMPARE(a->adjustment.kind, AdjustKind::Levels);
        QCOMPARE(a->adjustment.inBlack, 12);
        QCOMPARE(a->adjustment.inWhite, 240);
        QVERIFY(qAbs(a->adjustment.gamma - 1.4) < 1e-9);
        QVERIFY(qAbs(a->opacity - 0.5f) < 1e-4f);

        const LayerPtr e = back.root->children[4];
        QVERIFY(e->isPixel());
        QCOMPARE(e->image.size(), size);
        QCOMPARE(qAlpha(e->image.pixel(0, 0)), 0);
    }

    void foreignFile()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("foreign.ora"));
        QFile f(path);
        QVERIFY(f.open(QIODevice::WriteOnly));
        io::ZipWriter zip(&f);
        zip.add(QStringLiteral("mimetype"), "image/openraster", false);
        const QByteArray xml = "<?xml version='1.0' encoding='UTF-8'?>\n"
                               "<image w=\"20\" h=\"10\">"
                               "<stack>"
                               "<layer src=\"data/a.png\" x=\"15\" y=\"4\" name=\"Offset\" visibility=\"hidden\" composite-op=\"svg:overlay\"/>"
                               "<stack name=\"G\" isolation=\"isolate\"><layer src=\"data/b.png\"/></stack>"
                               "<layer src=\"data/b.png\" opacity=\"0.25\"/>"
                               "</stack></image>";
        zip.add(QStringLiteral("stack.xml"), xml, true);
        QImage a(10, 10, QImage::Format_ARGB32);
        a.fill(qRgba(0, 255, 0, 255));
        QImage b(20, 10, QImage::Format_ARGB32);
        b.fill(qRgba(0, 0, 255, 255));
        zip.add(QStringLiteral("data/a.png"), png(a), true);
        zip.add(QStringLiteral("data/b.png"), png(b), false);
        QVERIFY(zip.finish());
        f.close();

        const io::LoadedImage img = io::load(path);
        QVERIFY2(img.error.isEmpty(), qPrintable(img.error));
        QCOMPARE(img.size, QSize(20, 10));
        QCOMPARE(int(img.root->children.size()), 3);
        const LayerPtr bottom = img.root->children[0];
        QVERIFY(qAbs(bottom->opacity - 0.25f) < 1e-4f);
        QVERIFY(bottom->visible);
        QCOMPARE(bottom->mode, BlendMode::Normal);
        const LayerPtr g = img.root->children[1];
        QVERIFY(g->isGroup());
        QCOMPARE(g->mode, BlendMode::Normal);
        QCOMPARE(int(g->children.size()), 1);
        const LayerPtr top = img.root->children[2];
        QCOMPARE(top->name, QStringLiteral("Offset"));
        QVERIFY(!top->visible);
        QCOMPARE(top->mode, BlendMode::Overlay);
        QCOMPARE(top->image.size(), QSize(20, 10));
        QCOMPARE(top->image.pixel(15, 4), qRgba(0, 255, 0, 255));
        QCOMPARE(top->image.pixel(19, 9), qRgba(0, 255, 0, 255));
        QCOMPARE(qAlpha(top->image.pixel(14, 4)), 0);
        QCOMPARE(qAlpha(top->image.pixel(15, 3)), 0);
    }

    void zipRejectsGarbage()
    {
        io::ZipReader zip;
        QVERIFY(!zip.open(QByteArray("PK\x05\x06garbage", 11)));
        QByteArray fake(100, 0);
        fake.replace(78, 4, QByteArray("PK\x05\x06", 4));
        fake[78 + 10] = char(5);
        fake[78 + 16] = char(0x70);
        QVERIFY(!zip.open(fake));
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("bad.ora"));
        QFile f(path);
        f.open(QIODevice::WriteOnly);
        f.write("PK\x03\x04 not really a zip");
        f.close();
        QVERIFY(!io::load(path).error.isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestOra)
#include "test_ora.moc"
