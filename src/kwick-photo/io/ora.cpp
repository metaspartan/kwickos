#include "imageio.h"
#include "zip.h"

#include <QBuffer>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QPainter>
#include <QSaveFile>
#include <QXmlStreamReader>
#include <QXmlStreamWriter>
#include <QtConcurrent/QtConcurrentMap>
#include <algorithm>

namespace kp::io {

namespace {

const QString kNs = QStringLiteral("https://kwickos.org/ns/kwickphoto");

struct PngJob {
    QString path;
    QImage image;
    QByteArray data;
};

QRect opaqueBounds(const QImage &img)
{
    if (img.isNull()) {
        return {};
    }
    const int w = img.width();
    const int h = img.height();
    int top = -1;
    int bottom = -1;
    int left = w;
    int right = -1;
    for (int y = 0; y < h; ++y) {
        const auto *row = reinterpret_cast<const quint32 *>(img.constScanLine(y));
        int first = -1;
        for (int x = 0; x < w; ++x) {
            if (row[x] >> 24) {
                first = x;
                break;
            }
        }
        if (first < 0) {
            continue;
        }
        if (top < 0) {
            top = y;
        }
        bottom = y;
        left = std::min(left, first);
        for (int x = w - 1; x > right; --x) {
            if (row[x] >> 24) {
                right = x;
                break;
            }
        }
    }
    if (top < 0) {
        return {};
    }
    return QRect(QPoint(left, top), QPoint(right, bottom));
}

QByteArray encodePng(const QImage &image)
{
    QByteArray out;
    QBuffer buf(&out);
    buf.open(QIODevice::WriteOnly);
    image.save(&buf, "png", 50);
    return out;
}

QImage emptyPixel()
{
    QImage img(1, 1, QImage::Format_ARGB32);
    img.fill(Qt::transparent);
    return img;
}

QString joinInts(const QList<int> &list)
{
    QStringList parts;
    for (int v : list) {
        parts.append(QString::number(v));
    }
    return parts.join(QLatin1Char(','));
}

QList<int> splitInts(QStringView s)
{
    QList<int> out;
    for (QStringView part : s.split(QLatin1Char(','), Qt::SkipEmptyParts)) {
        bool ok = false;
        const int v = part.trimmed().toInt(&ok);
        if (ok) {
            out.append(v);
        }
    }
    return out;
}

class Writer {
public:
    Writer(QXmlStreamWriter &xml, QList<PngJob> &jobs)
        : m_xml(xml)
        , m_jobs(jobs)
    {
    }

    void common(const Layer &layer)
    {
        m_xml.writeAttribute(QStringLiteral("name"), layer.name);
        m_xml.writeAttribute(QStringLiteral("opacity"), QString::number(double(layer.opacity), 'g', 5));
        m_xml.writeAttribute(QStringLiteral("visibility"), layer.visible ? QStringLiteral("visible") : QStringLiteral("hidden"));
        const BlendMode oraMode = layer.mode == BlendMode::PassThrough ? BlendMode::Normal : layer.mode;
        m_xml.writeAttribute(QStringLiteral("composite-op"), blendModeOra(oraMode));
        m_xml.writeAttribute(kNs, QStringLiteral("mode"), QString::fromLatin1(blendModeKey(layer.mode)));
        if (layer.locked) {
            m_xml.writeAttribute(kNs, QStringLiteral("locked"), QStringLiteral("true"));
        }
        if (layer.alphaLocked) {
            m_xml.writeAttribute(kNs, QStringLiteral("alpha-locked"), QStringLiteral("true"));
        }
        if (layer.hasMask()) {
            const QString path = QStringLiteral("data/mask%1.png").arg(m_masks++);
            m_xml.writeAttribute(kNs, QStringLiteral("mask"), path);
            m_xml.writeAttribute(kNs, QStringLiteral("mask-enabled"), layer.maskEnabled ? QStringLiteral("true") : QStringLiteral("false"));
            QImage mask = layer.mask.format() == QImage::Format_Grayscale8 ? layer.mask : layer.mask.convertToFormat(QImage::Format_Grayscale8);
            m_jobs.append({path, mask, {}});
        }
    }

    void stack(const Layer &group, bool root)
    {
        m_xml.writeStartElement(QStringLiteral("stack"));
        if (!root) {
            common(group);
            m_xml.writeAttribute(QStringLiteral("isolation"), group.mode == BlendMode::PassThrough ? QStringLiteral("auto") : QStringLiteral("isolate"));
            if (!group.expanded) {
                m_xml.writeAttribute(kNs, QStringLiteral("collapsed"), QStringLiteral("true"));
            }
        }
        for (auto it = group.children.rbegin(); it != group.children.rend(); ++it) {
            const Layer &child = **it;
            if (child.isGroup()) {
                stack(child, false);
            } else {
                layer(child);
            }
        }
        m_xml.writeEndElement();
    }

