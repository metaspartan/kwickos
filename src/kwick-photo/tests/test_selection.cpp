#include "core/selectionops.h"

#include <QElapsedTimer>
#include <QPainter>
#include <QTest>

using namespace kp;

namespace {

int count(const QImage &mask, int threshold = 128)
{
    int n = 0;
    for (int y = 0; y < mask.height(); ++y) {
        for (int x = 0; x < mask.width(); ++x) {
            n += mask.constScanLine(y)[x] >= threshold;
        }
    }
    return n;
}

QImage twoBlobs()
{
    QImage img(100, 60, QImage::Format_ARGB32_Premultiplied);
    img.fill(qRgba(255, 255, 255, 255));
    QPainter p(&img);
    p.fillRect(QRect(10, 10, 20, 20), QColor(200, 30, 30));
    p.fillRect(QRect(60, 10, 20, 20), QColor(205, 32, 28));
    p.end();
    return img;
}

QImage rectMask(QSize s, QRect r)
{
    QImage m(s, QImage::Format_Grayscale8);
    m.fill(0);
    for (int y = r.top(); y <= r.bottom(); ++y) {
        for (int x = r.left(); x <= r.right(); ++x) {
            m.scanLine(y)[x] = 255;
        }
    }
    return m;
}

double pathArea(const QPainterPath &path)
{
    double area = 0.0;
    for (const QPolygonF &poly : path.toSubpathPolygons()) {
        double a = 0.0;
        for (int i = 0; i < poly.size(); ++i) {
            const QPointF &p = poly[i];
            const QPointF &q = poly[(i + 1) % poly.size()];
            a += p.x() * q.y() - q.x() * p.y();
        }
        area += a / 2.0;
    }
    return std::abs(area);
}

}

class TestSelection : public QObject {
    Q_OBJECT
private Q_SLOTS:
    void wandContiguous()
    {
        const QImage img = twoBlobs();
        const QImage m = magicWand(img, QPoint(15, 15), 16, true, false);
        QCOMPARE(m.format(), QImage::Format_Grayscale8);
        QCOMPARE(count(m), 400);
        QCOMPARE(int(m.constScanLine(15)[65]), 0);
        const QImage g = magicWand(img, QPoint(15, 15), 16, false, false);
        QCOMPARE(count(g), 800);
        const QImage tight = magicWand(img, QPoint(15, 15), 2, false, false);
        QCOMPARE(count(tight), 400);
        const QImage bg = magicWand(img, QPoint(0, 0), 10, true, false);
        QCOMPARE(count(bg), 6000 - 800);
        const QImage aa = magicWand(img, QPoint(15, 15), 16, true, true);
        QVERIFY(aa.constScanLine(20)[9] > 0 && aa.constScanLine(20)[9] < 255);
        QCOMPARE(int(aa.constScanLine(20)[20]), 255);
    }

    void quickSelectBounded()
    {
        QImage img(120, 80, QImage::Format_ARGB32_Premultiplied);
        img.fill(qRgba(240, 240, 240, 255));
        QPainter p(&img);
        p.fillRect(QRect(20, 20, 50, 40), QColor(40, 90, 160));
        p.end();
        const QImage m = quickSelect(img, {QPoint(35, 35), QPoint(50, 40)}, 4, 20, QImage());
        QCOMPARE(int(m.constScanLine(25)[25]), 255);
        QCOMPARE(int(m.constScanLine(55)[65]), 255);
        QCOMPARE(int(m.constScanLine(10)[10]), 0);
        QCOMPARE(int(m.constScanLine(40)[80]), 0);
        QVERIFY(count(m) >= 1900 && count(m) <= 2100);
        const QImage existing = rectMask(img.size(), QRect(90, 5, 10, 10));
        const QImage u = quickSelect(img, {QPoint(30, 30)}, 3, 20, existing);
        QCOMPARE(int(u.constScanLine(8)[95]), 255);
        QCOMPARE(int(u.constScanLine(30)[30]), 255);
    }

