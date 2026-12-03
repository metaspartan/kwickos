#include "core/resample.h"

#include <QElapsedTimer>
#include <QTest>
#include <cmath>

using namespace kp;

namespace {

quint32 px(const QImage &img, int x, int y)
{
    return reinterpret_cast<const quint32 *>(img.constScanLine(y))[x];
}

QImage pattern(int w, int h)
{
    QImage img(w, h, QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < h; ++y) {
        quint32 *row = reinterpret_cast<quint32 *>(img.scanLine(y));
        for (int x = 0; x < w; ++x) {
            row[x] = qRgba((x * 13) & 0xff, (y * 29) & 0xff, (x * y) & 0xff, 255);
        }
    }
    return img;
}

}

class TestResample : public QObject {
    Q_OBJECT
private Q_SLOTS:
    void flatStaysFlat()
    {
        QImage src(37, 23, QImage::Format_ARGB32_Premultiplied);
        src.fill(qRgba(10, 200, 99, 255));
        for (Resample m : {Resample::Nearest, Resample::Bilinear, Resample::Bicubic, Resample::Lanczos}) {
            for (QSize s : {QSize(80, 50), QSize(9, 7), QSize(37, 60)}) {
                const QImage out = resample(src, s, m);
                QCOMPARE(out.size(), s);
                for (int y = 0; y < s.height(); ++y) {
                    for (int x = 0; x < s.width(); ++x) {
                        QCOMPARE(px(out, x, y), qRgba(10, 200, 99, 255));
                    }
                }
            }
        }
    }

    void downscaleAverages()
    {
        QImage src(64, 64, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < 64; ++y) {
            for (int x = 0; x < 64; ++x) {
                reinterpret_cast<quint32 *>(src.scanLine(y))[x] = ((x + y) & 1) ? 0xffffffffu : 0xff000000u;
            }
        }
        for (Resample m : {Resample::Bilinear, Resample::Bicubic, Resample::Lanczos}) {
            const QImage out = resample(src, QSize(8, 8), m);
            for (int y = 1; y < 7; ++y) {
                for (int x = 1; x < 7; ++x) {
                    const int v = int(px(out, x, y) & 0xff);
                    QVERIFY2(std::abs(v - 128) <= 6, qPrintable(resampleName(m) + QString::number(v)));
                }
            }
        }
    }

    void lanczosClamped()
    {
        QImage src(20, 1, QImage::Format_ARGB32_Premultiplied);
        for (int x = 0; x < 20; ++x) {
            reinterpret_cast<quint32 *>(src.scanLine(0))[x] = x < 10 ? qRgba(0, 0, 0, 255) : qRgba(255, 255, 255, 255);
        }
        const QImage out = resample(src, QSize(77, 3), Resample::Lanczos);
        int lo = 255;
        int hi = 0;
        for (int x = 0; x < 77; ++x) {
            const quint32 p = px(out, x, 1);
            QCOMPARE(p >> 24, 255u);
            lo = std::min(lo, int(p & 0xff));
            hi = std::max(hi, int(p & 0xff));
        }
        QCOMPARE(lo, 0);
        QCOMPARE(hi, 255);
        QImage semi(10, 10, QImage::Format_ARGB32_Premultiplied);
        semi.fill(0);
        reinterpret_cast<quint32 *>(semi.scanLine(5))[5] = qPremultiply(qRgba(255, 0, 0, 100));
        const QImage up = resample(semi, QSize(33, 33), Resample::Lanczos);
        for (int y = 0; y < 33; ++y) {
            for (int x = 0; x < 33; ++x) {
                const quint32 p = px(up, x, y);
                QVERIFY(((p >> 16) & 0xff) <= (p >> 24));
            }
        }
    }

    void transformIdentity()
    {
        const QImage src = pattern(31, 17);
        for (Resample m : {Resample::Nearest, Resample::Bilinear, Resample::Bicubic}) {
            const QImage out = transformImage(src, QTransform(), src.size(), m);
            QCOMPARE(out, src);
        }
        const QImage shifted = transformImage(src, QTransform::fromTranslate(3, 2), src.size(), Resample::Bilinear);
        QCOMPARE(px(shifted, 10, 10), px(src, 7, 8));
        QCOMPARE(px(shifted, 1, 1), 0u);
    }

    void rotate90Nearest()
    {
        const QImage src = pattern(31, 17);
        QTransform t;
        t.translate(17, 0);
        t.rotate(90);
        const QImage out = transformImage(src, t, QSize(17, 31), Resample::Nearest);
        for (int y = 0; y < 31; ++y) {
            for (int x = 0; x < 17; ++x) {
                QCOMPARE(px(out, x, y), px(src, y, 16 - x));
            }
        }
        const QImage bil = transformImage(src, t, QSize(17, 31), Resample::Bilinear);
        QCOMPARE(px(bil, 5, 9), px(src, 9, 11));
    }

    void perspectiveAndMinify()
    {
        const QImage src = pattern(200, 200);
        QTransform p;
        QPolygonF from(QRectF(0, 0, 200, 200));
        QPolygonF to;
        to << QPointF(20, 10) << QPointF(180, 30) << QPointF(170, 190) << QPointF(10, 170);
        QVERIFY(QTransform::quadToQuad(from, to, p));
        const QImage out = transformImage(src, p, QSize(200, 200), Resample::Bicubic);
        QCOMPARE(px(out, 1, 1), 0u);
        QCOMPARE(px(out, 100, 100) >> 24, 255u);
        const QImage small = transformImage(src, QTransform::fromScale(0.1, 0.1), QSize(20, 20), Resample::Bilinear);
        QCOMPARE(px(small, 10, 10) >> 24, 255u);
    }

    void timing()
    {
        const QImage src = pattern(6000, 4000);
        QElapsedTimer t;
        t.start();
        QImage out = resample(src, QSize(3000, 2000), Resample::Lanczos);
        qInfo("lanczos 6000x4000 -> 3000x2000: %lld ms", static_cast<long long>(t.elapsed()));
        t.restart();
        out = resample(src, QSize(1200, 800), Resample::Bicubic);
        qInfo("bicubic 6000x4000 -> 1200x800: %lld ms", static_cast<long long>(t.elapsed()));
        QTransform r;
        r.rotate(17);
        t.restart();
        out = transformImage(src, r, src.size(), Resample::Bilinear);
        qInfo("rotate 17deg bilinear 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        QVERIFY(!out.isNull());
    }
};

QTEST_GUILESS_MAIN(TestResample)
#include "test_resample.moc"