    void layer(const Layer &layer)
    {
        const QString path = QStringLiteral("data/layer%1.png").arg(m_layers++);
        m_xml.writeStartElement(QStringLiteral("layer"));
        m_xml.writeAttribute(QStringLiteral("src"), path);
        QImage image;
        QPoint at;
        if (layer.isPixel() && !layer.image.isNull()) {
            const QImage src = layer.image.format() == QImage::Format_ARGB32_Premultiplied ? layer.image : layer.image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
            const QRect r = opaqueBounds(src);
            if (r.isEmpty()) {
                image = emptyPixel();
            } else {
                image = src.copy(r).convertToFormat(QImage::Format_ARGB32);
                at = r.topLeft();
            }
        } else {
            image = emptyPixel();
        }
        m_xml.writeAttribute(QStringLiteral("x"), QString::number(at.x()));
        m_xml.writeAttribute(QStringLiteral("y"), QString::number(at.y()));
        common(layer);
        if (layer.isAdjustment()) {
            m_xml.writeAttribute(kNs, QStringLiteral("adjustment"), QString::fromLatin1(adjustmentKey(layer.adjustment.kind)));
            const QJsonObject obj = QJsonObject::fromVariantMap(layer.adjustment.toMap());
            m_xml.writeAttribute(kNs, QStringLiteral("params"), QString::fromUtf8(QJsonDocument(obj).toJson(QJsonDocument::Compact)));
        }
        m_xml.writeEndElement();
        m_jobs.append({path, image, {}});
    }

private:
    QXmlStreamWriter &m_xml;
    QList<PngJob> &m_jobs;
    int m_layers = 0;
    int m_masks = 0;
};

QImage decodeImage(const QByteArray &data)
{
    QImage img;
    img.loadFromData(data);
    return img;
}

void placeInto(QImage &canvas, const QImage &src, const QPoint &at)
{
    if (src.isNull()) {
        return;
    }
    const QImage s = src.format() == QImage::Format_ARGB32_Premultiplied ? src : src.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    const QRect target = QRect(at, s.size()).intersected(canvas.rect());
    if (target.isEmpty()) {
        return;
    }
    for (int y = target.top(); y <= target.bottom(); ++y) {
        const auto *in = reinterpret_cast<const quint32 *>(s.constScanLine(y - at.y())) + (target.left() - at.x());
        auto *out = reinterpret_cast<quint32 *>(canvas.scanLine(y)) + target.left();
        std::copy(in, in + target.width(), out);
    }
}

class Reader {
public:
    Reader(const ZipReader &zip, const QSize &size)
        : m_zip(zip)
        , m_size(size)
    {
    }

    bool attrBool(const QXmlStreamAttributes &a, const QString &name, bool fallback)
    {
        const QStringView v = value(a, name);
        if (v.isEmpty()) {
            return fallback;
        }
        return v == QLatin1String("true") || v == QLatin1String("1");
    }

    QStringView value(const QXmlStreamAttributes &a, const QString &name)
    {
        QStringView v = a.value(kNs, name);
        if (v.isEmpty()) {
            v = a.value(QStringLiteral("kwickphoto:") + name);
        }
        return v;
    }

    void common(const QXmlStreamAttributes &a, Layer &layer)
    {
        layer.name = a.value(QStringLiteral("name")).toString();
        bool ok = false;
        const double op = a.value(QStringLiteral("opacity")).toDouble(&ok);
        layer.opacity = ok ? float(std::clamp(op, 0.0, 1.0)) : 1.0f;
        const QStringView vis = a.value(QStringLiteral("visibility"));
        layer.visible = vis != QLatin1String("hidden") && a.value(QStringLiteral("hidden")) != QLatin1String("true");
        const QStringView key = value(a, QStringLiteral("mode"));
        BlendMode mode = blendModeFromOra(a.value(QStringLiteral("composite-op")).toString());
        if (!key.isEmpty()) {
            mode = blendModeFromKey(key.toLatin1(), mode);
        }
        layer.mode = mode;
        layer.locked = attrBool(a, QStringLiteral("locked"), false) || a.value(QStringLiteral("edit-locked")) == QLatin1String("true");
        layer.alphaLocked = attrBool(a, QStringLiteral("alpha-locked"), false);
        const QString maskPath = value(a, QStringLiteral("mask")).toString();
        if (!maskPath.isEmpty()) {
            const QImage m = decodeImage(m_zip.read(maskPath));
            if (!m.isNull()) {
                QImage gray = m.convertToFormat(QImage::Format_Grayscale8);
                if (gray.size() != m_size) {
                    QImage full(m_size, QImage::Format_Grayscale8);
                    full.fill(255);
                    QPainter p(&full);
                    p.setCompositionMode(QPainter::CompositionMode_Source);
                    p.drawImage(0, 0, gray);
                    p.end();
                    gray = full;
                }
                layer.mask = gray;
                layer.maskEnabled = attrBool(a, QStringLiteral("mask-enabled"), true);
            }
        }
    }

