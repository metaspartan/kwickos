#include "io/imageio.h"

#include <QDir>
#include <QFile>
#include <QTemporaryDir>
#include <QTest>
#include <functional>

using namespace kp;

namespace {

void be16(QByteArray &b, quint16 v)
{
    b.append(char(v >> 8));
    b.append(char(v & 0xff));
}

void be32(QByteArray &b, quint32 v)
{
    be16(b, quint16(v >> 16));
    be16(b, quint16(v & 0xffff));
}

struct TChannel {
    qint16 id;
    QByteArray data;
};

struct TLayer {
    QRect rect;
    QList<TChannel> channels;
    QByteArray blend = "norm";
    quint8 opacity = 255;
    quint8 flags = 0;
    QString name;
    int section = 0;
    QByteArray sectionBlend;
    QRect maskRect;
    quint8 maskDefault = 0;
};

QByteArray plane(int w, int h, int depth, const std::function<int(int, int)> &value)
{
    QByteArray out;
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            const int v = value(x, y);
            if (depth == 16) {
                be16(out, quint16(v * 257));
            } else {
                out.append(char(v));
            }
        }
    }
    return out;
}

QByteArray header(int w, int h, int channels, int depth, int mode)
{
    QByteArray b("8BPS");
    be16(b, 1);
    b.append(QByteArray(6, 0));
    be16(b, quint16(channels));
    be32(b, quint32(h));
    be32(b, quint32(w));
    be16(b, quint16(depth));
    be16(b, quint16(mode));
    be32(b, 0);
    QByteArray res("8BIM");
    be16(res, 0x03ED);
    be16(res, 0);
    be32(res, 16);
    be32(res, 150u << 16);
    be16(res, 1);
    be16(res, 1);
    be32(res, 150u << 16);
    be16(res, 1);
    be16(res, 1);
    be32(b, quint32(res.size()));
    b.append(res);
    return b;
}

QByteArray writePsd(int w, int h, int depth, const QList<TLayer> &layers, const QByteArray &merged)
{
    QByteArray b = header(w, h, 4, depth, 3);
    QByteArray li;
    be16(li, quint16(layers.size()));
    for (const TLayer &l : layers) {
        be32(li, quint32(l.rect.top()));
        be32(li, quint32(l.rect.left()));
        be32(li, quint32(l.rect.top() + l.rect.height()));
        be32(li, quint32(l.rect.left() + l.rect.width()));
        be16(li, quint16(l.channels.size()));
        for (const TChannel &c : l.channels) {
            be16(li, quint16(c.id));
            be32(li, quint32(c.data.size() + 2));
        }
        li.append("8BIM");
        li.append(l.blend);
        li.append(char(l.opacity));
        li.append(char(0));
        li.append(char(l.flags));
        li.append(char(0));
        QByteArray extra;
        if (!l.maskRect.isNull()) {
            be32(extra, 20);
            be32(extra, quint32(l.maskRect.top()));
            be32(extra, quint32(l.maskRect.left()));
            be32(extra, quint32(l.maskRect.top() + l.maskRect.height()));
            be32(extra, quint32(l.maskRect.left() + l.maskRect.width()));
            extra.append(char(l.maskDefault));
            extra.append(char(0));
            extra.append(QByteArray(2, 0));
        } else {
            be32(extra, 0);
        }
        be32(extra, 0);
        const QByteArray latin = l.name.toLatin1();
        QByteArray pascal;
        pascal.append(char(latin.size()));
        pascal.append(latin);
        while (pascal.size() % 4) {
            pascal.append(char(0));
        }
        extra.append(pascal);
        extra.append("8BIMluni");
        QByteArray uni;
        be32(uni, quint32(l.name.size()));
        for (QChar c : l.name) {
            be16(uni, c.unicode());
        }
        while (uni.size() % 4) {
            uni.append(char(0));
        }
        be32(extra, quint32(uni.size()));
        extra.append(uni);
        if (l.section) {
            extra.append("8BIMlsct");
            QByteArray sec;
            be32(sec, quint32(l.section));
            if (!l.sectionBlend.isEmpty()) {
                sec.append("8BIM");
                sec.append(l.sectionBlend);
            }
            be32(extra, quint32(sec.size()));
            extra.append(sec);
        }
        be32(li, quint32(extra.size()));
        li.append(extra);
    }
    for (const TLayer &l : layers) {
        for (const TChannel &c : l.channels) {
            be16(li, 0);
            li.append(c.data);
        }
    }
    if (li.size() % 2) {
        li.append(char(0));
    }
    QByteArray lm;
    if (!layers.isEmpty()) {
        be32(lm, quint32(li.size()));
        lm.append(li);
        be32(lm, 0);
    }
    be32(b, quint32(lm.size()));
    b.append(lm);
    be16(b, 0);
    b.append(merged);
    return b;
}

