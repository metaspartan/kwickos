#include "previews.h"

#include <poppler-qt6.h>

#include <archive.h>
#include <archive_entry.h>
#include <libraw/libraw.h>

#include <QBuffer>
#include <QCollator>
#include <QFile>
#include <QIcon>
#include <QImageReader>
#include <QMutex>
#include <QMutexLocker>
#include <QPainter>
#include <QRunnable>
#include <QSvgRenderer>
#include <QThreadPool>
#include <QTransform>
#include <QUrl>

#include <algorithm>
#include <cmath>
#include <functional>
#include <memory>

namespace
{
QMutex pdfLock;
QString pdfPath;
std::unique_ptr<Poppler::Document> pdfDoc;

QImage renderPage(const QString &file, int page, int width)
{
    QMutexLocker locker(&pdfLock);
    if (file != pdfPath || !pdfDoc) {
        pdfDoc = Poppler::Document::load(file);
        pdfPath = file;
        if (!pdfDoc) {
            return {};
        }
        pdfDoc->setRenderHint(Poppler::Document::Antialiasing, true);
        pdfDoc->setRenderHint(Poppler::Document::TextAntialiasing, true);
        pdfDoc->setRenderHint(Poppler::Document::TextHinting, true);
    }
    std::unique_ptr<Poppler::Page> p = pdfDoc->page(page);
    if (!p) {
        return {};
    }
    const QSizeF points = p->pageSizeF();
    const double dpi = points.width() > 0 ? 72.0 * width / points.width() : 96.0;
    QImage image = p->renderToImage(dpi, dpi);
    if (image.isNull()) {
        return {};
    }
    QImage out(image.size(), QImage::Format_ARGB32_Premultiplied);
    out.fill(Qt::white);
    QPainter painter(&out);
    painter.drawImage(0, 0, image);
    return out;
}

class JobResponse : public QQuickImageResponse, public QRunnable
{
public:
    explicit JobResponse(std::function<QImage()> job)
        : m_job(std::move(job))
    {
        setAutoDelete(false);
    }

    QQuickTextureFactory *textureFactory() const override
    {
        return QQuickTextureFactory::textureFactoryForImage(m_image);
    }

    QString errorString() const override
    {
        return m_image.isNull() ? QStringLiteral("unreadable") : QString();
    }

    void run() override
    {
        m_image = m_job();
        Q_EMIT finished();
    }

private:
    std::function<QImage()> m_job;
    QImage m_image;
};

QQuickImageResponse *startJob(std::function<QImage()> job)
{
    auto *response = new JobResponse(std::move(job));
    QThreadPool::globalInstance()->start(response);
    return response;
}

QImage orient(QImage image, int flip)
{
    QTransform t;
    if (flip == 3) {
        t.rotate(180);
    } else if (flip == 5) {
        t.rotate(-90);
    } else if (flip == 6) {
        t.rotate(90);
    } else {
        return image;
    }
    return image.transformed(t, Qt::SmoothTransformation);
}

QString number(double v, int digits)
{
    return QString::number(v, 'f', digits);
}

QByteArray formatHint(const QString &name)
{
    QByteArray suffix = name.section(QLatin1Char('.'), -1).toLower().toLatin1();
    if (suffix == "jpeg") {
        suffix = "jpg";
    } else if (suffix == "tif") {
        suffix = "tiff";
    }
    return QImageReader::supportedImageFormats().contains(suffix) ? suffix : QByteArray();
}

bool isImageName(const QString &name)
{
    static const QStringList ext = {QStringLiteral("jpg"), QStringLiteral("jpeg"), QStringLiteral("png"), QStringLiteral("webp"), QStringLiteral("gif"),
                                    QStringLiteral("bmp"), QStringLiteral("avif"), QStringLiteral("jxl"), QStringLiteral("tif"),  QStringLiteral("tiff")};
    const int dot = name.lastIndexOf(QLatin1Char('.'));
    return dot > 0 && ext.contains(name.mid(dot + 1).toLower()) && !name.section(QLatin1Char('/'), -1).startsWith(QLatin1Char('.')) && !name.startsWith(QLatin1String("__MACOSX/"));
}
}

QQuickImageResponse *PdfProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    const int slash = id.indexOf(QLatin1Char('/'));
    const int page = id.left(slash).toInt();
    const QString file = QUrl::fromPercentEncoding(id.mid(slash + 1).toUtf8());
    const int width = std::clamp(requestedSize.width() > 0 ? requestedSize.width() : 1200, 64, 4000);
    return startJob([file, page, width]() { return renderPage(file, page, width); });
}

