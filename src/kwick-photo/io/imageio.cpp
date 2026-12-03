#include "imageio.h"
#include "zip.h"

#include <QFile>
#include <QFileInfo>
#include <QImageReader>
#include <QImageWriter>
#include <QMimeDatabase>
#include <QPainter>
#include <QSet>
#include <algorithm>

namespace kp::io {

namespace {

struct FormatInfo {
    const char *format;
    const char *label;
    const char *suffixes;
};

const FormatInfo kFormats[] = {
    {"png", "PNG", "png"},
    {"jpeg", "JPEG", "jpg jpeg jpe jfif"},
    {"webp", "WebP", "webp"},
    {"avif", "AVIF", "avif"},
    {"heif", "HEIF", "heif heic"},
    {"jxl", "JPEG XL", "jxl"},
    {"tiff", "TIFF", "tif tiff"},
    {"bmp", "BMP", "bmp"},
    {"gif", "GIF", "gif"},
    {"ora", "OpenRaster", "ora"},
    {"psd", "PSD", "psd psb"},
};

QByteArray writerFormat(const QByteArray &format)
{
    const QList<QByteArray> writable = QImageWriter::supportedImageFormats();
    if (writable.contains(format)) {
        return format;
    }
    if (format == "heif" && writable.contains("heic")) {
        return "heic";
    }
    if (format == "jpeg" && writable.contains("jpg")) {
        return "jpg";
    }
    if (format == "tiff" && writable.contains("tif")) {
        return "tif";
    }
    return {};
}

QImage toPremultiplied(QImage image)
{
    if (image.format() == QImage::Format_ARGB32_Premultiplied) {
        return image;
    }
    if (image.format() == QImage::Format_RGB32 || image.format() == QImage::Format_ARGB32) {
        image.convertTo(QImage::Format_ARGB32_Premultiplied);
        return image;
    }
    return image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
}

QByteArray sniff(const QString &path)
{
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly)) {
        return {};
    }
    return f.read(64);
}

bool looksOra(const QByteArray &head)
{
    return head.startsWith("PK\x03\x04") && head.mid(30, 8) == "mimetype" && head.mid(38, 16) == "image/openraster";
}

}

QByteArray formatForPath(const QString &path)
{
    const QString suffix = QFileInfo(path).suffix().toLower();
    for (const FormatInfo &f : kFormats) {
        const QList<QByteArray> parts = QByteArray(f.suffixes).split(' ');
        if (parts.contains(suffix.toLatin1())) {
            return f.format;
        }
    }
    return suffix.toLatin1();
}

bool formatHasQuality(const QByteArray &format)
{
    return format == "jpeg" || format == "webp" || format == "avif" || format == "heif" || format == "jxl";
}

bool formatHasLossless(const QByteArray &format)
{
    return format == "webp" || format == "avif" || format == "jxl";
}

bool formatHasAlpha(const QByteArray &format)
{
    return format == "png" || format == "webp" || format == "avif" || format == "heif" || format == "jxl" || format == "tiff" || format == "ora";
}

QList<QByteArray> exportFormats()
{
    QList<QByteArray> out;
    for (const FormatInfo &f : kFormats) {
        const QByteArray name(f.format);
        if (name == "ora" || name == "psd") {
            continue;
        }
        if (!writerFormat(name).isEmpty()) {
            out.append(name);
        }
    }
    return out;
}

QString formatLabel(const QByteArray &format)
{
    for (const FormatInfo &f : kFormats) {
        if (format == f.format) {
            return QString::fromLatin1(f.label);
        }
    }
    return QString::fromLatin1(format.toUpper());
}

QString openDialogFilter()
{
    const QList<QByteArray> readable = QImageReader::supportedImageFormats();
    QStringList all;
    QStringList groups;
    for (const FormatInfo &f : kFormats) {
        const QByteArray name(f.format);
        const bool ours = name == "ora" || name == "psd";
        bool supported = ours || readable.contains(name);
        if (!supported && name == "heif") {
            supported = readable.contains("heic");
        }
        if (!supported) {
            continue;
        }
        QStringList globs;
        for (const QByteArray &s : QByteArray(f.suffixes).split(' ')) {
            globs.append(QStringLiteral("*.") + QString::fromLatin1(s));
        }
        all.append(globs);
        groups.append(QStringLiteral("%1 (%2)").arg(QString::fromLatin1(f.label), globs.join(QLatin1Char(' '))));
    }
    QSet<QString> known(all.begin(), all.end());
    for (const QByteArray &r : readable) {
        const QString glob = QStringLiteral("*.") + QString::fromLatin1(r);
        if (!known.contains(glob)) {
            known.insert(glob);
            all.append(glob);
        }
    }
    QStringList parts;
    parts.append(QStringLiteral("Images (%1)").arg(all.join(QLatin1Char(' '))));
    parts.append(groups);
    parts.append(QStringLiteral("All files (*)"));
    return parts.join(QStringLiteral(";;"));
}

QStringList openMimeTypes()
{
    QStringList out;
    for (const QByteArray &m : QImageReader::supportedMimeTypes()) {
        out.append(QString::fromLatin1(m));
    }
    const QMimeDatabase db;
    for (const char *probe : {"x.ora", "x.psd"}) {
        const QMimeType t = db.mimeTypeForFile(QString::fromLatin1(probe), QMimeDatabase::MatchExtension);
        if (t.isValid() && !t.isDefault()) {
            out.append(t.name());
        }
    }
    out.append(QStringLiteral("image/openraster"));
    out.removeDuplicates();
    out.sort();
    return out;
}

