#include "core/filters.h"

#include <QElapsedTimer>
#include <QTest>
#include <cmath>

using namespace kp;

namespace {

QImage flat(int w, int h, QRgb c)
{
    QImage img(w, h, QImage::Format_ARGB32_Premultiplied);
    img.fill(qPremultiply(c));
    return img;
}

quint32 px(const QImage &img, int x, int y)
{
    return reinterpret_cast<const quint32 *>(img.constScanLine(y))[x];
}

double meanChannel(const QImage &img, int shift)
{
    double s = 0.0;
    for (int y = 0; y < img.height(); ++y) {
        for (int x = 0; x < img.width(); ++x) {
            s += (px(img, x, y) >> shift) & 0xff;
        }
    }
    return s / (static_cast<double>(img.width()) * img.height());
}

QImage pattern(int w, int h)
{
    QImage img(w, h, QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < h; ++y) {
        quint32 *row = reinterpret_cast<quint32 *>(img.scanLine(y));
        for (int x = 0; x < w; ++x) {
            row[x] = qRgba((x * 7 + y * 3) & 0xff, (x * y) & 0xff, (x ^ y) & 0xff, 255);
        }
    }
    return img;
}

bool premulValid(const QImage &img)
{
    for (int y = 0; y < img.height(); ++y) {
        for (int x = 0; x < img.width(); ++x) {
            const quint32 p = px(img, x, y);
            const quint32 a = p >> 24;
            if (((p >> 16) & 0xff) > a || ((p >> 8) & 0xff) > a || (p & 0xff) > a) {
                return false;
            }
        }
    }
    return true;
}

}

class TestFilters : public QObject {
    Q_OBJECT
private Q_SLOTS:
    void flatStaysFlat()
    {
        const QImage src = flat(64, 48, qRgba(30, 120, 200, 255));
        for (FilterKind k : {FilterKind::GaussianBlur, FilterKind::BoxBlur, FilterKind::MotionBlur, FilterKind::Sharpen, FilterKind::UnsharpMask,
                             FilterKind::ReduceNoise, FilterKind::Pixelate}) {
            FilterSpec spec;
            spec.kind = k;
            spec.radius = 5;
            const QImage out = applyFilter(src, spec);
            QCOMPARE(out.size(), src.size());
            for (int y = 0; y < out.height(); y += 7) {
                for (int x = 0; x < out.width(); x += 5) {
                    QCOMPARE(px(out, x, y), px(src, x, y));
                }
            }
        }
    }

    void blurPreservesMean()
    {
        const QImage src = pattern(200, 150);
        for (double r : {1.5, 8.0}) {
            FilterSpec spec;
            spec.radius = r;
            const QImage out = applyFilter(src, spec);
            for (int s : {0, 8, 16}) {
                QVERIFY(std::abs(meanChannel(out, s) - meanChannel(src, s)) < 2.5);
            }
            QVERIFY(premulValid(out));
        }
    }

    void gaussianImpulse()
    {
        QImage src = flat(41, 41, 0);
        reinterpret_cast<quint32 *>(src.scanLine(20))[20] = 0xffffffffu;
        for (double r : {1.0, 2.0, 5.0}) {
            FilterSpec spec;
            spec.radius = r;
            QImage big(41, 41, QImage::Format_ARGB32_Premultiplied);
            big.fill(0);
            for (int y = 15; y < 26; ++y) {
                for (int x = 15; x < 26; ++x) {
                    reinterpret_cast<quint32 *>(big.scanLine(y))[x] = 0xffffffffu;
                }
            }
            const QImage out = applyFilter(big, spec);
            double sum = 0.0;
            for (int y = 0; y < 41; ++y) {
                for (int x = 0; x < 41; ++x) {
                    sum += px(out, x, y) >> 24;
                    QCOMPARE(px(out, x, y) >> 24, px(out, 40 - x, y) >> 24);
                    QCOMPARE(px(out, x, y) >> 24, px(out, x, 40 - y) >> 24);
                    QVERIFY(std::abs(int(px(out, x, y) >> 24) - int(px(out, y, x) >> 24)) <= 1);
                }
            }
            QVERIFY2(std::abs(sum - 121.0 * 255.0) < 121.0 * 255.0 * 0.01, qPrintable(QString::number(sum)));
            const QImage imp = applyFilter(src, spec);
            QVERIFY((px(imp, 20, 20) >> 24) >= (px(imp, 21, 20) >> 24));
            QVERIFY((px(imp, 20, 20) >> 24) > 0);
            QCOMPARE(px(imp, 19, 20) >> 24, px(imp, 21, 20) >> 24);
        }
    }