    LayerPtr readStack(QXmlStreamReader &xml, bool root)
    {
        auto group = Layer::group(QString());
        if (!root) {
            const QXmlStreamAttributes a = xml.attributes();
            common(a, *group);
            const QStringView iso = a.value(QStringLiteral("isolation"));
            const QStringView key = value(a, QStringLiteral("mode"));
            if (key.isEmpty() && iso != QLatin1String("isolate") && group->mode == BlendMode::Normal) {
                group->mode = BlendMode::PassThrough;
            }
            group->expanded = !attrBool(a, QStringLiteral("collapsed"), false);
            if (group->name.isEmpty()) {
                group->name = QStringLiteral("Group");
            }
        }
        std::vector<LayerPtr> topFirst;
        while (xml.readNextStartElement()) {
            if (xml.name() == QLatin1String("stack")) {
                topFirst.push_back(readStack(xml, false));
            } else if (xml.name() == QLatin1String("layer")) {
                topFirst.push_back(readLayer(xml));
                xml.skipCurrentElement();
            } else {
                xml.skipCurrentElement();
            }
        }
        group->children.assign(topFirst.rbegin(), topFirst.rend());
        return group;
    }

    LayerPtr readLayer(QXmlStreamReader &xml)
    {
        const QXmlStreamAttributes a = xml.attributes();
        const QString adj = value(a, QStringLiteral("adjustment")).toString();
        LayerPtr layer;
        if (!adj.isEmpty() && adjustmentFromKey(adj.toLatin1()) != AdjustKind::None) {
            Adjustment adjustment = Adjustment::defaults(adjustmentFromKey(adj.toLatin1()));
            const QString params = value(a, QStringLiteral("params")).toString();
            if (!params.isEmpty()) {
                const QJsonDocument doc = QJsonDocument::fromJson(params.toUtf8());
                if (doc.isObject()) {
                    adjustment = Adjustment::fromMap(doc.object().toVariantMap());
                    if (adjustment.kind == AdjustKind::None) {
                        adjustment.kind = adjustmentFromKey(adj.toLatin1());
                    }
                }
            }
            layer = Layer::adjustmentLayer(adjustment, QString());
        } else {
            layer = Layer::pixel(m_size, QString());
            const QString src = a.value(QStringLiteral("src")).toString();
            const QImage img = decodeImage(m_zip.read(src));
            const QPoint at(a.value(QStringLiteral("x")).toInt(), a.value(QStringLiteral("y")).toInt());
            placeInto(layer->image, img, at);
            ++m_pixelLayers;
        }
        common(a, *layer);
        if (layer->name.isEmpty()) {
            layer->name = QStringLiteral("Layer");
        }
        return layer;
    }

