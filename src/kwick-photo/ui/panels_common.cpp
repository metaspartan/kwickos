#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "panels_common.h"

#include <algorithm>
#include <cmath>
#include <vector>

namespace kp::panel {

Histogram computeHistogram(const QImage &image)
{
    Histogram h;
    if (image.isNull()) {
        return h;
    }
    QImage src = image;
    if (src.format() != QImage::Format_ARGB32_Premultiplied && src.format() != QImage::Format_ARGB32 && src.format() != QImage::Format_RGB32) {
        src = src.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    }
    const qint64 total = qint64(src.width()) * src.height();
    const int step = std::max(1, int(std::sqrt(double(total) / 600000.0)));
    const bool premul = src.format() == QImage::Format_ARGB32_Premultiplied;
    for (int y = 0; y < src.height(); y += step) {
        const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
        for (int x = 0; x < src.width(); x += step) {
            const quint32 v = row[x];
            const quint32 a = v >> 24;
            if (a == 0) {
                continue;
            }
            int r = int((v >> 16) & 0xff);
            int g = int((v >> 8) & 0xff);
            int b = int(v & 0xff);
            if (premul && a < 255) {
                r = std::min(255, int(r * 255 / a));
                g = std::min(255, int(g * 255 / a));
                b = std::min(255, int(b * 255 / a));
            }
            const int l = (r * 77 + g * 151 + b * 28 + 128) >> 8;
            ++h.bins[0][l];
            ++h.bins[1][r];
            ++h.bins[2][g];
            ++h.bins[3][b];
        }
    }
    for (int c = 0; c < 4; ++c) {
        std::array<int, 256> sorted = h.bins[c];
        std::sort(sorted.begin(), sorted.end());
        const int p = sorted[250];
        h.peak[c] = std::max(1, p);
    }
    h.valid = true;
    return h;
}

void paintChecker(QPainter &p, const QRectF &rect, int cell)
{
    p.save();
    p.setClipRect(rect, Qt::IntersectClip);
    p.fillRect(rect, QColor(255, 255, 255));
    const QColor dark(214, 214, 218);
    for (qreal y = rect.top(); y < rect.bottom(); y += cell) {
        for (qreal x = rect.left(); x < rect.right(); x += cell) {
            const int ix = int((x - rect.left()) / cell);
            const int iy = int((y - rect.top()) / cell);
            if ((ix + iy) % 2) {
                p.fillRect(QRectF(x, y, cell, cell), dark);
            }
        }
    }
    p.restore();
}

QString adjustmentIcon(AdjustKind kind)
{
    switch (kind) {
    case AdjustKind::Levels: return QStringLiteral("levels");
    case AdjustKind::Curves: return QStringLiteral("curves");
    case AdjustKind::HueSaturation: return QStringLiteral("hue-sat");
    case AdjustKind::BrightnessContrast: return QStringLiteral("brightness");
    case AdjustKind::ColorBalance: return QStringLiteral("color-balance");
    case AdjustKind::BlackWhite: return QStringLiteral("black-white");
    case AdjustKind::Invert: return QStringLiteral("invert");
    case AdjustKind::Exposure: return QStringLiteral("exposure");
    case AdjustKind::Vibrance: return QStringLiteral("vibrance");
    case AdjustKind::Posterize: return QStringLiteral("posterize");
    case AdjustKind::Threshold: return QStringLiteral("threshold");
    case AdjustKind::None: break;
    }
    return QStringLiteral("adjust");
}

QString layerIcon(const Layer &layer)
{
    if (layer.isGroup()) {
        return QStringLiteral("folder");
    }
    if (layer.isAdjustment()) {
        return adjustmentIcon(layer.adjustment.kind);
    }
    return QStringLiteral("image");
}

std::array<double, 256> curveTable(const QList<QPointF> &input)
{
    std::array<double, 256> out{};
    QList<QPointF> pts = input;
    std::sort(pts.begin(), pts.end(), [](const QPointF &a, const QPointF &b) { return a.x() < b.x(); });
    QList<QPointF> uniq;
    for (const QPointF &p : pts) {
        if (!uniq.isEmpty() && std::abs(uniq.last().x() - p.x()) < 1e-9) {
            uniq.last() = p;
        } else {
            uniq.append(p);
        }
    }
    if (uniq.isEmpty()) {
        for (int i = 0; i < 256; ++i) {
            out[i] = i;
        }
        return out;
    }
    if (uniq.size() == 1) {
        out.fill(uniq.first().y());
        return out;
    }
    const int n = int(uniq.size());
    std::vector<double> xs(n), ys(n), d(n - 1), m(n);
    for (int i = 0; i < n; ++i) {
        xs[i] = uniq[i].x();
        ys[i] = uniq[i].y();
    }
    for (int i = 0; i < n - 1; ++i) {
        d[i] = (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]);
    }
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for (int i = 1; i < n - 1; ++i) {
        m[i] = (d[i - 1] * d[i] <= 0.0) ? 0.0 : (d[i - 1] + d[i]) / 2.0;
    }
    for (int i = 0; i < n - 1; ++i) {
        if (d[i] == 0.0) {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        const double a = m[i] / d[i];
        const double b = m[i + 1] / d[i];
        const double s = a * a + b * b;
        if (s > 9.0) {
            const double t = 3.0 / std::sqrt(s);
            m[i] = t * a * d[i];
            m[i + 1] = t * b * d[i];
        }
    }
    int seg = 0;
    for (int i = 0; i < 256; ++i) {
        const double x = i;
        if (x <= xs[0]) {
            out[i] = ys[0];
            continue;
        }
        if (x >= xs[n - 1]) {
            out[i] = ys[n - 1];
            continue;
        }
        while (seg < n - 2 && x > xs[seg + 1]) {
            ++seg;
        }
        const double hh = xs[seg + 1] - xs[seg];
        const double t = (x - xs[seg]) / hh;
        const double t2 = t * t;
        const double t3 = t2 * t;
        out[i] = (2 * t3 - 3 * t2 + 1) * ys[seg] + (t3 - 2 * t2 + t) * hh * m[seg] + (-2 * t3 + 3 * t2) * ys[seg + 1] + (t3 - t2) * hh * m[seg + 1];
    }
    return out;
}

QImage fastThumbnail(const QImage &image, const QSize &bound)
{
    if (image.isNull() || bound.isEmpty()) {
        return QImage();
    }
    const int step = std::max(1, std::min(image.width() / std::max(1, bound.width() * 3), image.height() / std::max(1, bound.height() * 3)));
    QImage reduced;
    if (step > 1 && image.depth() == 32) {
        const int w = std::max(1, image.width() / step);
        const int h = std::max(1, image.height() / step);
        reduced = QImage(w, h, QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < h; ++y) {
            const quint32 *s = reinterpret_cast<const quint32 *>(image.constScanLine(std::min(image.height() - 1, y * step + step / 2)));
            quint32 *d = reinterpret_cast<quint32 *>(reduced.scanLine(y));
            for (int x = 0; x < w; ++x) {
                d[x] = s[std::min(image.width() - 1, x * step + step / 2)];
            }
        }
    } else if (step > 1) {
        reduced = image.scaled(image.size() / step, Qt::IgnoreAspectRatio, Qt::FastTransformation);
    } else {
        reduced = image;
    }
    return reduced.scaled(bound, Qt::KeepAspectRatio, Qt::SmoothTransformation);
}

}