RawInfo rawInfo(const QString &file)
{
    RawInfo info;
    auto raw = std::make_unique<LibRaw>();
    if (raw->open_file(QFile::encodeName(file).constData()) != LIBRAW_SUCCESS) {
        return info;
    }
    const libraw_image_sizes_t &s = raw->imgdata.sizes;
    info.size = QSize(s.iwidth > 0 ? s.iwidth : s.width, s.iheight > 0 ? s.iheight : s.height);
    if (s.flip == 5 || s.flip == 6) {
        info.size.transpose();
    }
    const libraw_iparams_t &id = raw->imgdata.idata;
    const libraw_imgother_t &o = raw->imgdata.other;
    auto row = [&info](const QString &label, const QString &value) {
        if (!value.trimmed().isEmpty()) {
            info.meta.append(QVariantMap{{QStringLiteral("label"), label}, {QStringLiteral("value"), value.trimmed()}});
        }
    };
    row(QStringLiteral("Camera"), QString::fromUtf8(id.make) + QLatin1Char(' ') + QString::fromUtf8(id.model));
    row(QStringLiteral("Lens"), QString::fromUtf8(raw->imgdata.lens.Lens));
    if (o.aperture > 0) {
        row(QStringLiteral("Aperture"), QStringLiteral("ƒ/") + number(o.aperture, 1));
    }
    if (o.shutter > 0) {
        row(QStringLiteral("Exposure"), o.shutter >= 1 ? number(o.shutter, 1) + QStringLiteral(" s") : QStringLiteral("1/") + QString::number(qRound(1.0 / o.shutter)) + QStringLiteral(" s"));
    }
    if (o.iso_speed > 0) {
        row(QStringLiteral("ISO"), QString::number(qRound(o.iso_speed)));
    }
    if (o.focal_len > 0) {
        row(QStringLiteral("Focal Length"), number(o.focal_len, 0) + QStringLiteral(" mm"));
    }
    return info;
}

