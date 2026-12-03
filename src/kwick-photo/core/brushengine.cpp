#include "brushengine.h"

#include <algorithm>
#include <cmath>
#include <cstring>

namespace kp {

float brushFalloff(float distance, float radius, float hardness, bool aliased)
{
    if (aliased) {
        return distance <= std::max(radius, 0.5f) ? 1.0f : 0.0f;
    }
    const float edge = std::clamp(radius + 0.5f - distance, 0.0f, 1.0f);
    if (edge <= 0.0f) {
        return 0.0f;
    }
    if (radius <= 0.0f) {
        return edge;
    }
    const float h = std::clamp(hardness, 0.0f, 0.999f);
    const float t = distance / radius;
    float f = 1.0f;
    if (t > h) {
        const float s = std::min(1.0f, (t - h) / (1.0f - h));
        f = 1.0f - s * s * (3.0f - 2.0f * s);
    }
    return f * edge;
}

void Coverage::reset(const QSize &size)
{
    m_size = size;
    m_tilesX = (size.width() + Tile - 1) / Tile;
    m_tilesY = (size.height() + Tile - 1) / Tile;
    m_tiles.clear();
    m_tiles.resize(static_cast<size_t>(m_tilesX) * static_cast<size_t>(m_tilesY));
}

void Coverage::release()
{
    m_tiles.clear();
    m_size = QSize();
    m_tilesX = 0;
    m_tilesY = 0;
}

quint16 *Coverage::tileFor(int tx, int ty)
{
    auto &t = m_tiles[static_cast<size_t>(ty) * m_tilesX + tx];
    if (!t) {
        t.reset(new quint16[Tile * Tile]);
        std::memset(t.get(), 0, sizeof(quint16) * Tile * Tile);
    }
    return t.get();
}

const quint16 *Coverage::tile(int tx, int ty) const
{
    if (tx < 0 || ty < 0 || tx >= m_tilesX || ty >= m_tilesY) {
        return nullptr;
    }
    return m_tiles[static_cast<size_t>(ty) * m_tilesX + tx].get();
}

float Coverage::at(int x, int y) const
{
    if (x < 0 || y < 0 || x >= m_size.width() || y >= m_size.height()) {
        return 0.0f;
    }
    const quint16 *t = tile(x / Tile, y / Tile);
    if (!t) {
        return 0.0f;
    }
    return t[(y % Tile) * Tile + (x % Tile)] / 65535.0f;
}

qint64 Coverage::bytes() const
{
    qint64 n = 0;
    for (const auto &t : m_tiles) {
        if (t) {
            n += qint64(sizeof(quint16)) * Tile * Tile;
        }
    }
    return n;
}

QRect Coverage::stamp(const QPointF &center, qreal radius, qreal hardness, qreal flow, bool aliased)
{
    if (m_size.isEmpty() || flow <= 0.0) {
        return QRect();
    }
    const qreal reach = aliased ? std::max<qreal>(radius, 0.5) : radius + 1.0;
    QRect r(QPoint(int(std::floor(center.x() - reach)), int(std::floor(center.y() - reach))),
            QPoint(int(std::ceil(center.x() + reach)), int(std::ceil(center.y() + reach))));
    r = r.intersected(QRect(QPoint(0, 0), m_size));
    if (r.isEmpty()) {
        return QRect();
    }
    const float rad = float(radius);
    const float hard = float(hardness);
    const float fl = float(std::clamp(flow, 0.0, 1.0));
    const float cx = float(center.x());
    const float cy = float(center.y());
    bool any = false;
    for (int ty = r.top() / Tile; ty <= r.bottom() / Tile; ++ty) {
        for (int tx = r.left() / Tile; tx <= r.right() / Tile; ++tx) {
            const QRect tr = r.intersected(QRect(tx * Tile, ty * Tile, Tile, Tile));
            if (tr.isEmpty()) {
                continue;
            }
            quint16 *t = nullptr;
            for (int y = tr.top(); y <= tr.bottom(); ++y) {
                const float dy = float(y) + 0.5f - cy;
                const float dy2 = dy * dy;
                for (int x = tr.left(); x <= tr.right(); ++x) {
                    const float dx = float(x) + 0.5f - cx;
                    const float d = std::sqrt(dx * dx + dy2);
                    const float v = brushFalloff(d, rad, hard, aliased) * fl;
                    if (v <= 0.0f) {
                        continue;
                    }
                    if (!t) {
                        t = tileFor(tx, ty);
                    }
                    quint16 &c = t[(y - ty * Tile) * Tile + (x - tx * Tile)];
                    const float nc = float(c) + (65535.0f - float(c)) * v;
                    c = quint16(std::min(65535.0f, nc + 0.5f));
                    any = true;
                }
            }
        }
    }
    return any ? r : QRect();
}

void compositeCoverage(const QImage &base, QImage &target, const Coverage &coverage, const QRect &rect, float opacity, PaintMode mode, quint32 color,
                       const QImage *source, const QPoint &sourceOffset)
{
    const QRect r = rect.intersected(target.rect()).intersected(base.rect());
    if (r.isEmpty()) {
        return;
    }
    const int op = std::clamp(int(std::lround(opacity * 65535.0f)), 0, 65535);
    const quint32 ca = color >> 24;
    const quint32 cr = (color >> 16) & 0xff;
    const quint32 cg = (color >> 8) & 0xff;
    const quint32 cb = color & 0xff;
    for (int y = r.top(); y <= r.bottom(); ++y) {
        const quint32 *b = reinterpret_cast<const quint32 *>(base.constScanLine(y));
        quint32 *d = reinterpret_cast<quint32 *>(target.scanLine(y));
        const quint32 *s = nullptr;
        const int sy = y + sourceOffset.y();
        if (mode == PaintMode::Source) {
            if (!source || sy < 0 || sy >= source->height()) {
                for (int x = r.left(); x <= r.right(); ++x) {
                    d[x] = b[x];
                }
                continue;
            }
            s = reinterpret_cast<const quint32 *>(source->constScanLine(sy));
        }
        const int ty = y / Coverage::Tile;
        const int iy = y % Coverage::Tile;
        int x = r.left();
        while (x <= r.right()) {
            const int tx = x / Coverage::Tile;
            const int segEnd = std::min(r.right(), tx * Coverage::Tile + Coverage::Tile - 1);
            const quint16 *t = coverage.tile(tx, ty);
            if (!t) {
                for (int xx = x; xx <= segEnd; ++xx) {
                    d[xx] = b[xx];
                }
                x = segEnd + 1;
                continue;
            }
            const quint16 *row = t + iy * Coverage::Tile - tx * Coverage::Tile;
            for (int xx = x; xx <= segEnd; ++xx) {
                const quint32 c16 = row[xx];
                const quint32 bv = b[xx];
                if (c16 == 0) {
                    d[xx] = bv;
                    continue;
                }
                const quint32 a8 = (quint32(c16) * quint32(op) / 65535u * 255u + 32767u) / 65535u;
                if (a8 == 0) {
                    d[xx] = bv;
                    continue;
                }
                const quint32 inv = 255u - a8;
                if (mode == PaintMode::Erase) {
                    quint32 out = 0;
                    for (int sh = 0; sh < 32; sh += 8) {
                        out |= ((((bv >> sh) & 0xff) * inv + 127u) / 255u) << sh;
                    }
                    d[xx] = out;
                    continue;
                }
                quint32 sa;
                quint32 sr;
                quint32 sg;
                quint32 sb;
                if (mode == PaintMode::Source) {
                    const int sx = xx + sourceOffset.x();
                    if (sx < 0 || sx >= source->width()) {
                        d[xx] = bv;
                        continue;
                    }
                    const quint32 sv = s[sx];
                    sa = sv >> 24;
                    sr = (sv >> 16) & 0xff;
                    sg = (sv >> 8) & 0xff;
                    sb = sv & 0xff;
                } else {
                    sa = ca;
                    sr = cr;
                    sg = cg;
                    sb = cb;
                }
                sa = (sa * a8 + 127u) / 255u;
                sr = (sr * a8 + 127u) / 255u;
                sg = (sg * a8 + 127u) / 255u;
                sb = (sb * a8 + 127u) / 255u;
                const quint32 keep = 255u - sa;
                const quint32 oa = std::min(255u, sa + (((bv >> 24) & 0xff) * keep + 127u) / 255u);
                const quint32 orr = std::min(oa, sr + (((bv >> 16) & 0xff) * keep + 127u) / 255u);
                const quint32 og = std::min(oa, sg + (((bv >> 8) & 0xff) * keep + 127u) / 255u);
                const quint32 ob = std::min(oa, sb + ((bv & 0xff) * keep + 127u) / 255u);
                d[xx] = (oa << 24) | (orr << 16) | (og << 8) | ob;
            }
            x = segEnd + 1;
        }
    }
}

void DabSpacer::begin(const QPointF &pos, qreal pressure)
{
    m_last = pos;
    m_lastPressure = pressure;
    m_carry = 0.0;
}

QList<DabPoint> DabSpacer::moveTo(const QPointF &pos, qreal pressure, qreal step)
{
    QList<DabPoint> out;
    step = std::max<qreal>(step, 0.25);
    const QPointF delta = pos - m_last;
    const qreal len = std::hypot(delta.x(), delta.y());
    if (len <= 0.0) {
        return out;
    }
    qreal t = step - m_carry;
    while (t <= len) {
        const qreal f = t / len;
        out.append(DabPoint{m_last + delta * f, m_lastPressure + (pressure - m_lastPressure) * f});
        t += step;
    }
    m_carry = len - (t - step);
    m_last = pos;
    m_lastPressure = pressure;
    return out;
}

namespace {

void boxBlurPatch(std::vector<float> &data, int w, int h, int radius)
{
    if (radius <= 0 || w <= 0 || h <= 0) {
        return;
    }
    std::vector<float> tmp(data.size());
    const int n = 2 * radius + 1;
    for (int y = 0; y < h; ++y) {
        for (int c = 0; c < 4; ++c) {
            float sum = 0.0f;
            for (int k = -radius; k <= radius; ++k) {
                sum += data[(static_cast<size_t>(y) * w + std::clamp(k, 0, w - 1)) * 4 + c];
            }
            for (int x = 0; x < w; ++x) {
                tmp[(static_cast<size_t>(y) * w + x) * 4 + c] = sum / n;
                sum += data[(static_cast<size_t>(y) * w + std::clamp(x + radius + 1, 0, w - 1)) * 4 + c];
                sum -= data[(static_cast<size_t>(y) * w + std::clamp(x - radius, 0, w - 1)) * 4 + c];
            }
        }
    }
    for (int x = 0; x < w; ++x) {
        for (int c = 0; c < 4; ++c) {
            float sum = 0.0f;
            for (int k = -radius; k <= radius; ++k) {
                sum += tmp[(static_cast<size_t>(std::clamp(k, 0, h - 1)) * w + x) * 4 + c];
            }
            for (int y = 0; y < h; ++y) {
                data[(static_cast<size_t>(y) * w + x) * 4 + c] = sum / n;
                sum += tmp[(static_cast<size_t>(std::clamp(y + radius + 1, 0, h - 1)) * w + x) * 4 + c];
                sum -= tmp[(static_cast<size_t>(std::clamp(y - radius, 0, h - 1)) * w + x) * 4 + c];
            }
        }
    }
}

void readPatch(const QImage &img, const QRect &area, const QPoint &offset, const QImage *fallback, std::vector<float> &out)
{
    const int w = area.width();
    const int h = area.height();
    out.assign(static_cast<size_t>(w) * h * 4, 0.0f);
    for (int y = 0; y < h; ++y) {
        const int dy = area.top() + y;
        const int sy = dy + offset.y();
        for (int x = 0; x < w; ++x) {
            const int dx = area.left() + x;
            const int sx = dx + offset.x();
            quint32 v;
            if (sx >= 0 && sy >= 0 && sx < img.width() && sy < img.height()) {
                v = reinterpret_cast<const quint32 *>(img.constScanLine(sy))[sx];
            } else if (fallback && fallback->rect().contains(dx, dy)) {
                v = reinterpret_cast<const quint32 *>(fallback->constScanLine(dy))[dx];
            } else {
                v = 0;
            }
            float *p = &out[(static_cast<size_t>(y) * w + x) * 4];
            p[0] = float((v >> 16) & 0xff);
            p[1] = float((v >> 8) & 0xff);
            p[2] = float(v & 0xff);
            p[3] = float(v >> 24);
        }
    }
}

}

QImage healPatch(const QImage &source, const QPoint &sourceOffset, const QImage &destination, const QRect &rect, int blurRadius)
{
    const QRect r = rect.intersected(destination.rect());
    if (r.isEmpty()) {
        return QImage();
    }
    const QRect area = r.adjusted(-blurRadius, -blurRadius, blurRadius, blurRadius).intersected(destination.rect());
    std::vector<float> src;
    std::vector<float> dst;
    readPatch(source, area, sourceOffset, &destination, src);
    readPatch(destination, area, QPoint(), nullptr, dst);
    std::vector<float> srcLow = src;
    boxBlurPatch(srcLow, area.width(), area.height(), blurRadius);
    boxBlurPatch(dst, area.width(), area.height(), blurRadius);
    QImage out(r.size(), QImage::Format_ARGB32_Premultiplied);
    const int aw = area.width();
    for (int y = 0; y < r.height(); ++y) {
        quint32 *d = reinterpret_cast<quint32 *>(out.scanLine(y));
        const int py = r.top() + y - area.top();
        for (int x = 0; x < r.width(); ++x) {
            const int px = r.left() + x - area.left();
            const size_t i = (static_cast<size_t>(py) * aw + px) * 4;
            float c[4];
            for (int k = 0; k < 4; ++k) {
                c[k] = src[i + k] + dst[i + k] - srcLow[i + k];
            }
            const float a = std::clamp(c[3], 0.0f, 255.0f);
            const quint32 qa = quint32(a + 0.5f);
            const auto q = [qa](float v) { return std::min(qa, quint32(std::clamp(v, 0.0f, 255.0f) + 0.5f)); };
            d[x] = (qa << 24) | (q(c[0]) << 16) | (q(c[1]) << 8) | q(c[2]);
        }
    }
    return out;
}

}
