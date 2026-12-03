#include "io/imageio.h"

#include <QFileInfo>
#include <QImageWriter>
#include <QPainter>
#include <QTemporaryDir>
#include <QTest>

using namespace kp;

namespace {

QImage pattern(bool alpha)
{
    QImage img(96, 64, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);
    QPainter p(&img);
    for (int y = 0; y < 64; y += 8) {
        for (int x = 0; x < 96; x += 8) {
            p.fillRect(x, y, 8, 8, QColor((x * 3) % 256, (y * 4) % 256, ((x + y) * 2) % 256, alpha && x >= 48 ? 128 : 255));
        }
    }
    p.end();
    return img;
}

int maxDiff(const QImage &a, const QImage &b)
{
    int worst = 0;
    for (int y = 0; y < a.height(); ++y) {
        for (int x = 0; x < a.width(); ++x) {
            const QRgb p = a.pixel(x, y);
            const QRgb q = b.pixel(x, y);
            worst = std::max({worst, qAbs(qRed(p) - qRed(q)), qAbs(qGreen(p) - qGreen(q)), qAbs(qBlue(p) - qBlue(q)), qAbs(qAlpha(p) - qAlpha(q))});
        }
    }
    return worst;
}

double meanDiff(const QImage &a, const QImage &b)
{
    double sum = 0;
    for (int y = 0; y < a.height(); ++y) {
        for (int x = 0; x < a.width(); ++x) {
            const QRgb p = a.pixel(x, y);
            const QRgb q = b.pixel(x, y);
            sum += qAbs(qRed(p) - qRed(q)) + qAbs(qGreen(p) - qGreen(q)) + qAbs(qBlue(p) - qBlue(q)) + qAbs(qAlpha(p) - qAlpha(q));
        }
    }
    return sum / (4.0 * a.width() * a.height());
}

}