    void boxExact()
    {
        QImage src = flat(5, 1, 0);
        quint32 *row = reinterpret_cast<quint32 *>(src.scanLine(0));
        row[2] = qRgba(90, 90, 90, 255);
        FilterSpec spec;
        spec.kind = FilterKind::BoxBlur;
        spec.radius = 1;
        const QImage out = applyFilter(src, spec);
        QCOMPARE(px(out, 1, 0) >> 24, 85u);
        QCOMPARE(px(out, 2, 0) >> 24, 85u);
        QCOMPARE(px(out, 3, 0) >> 24, 85u);
        QCOMPARE(px(out, 0, 0) >> 24, 0u);
        QCOMPARE((px(out, 2, 0) >> 16) & 0xff, 30u);
    }

    void unsharpIncreasesContrast()
    {
        QImage src(40, 10, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < 10; ++y) {
            for (int x = 0; x < 40; ++x) {
                reinterpret_cast<quint32 *>(src.scanLine(y))[x] = x < 20 ? qRgba(80, 80, 80, 255) : qRgba(160, 160, 160, 255);
            }
        }
        FilterSpec spec;
        spec.kind = FilterKind::UnsharpMask;
        spec.radius = 2;
        spec.amount = 1.5;
        const QImage out = applyFilter(src, spec);
        QVERIFY((px(out, 19, 5) & 0xff) < 80);
        QVERIFY((px(out, 20, 5) & 0xff) > 160);
        QCOMPARE(px(out, 2, 5) & 0xff, 80u);
        spec.threshold = 200;
        const QImage none = applyFilter(src, spec);
        QCOMPARE(px(none, 19, 5), px(src, 19, 5));
        spec.kind = FilterKind::Sharpen;
        spec.amount = 1.0;
        const QImage sh = applyFilter(src, spec);
        QVERIFY((px(sh, 19, 5) & 0xff) < 80);
    }

    void pixelateCells()
    {
        const QImage src = pattern(37, 23);
        FilterSpec spec;
        spec.kind = FilterKind::Pixelate;
        spec.cellSize = 8;
        const QImage out = applyFilter(src, spec);
        for (int cy = 0; cy < 23; cy += 8) {
            for (int cx = 0; cx < 37; cx += 8) {
                const quint32 ref = px(out, cx, cy);
                for (int y = cy; y < std::min(23, cy + 8); ++y) {
                    for (int x = cx; x < std::min(37, cx + 8); ++x) {
                        QCOMPARE(px(out, x, y), ref);
                    }
                }
            }
        }
    }

    void noiseDeterministic()
    {
        const QImage src = flat(64, 64, qRgba(128, 128, 128, 255));
        FilterSpec spec;
        spec.kind = FilterKind::AddNoise;
        spec.amount = 0.2;
        spec.seed = 7;
        const QImage a = applyFilter(src, spec);
        const QImage b = applyFilter(src, spec);
        QCOMPARE(a, b);
        spec.seed = 8;
        const QImage c = applyFilter(src, spec);
        QVERIFY(a != c);
        QVERIFY(a != src);
        spec.monochrome = true;
        const QImage m = applyFilter(src, spec);
        for (int x = 0; x < 64; ++x) {
            const quint32 p = px(m, x, 3);
            QCOMPARE((p >> 16) & 0xff, p & 0xff);
        }
        QVERIFY(std::abs(meanChannel(a, 0) - 128.0) < 3.0);
    }

