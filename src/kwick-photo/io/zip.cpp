#include "zip.h"

#include <QFile>
#include <algorithm>
#include <zlib.h>

namespace kp::io {

namespace {

void put16(QByteArray &b, quint16 v)
{
    b.append(char(v & 0xff));
    b.append(char((v >> 8) & 0xff));
}

void put32(QByteArray &b, quint32 v)
{
    put16(b, quint16(v & 0xffff));
    put16(b, quint16(v >> 16));
}

quint16 get16(const QByteArray &b, qint64 at)
{
    const auto *p = reinterpret_cast<const uchar *>(b.constData()) + at;
    return quint16(p[0] | (p[1] << 8));
}

quint32 get32(const QByteArray &b, qint64 at)
{
    const auto *p = reinterpret_cast<const uchar *>(b.constData()) + at;
    return quint32(p[0]) | (quint32(p[1]) << 8) | (quint32(p[2]) << 16) | (quint32(p[3]) << 24);
}

}

quint32 crc32Of(const QByteArray &data)
{
    uLong crc = crc32(0L, Z_NULL, 0);
    qint64 done = 0;
    while (done < data.size()) {
        const uInt chunk = uInt(std::min<qint64>(data.size() - done, 1 << 30));
        crc = crc32(crc, reinterpret_cast<const Bytef *>(data.constData() + done), chunk);
        done += chunk;
    }
    return quint32(crc);
}

QByteArray deflateRaw(const QByteArray &data)
{
    z_stream s{};
    if (deflateInit2(&s, 6, Z_DEFLATED, -15, 8, Z_DEFAULT_STRATEGY) != Z_OK) {
        return {};
    }
    QByteArray out;
    out.resize(qsizetype(deflateBound(&s, uLong(data.size()))) + 64);
    s.next_in = reinterpret_cast<Bytef *>(const_cast<char *>(data.constData()));
    s.avail_in = uInt(data.size());
    s.next_out = reinterpret_cast<Bytef *>(out.data());
    s.avail_out = uInt(out.size());
    const int r = deflate(&s, Z_FINISH);
    const qsizetype produced = qsizetype(s.total_out);
    deflateEnd(&s);
    if (r != Z_STREAM_END) {
        return {};
    }
    out.resize(produced);
    return out;
}

static bool inflateWith(int windowBits, const char *data, qint64 size, qint64 expected, QByteArray *out)
{
    if (expected < 0 || expected > (qint64(1) << 31)) {
        return false;
    }
    z_stream s{};
    if (inflateInit2(&s, windowBits) != Z_OK) {
        return false;
    }
    out->resize(qsizetype(expected));
    s.next_in = reinterpret_cast<Bytef *>(const_cast<char *>(data));
    s.avail_in = uInt(size);
    s.next_out = reinterpret_cast<Bytef *>(out->data());
    s.avail_out = uInt(expected);
    int r = inflate(&s, Z_FINISH);
    if (r == Z_BUF_ERROR && s.avail_out == 0) {
        r = Z_STREAM_END;
    }
    const qint64 produced = qint64(s.total_out);
    inflateEnd(&s);
    if (r != Z_STREAM_END || produced != expected) {
        return false;
    }
    return true;
}

bool inflateRaw(const QByteArray &data, qint64 expected, QByteArray *out)
{
    return inflateWith(-15, data.constData(), data.size(), expected, out);
}

bool inflateZlib(const char *data, qint64 size, qint64 expected, QByteArray *out)
{
    return inflateWith(15, data, size, expected, out);
}

ZipWriter::ZipWriter(QIODevice *device)
    : m_device(device)
{
}

bool ZipWriter::add(const QString &name, const QByteArray &data, bool compress)
{
    if (!m_ok) {
        return false;
    }
    Entry e;
    e.name = name.toUtf8();
    e.crc = crc32Of(data);
    e.size = quint32(data.size());
    QByteArray payload = data;
    if (compress) {
        QByteArray packed = deflateRaw(data);
        if (!packed.isEmpty() && packed.size() < data.size()) {
            payload = packed;
            e.method = 8;
        }
    }
    e.compressedSize = quint32(payload.size());
    const qint64 pos = m_device->pos();
    if (pos > 0xfffffff0LL || data.size() > 0xfffffff0LL) {
        m_ok = false;
        return false;
    }
    e.offset = quint32(pos);
    QByteArray h;
    put32(h, 0x04034b50);
    put16(h, 20);
    put16(h, 0x0800);
    put16(h, e.method);
    put16(h, 0);
    put16(h, 0x21);
    put32(h, e.crc);
    put32(h, e.compressedSize);
    put32(h, e.size);
    put16(h, quint16(e.name.size()));
    put16(h, 0);
    h.append(e.name);
    if (m_device->write(h) != h.size() || m_device->write(payload) != payload.size()) {
        m_ok = false;
        return false;
    }
    m_entries.append(e);
    return true;
}

bool ZipWriter::finish()
{
    if (!m_ok) {
        return false;
    }
    const qint64 start = m_device->pos();
    QByteArray cd;
    for (const Entry &e : m_entries) {
        put32(cd, 0x02014b50);
        put16(cd, 20);
        put16(cd, 20);
        put16(cd, 0x0800);
        put16(cd, e.method);
        put16(cd, 0);
        put16(cd, 0x21);
        put32(cd, e.crc);
        put32(cd, e.compressedSize);
        put32(cd, e.size);
        put16(cd, quint16(e.name.size()));
        put16(cd, 0);
        put16(cd, 0);
        put16(cd, 0);
        put16(cd, 0);
        put32(cd, 0);
        put32(cd, e.offset);
        cd.append(e.name);
    }
    const quint32 cdSize = quint32(cd.size());
    if (m_entries.size() > 0xfffe || start > 0xfffffff0LL) {
        m_ok = false;
        return false;
    }
    put32(cd, 0x06054b50);
    put16(cd, 0);
    put16(cd, 0);
    put16(cd, quint16(m_entries.size()));
    put16(cd, quint16(m_entries.size()));
    put32(cd, cdSize);
    put32(cd, quint32(start));
    put16(cd, 0);
    if (m_device->write(cd) != cd.size()) {
        m_ok = false;
    }
    return m_ok;
}

bool ZipReader::openFile(const QString &path)
{
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly)) {
        m_error = f.errorString();
        return false;
    }
    return open(f.readAll());
}

