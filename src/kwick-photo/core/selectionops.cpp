#include "selectionops.h"
#include "filters.h"
#include "parallel.h"

#include <QPainter>
#include <algorithm>
#include <cmath>
#include <limits>
#include <unordered_map>
#include <vector>

namespace kp {

namespace {

inline int channelDiff(quint32 a, quint32 b)
{
    int d = 0;
    for (int s = 0; s < 32; s += 8) {
        d = std::max(d, std::abs(static_cast<int>((a >> s) & 0xff) - static_cast<int>((b >> s) & 0xff)));
    }
    return d;
}

QImage argb(const QImage &src)
{
    return src.format() == QImage::Format_ARGB32_Premultiplied ? src : src.convertToFormat(QImage::Format_ARGB32_Premultiplied);
}

QImage blankMask(const QSize &size)
{
    QImage m(size, QImage::Format_Grayscale8);
    m.fill(0);
    return m;
}

void softenEdges(QImage &mask)
{
    const int w = mask.width();
    const int h = mask.height();
    const QImage src = mask.copy();
    parallelRange(h, 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const uchar *up = src.constScanLine(std::max(y - 1, 0));
            const uchar *mid = src.constScanLine(y);
            const uchar *dn = src.constScanLine(std::min(y + 1, h - 1));
            uchar *out = mask.scanLine(y);
            for (int x = 0; x < w; ++x) {
                const int l = std::max(x - 1, 0);
                const int r = std::min(x + 1, w - 1);
                const uchar c = mid[x];
                if (c == mid[l] && c == mid[r] && c == up[x] && c == dn[x]) {
                    continue;
                }
                int sum = 0;
                for (const uchar *row : {up, mid, dn}) {
                    sum += row[l] + row[x] + row[r];
                }
                out[x] = static_cast<uchar>((sum * 2 + c * 9 + 13) / 27);
            }
        }
    });
}

QImage floodContiguous(const QImage &src, const QPoint &seed, const std::vector<uchar> &accept)
{
    const int w = src.width();
    const int h = src.height();
    QImage mask = blankMask(src.size());
    std::vector<QPoint> stack;
    stack.push_back(seed);
    auto ok = [&](int x, int y) { return accept[static_cast<size_t>(y) * w + x] && mask.constScanLine(y)[x] == 0; };
    while (!stack.empty()) {
        const QPoint p = stack.back();
        stack.pop_back();
        const int y = p.y();
        int x = p.x();
        if (!ok(x, y)) {
            continue;
        }
        while (x > 0 && ok(x - 1, y)) {
            --x;
        }
        uchar *row = mask.scanLine(y);
        bool upOpen = false;
        bool dnOpen = false;
        while (x < w && ok(x, y)) {
            row[x] = 255;
            if (y > 0) {
                const bool can = ok(x, y - 1);
                if (can && !upOpen) {
                    stack.emplace_back(x, y - 1);
                }
                upOpen = can;
            }
            if (y < h - 1) {
                const bool can = ok(x, y + 1);
                if (can && !dnOpen) {
                    stack.emplace_back(x, y + 1);
                }
                dnOpen = can;
            }
            ++x;
        }
    }
    return mask;
}

std::vector<float> edt1d(const std::vector<float> &f, int n)
{
    std::vector<float> d(n);
    std::vector<int> v(n);
    std::vector<double> z(n + 1);
    const double inf = std::numeric_limits<double>::infinity();
    int k = 0;
    v[0] = 0;
    z[0] = -inf;
    z[1] = inf;
    for (int q = 1; q < n; ++q) {
        const double fq = static_cast<double>(f[q]) + static_cast<double>(q) * q;
        double s = (fq - (static_cast<double>(f[v[k]]) + static_cast<double>(v[k]) * v[k])) / (2.0 * (q - v[k]));
        while (s <= z[k]) {
            --k;
            s = (fq - (static_cast<double>(f[v[k]]) + static_cast<double>(v[k]) * v[k])) / (2.0 * (q - v[k]));
        }
        ++k;
        v[k] = q;
        z[k] = s;
        z[k + 1] = inf;
    }
    k = 0;
    for (int q = 0; q < n; ++q) {
        while (z[k + 1] < q) {
            ++k;
        }
        const double dq = static_cast<double>(q - v[k]);
        d[q] = static_cast<float>(dq * dq + f[v[k]]);
    }
    return d;
}

