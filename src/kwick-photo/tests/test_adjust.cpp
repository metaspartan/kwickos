#include "core/adjust.h"

#include <QTest>
#include <vector>

using namespace kp;

namespace {

std::vector<quint32> samples()
{
    std::vector<quint32> v;
    for (int r = 0; r < 256; r += 17) {
        for (int g = 0; g < 256; g += 51) {
            for (int b = 0; b < 256; b += 85) {
                v.push_back(qRgba(r, g, b, 255));
                v.push_back(qPremultiply(qRgba(r, g, b, 128)));
            }
        }
    }
    v.push_back(0);
    return v;
}

quint32 one(const Adjustment &a, QRgb c)
{
    quint32 p = qPremultiply(c);
    PreparedAdjustment(a).apply(&p, 1);
    return p;
}

}

class TestAdjust : public QObject {
    Q_OBJECT
private Q_SLOTS:
    void identityDefaults()
    {
        for (AdjustKind k : adjustmentKinds()) {
            if (k == AdjustKind::Invert || k == AdjustKind::BlackWhite || k == AdjustKind::Posterize || k == AdjustKind::Threshold) {
                continue;
            }
            const Adjustment a = Adjustment::defaults(k);
            PreparedAdjustment prep(a);
            std::vector<quint32> px = samples();
            const std::vector<quint32> orig = px;
            prep.apply(px.data(), static_cast<int>(px.size()));
            for (size_t i = 0; i < px.size(); ++i) {
                const quint32 a8 = orig[i] >> 24;
                for (int s = 0; s < 32; s += 8) {
                    const int d = std::abs(int((px[i] >> s) & 0xff) - int((orig[i] >> s) & 0xff));
                    QVERIFY2(d <= (a8 == 255 ? 1 : 2), qPrintable(adjustmentName(k)));
                }
            }
        }
    }

    void invertTwice()
    {
        const Adjustment a = Adjustment::defaults(AdjustKind::Invert);
        PreparedAdjustment prep(a);
        std::vector<quint32> px = samples();
        const std::vector<quint32> orig = px;
        prep.apply(px.data(), static_cast<int>(px.size()));
        QCOMPARE(px[0], qRgba(255, 255, 255, 255));
        prep.apply(px.data(), static_cast<int>(px.size()));
        for (size_t i = 0; i < px.size(); ++i) {
            if ((orig[i] >> 24) == 255) {
                QCOMPARE(px[i], orig[i]);
            }
            QCOMPARE(px[i] >> 24, orig[i] >> 24);
        }
    }

    void levelsPoints()
    {
        Adjustment a = Adjustment::defaults(AdjustKind::Levels);
        a.inBlack = 50;
        a.inWhite = 200;
        QCOMPARE(one(a, qRgba(50, 49, 200, 255)), qRgba(0, 0, 255, 255));
        QCOMPARE(one(a, qRgba(125, 125, 125, 255)), qRgba(128, 128, 128, 255));
        a.outBlack = 20;
        a.outWhite = 220;
        QCOMPARE(one(a, qRgba(50, 250, 0, 255)), qRgba(20, 220, 20, 255));
        a = Adjustment::defaults(AdjustKind::Levels);
        a.gamma = 2.0;
        QVERIFY(qRed(one(a, qRgba(64, 64, 64, 255))) > 64);
    }

    void curvesThroughPoints()
    {
        Adjustment a = Adjustment::defaults(AdjustKind::Curves);
        a.curves[0] = {QPointF(0, 0), QPointF(64, 100), QPointF(192, 200), QPointF(255, 255)};
        QCOMPARE(qRed(one(a, qRgba(64, 64, 64, 255))), 100);
        QCOMPARE(qGreen(one(a, qRgba(192, 192, 192, 255))), 200);
        a.curves[0] = {};
        a.curves[1] = {QPointF(0, 255), QPointF(255, 0)};
        const QRgb r = one(a, qRgba(0, 10, 10, 255));
        QCOMPARE(qRed(r), 255);
        QCOMPARE(qGreen(r), 10);
        a.curves[1] = {QPointF(0, 0), QPointF(100, 110), QPointF(255, 255)};
        int prev = -1;
        for (int v = 0; v < 256; ++v) {
            const int out = qRed(one(a, qRgba(v, 0, 0, 255)));
            QVERIFY(out >= prev);
            prev = out;
        }
    }

    void hueRotation()
    {
        Adjustment a = Adjustment::defaults(AdjustKind::HueSaturation);
        a.hue = 120;
        QCOMPARE(one(a, qRgba(255, 0, 0, 255)), qRgba(0, 255, 0, 255));
        a.hue = -120;
        QCOMPARE(one(a, qRgba(255, 0, 0, 255)), qRgba(0, 0, 255, 255));
        a.hue = 0;
        a.saturation = -100;
        const QRgb g = one(a, qRgba(200, 50, 50, 255));
        QCOMPARE(qRed(g), qGreen(g));
        QCOMPARE(qGreen(g), qBlue(g));
    }