    int pixelLayers() const { return m_pixelLayers; }

private:
    const ZipReader &m_zip;
    QSize m_size;
    int m_pixelLayers = 0;
};

}

bool saveOra(const QString &path, const SaveDocument &doc, QString *error)
{
    if (!doc.root || doc.size.isEmpty()) {
        if (error) {
            *error = QStringLiteral("Nothing to save");
        }
        return false;
    }
    QList<PngJob> jobs;
    QByteArray stackXml;
    {
        QXmlStreamWriter xml(&stackXml);
        xml.setAutoFormatting(true);
        xml.writeStartDocument();
        xml.writeNamespace(kNs, QStringLiteral("kwickphoto"));
        xml.writeStartElement(QStringLiteral("image"));
        xml.writeAttribute(QStringLiteral("version"), QStringLiteral("0.0.5"));
        xml.writeAttribute(QStringLiteral("w"), QString::number(doc.size.width()));
        xml.writeAttribute(QStringLiteral("h"), QString::number(doc.size.height()));
        xml.writeAttribute(QStringLiteral("xres"), QString::number(qRound(doc.dpi)));
        xml.writeAttribute(QStringLiteral("yres"), QString::number(qRound(doc.dpi)));
        if (!doc.horizontalGuides.isEmpty()) {
            xml.writeAttribute(kNs, QStringLiteral("guides-h"), joinInts(doc.horizontalGuides));
        }
        if (!doc.verticalGuides.isEmpty()) {
            xml.writeAttribute(kNs, QStringLiteral("guides-v"), joinInts(doc.verticalGuides));
        }
        Writer writer(xml, jobs);
        writer.stack(*doc.root, true);
        xml.writeEndElement();
        xml.writeEndDocument();
    }
    QImage merged = doc.merged.isNull() ? QImage(doc.size, QImage::Format_ARGB32) : doc.merged.convertToFormat(QImage::Format_ARGB32);
    if (doc.merged.isNull()) {
        merged.fill(Qt::transparent);
    }
    jobs.append({QStringLiteral("mergedimage.png"), merged, {}});
    jobs.append({QStringLiteral("Thumbnails/thumbnail.png"), merged.width() > 256 || merged.height() > 256 ? merged.scaled(256, 256, Qt::KeepAspectRatio, Qt::SmoothTransformation) : merged, {}});
    QtConcurrent::blockingMap(jobs, [](PngJob &job) { job.data = encodePng(job.image); });

    QSaveFile file(path);
    if (!file.open(QIODevice::WriteOnly)) {
        if (error) {
            *error = file.errorString();
        }
        return false;
    }
    ZipWriter zip(&file);
    zip.add(QStringLiteral("mimetype"), QByteArrayLiteral("image/openraster"), false);
    zip.add(QStringLiteral("stack.xml"), stackXml, true);
    for (const PngJob &job : jobs) {
        if (job.data.isEmpty()) {
            if (error) {
                *error = QStringLiteral("Could not encode %1").arg(job.path);
            }
            file.cancelWriting();
            return false;
        }
        zip.add(job.path, job.data, false);
    }
    if (!zip.finish() || !file.commit()) {
        if (error) {
            *error = file.errorString().isEmpty() ? QStringLiteral("Could not write the file") : file.errorString();
        }
        return false;
    }
    return true;
}

LoadedImage loadOra(const QString &path)
{
    LoadedImage result;
    result.format = "ora";
    ZipReader zip;
    if (!zip.openFile(path)) {
        result.error = zip.error();
        return result;
    }
    bool ok = false;
    const QByteArray stackXml = zip.read(QStringLiteral("stack.xml"), &ok);
    if (!ok) {
        result.error = QStringLiteral("The file has no readable stack.xml");
        return result;
    }
    QXmlStreamReader xml(stackXml);
    if (!xml.readNextStartElement() || xml.name() != QLatin1String("image")) {
        result.error = QStringLiteral("The OpenRaster stack is not valid");
        return result;
    }
    const QXmlStreamAttributes a = xml.attributes();
    const int w = a.value(QStringLiteral("w")).toInt();
    const int h = a.value(QStringLiteral("h")).toInt();
    if (w <= 0 || h <= 0 || qint64(w) * h > (qint64(1) << 30)) {
        result.error = QStringLiteral("The image size is not valid");
        return result;
    }
    result.size = QSize(w, h);
    bool dpiOk = false;
    const double xres = a.value(QStringLiteral("xres")).toDouble(&dpiOk);
    if (dpiOk && xres > 0) {
        result.dpi = xres;
    }
    QStringView gh = a.value(kNs, QStringLiteral("guides-h"));
    QStringView gv = a.value(kNs, QStringLiteral("guides-v"));
    result.horizontalGuides = splitInts(gh);
    result.verticalGuides = splitInts(gv);
    Reader reader(zip, result.size);
    LayerPtr root;
    while (xml.readNextStartElement()) {
        if (xml.name() == QLatin1String("stack") && !root) {
            root = reader.readStack(xml, true);
        } else {
            xml.skipCurrentElement();
        }
    }
    if (xml.hasError() && !root) {
        result.error = xml.errorString();
        return result;
    }
    if (!root) {
        root = Layer::group(QString());
    }
    if (root->children.empty()) {
        const QImage merged = decodeImage(zip.read(QStringLiteral("mergedimage.png")));
        if (!merged.isNull()) {
            auto layer = Layer::pixel(result.size, QStringLiteral("Background"));
            placeInto(layer->image, merged, QPoint());
            root->children.push_back(layer);
        }
    }
    root->name = QStringLiteral("Root");
    result.root = root;
    result.layered = true;
    return result;
}

}