std::vector<float> distanceTo(const std::vector<uchar> &target, int w, int h)
{
    const float inf = 1e20f;
    std::vector<float> grid(static_cast<size_t>(w) * h);
    parallelRange(w, 16, [&](int b, int e) {
        std::vector<float> col(h);
        for (int x = b; x < e; ++x) {
            for (int y = 0; y < h; ++y) {
                col[y] = target[static_cast<size_t>(y) * w + x] ? 0.0f : inf;
            }
            const std::vector<float> d = edt1d(col, h);
            for (int y = 0; y < h; ++y) {
                grid[static_cast<size_t>(y) * w + x] = d[y];
            }
        }
    });
    parallelRange(h, 16, [&](int b, int e) {
        std::vector<float> row(w);
        for (int y = b; y < e; ++y) {
            std::copy(grid.begin() + static_cast<size_t>(y) * w, grid.begin() + static_cast<size_t>(y + 1) * w, row.begin());
            const std::vector<float> d = edt1d(row, w);
            for (int x = 0; x < w; ++x) {
                grid[static_cast<size_t>(y) * w + x] = std::sqrt(d[x]);
            }
        }
    });
    return grid;
}

}

QImage magicWand(const QImage &source, const QPoint &seed, int tolerance, bool contiguous, bool antialias)
{
    const QImage src = argb(source);
    if (src.isNull() || !src.rect().contains(seed)) {
        return blankMask(src.size());
    }
    const int w = src.width();
    const int h = src.height();
    const quint32 ref = reinterpret_cast<const quint32 *>(src.constScanLine(seed.y()))[seed.x()];
    std::vector<uchar> accept(static_cast<size_t>(w) * h);
    parallelRange(h, 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            uchar *a = accept.data() + static_cast<size_t>(y) * w;
            for (int x = 0; x < w; ++x) {
                a[x] = channelDiff(row[x], ref) <= tolerance ? 1 : 0;
            }
        }
    });
    QImage mask;
    if (contiguous) {
        mask = floodContiguous(src, seed, accept);
    } else {
        mask = blankMask(src.size());
        for (int y = 0; y < h; ++y) {
            uchar *row = mask.scanLine(y);
            const uchar *a = accept.data() + static_cast<size_t>(y) * w;
            for (int x = 0; x < w; ++x) {
                row[x] = a[x] ? 255 : 0;
            }
        }
    }
    if (antialias) {
        softenEdges(mask);
    }
    return mask;
}

