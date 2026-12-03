#include "core/blend.h"
#include "core/document.h"

#include <QTest>
#include <cmath>

using namespace kp;

namespace {

quint32 opaque(int r, int g, int b)
{
    return 0xff000000u | (quint32(r) << 16) | (quint32(g) << 8) | quint32(b);
}

quint32 blendOne(quint32 dst, quint32 src, BlendMode mode, int opacity = 255)
{
    blendSpan(&dst, &src, 1, mode, opacity, nullptr);
    return dst;
}

int channel(quint32 p, int shift)
{
    return int((p >> shift) & 0xff);
}

void expectNear(quint32 got, int r, int g, int b, int a = 255, int tol = 1)
{
    QVERIFY2(std::abs(channel(got, 16) - r) <= tol, qPrintable(QStringLiteral("red %1 vs %2").arg(channel(got, 16)).arg(r)));
    QVERIFY2(std::abs(channel(got, 8) - g) <= tol, qPrintable(QStringLiteral("green %1 vs %2").arg(channel(got, 8)).arg(g)));
    QVERIFY2(std::abs(channel(got, 0) - b) <= tol, qPrintable(QStringLiteral("blue %1 vs %2").arg(channel(got, 0)).arg(b)));
    QVERIFY2(std::abs(channel(got, 24) - a) <= tol, qPrintable(QStringLiteral("alpha %1 vs %2").arg(channel(got, 24)).arg(a)));
}

int ref(double v)
{
    return int(std::lround(std::clamp(v, 0.0, 1.0) * 255.0));
}

}

