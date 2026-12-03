#include "core/brushengine.h"

#include <QElapsedTimer>
#include <QTest>

using namespace kp;

class TestBrush : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void opacityCapWithOverlappingDabs()
    {
        const QSize size(64, 64);
        Coverage cov;
        cov.reset(size);
        for (int i = 0; i < 40; ++i) {
            cov.stamp(QPointF(32, 32), 10, 1.0, 0.5, false);
        }
        QImage base(size, QImage::Format_ARGB32_Premultiplied);
        base.fill(0xffffffffu);
        QImage target = base.copy();
        compositeCoverage(base, target, cov, target.rect(), 0.5f, PaintMode::Paint, 0xff000000u);
        const QRgb center = target.pixel(32, 32);
        QVERIFY(std::abs(qRed(center) - 128) <= 2);
        QCOMPARE(qAlpha(center), 255);
        QCOMPARE(target.pixel(0, 0), base.pixel(0, 0));
    }

    void flowAccumulates()
    {
        Coverage cov;
        cov.reset(QSize(32, 32));
        cov.stamp(QPointF(16, 16), 6, 1.0, 0.3, false);
        const float one = cov.at(16, 16);
        cov.stamp(QPointF(16, 16), 6, 1.0, 0.3, false);
        const float two = cov.at(16, 16);
        QVERIFY(std::abs(one - 0.3f) < 0.01f);
        QVERIFY(std::abs(two - (0.3f + 0.7f * 0.3f)) < 0.01f);
    }

    void hardnessFalloffMonotonic()
    {
        for (float h : {0.0f, 0.3f, 0.8f, 1.0f}) {
            float prev = 2.0f;
            for (float d = 0.0f; d <= 21.0f; d += 0.25f) {
                const float v = brushFalloff(d, 20.0f, h, false);
                QVERIFY(v <= prev + 1e-6f);
                QVERIFY(v >= 0.0f && v <= 1.0f);
                prev = v;
            }
            QCOMPARE(brushFalloff(0.0f, 20.0f, h, false), 1.0f);
            QCOMPARE(brushFalloff(21.0f, 20.0f, h, false), 0.0f);
        }
        QVERIFY(brushFalloff(15.0f, 20.0f, 0.0f, false) < brushFalloff(15.0f, 20.0f, 0.9f, false));
        QCOMPARE(brushFalloff(0.4f, 0.5f, 1.0f, true), 1.0f);
        QCOMPARE(brushFalloff(0.6f, 0.5f, 1.0f, true), 0.0f);
    }

    void spacingIsContinuous()
    {
        Coverage cov;
        cov.reset(QSize(400, 60));
        DabSpacer spacer;
        spacer.begin(QPointF(20, 30), 1.0);
        cov.stamp(QPointF(20, 30), 8, 0.8, 1.0, false);
        int dabs = 1;
        for (int x = 25; x <= 380; x += 17) {
            for (const DabPoint &p : spacer.moveTo(QPointF(x, 30), 1.0, 1.6)) {
                cov.stamp(p.pos, 8, 0.8, 1.0, false);
                ++dabs;
            }
        }
        QVERIFY(dabs > 200);
        for (int x = 20; x <= 368; ++x) {
            QVERIFY2(cov.at(x, 30) > 0.99f, qPrintable(QString::number(x)));
        }
        QCOMPARE(cov.at(200, 50), 0.0f);
    }

    void eraserReducesAlpha()
    {
        const QSize size(32, 32);
        Coverage cov;
        cov.reset(size);
        cov.stamp(QPointF(16, 16), 5, 1.0, 1.0, false);
        QImage base(size, QImage::Format_ARGB32_Premultiplied);
        base.fill(qRgb(200, 100, 50));
        QImage target = base.copy();
        compositeCoverage(base, target, cov, target.rect(), 0.75f, PaintMode::Erase, 0);
        const QRgb c = target.pixel(16, 16);
        QVERIFY(std::abs(qAlpha(c) - 64) <= 2);
        QCOMPARE(target.pixel(2, 2), base.pixel(2, 2));
    }

    void sourceMode()
    {
        const QSize size(32, 32);
        Coverage cov;
        cov.reset(size);
        cov.stamp(QPointF(8, 8), 4, 1.0, 1.0, false);
        QImage base(size, QImage::Format_ARGB32_Premultiplied);
        base.fill(qRgb(0, 0, 0));
        QImage src(size, QImage::Format_ARGB32_Premultiplied);
        src.fill(qRgb(0, 0, 0));
        src.setPixel(18, 18, qRgb(255, 0, 0));
        QImage target = base.copy();
        compositeCoverage(base, target, cov, target.rect(), 1.0f, PaintMode::Source, 0, &src, QPoint(10, 10));
        QCOMPARE(target.pixel(8, 8), qRgb(255, 0, 0));
    }

    void healMatchesTone()
    {
        const QSize size(80, 40);
        QImage img(size, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < 40; ++y) {
            for (int x = 0; x < 80; ++x) {
                const int tex = ((x + y) % 4) * 6;
                img.setPixel(x, y, x < 40 ? qRgb(60 + tex, 60 + tex, 60 + tex) : qRgb(180 + tex, 180 + tex, 180 + tex));
            }
        }
        const QImage patch = healPatch(img, QPoint(-40, 0), img, QRect(50, 10, 20, 20), 6);
        QCOMPARE(patch.size(), QSize(20, 20));
        const int g = qRed(patch.pixel(10, 10));
        QVERIFY2(g > 160, qPrintable(QString::number(g)));
    }

    void benchmarkStroke()
    {
        const QSize size(6000, 4000);
        QImage base(size, QImage::Format_ARGB32_Premultiplied);
        base.fill(qRgb(240, 240, 240));
        QImage target = base.copy();
        Coverage cov;
        cov.reset(size);
        DabSpacer spacer;
        QElapsedTimer timer;
        timer.start();
        QPointF p(500, 2000);
        spacer.begin(p, 1.0);
        int events = 0;
        qint64 worst = 0;
        for (int i = 0; i < 300; ++i) {
            QElapsedTimer ev;
            ev.start();
            const QPointF next(500 + i * 10.0, 2000 + 300 * std::sin(i / 30.0));
            QRect dirty;
            for (const DabPoint &d : spacer.moveTo(next, 1.0, 20.0)) {
                dirty |= cov.stamp(d.pos, 100, 0.7, 0.8, false);
            }
            compositeCoverage(base, target, cov, dirty, 0.9f, PaintMode::Paint, 0xff1060c0u);
            worst = std::max(worst, ev.elapsed());
            ++events;
        }
        qInfo("3000 px stroke, 200 px brush, 6000x4000: %lld ms total, %d events, worst event %lld ms, coverage %lld KB", static_cast<long long>(timer.elapsed()), events,
              static_cast<long long>(worst), static_cast<long long>(cov.bytes() / 1024));
        QVERIFY(timer.elapsed() < 3000);
    }
};

QTEST_GUILESS_MAIN(TestBrush)
#include "test_brush.moc"