QImage rawImage(const QString &file, int maxEdge)
{
    auto raw = std::make_unique<LibRaw>();
    if (raw->open_file(QFile::encodeName(file).constData()) != LIBRAW_SUCCESS) {
        return {};
    }
    const int flip = raw->imgdata.sizes.flip;
    const int fullEdge = std::max<int>(raw->imgdata.sizes.width, raw->imgdata.sizes.height);
    QImage image;
    if (raw->unpack_thumb() == LIBRAW_SUCCESS) {
        int err = 0;
        libraw_processed_image_t *thumb = raw->dcraw_make_mem_thumb(&err);
        if (thumb) {
            if (thumb->type == LIBRAW_IMAGE_JPEG) {
                QByteArray bytes = QByteArray::fromRawData(reinterpret_cast<const char *>(thumb->data), qsizetype(thumb->data_size));
                QBuffer buffer(&bytes);
                QImageReader reader(&buffer, "jpeg");
                reader.setAutoTransform(false);
                image = reader.read();
            } else if (thumb->type == LIBRAW_IMAGE_BITMAP && thumb->bits == 8 && thumb->colors == 3) {
                image = QImage(thumb->data, thumb->width, thumb->height, thumb->width * 3, QImage::Format_RGB888).copy();
            }
            LibRaw::dcraw_clear_mem(thumb);
        }
    }
    if (!image.isNull()) {
        image = orient(image, flip);
    }
    if (image.isNull() || std::max(image.width(), image.height()) < std::min(fullEdge / 3, 1600)) {
        raw->imgdata.params.half_size = 1;
        raw->imgdata.params.use_camera_wb = 1;
        raw->imgdata.params.output_bps = 8;
        if (raw->unpack() == LIBRAW_SUCCESS && raw->dcraw_process() == LIBRAW_SUCCESS) {
            int err = 0;
            libraw_processed_image_t *processed = raw->dcraw_make_mem_image(&err);
            if (processed) {
                if (processed->bits == 8 && processed->colors == 3) {
                    image = QImage(processed->data, processed->width, processed->height, processed->width * 3, QImage::Format_RGB888).copy();
                }
                LibRaw::dcraw_clear_mem(processed);
            }
        }
    }
    if (!image.isNull() && maxEdge > 0 && std::max(image.width(), image.height()) > maxEdge) {
        image = image.scaled(maxEdge, maxEdge, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return image;
}

QQuickImageResponse *RawProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    const QString file = QUrl::fromPercentEncoding(id.toUtf8());
    const int edge = std::max(requestedSize.width(), requestedSize.height());
    return startJob([file, edge]() { return rawImage(file, edge > 0 ? std::max(edge, 1024) : 0); });
}

QByteArray archiveEntry(const QString &archive, const QString &entry, qint64 limit)
{
    QByteArray out;
    struct archive *a = archive_read_new();
    archive_read_support_filter_all(a);
    archive_read_support_format_all(a);
    if (archive_read_open_filename(a, QFile::encodeName(archive).constData(), 65536) == ARCHIVE_OK) {
        struct archive_entry *e;
        while (archive_read_next_header(a, &e) == ARCHIVE_OK) {
            const char *raw = archive_entry_pathname_utf8(e) ? archive_entry_pathname_utf8(e) : archive_entry_pathname(e);
            if (raw && QString::fromUtf8(raw) == entry) {
                char buf[65536];
                la_ssize_t n;
                while ((n = archive_read_data(a, buf, sizeof buf)) > 0 && out.size() < limit) {
                    out.append(buf, qsizetype(n));
                }
                break;
            }
            archive_read_data_skip(a);
        }
    }
    archive_read_free(a);
    return out;
}

QStringList archiveImages(const QString &archive, QSize *firstSize)
{
    QStringList names;
    struct archive *a = archive_read_new();
    archive_read_support_filter_all(a);
    archive_read_support_format_all(a);
    if (archive_read_open_filename(a, QFile::encodeName(archive).constData(), 65536) == ARCHIVE_OK) {
        struct archive_entry *e;
        while (archive_read_next_header(a, &e) == ARCHIVE_OK) {
            const char *raw = archive_entry_pathname_utf8(e) ? archive_entry_pathname_utf8(e) : archive_entry_pathname(e);
            if (raw && archive_entry_filetype(e) == AE_IFREG) {
                const QString name = QString::fromUtf8(raw);
                if (isImageName(name)) {
                    names.append(name);
                }
            }
            archive_read_data_skip(a);
        }
    }
    archive_read_free(a);
    QCollator collator;
    collator.setNumericMode(true);
    collator.setCaseSensitivity(Qt::CaseInsensitive);
    std::sort(names.begin(), names.end(), [&collator](const QString &x, const QString &y) { return collator.compare(x, y) < 0; });
    if (firstSize && !names.isEmpty()) {
        QByteArray bytes = archiveEntry(archive, names.first(), 64 * 1024 * 1024);
        QBuffer buffer(&bytes);
        QImageReader reader(&buffer, formatHint(names.first()));
        reader.setAutoTransform(true);
        *firstSize = reader.size();
    }
    return names;
}

QString entryUrl(const QString &archive, const QString &entry)
{
    return QStringLiteral("image://entry/") + QString::fromLatin1(QUrl::toPercentEncoding(archive)) + QLatin1Char('/') + QString::fromLatin1(QUrl::toPercentEncoding(entry));
}

QQuickImageResponse *EntryProvider::requestImageResponse(const QString &id, const QSize &requestedSize)
{
    const int bar = id.indexOf(QLatin1Char('/'));
    const QString archive = QUrl::fromPercentEncoding(id.left(bar).toUtf8());
    const QString entry = QUrl::fromPercentEncoding(id.mid(bar + 1).toUtf8());
    const QSize want = requestedSize;
    return startJob([archive, entry, want]() {
        QByteArray bytes = archiveEntry(archive, entry, 128 * 1024 * 1024);
        QBuffer buffer(&bytes);
        QImageReader reader(&buffer, formatHint(entry));
        reader.setAutoTransform(true);
        const QSize full = reader.size();
        if (want.width() > 0 && full.width() > want.width()) {
            reader.setScaledSize(QSize(want.width(), int(std::lround(double(full.height()) * want.width() / full.width()))));
        }
        return reader.read();
    });
}

IconProvider::IconProvider()
    : QQuickImageProvider(QQuickImageProvider::Pixmap)
{
}

QPixmap IconProvider::requestPixmap(const QString &id, QSize *size, const QSize &requestedSize)
{
    const int edge = requestedSize.width() > 0 ? requestedSize.width() : 256;
    QIcon icon = QIcon::fromTheme(id);
    if (icon.isNull()) {
        icon = QIcon::fromTheme(QStringLiteral("application-octet-stream"));
    }
    QPixmap pixmap = icon.pixmap(QSize(edge, edge));
    if (size) {
        *size = pixmap.size();
    }
    return pixmap;
}

GlyphProvider::GlyphProvider()
    : QQuickImageProvider(QQuickImageProvider::Image)
{
}

QImage GlyphProvider::requestImage(const QString &id, QSize *size, const QSize &requestedSize)
{
    const QStringList parts = id.split(QLatin1Char('/'));
    const QString name = parts.value(0);
    const QColor tint(QLatin1Char('#') + parts.value(1, QStringLiteral("ffffff")));
    const QSize edge = requestedSize.isValid() && !requestedSize.isEmpty() ? requestedSize : QSize(32, 32);
    QImage image(edge, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    QSvgRenderer renderer(QStringLiteral(":/qt/qml/KwickQuickLook/icons/") + name + QStringLiteral(".svg"));
    QPainter painter(&image);
    painter.setRenderHint(QPainter::Antialiasing);
    renderer.render(&painter);
    painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
    painter.fillRect(image.rect(), tint);
    painter.end();
    if (size) {
        *size = edge;
    }
    return image;
}
