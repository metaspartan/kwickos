#include "imageio.h"
#include "zip.h"

#include <QFile>
#include <algorithm>
#include <cstring>

namespace kp::io {

namespace {

class Stream {
public:
    explicit Stream(const QByteArray &data)
        : m_data(reinterpret_cast<const uchar *>(data.constData()))
        , m_size(data.size())
    {
    }

    bool ok() const { return m_ok; }
    qint64 pos() const { return m_pos; }
    qint64 size() const { return m_size; }
    const uchar *at(qint64 p) const { return m_data + p; }

    bool need(qint64 n)
    {
        if (!m_ok || n < 0 || m_pos + n > m_size) {
            m_ok = false;
            return false;
        }
        return true;
    }

    void seek(qint64 p)
    {
        if (p < 0 || p > m_size) {
            m_ok = false;
            return;
        }
        m_pos = p;
    }

    void skip(qint64 n)
    {
        if (need(n)) {
            m_pos += n;
        }
    }

    quint8 u8()
    {
        if (!need(1)) {
            return 0;
        }
        return m_data[m_pos++];
    }

    quint16 u16()
    {
        if (!need(2)) {
            return 0;
        }
        const quint16 v = quint16((m_data[m_pos] << 8) | m_data[m_pos + 1]);
        m_pos += 2;
        return v;
    }

    quint32 u32()
    {
        if (!need(4)) {
            return 0;
        }
        const quint32 v = (quint32(m_data[m_pos]) << 24) | (quint32(m_data[m_pos + 1]) << 16) | (quint32(m_data[m_pos + 2]) << 8) | quint32(m_data[m_pos + 3]);
        m_pos += 4;
        return v;
    }

    quint64 u64()
    {
        const quint64 hi = u32();
        const quint64 lo = u32();
        return (hi << 32) | lo;
    }

    qint16 i16() { return qint16(u16()); }
    qint32 i32() { return qint32(u32()); }

    QByteArray bytes(qint64 n)
    {
        if (!need(n)) {
            return {};
        }
        QByteArray b(reinterpret_cast<const char *>(m_data + m_pos), qsizetype(n));
        m_pos += n;
        return b;
    }