class TestImageIo : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void formats_data()
    {
        QTest::addColumn<QByteArray>("format");
        QTest::addColumn<QString>("suffix");
        QTest::addColumn<int>("tolerance");
        QTest::addColumn<bool>("lossless");
        QTest::newRow("png") << QByteArray("png") << QStringLiteral("png") << 1 << false;
        QTest::newRow("jpeg") << QByteArray("jpeg") << QStringLiteral("jpg") << 40 << false;
        QTest::newRow("webp") << QByteArray("webp") << QStringLiteral("webp") << 1 << true;
        QTest::newRow("tiff") << QByteArray("tiff") << QStringLiteral("tif") << 1 << false;
        QTest::newRow("bmp") << QByteArray("bmp") << QStringLiteral("bmp") << 0 << false;
        QTest::newRow("avif") << QByteArray("avif") << QStringLiteral("avif") << 2 << true;
        QTest::newRow("heif") << QByteArray("heif") << QStringLiteral("heic") << 60 << false;
        QTest::newRow("jxl") << QByteArray("jxl") << QStringLiteral("jxl") << 1 << true;
    }

    void formats()
    {
        QFETCH(QByteArray, format);
        QFETCH(QString, suffix);
        QFETCH(int, tolerance);
        QFETCH(bool, lossless);
        if (!io::exportFormats().contains(format)) {
            if (format == "png" || format == "jpeg" || format == "bmp") {
                QFAIL("a core format is not writable");
            }
            QSKIP("format not writable on this system");
        }
        QCOMPARE(io::formatForPath(QStringLiteral("x.") + suffix), format);
        const bool alpha = io::formatHasAlpha(format);
        const QImage src = pattern(alpha);
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("out.") + suffix);
        io::ExportOptions opt;
        opt.format = format;
        opt.quality = 95;
        opt.lossless = lossless;
        opt.dpi = 144;
        QString error;
        QVERIFY2(io::exportImage(path, src, opt, &error), qPrintable(error));
        const io::LoadedImage back = io::load(path);
        QVERIFY2(back.error.isEmpty(), qPrintable(back.error));
        QCOMPARE(back.format, format);
        QVERIFY(!back.layered);
        QCOMPARE(int(back.root->children.size()), 1);
        const QImage img = back.root->children[0]->image;
        QCOMPARE(img.size(), src.size());
        QCOMPARE(img.format(), QImage::Format_ARGB32_Premultiplied);
        QImage expect = src;
        if (!alpha) {
            expect = QImage(src.size(), QImage::Format_ARGB32_Premultiplied);
            expect.fill(Qt::white);
            QPainter p(&expect);
            p.drawImage(0, 0, src);
        }
        if (tolerance > 2) {
            const double d = meanDiff(img, expect);
            QVERIFY2(d <= 6.0, qPrintable(QStringLiteral("mean difference %1").arg(d)));
        } else {
            const int d = maxDiff(img, expect);
            QVERIFY2(d <= tolerance, qPrintable(QStringLiteral("difference %1").arg(d)));
        }
        if (format == "png" || format == "jpeg" || format == "tiff") {
            QVERIFY(qAbs(back.dpi - 144.0) < 1.0);
        }
    }

    void jpegQualityAffectsSize()
    {
        QImage src(256, 256, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < 256; ++y) {
            for (int x = 0; x < 256; ++x) {
                src.setPixel(x, y, qRgb((x * y) & 255, (x ^ y) & 255, (x + 3 * y) & 255));
            }
        }
        QTemporaryDir dir;
        io::ExportOptions lo;
        lo.format = "jpeg";
        lo.quality = 20;
        io::ExportOptions hi = lo;
        hi.quality = 95;
        QVERIFY(io::exportImage(dir.filePath(QStringLiteral("lo.jpg")), src, lo, nullptr));
        QVERIFY(io::exportImage(dir.filePath(QStringLiteral("hi.jpg")), src, hi, nullptr));
        QVERIFY(QFileInfo(dir.filePath(QStringLiteral("lo.jpg"))).size() * 2 < QFileInfo(dir.filePath(QStringLiteral("hi.jpg"))).size());
    }

    void jpegFlattensOntoMatte()
    {
        QImage src(16, 16, QImage::Format_ARGB32_Premultiplied);
        src.fill(Qt::transparent);
        QTemporaryDir dir;
        io::ExportOptions opt;
        opt.format = "jpeg";
        opt.quality = 100;
        opt.matte = QColor(0, 128, 255);
        const QString path = dir.filePath(QStringLiteral("m.jpg"));
        QVERIFY(io::exportImage(path, src, opt, nullptr));
        const QImage img = io::load(path).root->children[0]->image;
        const QRgb p = img.pixel(8, 8);
        QCOMPARE(qAlpha(p), 255);
        QVERIFY(qAbs(qRed(p) - 0) <= 3 && qAbs(qGreen(p) - 128) <= 3 && qAbs(qBlue(p) - 255) <= 3);
    }

    void pngKeepAlphaOff()
    {
        QImage src(4, 4, QImage::Format_ARGB32_Premultiplied);
        src.fill(Qt::transparent);
        QTemporaryDir dir;
        io::ExportOptions opt;
        opt.format = "png";
        opt.keepAlpha = false;
        opt.matte = Qt::black;
        const QString path = dir.filePath(QStringLiteral("a.png"));
        QVERIFY(io::exportImage(path, src, opt, nullptr));
        QCOMPARE(io::load(path).root->children[0]->image.pixel(1, 1), qRgba(0, 0, 0, 255));
    }

    void helpers()
    {
        QCOMPARE(io::formatForPath(QStringLiteral("/a/b.JPEG")), QByteArray("jpeg"));
        QCOMPARE(io::formatForPath(QStringLiteral("b.psb")), QByteArray("psd"));
        QCOMPARE(io::formatLabel("jxl"), QStringLiteral("JPEG XL"));
        QVERIFY(io::formatHasQuality("jpeg"));
        QVERIFY(!io::formatHasQuality("png"));
        QVERIFY(!io::formatHasAlpha("jpeg"));
        QVERIFY(io::exportFormats().contains("png"));
        QVERIFY(!io::exportFormats().contains("gif") || QImageWriter::supportedImageFormats().contains("gif"));
        const QString filter = io::openDialogFilter();
        QVERIFY(filter.contains(QStringLiteral("*.ora")));
        QVERIFY(filter.contains(QStringLiteral("*.psd")));
        QVERIFY(filter.contains(QStringLiteral("*.jpg")));
        QVERIFY(filter.contains(QStringLiteral("PSD (*.psd *.psb)")));
        const QStringList mimes = io::openMimeTypes();
        QVERIFY(mimes.contains(QStringLiteral("image/png")));
        QVERIFY(mimes.contains(QStringLiteral("image/openraster")));
        QVERIFY(io::load(QStringLiteral("/nonexistent/file.png")).root == nullptr);
    }

    void thumbnails()
    {
        QTemporaryDir dir;
        const QString path = dir.filePath(QStringLiteral("t.png"));
        io::ExportOptions opt;
        opt.format = "png";
        QVERIFY(io::exportImage(path, pattern(false), opt, nullptr));
        const QImage t = io::readThumbnailOrMerged(path, QSize(48, 48));
        QCOMPARE(t.size(), QSize(48, 32));
        const QImage ps = io::readThumbnailOrMerged(QStringLiteral(KP_TEST_DATA "/sample.psd"), QSize(32, 32));
        QVERIFY(!ps.isNull());
        QVERIFY(ps.width() <= 32 && ps.height() <= 32);
    }
};

QTEST_GUILESS_MAIN(TestImageIo)
#include "test_imageio.moc"