class TestBlend : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void separableModes_data()
    {
        QTest::addColumn<int>("mode");
        QTest::addColumn<double>("b");
        QTest::addColumn<double>("s");
        QTest::addColumn<double>("expected");
        const double b = 0.6;
        const double s = 0.3;
        QTest::newRow("normal") << int(BlendMode::Normal) << b << s << s;
        QTest::newRow("darken") << int(BlendMode::Darken) << b << s << std::min(b, s);
        QTest::newRow("multiply") << int(BlendMode::Multiply) << b << s << b * s;
        QTest::newRow("colorburn") << int(BlendMode::ColorBurn) << b << s << 1.0 - std::min(1.0, (1.0 - b) / s);
        QTest::newRow("linearburn") << int(BlendMode::LinearBurn) << b << s << std::max(0.0, b + s - 1.0);
        QTest::newRow("lighten") << int(BlendMode::Lighten) << b << s << std::max(b, s);
        QTest::newRow("screen") << int(BlendMode::Screen) << b << s << b + s - b * s;
        QTest::newRow("colordodge") << int(BlendMode::ColorDodge) << b << s << std::min(1.0, b / (1.0 - s));
        QTest::newRow("add") << int(BlendMode::Add) << b << s << std::min(1.0, b + s);
        QTest::newRow("overlay") << int(BlendMode::Overlay) << b << s << (1.0 - 2.0 * (1.0 - b) * (1.0 - s));
        QTest::newRow("softlight") << int(BlendMode::SoftLight) << b << s << b - (1.0 - 2.0 * s) * b * (1.0 - b);
        QTest::newRow("hardlight") << int(BlendMode::HardLight) << b << s << 2.0 * b * s;
        QTest::newRow("linearlight") << int(BlendMode::LinearLight) << b << s << b + 2.0 * s - 1.0;
        QTest::newRow("pinlight") << int(BlendMode::PinLight) << b << s << std::min(b, 2.0 * s);
        QTest::newRow("hardmix") << int(BlendMode::HardMix) << b << s << 0.0;
        QTest::newRow("difference") << int(BlendMode::Difference) << b << s << std::fabs(b - s);
        QTest::newRow("exclusion") << int(BlendMode::Exclusion) << b << s << b + s - 2.0 * b * s;
        QTest::newRow("subtract") << int(BlendMode::Subtract) << b << s << b - s;
        QTest::newRow("divide") << int(BlendMode::Divide) << b << s << 1.0;
        QTest::newRow("vividlight") << int(BlendMode::VividLight) << b << s << 1.0 - std::min(1.0, (1.0 - b) / (2.0 * s));
    }

    void separableModes()
    {
        QFETCH(int, mode);
        QFETCH(double, b);
        QFETCH(double, s);
        QFETCH(double, expected);
        const int bv = ref(b);
        const int sv = ref(s);
        const quint32 got = blendOne(opaque(bv, bv, bv), opaque(sv, sv, sv), BlendMode(mode));
        const int e = ref(expected);
        expectNear(got, e, e, e, 255, 2);
    }

    void normalOverTransparentKeepsSource()
    {
        const quint32 src = 0x80402010u;
        QCOMPARE(blendOne(0u, src, BlendMode::Multiply), src);
        QCOMPARE(blendOne(0u, src, BlendMode::Normal), src);
    }

    void normalAlphaComposite()
    {
        const quint32 dst = opaque(0, 0, 255);
        const quint32 src = 0x80800000u;
        expectNear(blendOne(dst, src, BlendMode::Normal), 128, 0, 127, 255);
    }

    void opacityAndMask()
    {
        const quint32 dst = opaque(0, 0, 0);
        const quint32 src = opaque(255, 255, 255);
        expectNear(blendOne(dst, src, BlendMode::Normal, 0), 0, 0, 0);
        expectNear(blendOne(dst, src, BlendMode::Normal, 128), 128, 128, 128);
        quint32 d[2] = {dst, dst};
        const quint32 s[2] = {src, src};
        const quint8 m[2] = {0, 255};
        blendSpan(d, s, 2, BlendMode::Screen, 255, m);
        expectNear(d[0], 0, 0, 0);
        expectNear(d[1], 255, 255, 255);
    }

    void semiTransparentBackdrop()
    {
        const quint32 dst = 0x80800000u;
        const quint32 src = opaque(0, 255, 0);
        const quint32 got = blendOne(dst, src, BlendMode::Multiply);
        expectNear(got, 0, 128, 0, 255, 1);
    }

    void premultipliedInvariant()
    {
        for (BlendMode mode : layerBlendModes()) {
            for (quint32 a : {0x20u, 0x80u, 0xffu}) {
                for (quint32 ba : {0x10u, 0x90u, 0xffu}) {
                    const quint32 src = (a << 24) | (a << 16) | ((a / 2) << 8) | (a / 3);
                    const quint32 dst = (ba << 24) | ((ba / 4) << 16) | (ba << 8) | (ba / 2);
                    const quint32 got = blendOne(dst, src, mode, 200);
                    const int alpha = channel(got, 24);
                    QVERIFY(channel(got, 16) <= alpha && channel(got, 8) <= alpha && channel(got, 0) <= alpha);
                    QVERIFY(alpha >= int(ba) - 1);
                }
            }
        }
    }

    void nonSeparableModes()
    {
        const quint32 dst = opaque(200, 60, 40);
        const quint32 src = opaque(40, 90, 220);
        const quint32 lum = blendOne(dst, src, BlendMode::Luminosity);
        const double ls = 0.3 * 40 + 0.59 * 90 + 0.11 * 220;
        const double lr = 0.3 * channel(lum, 16) + 0.59 * channel(lum, 8) + 0.11 * channel(lum, 0);
        QVERIFY(std::fabs(ls - lr) < 2.0);
        const quint32 col = blendOne(dst, src, BlendMode::Color);
        const double lb = 0.3 * 200 + 0.59 * 60 + 0.11 * 40;
        const double lc = 0.3 * channel(col, 16) + 0.59 * channel(col, 8) + 0.11 * channel(col, 0);
        QVERIFY(std::fabs(lb - lc) < 2.0);
        QVERIFY(channel(col, 0) > channel(col, 16));
        const quint32 hue = blendOne(opaque(128, 128, 128), src, BlendMode::Hue);
        expectNear(hue, 128, 128, 128, 255, 1);
        const quint32 satur = blendOne(dst, opaque(128, 128, 128), BlendMode::Saturation);
        QVERIFY(std::abs(channel(satur, 16) - channel(satur, 0)) <= 1);
    }

    void keepAlpha()
    {
        quint32 dst = 0x80400000u;
        const quint32 src = 0x80004000u;
        blendSpanKeepAlpha(&dst, &src, 1, BlendMode::Normal, 255, nullptr);
        QCOMPARE(dst, 0x80004000u);
        quint32 empty = 0;
        blendSpanKeepAlpha(&empty, &src, 1, BlendMode::Normal, 255, nullptr);
        QCOMPARE(empty, 0u);
    }

    void keys()
    {
        for (BlendMode mode : layerBlendModes()) {
            QCOMPARE(blendModeFromKey(blendModeKey(mode)), mode);
            QCOMPARE(blendModeFromPsd(blendModePsd(mode)), mode);
            QVERIFY(!blendModeName(mode).isEmpty());
        }
        QCOMPARE(blendModeFromOra(QStringLiteral("svg:multiply")), BlendMode::Multiply);
        QCOMPARE(blendModeFromOra(QStringLiteral("svg:src-over")), BlendMode::Normal);
    }

    void compositorGroupsAndAdjustments()
    {
        const QSize size(4, 2);
        Document doc(size);
        LayerPtr bottom = Layer::pixel(size, QStringLiteral("bottom"));
        bottom->image.fill(QColor(100, 100, 100));
        LayerPtr group = Layer::group(QStringLiteral("group"));
        LayerPtr top = Layer::pixel(size, QStringLiteral("top"));
        top->image.fill(QColor(200, 0, 0));
        top->mode = BlendMode::Multiply;
        group->children.push_back(top);
        LayerPtr root = Layer::group(QStringLiteral("Root"));
        root->children = {bottom, group};
        doc.setRoot(root, size);
        QImage out = doc.flatten();
        expectNear(out.pixel(0, 0), 200 * 100 / 255, 0, 0);
        group->mode = BlendMode::Normal;
        out = doc.flatten();
        expectNear(out.pixel(0, 0), 200, 0, 0);
        group->mode = BlendMode::PassThrough;
        group->opacity = 0.5f;
        out = doc.flatten();
        expectNear(out.pixel(0, 0), (100 + 78) / 2, 50, 50, 255, 2);
        group->visible = false;
        Adjustment inv = Adjustment::defaults(AdjustKind::Invert);
        LayerPtr adj = Layer::adjustmentLayer(inv, QStringLiteral("Invert"));
        root->children.push_back(adj);
        out = doc.flatten();
        expectNear(out.pixel(1, 1), 155, 155, 155);
        adj->mask = QImage(size, QImage::Format_Grayscale8);
        adj->mask.fill(0);
        adj->mask.scanLine(0)[0] = 255;
        out = doc.flatten();
        expectNear(out.pixel(0, 0), 155, 155, 155);
        expectNear(out.pixel(1, 0), 100, 100, 100);
        bottom->previewOffset = QPoint(2, 0);
        out = doc.flatten();
        QCOMPARE(qAlpha(out.pixel(1, 0)), 0);
        QCOMPARE(qAlpha(out.pixel(2, 0)), 255);
    }

    void compositorThreadedMatchesSerial()
    {
        const QSize size(700, 500);
        Document doc(size);
        LayerPtr a = Layer::pixel(size, QStringLiteral("a"));
        LayerPtr b = Layer::pixel(size, QStringLiteral("b"));
        for (int y = 0; y < size.height(); ++y) {
            for (int x = 0; x < size.width(); ++x) {
                a->image.setPixel(x, y, qRgba(x % 256, y % 256, (x + y) % 256, 255));
                b->image.setPixel(x, y, qPremultiply(qRgba((x * 3) % 256, 40, 200, (x + 2 * y) % 256)));
            }
        }
        b->mode = BlendMode::Overlay;
        LayerPtr root = Layer::group(QStringLiteral("Root"));
        root->children = {a, b};
        doc.setRoot(root, size);
        QImage whole = doc.flatten();
        QImage part;
        doc.composite(QRect(13, 17, 50, 40), part);
        QCOMPARE(part, whole.copy(13, 17, 50, 40));
    }

    void benchmarkComposite()
    {
        const QSize size(6000, 4000);
        Document doc(size);
        LayerPtr a = Layer::pixel(size, QStringLiteral("a"));
        a->image.fill(QColor(30, 90, 160));
        LayerPtr b = Layer::pixel(size, QStringLiteral("b"));
        b->image.fill(QColor(200, 120, 20, 128));
        b->mode = BlendMode::SoftLight;
        LayerPtr root = Layer::group(QStringLiteral("Root"));
        root->children = {a, b};
        doc.setRoot(root, size);
        QElapsedTimer t;
        t.start();
        QImage out = doc.flatten();
        qInfo("composite 24MP normal+softlight: %lld ms", static_cast<long long>(t.elapsed()));
        QImage dab;
        t.restart();
        for (int i = 0; i < 1000; ++i) {
            doc.composite(QRect(100 + i, 100, 64, 64), dab);
        }
        qInfo("1000 64x64 dab composites: %lld ms", static_cast<long long>(t.elapsed()));
    }
};

QTEST_GUILESS_MAIN(TestBlend)
#include "test_blend.moc"