    void growShrink()
    {
        const QImage m = rectMask(QSize(60, 60), QRect(20, 20, 20, 20));
        const QImage g = growMask(m, 5);
        QCOMPARE(int(g.constScanLine(30)[15]), 255);
        QCOMPARE(int(g.constScanLine(30)[13]), 0);
        QCOMPARE(int(g.constScanLine(15)[15]), 0);
        const QImage s = growMask(m, -5);
        QCOMPARE(int(s.constScanLine(30)[24]), 0);
        QCOMPARE(int(s.constScanLine(30)[25]), 255);
        QCOMPARE(maskBounds(s), QRect(25, 25, 10, 10));
        QCOMPARE(maskBounds(g), QRect(15, 15, 30, 30));
        QCOMPARE(maskBounds(m), QRect(20, 20, 20, 20));
        QCOMPARE(count(invertMask(m)), 3600 - 400);
        QVERIFY(maskBounds(rectMask(QSize(10, 10), QRect())).isNull());
    }

    void outline()
    {
        const QImage m = rectMask(QSize(50, 40), QRect(5, 7, 30, 20));
        const QPainterPath path = maskOutline(m);
        QCOMPARE(path.boundingRect(), QRectF(5, 7, 30, 20));
        QCOMPARE(pathArea(path), 600.0);
        QCOMPARE(path.elementCount(), 5);
        QImage holed = m;
        for (int y = 12; y < 17; ++y) {
            for (int x = 10; x < 20; ++x) {
                holed.scanLine(y)[x] = 0;
            }
        }
        const QPainterPath hp = maskOutline(holed);
        QCOMPARE(hp.toSubpathPolygons().size(), 2);
        QVERIFY(!hp.contains(QPointF(15, 14)));
        QVERIFY(hp.contains(QPointF(25, 20)));
        const QImage back = pathToMask(m.size(), hp, false);
        QCOMPARE(count(back), 600 - 50);
    }

    void pathAndRange()
    {
        QPainterPath p;
        p.addRect(QRectF(2, 3, 10, 5));
        const QImage m = pathToMask(QSize(20, 20), p, false);
        QCOMPARE(count(m), 50);
        QCOMPARE(maskBounds(m), QRect(2, 3, 10, 5));
        QPainterPath e;
        e.addEllipse(QRectF(0, 0, 20, 20));
        const QImage em = pathToMask(QSize(20, 20), e, true);
        bool partial = false;
        for (int x = 0; x < 20; ++x) {
            partial = partial || (em.constScanLine(10)[x] > 0 && em.constScanLine(10)[x] < 255) || (em.constScanLine(3)[x] > 0 && em.constScanLine(3)[x] < 255);
        }
        QVERIFY(partial);
        const QImage img = twoBlobs();
        const QImage cr = colorRange(img, qRgb(200, 30, 30), 10);
        QCOMPARE(count(cr), 800);
    }

    void timing()
    {
        QImage img(6000, 4000, QImage::Format_ARGB32_Premultiplied);
        img.fill(qRgba(200, 200, 200, 255));
        QPainter p(&img);
        p.setBrush(QColor(20, 40, 200));
        p.setPen(Qt::NoPen);
        p.drawEllipse(QRect(1000, 800, 3000, 2400));
        p.end();
        QElapsedTimer t;
        t.start();
        const QImage m = magicWand(img, QPoint(2500, 2000), 20, true, true);
        qInfo("magic wand 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        t.restart();
        const QPainterPath path = maskOutline(m);
        qInfo("mask outline 6000x4000: %lld ms, %d elements", static_cast<long long>(t.elapsed()), path.elementCount());
        t.restart();
        const QImage g = growMask(m, 12);
        qInfo("grow 12px 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        t.restart();
        const QImage q = quickSelect(img, {QPoint(2400, 2000), QPoint(2600, 2100)}, 20, 20, QImage());
        qInfo("quick select 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        QVERIFY(count(q) > 5000000);
        QVERIFY(!g.isNull());
    }
};

QTEST_GUILESS_MAIN(TestSelection)
#include "test_selection.moc"