bool ZipReader::open(const QByteArray &archive)
{
    m_data = archive;
    m_entries.clear();
    m_order.clear();
    const qint64 n = m_data.size();
    if (n < 22) {
        m_error = QStringLiteral("not a zip archive");
        return false;
    }
    qint64 eocd = -1;
    const qint64 lowest = std::max<qint64>(0, n - 22 - 65535);
    for (qint64 i = n - 22; i >= lowest; --i) {
        if (get32(m_data, i) == 0x06054b50) {
            eocd = i;
            break;
        }
    }
    if (eocd < 0) {
        m_error = QStringLiteral("not a zip archive");
        return false;
    }
    const quint16 count = get16(m_data, eocd + 10);
    const quint32 cdSize = get32(m_data, eocd + 12);
    const quint32 cdOffset = get32(m_data, eocd + 16);
    if (count == 0xffff || cdOffset == 0xffffffffu || cdSize == 0xffffffffu) {
        m_error = QStringLiteral("zip64 archives are not supported");
        return false;
    }
    if (qint64(cdOffset) + qint64(cdSize) > eocd) {
        m_error = QStringLiteral("damaged zip archive");
        return false;
    }
    qint64 p = cdOffset;
    for (int i = 0; i < count; ++i) {
        if (p + 46 > eocd || get32(m_data, p) != 0x02014b50) {
            m_error = QStringLiteral("damaged zip directory");
            return false;
        }
        Entry e;
        const quint16 flags = get16(m_data, p + 8);
        e.method = get16(m_data, p + 10);
        e.crc = get32(m_data, p + 16);
        e.compressedSize = get32(m_data, p + 20);
        e.size = get32(m_data, p + 24);
        const quint16 nameLen = get16(m_data, p + 28);
        const quint16 extraLen = get16(m_data, p + 30);
        const quint16 commentLen = get16(m_data, p + 32);
        e.localOffset = get32(m_data, p + 42);
        if (p + 46 + nameLen + extraLen + commentLen > eocd) {
            m_error = QStringLiteral("damaged zip directory");
            return false;
        }
        const QByteArray rawName = m_data.mid(p + 46, nameLen);
        const QString name = (flags & 0x0800) ? QString::fromUtf8(rawName) : QString::fromLatin1(rawName);
        if (!m_entries.contains(name)) {
            m_order.append(name);
        }
        m_entries.insert(name, e);
        p += 46 + nameLen + extraLen + commentLen;
    }
    return true;
}

QStringList ZipReader::names() const
{
    return m_order;
}

bool ZipReader::contains(const QString &name) const
{
    return m_entries.contains(name);
}

QByteArray ZipReader::read(const QString &name, bool *ok) const
{
    if (ok) {
        *ok = false;
    }
    auto it = m_entries.constFind(name);
    if (it == m_entries.constEnd()) {
        return {};
    }
    const Entry &e = it.value();
    const qint64 lo = e.localOffset;
    if (lo + 30 > m_data.size() || get32(m_data, lo) != 0x04034b50) {
        return {};
    }
    const qint64 start = lo + 30 + get16(m_data, lo + 26) + get16(m_data, lo + 28);
    if (start + qint64(e.compressedSize) > m_data.size()) {
        return {};
    }
    const QByteArray payload = QByteArray::fromRawData(m_data.constData() + start, qsizetype(e.compressedSize));
    QByteArray out;
    if (e.method == 0) {
        if (e.compressedSize != e.size) {
            return {};
        }
        out = QByteArray(payload.constData(), payload.size());
    } else if (e.method == 8) {
        if (!inflateRaw(payload, e.size, &out)) {
            return {};
        }
    } else {
        return {};
    }
    if (crc32Of(out) != e.crc) {
        return {};
    }
    if (ok) {
        *ok = true;
    }
    return out;
}

}