    void blackWhiteWeights()
    {
        Adjustment a = Adjustment::defaults(AdjustKind::BlackWhite);
        QCOMPARE(one(a, qRgba(255, 0, 0, 255)), qRgba(102, 102, 102, 255));
        QCOMPARE(one(a, qRgba(90, 90, 90, 255)), qRgba(90, 90, 90, 255));
        a.mix[0] = 100;
        QCOMPARE(one(a, qRgba(255, 0, 0, 255)), qRgba(255, 255, 255, 255));
        a.mix[0] = 0;
        QCOMPARE(one(a, qRgba(255, 0, 0, 255)), qRgba(0, 0, 0, 255));
        a.mix[1] = 100;
        QCOMPARE(one(a, qRgba(255, 255, 0, 255)), qRgba(255, 255, 255, 255));
        a.mix[4] = 50;
        QCOMPARE(qRed(one(a, qRgba(0, 0, 255, 255))), 128);
    }

    void otherKinds()
    {
        Adjustment t = Adjustment::defaults(AdjustKind::Threshold);
        QCOMPARE(one(t, qRgba(200, 200, 200, 255)), qRgba(255, 255, 255, 255));
        QCOMPARE(one(t, qRgba(20, 20, 20, 255)), qRgba(0, 0, 0, 255));
        Adjustment p = Adjustment::defaults(AdjustKind::Posterize);
        p.levels = 2;
        QCOMPARE(one(p, qRgba(100, 200, 0, 255)), qRgba(0, 255, 0, 255));
        Adjustment e = Adjustment::defaults(AdjustKind::Exposure);
        e.exposure = 1.0;
        QVERIFY(qRed(one(e, qRgba(100, 100, 100, 255))) > 120);
        Adjustment b = Adjustment::defaults(AdjustKind::BrightnessContrast);
        b.brightness = 50;
        QVERIFY(qRed(one(b, qRgba(100, 100, 100, 255))) > 100);
        b.brightness = 0;
        b.contrast = 50;
        QVERIFY(qRed(one(b, qRgba(60, 60, 60, 255))) < 60);
        Adjustment cb = Adjustment::defaults(AdjustKind::ColorBalance);
        cb.balance[1][0] = 50;
        cb.preserveLuminosity = false;
        const QRgb shifted = one(cb, qRgba(120, 120, 120, 255));
        QVERIFY(qRed(shifted) > 130);
        Adjustment v = Adjustment::defaults(AdjustKind::Vibrance);
        v.vibrance = 80;
        const QRgb vv = one(v, qRgba(140, 120, 110, 255));
        QVERIFY(qRed(vv) - qBlue(vv) > 30);
    }

    void roundTrip()
    {
        Adjustment a = Adjustment::defaults(AdjustKind::Curves);
        a.curves[2] = {QPointF(0, 10), QPointF(128, 140.5), QPointF(255, 250)};
        a.hue = 33;
        a.balance[2][1] = -12.5;
        a.mix[3] = 77;
        a.colorize = true;
        a.levels = 9;
        a.exposure = -1.25;
        const Adjustment b = Adjustment::fromMap(a.toMap());
        QVERIFY(a == b);
        QCOMPARE(adjustmentFromKey(adjustmentKey(AdjustKind::HueSaturation)), AdjustKind::HueSaturation);
        QCOMPARE(adjustmentName(AdjustKind::BlackWhite), QStringLiteral("Black & White"));
        QCOMPARE(adjustmentKinds().size(), 11);
    }

    void alphaPreserved()
    {
        for (AdjustKind k : adjustmentKinds()) {
            Adjustment a = Adjustment::defaults(k);
            a.hue = 40;
            a.brightness = 30;
            a.inBlack = 20;
            a.exposure = 0.5;
            a.vibrance = 30;
            a.balance[0][0] = 30;
            std::vector<quint32> px = samples();
            const std::vector<quint32> orig = px;
            PreparedAdjustment(a).apply(px.data(), static_cast<int>(px.size()));
            for (size_t i = 0; i < px.size(); ++i) {
                QCOMPARE(px[i] >> 24, orig[i] >> 24);
                const quint32 al = px[i] >> 24;
                QVERIFY(((px[i] >> 16) & 0xff) <= al && ((px[i] >> 8) & 0xff) <= al && (px[i] & 0xff) <= al);
            }
        }
    }
};

QTEST_GUILESS_MAIN(TestAdjust)
#include "test_adjust.moc"