LoadedImage loadFromImage(const QImage &image, const QString &name)
{
    LoadedImage result;
    if (image.isNull()) {
        result.error = QStringLiteral("The image is empty");
        return result;
    }
    result.size = image.size();
    if (image.dotsPerMeterX() > 0) {
        result.dpi = image.dotsPerMeterX() * 0.0254;
    }
    auto root = Layer::group(QStringLiteral("Root"));
    auto layer = std::make_shared<Layer>();
    layer->kind = LayerKind::Pixel;
    layer->name = name.isEmpty() ? QStringLiteral("Background") : name;
    layer->uid = Layer::nextUid();
    layer->image = toPremultiplied(image);
    root->children.push_back(layer);
    result.root = root;
    return result;
}

LoadedImage load(const QString &path)
{
    const QByteArray head = sniff(path);
    const QByteArray ext = formatForPath(path);
    if (head.startsWith("8BPS")) {
        return loadPsd(path);
    }
    if (looksOra(head) || (ext == "ora" && head.startsWith("PK"))) {
        return loadOra(path);
    }
    QImageReader::setAllocationLimit(0);
    QImageReader reader(path);
    reader.setAutoTransform(true);
    QByteArray fmt = reader.format();
    QImage image;
    if (!reader.read(&image)) {
        LoadedImage failed;
        failed.error = reader.errorString();
        if (!QFileInfo::exists(path)) {
            failed.error = QStringLiteral("The file does not exist");
        }
        return failed;
    }
    LoadedImage result = loadFromImage(image, QStringLiteral("Background"));
    if (fmt.isEmpty()) {
        fmt = reader.format();
    }
    if (fmt == "jpg") {
        fmt = "jpeg";
    } else if (fmt == "heic") {
        fmt = "heif";
    } else if (fmt == "tif") {
        fmt = "tiff";
    }
    result.format = fmt;
    return result;
}

bool exportImage(const QString &path, const QImage &flattened, const ExportOptions &options, QString *error)
{
    QByteArray format = options.format.isEmpty() ? formatForPath(path) : options.format;
    const QByteArray writer = writerFormat(format);
    if (writer.isEmpty() || flattened.isNull()) {
        if (error) {
            *error = flattened.isNull() ? QStringLiteral("The image is empty") : QStringLiteral("%1 files cannot be written on this system").arg(formatLabel(format));
        }
        return false;
    }
    QImage image;
    if (!formatHasAlpha(format) || !options.keepAlpha) {
        image = QImage(flattened.size(), QImage::Format_RGB32);
        image.fill(options.matte.isValid() ? options.matte.rgb() : qRgb(255, 255, 255));
        QPainter p(&image);
        p.drawImage(0, 0, flattened);
        p.end();
        if (format == "jpeg" || format == "bmp") {
            image.convertTo(QImage::Format_RGB888);
        }
    } else {
        image = flattened.convertToFormat(QImage::Format_ARGB32);
    }
    const int dpm = qRound(options.dpi / 0.0254);
    if (dpm > 0) {
        image.setDotsPerMeterX(dpm);
        image.setDotsPerMeterY(dpm);
    }
    QImageWriter w(path, writer);
    const int quality = std::clamp(options.quality, 0, 100);
    if (format == "jpeg") {
        w.setQuality(quality);
        w.setProgressiveScanWrite(options.progressive);
        w.setOptimizedWrite(true);
    } else if (format == "webp" || format == "avif" || format == "jxl") {
        w.setQuality(options.lossless ? 100 : std::min(quality, 99));
    } else if (format == "heif") {
        w.setQuality(quality);
    } else if (format == "tiff") {
        w.setCompression(1);
    } else if (format == "png") {
        w.setQuality(-1);
    }
    if (!w.write(image)) {
        if (error) {
            *error = w.errorString();
        }
        return false;
    }
    return true;
}

QImage readThumbnailOrMerged(const QString &path, const QSize &bound)
{
    const QByteArray head = sniff(path);
    QImage img;
    if (looksOra(head) || formatForPath(path) == "ora") {
        ZipReader zip;
        if (zip.openFile(path)) {
            const QByteArray t = zip.read(QStringLiteral("Thumbnails/thumbnail.png"));
            img.loadFromData(t);
            const QSize want = bound.isValid() ? bound : QSize(256, 256);
            if (img.isNull() || (img.width() < want.width() && img.height() < want.height())) {
                QImage merged;
                merged.loadFromData(zip.read(QStringLiteral("mergedimage.png")));
                if (!merged.isNull()) {
                    img = merged;
                }
            }
        }
    } else {
        QImageReader::setAllocationLimit(0);
        QImageReader reader(path);
        reader.setAutoTransform(true);
        if (bound.isValid() && reader.size().isValid()) {
            const QSize s = reader.size().scaled(bound, Qt::KeepAspectRatio);
            if (s.width() < reader.size().width() && reader.supportsOption(QImageIOHandler::ScaledSize)) {
                reader.setScaledSize(s);
            }
        }
        img = reader.read();
        if (img.isNull() && head.startsWith("8BPS")) {
            const LoadedImage l = loadPsd(path);
            if (l.root && !l.root->children.empty() && l.root->children.front()->isPixel()) {
                img = l.root->children.front()->image;
            }
        }
    }
    if (img.isNull()) {
        return {};
    }
    if (bound.isValid() && (img.width() > bound.width() || img.height() > bound.height())) {
        img = img.scaled(bound, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return toPremultiplied(img);
}

}