    qint64 len(bool big)
    {
        if (big) {
            const quint64 v = u64();
            return v > quint64(m_size) ? -1 : qint64(v);
        }
        return qint64(u32());
    }

private:
    const uchar *m_data;
    qint64 m_size;
    qint64 m_pos = 0;
    bool m_ok = true;
};

struct ChannelInfo {
    qint16 id = 0;
    qint64 length = 0;
};

struct Record {
    QRect rect;
    QList<ChannelInfo> channels;
    QByteArray blend = "norm";
    quint8 opacity = 255;
    quint8 flags = 0;
    QRect maskRect;
    quint8 maskDefault = 0;
    quint8 maskFlags = 0;
    bool hasMask = false;
    QString name;
    int section = 0;
    QByteArray sectionBlend;
    QHash<qint16, QByteArray> planes;
};

struct Header {
    int version = 1;
    int channels = 0;
    int width = 0;
    int height = 0;
    int depth = 8;
    int mode = 3;
    bool big() const { return version == 2; }
};

bool unpackBits(const uchar *src, qint64 srcLen, uchar *dst, qint64 dstLen)
{
    qint64 i = 0;
    qint64 o = 0;
    while (o < dstLen) {
        if (i >= srcLen) {
            return false;
        }
        const int n = qint8(src[i++]);
        if (n >= 0) {
            const qint64 count = n + 1;
            if (i + count > srcLen || o + count > dstLen) {
                return false;
            }
            std::memcpy(dst + o, src + i, size_t(count));
            i += count;
            o += count;
        } else if (n != -128) {
            const qint64 count = 1 - n;
            if (i >= srcLen || o + count > dstLen) {
                return false;
            }
            std::memset(dst + o, src[i++], size_t(count));
            o += count;
        }
    }
    return true;
}

bool decodePlane(Stream &s, qint64 end, const Header &h, int w, int rows, int compression, QByteArray *out)
{
    const int bpc = h.depth / 8;
    const qint64 rowBytes = qint64(w) * bpc;
    const qint64 total = rowBytes * rows;
    if (total > (qint64(1) << 31)) {
        return false;
    }
    if (total == 0) {
        out->clear();
        s.seek(std::min(end, s.size()));
        return true;
    }
    out->resize(qsizetype(total));
    auto *dst = reinterpret_cast<uchar *>(out->data());
    if (compression == 0) {
        if (!s.need(total) || s.pos() + total > end) {
            return false;
        }
        std::memcpy(dst, s.at(s.pos()), size_t(total));
        s.skip(total);
        return true;
    }
    if (compression == 1) {
        QList<qint64> counts(rows);
        for (int r = 0; r < rows; ++r) {
            counts[r] = h.big() ? s.u32() : s.u16();
        }
        if (!s.ok()) {
            return false;
        }
        for (int r = 0; r < rows; ++r) {
            if (!s.need(counts[r]) || s.pos() + counts[r] > end) {
                return false;
            }
            if (!unpackBits(s.at(s.pos()), counts[r], dst + r * rowBytes, rowBytes)) {
                return false;
            }
            s.skip(counts[r]);
        }
        return true;
    }
    if (compression == 2 || compression == 3) {
        const qint64 avail = end - s.pos();
        if (avail < 0 || !s.need(avail)) {
            return false;
        }
        QByteArray tmp;
        if (!inflateZlib(reinterpret_cast<const char *>(s.at(s.pos())), avail, total, &tmp)) {
            return false;
        }
        s.skip(avail);
        std::memcpy(dst, tmp.constData(), size_t(total));
        if (compression == 3) {
            for (int r = 0; r < rows; ++r) {
                uchar *row = dst + r * rowBytes;
                if (bpc == 1) {
                    for (int x = 1; x < w; ++x) {
                        row[x] = uchar(row[x] + row[x - 1]);
                    }
                } else if (bpc == 2) {
                    for (int x = 1; x < w; ++x) {
                        const quint16 prev = quint16((row[2 * x - 2] << 8) | row[2 * x - 1]);
                        const quint16 cur = quint16(((row[2 * x] << 8) | row[2 * x + 1]) + prev);
                        row[2 * x] = uchar(cur >> 8);
                        row[2 * x + 1] = uchar(cur & 0xff);
                    }
                } else {
                    return false;
                }
            }
        }
        return true;
    }
    return false;
}

inline quint8 sample(const QByteArray &plane, qint64 index, int bpc)
{
    const auto *p = reinterpret_cast<const uchar *>(plane.constData());
    if (bpc == 1) {
        return p[index];
    }
    if (bpc == 2) {
        const quint32 v = (quint32(p[2 * index]) << 8) | p[2 * index + 1];
        return quint8((v * 255 + 32767) / 65535);
    }
    float f;
    const quint32 bits = (quint32(p[4 * index]) << 24) | (quint32(p[4 * index + 1]) << 16) | (quint32(p[4 * index + 2]) << 8) | p[4 * index + 3];
    std::memcpy(&f, &bits, 4);
    return quint8(std::clamp(f, 0.0f, 1.0f) * 255.0f + 0.5f);
}

QImage composeRect(const Header &h, int w, int rows, const QByteArray *r, const QByteArray *g, const QByteArray *b, const QByteArray *a)
{
    QImage img(w, rows, QImage::Format_ARGB32);
    const int bpc = h.depth / 8;
    for (int y = 0; y < rows; ++y) {
        auto *line = reinterpret_cast<quint32 *>(img.scanLine(y));
        for (int x = 0; x < w; ++x) {
            const qint64 i = qint64(y) * w + x;
            const quint8 rv = r ? sample(*r, i, bpc) : 0;
            const quint8 gv = g ? sample(*g, i, bpc) : rv;
            const quint8 bv = b ? sample(*b, i, bpc) : rv;
            const quint8 av = a ? sample(*a, i, bpc) : 255;
            line[x] = (quint32(av) << 24) | (quint32(rv) << 16) | (quint32(gv) << 8) | bv;
        }
    }
    return img;
}

bool validPlane(const QByteArray *p, int w, int rows, int bpc)
{
    return p && p->size() == qint64(w) * rows * bpc;
}

QImage recordImage(const Header &h, const Record &rec)
{
    const int w = rec.rect.width();
    const int rows = rec.rect.height();
    const int bpc = h.depth / 8;
    auto plane = [&](qint16 id) -> const QByteArray * {
        auto it = rec.planes.constFind(id);
        if (it == rec.planes.constEnd() || !validPlane(&it.value(), w, rows, bpc)) {
            return nullptr;
        }
        return &it.value();
    };
    if (h.mode == 1 || h.mode == 8) {
        return composeRect(h, w, rows, plane(0), nullptr, nullptr, plane(-1));
    }
    return composeRect(h, w, rows, plane(0), plane(1), plane(2), plane(-1));
}

void placePremultiplied(QImage &canvas, const QImage &src, const QPoint &at)
{
    const QImage s = src.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    const QRect target = QRect(at, s.size()).intersected(canvas.rect());
    for (int y = target.top(); y <= target.bottom(); ++y) {
        const auto *in = reinterpret_cast<const quint32 *>(s.constScanLine(y - at.y())) + (target.left() - at.x());
        auto *out = reinterpret_cast<quint32 *>(canvas.scanLine(y)) + target.left();
        std::copy(in, in + target.width(), out);
    }
}

bool readRecords(Stream &s, const Header &h, qint64 end, QList<Record> &records)
{
    if (end - s.pos() < 2) {
        return true;
    }
    int count = s.i16();
    count = std::abs(count);
    if (count > 10000) {
        return false;
    }
    for (int i = 0; i < count; ++i) {
        Record rec;
        const qint32 top = s.i32();
        const qint32 left = s.i32();
        const qint32 bottom = s.i32();
        const qint32 right = s.i32();
        if (bottom < top || right < left || qint64(bottom - top) * (right - left) > (qint64(1) << 28)) {
            return false;
        }
        rec.rect = QRect(left, top, right - left, bottom - top);
        const int nch = s.u16();
        if (nch > 64) {
            return false;
        }
        for (int c = 0; c < nch; ++c) {
            ChannelInfo ci;
            ci.id = s.i16();
            ci.length = s.len(h.big());
            if (ci.length < 0) {
                return false;
            }
            rec.channels.append(ci);
        }
        const QByteArray sig = s.bytes(4);
        if (sig != "8BIM" && sig != "8B64") {
            return false;
        }
        rec.blend = s.bytes(4);
        rec.opacity = s.u8();
        s.u8();
        rec.flags = s.u8();
        s.u8();
        const qint64 extra = s.u32();
        const qint64 extraEnd = s.pos() + extra;
        if (!s.ok() || extraEnd > end) {
            return false;
        }
        const qint64 maskLen = s.u32();
        const qint64 maskEnd = s.pos() + maskLen;
        if (maskLen >= 20 && maskEnd <= extraEnd) {
            const qint32 mt = s.i32();
            const qint32 ml = s.i32();
            const qint32 mb = s.i32();
            const qint32 mr = s.i32();
            rec.maskDefault = s.u8();
            rec.maskFlags = s.u8();
            if (mb >= mt && mr >= ml && qint64(mb - mt) * (mr - ml) <= (qint64(1) << 28)) {
                rec.maskRect = QRect(ml, mt, mr - ml, mb - mt);
                rec.hasMask = true;
            }
        }
        s.seek(maskEnd);
        const qint64 rangesLen = s.u32();
        s.skip(rangesLen);
        const int nameLen = s.u8();
        const QByteArray pascal = s.bytes(nameLen);
        rec.name = QString::fromLatin1(pascal);
        const int padded = ((nameLen + 1 + 3) / 4) * 4;
        s.skip(padded - nameLen - 1);
        while (s.ok() && s.pos() + 12 <= extraEnd) {
            const QByteArray bsig = s.bytes(4);
            if (bsig != "8BIM" && bsig != "8B64") {
                break;
            }
            const QByteArray key = s.bytes(4);
            const qint64 blen = s.u32();
            const qint64 bstart = s.pos();
            if (bstart + blen > extraEnd) {
                break;
            }
            if (key == "luni" && blen >= 4) {
                const quint32 chars = s.u32();
                if (chars * 2 + 4 <= quint64(blen)) {
                    QString n;
                    n.reserve(int(chars));
                    for (quint32 k = 0; k < chars; ++k) {
                        n.append(QChar(s.u16()));
                    }
                    while (n.endsWith(QChar(0))) {
                        n.chop(1);
                    }
                    rec.name = n;
                }
            } else if ((key == "lsct" || key == "lsdk") && blen >= 4) {
                rec.section = int(s.u32());
                if (blen >= 12) {
                    s.skip(4);
                    rec.sectionBlend = s.bytes(4);
                }
            }
            s.seek(bstart + blen);
            if (blen % 2 && s.pos() < extraEnd && s.pos() + 4 <= extraEnd && std::memcmp(s.at(s.pos()), "8B", 2) != 0) {
                s.skip(1);
            }
        }
        s.seek(extraEnd);
        if (!s.ok()) {
            return false;
        }
        records.append(rec);
    }
    for (Record &rec : records) {
        for (const ChannelInfo &ci : rec.channels) {
            const qint64 start = s.pos();
            const qint64 chEnd = start + ci.length;
            if (chEnd > end || ci.length < 2) {
                if (ci.length == 0) {
                    continue;
                }
                return false;
            }
            const int compression = s.u16();
            QRect r = rec.rect;
            if (ci.id == -2) {
                r = rec.maskRect;
            } else if (ci.id < -2) {
                s.seek(chEnd);
                continue;
            }
            QByteArray plane;
            if (decodePlane(s, chEnd, h, r.width(), r.height(), compression, &plane)) {
                rec.planes.insert(ci.id, plane);
            }
            s.seek(chEnd);
            if (!s.ok()) {
                return false;
            }
        }
    }
    return true;
}

LayerPtr buildTree(const Header &h, QList<Record> &records, const QSize &size)
{
    auto root = Layer::group(QStringLiteral("Root"));
    std::vector<LayerPtr> stack{root};
    for (Record &rec : records) {
        if (rec.section == 3) {
            auto g = Layer::group(QString());
            stack.push_back(g);
            continue;
        }
        LayerPtr layer;
        if (rec.section == 1 || rec.section == 2) {
            if (stack.size() > 1) {
                layer = stack.back();
                stack.pop_back();
            } else {
                layer = Layer::group(QString());
            }
            layer->expanded = rec.section == 1;
            const QByteArray key = rec.sectionBlend.isEmpty() ? rec.blend : rec.sectionBlend;
            layer->mode = key == "pass" ? BlendMode::PassThrough : blendModeFromPsd(key);
        } else {
            layer = Layer::pixel(size, QString());
            if (!rec.rect.isEmpty()) {
                const QImage img = recordImage(h, rec);
                placePremultiplied(layer->image, img, rec.rect.topLeft());
            }
            layer->mode = blendModeFromPsd(rec.blend);
            if (layer->mode == BlendMode::PassThrough) {
                layer->mode = BlendMode::Normal;
            }
        }
        layer->name = rec.name.isEmpty() ? (layer->isGroup() ? QStringLiteral("Group") : QStringLiteral("Layer")) : rec.name;
        layer->opacity = float(rec.opacity) / 255.0f;
        layer->visible = !(rec.flags & 0x02);
        if (rec.hasMask) {
            auto it = rec.planes.constFind(-2);
            QImage mask(size, QImage::Format_Grayscale8);
            mask.fill(rec.maskDefault);
            const int bpc = h.depth / 8;
            if (it != rec.planes.constEnd() && validPlane(&it.value(), rec.maskRect.width(), rec.maskRect.height(), bpc)) {
                const QRect target = rec.maskRect.intersected(mask.rect());
                for (int y = target.top(); y <= target.bottom(); ++y) {
                    uchar *line = mask.scanLine(y);
                    for (int x = target.left(); x <= target.right(); ++x) {
                        const qint64 i = qint64(y - rec.maskRect.top()) * rec.maskRect.width() + (x - rec.maskRect.left());
                        line[x] = sample(it.value(), i, bpc);
                    }
                }
            }
            layer->mask = mask;
            layer->maskEnabled = !(rec.maskFlags & 0x02);
        }
        stack.back()->children.push_back(layer);
    }
    while (stack.size() > 1) {
        LayerPtr g = stack.back();
        stack.pop_back();
        if (g->name.isEmpty()) {
            g->name = QStringLiteral("Group");
        }
        stack.back()->children.push_back(g);
    }
    return root;
}

QImage readMerged(Stream &s, const Header &h)
{
    const int compression = s.u16();
    const int w = h.width;
    const int rows = h.height;
    const int bpc = h.depth / 8;
    const qint64 rowBytes = qint64(w) * bpc;
    const int base = (h.mode == 1 || h.mode == 8) ? 1 : 3;
    const int use = std::min(h.channels, base + 1);
    QList<QByteArray> planes(use);
    if (compression == 0) {
        for (int c = 0; c < use; ++c) {
            if (!decodePlane(s, s.size(), h, w, rows, 0, &planes[c])) {
                return {};
            }
        }
    } else if (compression == 1) {
        QList<qint64> counts(qsizetype(h.channels) * rows);
        for (qint64 &c : counts) {
            c = h.big() ? s.u32() : s.u16();
        }
        if (!s.ok()) {
            return {};
        }
        for (int c = 0; c < use; ++c) {
            planes[c].resize(qsizetype(rowBytes * rows));
            auto *dst = reinterpret_cast<uchar *>(planes[c].data());
            for (int r = 0; r < rows; ++r) {
                const qint64 n = counts[qsizetype(c) * rows + r];
                if (!s.need(n) || !unpackBits(s.at(s.pos()), n, dst + r * rowBytes, rowBytes)) {
                    return {};
                }
                s.skip(n);
            }
        }
    } else {
        return {};
    }
    const QByteArray *alpha = use > base ? &planes[base] : nullptr;
    if (base == 1) {
        return composeRect(h, w, rows, &planes[0], nullptr, nullptr, alpha);
    }
    if (use < 3) {
        return {};
    }
    return composeRect(h, w, rows, &planes[0], &planes[1], &planes[2], alpha);
}

}

LoadedImage loadPsd(const QString &path)
{
    LoadedImage result;
    result.format = "psd";
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        result.error = file.errorString();
        return result;
    }
    const QByteArray data = file.readAll();
    Stream s(data);
    if (s.bytes(4) != "8BPS") {
        result.error = QStringLiteral("This is not a PSD file");
        return result;
    }
    Header h;
    h.version = s.u16();
    s.skip(6);
    h.channels = s.u16();
    h.height = int(s.u32());
    h.width = int(s.u32());
    h.depth = s.u16();
    h.mode = s.u16();
    if (!s.ok() || (h.version != 1 && h.version != 2)) {
        result.error = QStringLiteral("This PSD version is not supported");
        return result;
    }
    if (h.width <= 0 || h.height <= 0 || qint64(h.width) * h.height > (qint64(1) << 30) || h.channels < 1 || h.channels > 56) {
        result.error = QStringLiteral("The image size is not valid");
        return result;
    }
    if (h.depth != 8 && h.depth != 16 && h.depth != 32) {
        result.error = QStringLiteral("Only 8, 16 and 32 bits per channel are supported");
        return result;
    }
    if (h.mode != 3 && h.mode != 1 && h.mode != 8) {
        result.error = QStringLiteral("Only RGB and grayscale PSD files are supported");
        return result;
    }
    result.size = QSize(h.width, h.height);
    s.skip(s.u32());
    const qint64 resLen = s.u32();
    const qint64 resEnd = s.pos() + resLen;
    while (s.ok() && s.pos() + 12 <= resEnd) {
        if (s.bytes(4) != "8BIM") {
            break;
        }
        const int id = s.u16();
        const int nameLen = s.u8();
        s.skip(nameLen + ((nameLen + 1) % 2));
        const qint64 size = s.u32();
        const qint64 start = s.pos();
        if (id == 0x03ED && size >= 16) {
            const quint32 hres = s.u32();
            const int unit = s.u16();
            const double dpi = double(hres) / 65536.0;
            if (dpi > 0) {
                result.dpi = unit == 2 ? dpi * 2.54 : dpi;
            }
        }
        s.seek(start + size + (size % 2));
    }
    s.seek(resEnd);
    if (!s.ok()) {
        result.error = QStringLiteral("The PSD file is damaged");
        return result;
    }
    const qint64 lmLen = s.len(h.big());
    const qint64 lmStart = s.pos();
    const qint64 lmEnd = lmStart + lmLen;
    QList<Record> records;
    bool recordsOk = true;
    if (lmLen > 0 && lmEnd <= s.size()) {
        const qint64 liLen = s.len(h.big());
        const qint64 liEnd = s.pos() + liLen;
        if (liLen > 0 && liEnd <= lmEnd) {
            recordsOk = readRecords(s, h, liEnd, records);
        }
        s.seek(std::min(liEnd, lmEnd));
        if (records.isEmpty() && s.ok() && s.pos() + 4 <= lmEnd) {
            const qint64 gl = s.u32();
            s.skip(gl);
            while (s.ok() && s.pos() + 12 <= lmEnd) {
                const QByteArray sig = s.bytes(4);
                if (sig != "8BIM" && sig != "8B64") {
                    break;
                }
                const QByteArray key = s.bytes(4);
                const bool longLen = h.big() && (key == "Lr16" || key == "Lr32" || key == "Layr" || key == "LMsk" || key == "Mt16" || key == "Mt32" || key == "Mtrn" || key == "Alph" || key == "FMsk" || key == "lnk2" || key == "FEid" || key == "FXid" || key == "PxSD");
                const qint64 blen = s.len(longLen);
                const qint64 bstart = s.pos();
                if (blen < 0 || bstart + blen > lmEnd) {
                    break;
                }
                if (key == "Lr16" || key == "Lr32" || key == "Layr") {
                    recordsOk = readRecords(s, h, bstart + blen, records);
                }
                s.seek(bstart + blen);
                while (s.ok() && s.pos() < lmEnd && (s.pos() - lmStart) % 4) {
                    s.skip(1);
                }
            }
        }
    }
    if (!s.ok() && records.isEmpty()) {
        result.error = QStringLiteral("The PSD file is damaged");
        return result;
    }
    if (recordsOk && !records.isEmpty()) {
        result.root = buildTree(h, records, result.size);
        result.layered = true;
        if (!result.root->children.empty()) {
            return result;
        }
    }
    Stream m(data);
    m.seek(lmEnd);
    const QImage merged = m.ok() ? readMerged(m, h) : QImage();
    if (merged.isNull()) {
        result.error = QStringLiteral("The PSD file has no readable image data");
        result.root.reset();
        return result;
    }
    auto root = Layer::group(QStringLiteral("Root"));
    auto layer = Layer::pixel(result.size, QStringLiteral("Background"));
    placePremultiplied(layer->image, merged, QPoint());
    root->children.push_back(layer);
    result.root = root;
    result.layered = true;
    return result;
}

}