QString writeTemp(const QTemporaryDir &dir, const QString &name, const QByteArray &data)
{
    const QString path = dir.filePath(name);
    QFile f(path);
    f.open(QIODevice::WriteOnly);
    f.write(data);
    return path;
}

QRgb px(const LayerPtr &layer, int x, int y)
{
    return qUnpremultiply(layer->image.pixel(x, y));
}

}

class TestPsd : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void sampleRle()
    {
        const io::LoadedImage img = io::load(QStringLiteral(KP_TEST_DATA "/sample.psd"));
        QVERIFY2(img.error.isEmpty(), qPrintable(img.error));
        QVERIFY(img.layered);
        QCOMPARE(img.size, QSize(64, 48));
        QCOMPARE(int(img.root->children.size()), 3);
        const LayerPtr bg = img.root->children[0];
        const LayerPtr red = img.root->children[1];
        const LayerPtr blue = img.root->children[2];
        QCOMPARE(bg->name, QStringLiteral("Background"));
        QCOMPARE(red->name, QStringLiteral("Red Box"));
        QCOMPARE(blue->name, QStringLiteral("Blue Half"));
        for (const LayerPtr &l : img.root->children) {
            QCOMPARE(l->image.size(), QSize(64, 48));
            QCOMPARE(l->image.format(), QImage::Format_ARGB32_Premultiplied);
        }
        QCOMPARE(px(bg, 0, 0), qRgba(250, 250, 240, 255));
        QCOMPARE(px(red, 5, 6), qRgba(255, 0, 0, 255));
        QCOMPARE(px(red, 24, 15), qRgba(255, 0, 0, 255));
        QCOMPARE(qAlpha(red->image.pixel(4, 6)), 0);
        QCOMPARE(qAlpha(red->image.pixel(25, 6)), 0);
        QCOMPARE(qAlpha(red->image.pixel(5, 16)), 0);
        const QRgb b = blue->image.pixel(30, 20);
        QVERIFY(qAbs(qAlpha(b) - 128) <= 1);
        QVERIFY(qBlue(qUnpremultiply(b)) >= 250);
        QCOMPARE(qRed(qUnpremultiply(b)), 0);
        QCOMPARE(qAlpha(blue->image.pixel(29, 20)), 0);
    }

    void sampleRaw()
    {
        const io::LoadedImage img = io::load(QStringLiteral(KP_TEST_DATA "/raw.psd"));
        QVERIFY2(img.error.isEmpty(), qPrintable(img.error));
        QCOMPARE(int(img.root->children.size()), 2);
        QCOMPARE(img.root->children[1]->name, QStringLiteral("Red Box"));
        QCOMPARE(px(img.root->children[1], 10, 10), qRgba(255, 0, 0, 255));
    }

    void grayscale16()
    {
        const io::LoadedImage img = io::load(QStringLiteral(KP_TEST_DATA "/gray16.psd"));
        QVERIFY2(img.error.isEmpty(), qPrintable(img.error));
        QCOMPARE(int(img.root->children.size()), 3);
        const QRgb p = px(img.root->children[1], 6, 7);
        QCOMPARE(qAlpha(p), 255);
        QCOMPARE(qRed(p), qGreen(p));
        QCOMPARE(qGreen(p), qBlue(p));
        QCOMPARE(qAlpha(img.root->children[1]->image.pixel(0, 0)), 0);
    }

    void groupsMaskBlend16()
    {
        QTemporaryDir dir;
        const int W = 32;
        const int H = 24;
        QList<TLayer> layers;
        TLayer bottom;
        bottom.rect = QRect(0, 0, W, H);
        bottom.name = QStringLiteral("Base");
        bottom.channels = {{-1, plane(W, H, 16, [](int, int) { return 255; })},
                           {0, plane(W, H, 16, [](int, int) { return 10; })},
                           {1, plane(W, H, 16, [](int, int) { return 20; })},
                           {2, plane(W, H, 16, [](int, int) { return 30; })}};
        layers.append(bottom);
        TLayer divider;
        divider.rect = QRect();
        divider.name = QStringLiteral("</Layer group>");
        divider.section = 3;
        layers.append(divider);
        TLayer child;
        child.rect = QRect(4, 2, 8, 6);
        child.name = QStringLiteral("Schicht ä");
        child.blend = "mul ";
        child.opacity = 128;
        child.flags = 0x02;
        child.channels = {{-1, plane(8, 6, 16, [](int, int) { return 255; })},
                          {0, plane(8, 6, 16, [](int x, int) { return x * 30; })},
                          {1, plane(8, 6, 16, [](int, int) { return 100; })},
                          {2, plane(8, 6, 16, [](int, int y) { return y * 40; })},
                          {-2, plane(4, 4, 16, [](int, int) { return 77; })}};
        child.maskRect = QRect(6, 3, 4, 4);
        child.maskDefault = 255;
        layers.append(child);
        TLayer folder;
        folder.rect = QRect();
        folder.name = QStringLiteral("Folder");
        folder.section = 1;
        folder.blend = "pass";
        folder.sectionBlend = "pass";
        folder.opacity = 200;
        layers.append(folder);
        TLayer top;
        top.rect = QRect(30, 20, 4, 4);
        top.name = QStringLiteral("Edge");
        top.blend = "scrn";
        top.channels = {{0, plane(4, 4, 16, [](int, int) { return 255; })},
                        {1, plane(4, 4, 16, [](int, int) { return 0; })},
                        {2, plane(4, 4, 16, [](int, int) { return 0; })}};
        layers.append(top);
        const QByteArray merged(W * H * 4 * 2, char(0));
        const QString path = writeTemp(dir, QStringLiteral("groups.psd"), writePsd(W, H, 16, layers, merged));
        const io::LoadedImage img = io::loadPsd(path);
        QVERIFY2(img.error.isEmpty(), qPrintable(img.error));
        QCOMPARE(img.dpi, 150.0);
        QCOMPARE(int(img.root->children.size()), 3);
        const LayerPtr base = img.root->children[0];
        const LayerPtr group = img.root->children[1];
        const LayerPtr edge = img.root->children[2];
        QCOMPARE(base->name, QStringLiteral("Base"));
        QCOMPARE(px(base, 3, 3), qRgba(10, 20, 30, 255));
        QVERIFY(group->isGroup());
        QCOMPARE(group->name, QStringLiteral("Folder"));
        QCOMPARE(group->mode, BlendMode::PassThrough);
        QVERIFY(qAbs(group->opacity - 200.0f / 255.0f) < 1e-4f);
        QVERIFY(group->expanded);
        QCOMPARE(int(group->children.size()), 1);
        const LayerPtr c = group->children[0];
        QCOMPARE(c->name, QStringLiteral("Schicht ä"));
        QCOMPARE(c->mode, BlendMode::Multiply);
        QVERIFY(!c->visible);
        QVERIFY(qAbs(c->opacity - 128.0f / 255.0f) < 1e-4f);
        QCOMPARE(px(c, 4 + 3, 2 + 4), qRgba(90, 100, 160, 255));
        QCOMPARE(qAlpha(c->image.pixel(3, 2)), 0);
        QVERIFY(c->hasMask());
        QCOMPARE(c->mask.size(), QSize(W, H));
        QCOMPARE(c->mask.format(), QImage::Format_Grayscale8);
        QCOMPARE(int(c->mask.constScanLine(4)[7]), 77);
        QCOMPARE(int(c->mask.constScanLine(0)[0]), 255);
        QCOMPARE(edge->mode, BlendMode::Screen);
        QCOMPARE(px(edge, 31, 23), qRgba(255, 0, 0, 255));
        QCOMPARE(px(edge, 30, 20), qRgba(255, 0, 0, 255));
    }

    void mergedFallback()
    {
        QTemporaryDir dir;
        const int W = 5;
        const int H = 3;
        QByteArray merged;
        merged.append(plane(W, H, 8, [](int x, int) { return x * 50; }));
        merged.append(plane(W, H, 8, [](int, int y) { return y * 100; }));
        merged.append(plane(W, H, 8, [](int, int) { return 7; }));
        merged.append(plane(W, H, 8, [](int, int) { return 255; }));
        const QString path = writeTemp(dir, QStringLiteral("flat.psd"), writePsd(W, H, 8, {}, merged));
        const io::LoadedImage img = io::load(path);
        QVERIFY2(img.error.isEmpty(), qPrintable(img.error));
        QCOMPARE(int(img.root->children.size()), 1);
        QCOMPARE(px(img.root->children[0], 4, 2), qRgba(200, 200, 7, 255));
        QCOMPARE(px(img.root->children[0], 0, 0), qRgba(0, 0, 7, 255));
    }

    void rejectsGarbage()
    {
        QTemporaryDir dir;
        QByteArray junk = header(10, 10, 3, 8, 3);
        junk.append(QByteArray(7, char(0xff)));
        const QString path = writeTemp(dir, QStringLiteral("junk.psd"), junk);
        const io::LoadedImage img = io::loadPsd(path);
        QVERIFY(!img.error.isEmpty());
        QByteArray trunc = writePsd(8, 8, 8, {}, QByteArray());
        const QString p2 = writeTemp(dir, QStringLiteral("trunc.psd"), trunc);
        QVERIFY(!io::loadPsd(p2).error.isEmpty());
    }
};

QTEST_GUILESS_MAIN(TestPsd)
#include "test_psd.moc"