QImage quickSelect(const QImage &source, const QList<QPoint> &stroke, int radius, int tolerance, const QImage &existing)
{
    const QImage src = argb(source);
    QImage result = existing.isNull() || existing.size() != src.size() ? blankMask(src.size()) : existing.convertToFormat(QImage::Format_Grayscale8);
    if (src.isNull() || stroke.isEmpty()) {
        return result;
    }
    const int w = src.width();
    const int h = src.height();
    radius = std::max(1, radius);
    QPainterPath strokePath;
    strokePath.moveTo(stroke.first());
    for (const QPoint &p : stroke) {
        strokePath.lineTo(p);
    }
    QImage seedMask = blankMask(src.size());
    {
        QRect bounds = strokePath.boundingRect().toAlignedRect().adjusted(-radius - 2, -radius - 2, radius + 2, radius + 2) & src.rect();
        QImage tmp(bounds.size(), QImage::Format_ARGB32_Premultiplied);
        tmp.fill(Qt::transparent);
        QPainter p(&tmp);
        p.translate(-bounds.topLeft());
        p.setPen(QPen(Qt::black, radius * 2.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        p.setBrush(Qt::NoBrush);
        if (stroke.size() == 1) {
            p.setPen(Qt::NoPen);
            p.setBrush(Qt::black);
            p.drawEllipse(QPointF(stroke.first()), radius, radius);
        } else {
            p.drawPath(strokePath);
        }
        p.end();
        for (int y = 0; y < bounds.height(); ++y) {
            const quint32 *s = reinterpret_cast<const quint32 *>(tmp.constScanLine(y));
            uchar *d = seedMask.scanLine(bounds.top() + y) + bounds.left();
            for (int x = 0; x < bounds.width(); ++x) {
                d[x] = (s[x] >> 24) >= 128 ? 255 : 0;
            }
        }
    }
    double sum[3] = {0, 0, 0};
    double sq[3] = {0, 0, 0};
    qint64 count = 0;
    for (int y = 0; y < h; ++y) {
        const uchar *m = seedMask.constScanLine(y);
        const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
        for (int x = 0; x < w; ++x) {
            if (!m[x]) {
                continue;
            }
            const QRgb u = qUnpremultiply(row[x]);
            const double c[3] = {static_cast<double>(qRed(u)), static_cast<double>(qGreen(u)), static_cast<double>(qBlue(u))};
            for (int i = 0; i < 3; ++i) {
                sum[i] += c[i];
                sq[i] += c[i] * c[i];
            }
            ++count;
        }
    }
    if (count == 0) {
        return result;
    }
    double mean[3];
    double spread = 0.0;
    for (int i = 0; i < 3; ++i) {
        mean[i] = sum[i] / count;
        spread = std::max(spread, std::sqrt(std::max(0.0, sq[i] / count - mean[i] * mean[i])));
    }
    const double limit = tolerance + spread * 1.5;
    const int margin = std::max(radius * 10, std::max(w, h) / 2);
    const QRect roi = strokePath.boundingRect().toAlignedRect().adjusted(-margin, -margin, margin, margin) & src.rect();
    std::vector<uchar> lum(static_cast<size_t>(w) * h);
    for (int y = roi.top(); y <= roi.bottom(); ++y) {
        const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
        for (int x = roi.left(); x <= roi.right(); ++x) {
            const QRgb u = qUnpremultiply(row[x]);
            lum[static_cast<size_t>(y) * w + x] = static_cast<uchar>((qRed(u) * 77 + qGreen(u) * 150 + qBlue(u) * 29) >> 8);
        }
    }
    const double edgeLimit = std::max(40.0, tolerance * 2.5);
    std::vector<uchar> accept(static_cast<size_t>(w) * h, 0);
    parallelRange(roi.height(), 16, [&](int b, int e) {
        for (int yy = b; yy < e; ++yy) {
            const int y = roi.top() + yy;
            const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            const uchar *seedRow = seedMask.constScanLine(y);
            for (int x = roi.left(); x <= roi.right(); ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                if (seedRow[x]) {
                    accept[i] = 1;
                    continue;
                }
                const QRgb u = qUnpremultiply(row[x]);
                const double dr = qRed(u) - mean[0];
                const double dg = qGreen(u) - mean[1];
                const double db = qBlue(u) - mean[2];
                const double dist = std::sqrt((dr * dr + dg * dg + db * db) / 3.0);
                if (dist > limit) {
                    continue;
                }
                if (dist <= limit * 0.35) {
                    accept[i] = 1;
                    continue;
                }
                const int xl = std::max(x - 1, roi.left());
                const int xr = std::min(x + 1, roi.right());
                const int yu = std::max(y - 1, roi.top());
                const int yd = std::min(y + 1, roi.bottom());
                auto L = [&](int xx, int yy2) { return static_cast<double>(lum[static_cast<size_t>(yy2) * w + xx]); };
                const double gx = (L(xr, yu) + 2 * L(xr, y) + L(xr, yd)) - (L(xl, yu) + 2 * L(xl, y) + L(xl, yd));
                const double gy = (L(xl, yd) + 2 * L(x, yd) + L(xr, yd)) - (L(xl, yu) + 2 * L(x, yu) + L(xr, yu));
                if (std::sqrt(gx * gx + gy * gy) * 0.25 > edgeLimit) {
                    continue;
                }
                accept[i] = 1;
            }
        }
    });
    QImage grown = blankMask(src.size());
    std::vector<QPoint> stack;
    for (int y = roi.top(); y <= roi.bottom(); ++y) {
        const uchar *s = seedMask.constScanLine(y);
        for (int x = roi.left(); x <= roi.right(); ++x) {
            if (s[x]) {
                stack.emplace_back(x, y);
            }
        }
    }
    while (!stack.empty()) {
        const QPoint p = stack.back();
        stack.pop_back();
        uchar &g = grown.scanLine(p.y())[p.x()];
        if (g) {
            continue;
        }
        g = 255;
        const QPoint nb[4] = {{p.x() - 1, p.y()}, {p.x() + 1, p.y()}, {p.x(), p.y() - 1}, {p.x(), p.y() + 1}};
        for (const QPoint &n : nb) {
            if (!roi.contains(n)) {
                continue;
            }
            if (accept[static_cast<size_t>(n.y()) * w + n.x()] && !grown.constScanLine(n.y())[n.x()]) {
                stack.push_back(n);
            }
        }
    }
    softenEdges(grown);
    for (int y = 0; y < h; ++y) {
        uchar *r = result.scanLine(y);
        const uchar *g = grown.constScanLine(y);
        for (int x = 0; x < w; ++x) {
            r[x] = std::max(r[x], g[x]);
        }
    }
    return result;
}

QImage pathToMask(const QSize &size, const QPainterPath &path, bool antialias)
{
    QImage mask = blankMask(size);
    const QRect bounds = path.boundingRect().toAlignedRect().adjusted(-1, -1, 1, 1) & QRect(QPoint(0, 0), size);
    if (bounds.isEmpty()) {
        return mask;
    }
    QImage tmp(bounds.size(), QImage::Format_ARGB32_Premultiplied);
    tmp.fill(Qt::transparent);
    QPainter p(&tmp);
    p.setRenderHint(QPainter::Antialiasing, antialias);
    p.translate(-bounds.topLeft());
    p.setPen(Qt::NoPen);
    p.setBrush(Qt::black);
    p.drawPath(path);
    p.end();
    for (int y = 0; y < bounds.height(); ++y) {
        const quint32 *s = reinterpret_cast<const quint32 *>(tmp.constScanLine(y));
        uchar *d = mask.scanLine(bounds.top() + y) + bounds.left();
        for (int x = 0; x < bounds.width(); ++x) {
            d[x] = static_cast<uchar>(s[x] >> 24);
        }
    }
    return mask;
}

QImage growMask(const QImage &input, int pixels)
{
    if (input.isNull() || pixels == 0) {
        return input;
    }
    const QImage mask = input.format() == QImage::Format_Grayscale8 ? input : input.convertToFormat(QImage::Format_Grayscale8);
    const int w = mask.width();
    const int h = mask.height();
    const bool grow = pixels > 0;
    const float r = static_cast<float>(std::abs(pixels));
    QRect area;
    if (grow) {
        area = maskBounds(mask);
        if (area.isEmpty()) {
            return mask;
        }
        area = area.adjusted(-pixels - 1, -pixels - 1, pixels + 1, pixels + 1) & mask.rect();
    } else {
        area = mask.rect();
    }
    const int aw = area.width();
    const int ah = area.height();
    std::vector<uchar> target(static_cast<size_t>(aw) * ah);
    for (int y = 0; y < ah; ++y) {
        const uchar *row = mask.constScanLine(area.top() + y) + area.left();
        for (int x = 0; x < aw; ++x) {
            const bool in = row[x] >= 128;
            target[static_cast<size_t>(y) * aw + x] = grow ? in : !in;
        }
    }
    if (!grow) {
        bool any = false;
        for (uchar t : target) {
            any = any || t;
        }
        if (!any) {
            return mask;
        }
    }
    const std::vector<float> dist = distanceTo(target, aw, ah);
    QImage out = grow ? mask.copy() : blankMask(mask.size());
    for (int y = 0; y < ah; ++y) {
        uchar *row = out.scanLine(area.top() + y) + area.left();
        const uchar *orig = mask.constScanLine(area.top() + y) + area.left();
        for (int x = 0; x < aw; ++x) {
            const float d = dist[static_cast<size_t>(y) * aw + x];
            if (grow) {
                const float v = std::clamp(r + 1.0f - d, 0.0f, 1.0f) * 255.0f;
                row[x] = std::max(row[x], static_cast<uchar>(v + 0.5f));
            } else {
                const float v = std::clamp(d - r, 0.0f, 1.0f) * 255.0f;
                row[x] = std::min(orig[x], static_cast<uchar>(v + 0.5f));
            }
        }
    }
    return out;
}

QImage invertMask(const QImage &mask)
{
    if (mask.isNull()) {
        return mask;
    }
    QImage out = mask.format() == QImage::Format_Grayscale8 ? mask.copy() : mask.convertToFormat(QImage::Format_Grayscale8);
    for (int y = 0; y < out.height(); ++y) {
        uchar *row = out.scanLine(y);
        for (int x = 0; x < out.width(); ++x) {
            row[x] = 255 - row[x];
        }
    }
    return out;
}

QRect maskBounds(const QImage &input)
{
    if (input.isNull()) {
        return QRect();
    }
    const QImage mask = input.format() == QImage::Format_Grayscale8 ? input : input.convertToFormat(QImage::Format_Grayscale8);
    int top = -1;
    int bottom = -1;
    int left = mask.width();
    int right = -1;
    for (int y = 0; y < mask.height(); ++y) {
        const uchar *row = mask.constScanLine(y);
        int first = -1;
        for (int x = 0; x < mask.width(); ++x) {
            if (row[x]) {
                first = x;
                break;
            }
        }
        if (first < 0) {
            continue;
        }
        int last = first;
        for (int x = mask.width() - 1; x > first; --x) {
            if (row[x]) {
                last = x;
                break;
            }
        }
        if (top < 0) {
            top = y;
        }
        bottom = y;
        left = std::min(left, first);
        right = std::max(right, last);
    }
    if (top < 0) {
        return QRect();
    }
    return QRect(QPoint(left, top), QPoint(right, bottom));
}

QPainterPath maskOutline(const QImage &input)
{
    QPainterPath path;
    if (input.isNull()) {
        return path;
    }
    const QImage mask = input.format() == QImage::Format_Grayscale8 ? input : input.convertToFormat(QImage::Format_Grayscale8);
    const int w = mask.width();
    const int h = mask.height();
    auto in = [&](int x, int y) { return x >= 0 && y >= 0 && x < w && y < h && mask.constScanLine(y)[x] >= 128; };
    struct Edge {
        int x0, y0, x1, y1;
        bool used;
    };
    std::vector<Edge> edges;
    auto key = [w](int x, int y) { return static_cast<quint64>(y) * static_cast<quint64>(w + 1) + static_cast<quint64>(x); };
    std::unordered_multimap<quint64, int> from;
    auto add = [&](int x0, int y0, int x1, int y1) {
        from.emplace(key(x0, y0), static_cast<int>(edges.size()));
        edges.push_back({x0, y0, x1, y1, false});
    };
    for (int y = 0; y <= h; ++y) {
        int x = 0;
        while (x < w) {
            const bool a = in(x, y - 1);
            const bool b = in(x, y);
            int x2 = x + 1;
            while (x2 < w && in(x2, y - 1) == a && in(x2, y) == b) {
                ++x2;
            }
            if (a != b) {
                if (b) {
                    add(x, y, x2, y);
                } else {
                    add(x2, y, x, y);
                }
            }
            x = x2;
        }
    }
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x <= w; ++x) {
            const bool l = in(x - 1, y);
            const bool r = in(x, y);
            if (l == r) {
                continue;
            }
            if (r) {
                add(x, y + 1, x, y);
            } else {
                add(x, y, x, y + 1);
            }
        }
    }
    for (size_t i = 0; i < edges.size(); ++i) {
        if (edges[i].used) {
            continue;
        }
        std::vector<QPoint> pts;
        int cur = static_cast<int>(i);
        const QPoint start(edges[i].x0, edges[i].y0);
        pts.push_back(start);
        while (cur >= 0 && !edges[cur].used) {
            edges[cur].used = true;
            const QPoint end(edges[cur].x1, edges[cur].y1);
            pts.push_back(end);
            if (end == start) {
                break;
            }
            int next = -1;
            auto range = from.equal_range(key(end.x(), end.y()));
            for (auto it = range.first; it != range.second; ++it) {
                if (!edges[it->second].used) {
                    next = it->second;
                    break;
                }
            }
            cur = next;
        }
        std::vector<QPoint> simple;
        for (const QPoint &p : pts) {
            while (simple.size() >= 2) {
                const QPoint &a = simple[simple.size() - 2];
                const QPoint &b = simple.back();
                const bool collinear = (a.x() == b.x() && b.x() == p.x()) || (a.y() == b.y() && b.y() == p.y());
                if (!collinear) {
                    break;
                }
                simple.pop_back();
            }
            simple.push_back(p);
        }
        if (simple.size() >= 2 && simple.front() == simple.back()) {
            simple.pop_back();
        }
        if (simple.size() >= 3) {
            const QPoint &a = simple[simple.size() - 1];
            const QPoint &b = simple[0];
            const QPoint &c = simple[1];
            if ((a.x() == b.x() && b.x() == c.x()) || (a.y() == b.y() && b.y() == c.y())) {
                simple.erase(simple.begin());
            }
        }
        if (simple.size() < 3) {
            continue;
        }
        path.moveTo(simple[0]);
        for (size_t k = 1; k < simple.size(); ++k) {
            path.lineTo(simple[k]);
        }
        path.closeSubpath();
    }
    path.setFillRule(Qt::OddEvenFill);
    return path;
}

QImage colorRange(const QImage &source, QRgb color, int tolerance)
{
    const QImage src = argb(source);
    QImage mask = blankMask(src.size());
    const quint32 ref = qPremultiply(color);
    parallelRange(src.height(), 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            uchar *m = mask.scanLine(y);
            for (int x = 0; x < src.width(); ++x) {
                const int d = channelDiff(row[x], ref);
                if (d <= tolerance) {
                    m[x] = 255;
                } else if (d <= tolerance + tolerance / 2 + 1) {
                    m[x] = static_cast<uchar>(255 * (tolerance + tolerance / 2 + 1 - d) / (tolerance / 2 + 1));
                }
            }
        }
    });
    return mask;
}

}