    void edgeDetectFlat()
    {
        const QImage src = flat(30, 30, qRgba(200, 10, 90, 255));
        FilterSpec spec;
        spec.kind = FilterKind::EdgeDetect;
        spec.amount = 1.0;
        const QImage out = applyFilter(src, spec);
        for (int y = 0; y < 30; ++y) {
            for (int x = 0; x < 30; ++x) {
                QCOMPARE(px(out, x, y), 0xff000000u);
            }
        }
        spec.kind = FilterKind::Emboss;
        const QImage emb = applyFilter(src, spec);
        QCOMPARE(px(emb, 10, 10), qRgba(128, 128, 128, 255));
    }

    void motionDirection()
    {
        QImage src = flat(41, 41, qRgba(0, 0, 0, 255));
        for (int y = 0; y < 41; ++y) {
            reinterpret_cast<quint32 *>(src.scanLine(y))[20] = 0xffffffffu;
        }
        FilterSpec spec;
        spec.kind = FilterKind::MotionBlur;
        spec.angle = 0;
        spec.distance = 9;
        const QImage h = applyFilter(src, spec);
        QVERIFY((px(h, 23, 20) & 0xff) > 0);
        QVERIFY((px(h, 20, 20) & 0xff) < 255);
        spec.angle = 90;
        const QImage v = applyFilter(src, spec);
        QCOMPARE(px(v, 23, 20) & 0xff, 0u);
        QCOMPARE(px(v, 20, 20) & 0xff, 255u);
    }

    void cancelReturnsNull()
    {
        const QImage src = pattern(512, 512);
        std::atomic<bool> cancel{true};
        FilterSpec spec;
        spec.radius = 12;
        QVERIFY(applyFilter(src, spec, &cancel).isNull());
    }

    void featherAndInPlace()
    {
        QImage mask(50, 50, QImage::Format_Grayscale8);
        mask.fill(0);
        for (int y = 10; y < 40; ++y) {
            for (int x = 10; x < 40; ++x) {
                mask.scanLine(y)[x] = 255;
            }
        }
        const QImage f = featherMask(mask, 3.0);
        QCOMPARE(f.format(), QImage::Format_Grayscale8);
        QCOMPARE(int(f.constScanLine(25)[25]), 255);
        QVERIFY(f.constScanLine(25)[10] > 64 && f.constScanLine(25)[10] < 192);
        QImage g = pattern(64, 64);
        gaussianBlurInPlace(g, 2.0);
        QVERIFY(premulValid(g));
        boxBlurInPlace(g, 3);
        QVERIFY(premulValid(g));
    }

    void timing()
    {
        const QImage src = pattern(6000, 4000);
        QElapsedTimer t;
        FilterSpec spec;
        spec.radius = 10;
        t.start();
        QImage out = applyFilter(src, spec);
        qInfo("gaussian blur r10 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        QVERIFY(!out.isNull());
        spec.radius = 2;
        t.restart();
        out = applyFilter(src, spec);
        qInfo("gaussian blur r2 (exact kernel) 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        spec.kind = FilterKind::UnsharpMask;
        spec.radius = 3;
        spec.amount = 1.0;
        t.restart();
        out = applyFilter(src, spec);
        qInfo("unsharp mask r3 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        spec.kind = FilterKind::ReduceNoise;
        spec.radius = 4;
        spec.amount = 0.5;
        t.restart();
        out = applyFilter(src, spec);
        qInfo("reduce noise r4 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        spec.kind = FilterKind::MotionBlur;
        spec.angle = 30;
        spec.distance = 20;
        t.restart();
        out = applyFilter(src, spec);
        qInfo("motion blur 20px 6000x4000: %lld ms", static_cast<long long>(t.elapsed()));
        QVERIFY(!out.isNull());
    }
};

QTEST_GUILESS_MAIN(TestFilters)
#include "test_filters.moc"
