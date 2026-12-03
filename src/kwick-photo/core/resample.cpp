#include "resample.h"
#include "parallel.h"

#include <QCoreApplication>
#include <algorithm>
#include <cmath>
#include <vector>

namespace kp {

namespace {

constexpr int kShift = 14;
constexpr int kOne = 1 << kShift;

double kernelValue(Resample m, double x)
{
    x = std::abs(x);
    switch (m) {
    case Resample::Bilinear:
        return x < 1.0 ? 1.0 - x : 0.0;
    case Resample::Bicubic: {
        const double a = -0.5;
        if (x < 1.0) {
            return ((a + 2.0) * x - (a + 3.0)) * x * x + 1.0;
        }
        if (x < 2.0) {
            return ((a * x - 5.0 * a) * x + 8.0 * a) * x - 4.0 * a;
        }
        return 0.0;
    }
    case Resample::Lanczos: {
        if (x < 1e-8) {
            return 1.0;
        }
        if (x >= 3.0) {
            return 0.0;
        }
        const double px = M_PI * x;
        return 3.0 * std::sin(px) * std::sin(px / 3.0) / (px * px);
    }
    default:
        return x < 0.5 ? 1.0 : 0.0;
    }
}

double support(Resample m)
{
    switch (m) {
    case Resample::Bilinear:
        return 1.0;
    case Resample::Bicubic:
        return 2.0;
    case Resample::Lanczos:
        return 3.0;
    default:
        return 0.5;
    }
}

struct Weights {
    std::vector<int> start;
    std::vector<int> count;
    std::vector<qint32> w;
    int taps = 0;
};

Weights makeWeights(int srcLen, int dstLen, Resample m)
{
    Weights out;
    const double scale = static_cast<double>(dstLen) / srcLen;
    const double fscale = std::min(1.0, scale);
    const double sup = support(m) / fscale;
    out.taps = static_cast<int>(std::ceil(sup * 2.0)) + 2;
    out.start.resize(dstLen);
    out.count.resize(dstLen);
    out.w.assign(static_cast<size_t>(dstLen) * out.taps, 0);
    std::vector<double> tmp(out.taps);
    for (int i = 0; i < dstLen; ++i) {
        const double center = (i + 0.5) / scale;
        int lo = static_cast<int>(std::floor(center - sup));
        int hi = static_cast<int>(std::ceil(center + sup));
        lo = std::max(lo, 0);
        hi = std::min(hi, srcLen);
        if (hi - lo > out.taps) {
            hi = lo + out.taps;
        }
        double sum = 0.0;
        int n = 0;
        for (int j = lo; j < hi; ++j) {
            const double v = kernelValue(m, (j + 0.5 - center) * fscale);
            tmp[n++] = v;
            sum += v;
        }
        if (std::abs(sum) < 1e-12) {
            const int nearest = std::clamp(static_cast<int>(center), 0, srcLen - 1);
            out.start[i] = nearest;
            out.count[i] = 1;
            out.w[static_cast<size_t>(i) * out.taps] = kOne;
            continue;
        }
        qint32 total = 0;
        int peak = 0;
        for (int k = 0; k < n; ++k) {
            const qint32 q = static_cast<qint32>(std::lround(tmp[k] / sum * kOne));
            out.w[static_cast<size_t>(i) * out.taps + k] = q;
            total += q;
            if (tmp[k] > tmp[peak]) {
                peak = k;
            }
        }
        out.w[static_cast<size_t>(i) * out.taps + peak] += kOne - total;
        out.start[i] = lo;
        out.count[i] = n;
    }
    return out;
}

inline quint32 packClamped(qint32 a, qint32 r, qint32 g, qint32 b, bool clampToAlpha)
{
    const auto q = [](qint32 v) { return static_cast<quint32>(std::clamp((v + (kOne >> 1)) >> kShift, 0, 255)); };
    const quint32 qa = q(a);
    quint32 qr = q(r);
    quint32 qg = q(g);
    quint32 qb = q(b);
    if (clampToAlpha) {
        qr = std::min(qr, qa);
        qg = std::min(qg, qa);
        qb = std::min(qb, qa);
    }
    return (qa << 24) | (qr << 16) | (qg << 8) | qb;
}

QImage horizontal(const QImage &src, int dstW, Resample m)
{
    const Weights wt = makeWeights(src.width(), dstW, m);
    QImage out(dstW, src.height(), QImage::Format_ARGB32_Premultiplied);
    parallelRange(src.height(), 16, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *s = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            quint32 *d = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < dstW; ++x) {
                const qint32 *w = wt.w.data() + static_cast<size_t>(x) * wt.taps;
                const quint32 *p = s + wt.start[x];
                qint32 acc[4] = {0, 0, 0, 0};
                for (int k = 0; k < wt.count[x]; ++k) {
                    const quint32 v = p[k];
                    acc[0] += w[k] * static_cast<qint32>(v >> 24);
                    acc[1] += w[k] * static_cast<qint32>((v >> 16) & 0xff);
                    acc[2] += w[k] * static_cast<qint32>((v >> 8) & 0xff);
                    acc[3] += w[k] * static_cast<qint32>(v & 0xff);
                }
                d[x] = packClamped(acc[0], acc[1], acc[2], acc[3], false);
            }
        }
    });
    return out;
}

QImage vertical(const QImage &src, int dstH, Resample m, bool clampAlpha)
{
    const Weights wt = makeWeights(src.height(), dstH, m);
    const int w = src.width();
    QImage out(w, dstH, QImage::Format_ARGB32_Premultiplied);
    parallelRange(dstH, 8, [&](int b, int e) {
        std::vector<qint32> acc(static_cast<size_t>(w) * 4);
        for (int y = b; y < e; ++y) {
            std::fill(acc.begin(), acc.end(), 0);
            const qint32 *wy = wt.w.data() + static_cast<size_t>(y) * wt.taps;
            for (int k = 0; k < wt.count[y]; ++k) {
                const uchar *row = src.constScanLine(wt.start[y] + k);
                const qint32 wk = wy[k];
                qint32 *a = acc.data();
                for (int i = 0; i < w * 4; ++i) {
                    a[i] += wk * static_cast<qint32>(row[i]);
                }
            }
            uchar *d = out.scanLine(y);
            const qint32 *a = acc.data();
            for (int i = 0; i < w * 4; ++i) {
                d[i] = static_cast<uchar>(std::clamp((a[i] + (kOne >> 1)) >> kShift, 0, 255));
            }
            if (clampAlpha) {
                quint32 *px = reinterpret_cast<quint32 *>(d);
                for (int x = 0; x < w; ++x) {
                    const quint32 p = px[x];
                    const quint32 al = p >> 24;
                    px[x] = (al << 24) | (std::min((p >> 16) & 0xff, al) << 16) | (std::min((p >> 8) & 0xff, al) << 8) | std::min(p & 0xff, al);
                }
            }
        }
    });
    return out;
}

QImage nearest(const QImage &src, const QSize &size)
{
    QImage out(size, QImage::Format_ARGB32_Premultiplied);
    std::vector<int> xs(size.width());
    for (int x = 0; x < size.width(); ++x) {
        xs[x] = std::min(src.width() - 1, static_cast<int>((x + 0.5) * src.width() / size.width()));
    }
    parallelRange(size.height(), 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const int sy = std::min(src.height() - 1, static_cast<int>((y + 0.5) * src.height() / size.height()));
            const quint32 *s = reinterpret_cast<const quint32 *>(src.constScanLine(sy));
            quint32 *d = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < size.width(); ++x) {
                d[x] = s[xs[x]];
            }
        }
    });
    return out;
}

inline quint32 pixelAt(const QImage &img, int x, int y)
{
    if (x < 0 || y < 0 || x >= img.width() || y >= img.height()) {
        return 0;
    }
    return reinterpret_cast<const quint32 *>(img.constScanLine(y))[x];
}

inline void addWeighted(float *acc, quint32 p, float w)
{
    acc[0] += w * static_cast<float>(p >> 24);
    acc[1] += w * static_cast<float>((p >> 16) & 0xff);
    acc[2] += w * static_cast<float>((p >> 8) & 0xff);
    acc[3] += w * static_cast<float>(p & 0xff);
}

inline quint32 packFloat(const float *acc)
{
    const quint32 a = static_cast<quint32>(std::clamp(acc[0] + 0.5f, 0.0f, 255.0f));
    const quint32 r = std::min(a, static_cast<quint32>(std::clamp(acc[1] + 0.5f, 0.0f, 255.0f)));
    const quint32 g = std::min(a, static_cast<quint32>(std::clamp(acc[2] + 0.5f, 0.0f, 255.0f)));
    const quint32 b = std::min(a, static_cast<quint32>(std::clamp(acc[3] + 0.5f, 0.0f, 255.0f)));
    return (a << 24) | (r << 16) | (g << 8) | b;
}

inline float cubicW(float x)
{
    x = std::abs(x);
    const float a = -0.5f;
    if (x < 1.0f) {
        return ((a + 2.0f) * x - (a + 3.0f)) * x * x + 1.0f;
    }
    if (x < 2.0f) {
        return ((a * x - 5.0f * a) * x + 8.0f * a) * x - 4.0f * a;
    }
    return 0.0f;
}

quint32 sampleAt(const QImage &img, float sx, float sy, Resample m)
{
    if (m == Resample::Nearest) {
        return pixelAt(img, static_cast<int>(std::floor(sx)), static_cast<int>(std::floor(sy)));
    }
    const float fx = sx - 0.5f;
    const float fy = sy - 0.5f;
    const int x0 = static_cast<int>(std::floor(fx));
    const int y0 = static_cast<int>(std::floor(fy));
    const float tx = fx - x0;
    const float ty = fy - y0;
    float acc[4] = {0, 0, 0, 0};
    if (m == Resample::Bilinear) {
        addWeighted(acc, pixelAt(img, x0, y0), (1 - tx) * (1 - ty));
        addWeighted(acc, pixelAt(img, x0 + 1, y0), tx * (1 - ty));
        addWeighted(acc, pixelAt(img, x0, y0 + 1), (1 - tx) * ty);
        addWeighted(acc, pixelAt(img, x0 + 1, y0 + 1), tx * ty);
        return packFloat(acc);
    }
    float wx[4];
    float wy[4];
    for (int i = 0; i < 4; ++i) {
        wx[i] = cubicW(tx - (i - 1));
        wy[i] = cubicW(ty - (i - 1));
    }
    for (int j = 0; j < 4; ++j) {
        for (int i = 0; i < 4; ++i) {
            addWeighted(acc, pixelAt(img, x0 + i - 1, y0 + j - 1), wx[i] * wy[j]);
        }
    }
    return packFloat(acc);
}

}

QString resampleName(Resample method)
{
    switch (method) {
    case Resample::Nearest:
        return QCoreApplication::translate("Resample", "Nearest Neighbor");
    case Resample::Bilinear:
        return QCoreApplication::translate("Resample", "Bilinear");
    case Resample::Bicubic:
        return QCoreApplication::translate("Resample", "Bicubic");
    case Resample::Lanczos:
        return QCoreApplication::translate("Resample", "Lanczos");
    }
    return QString();
}

QImage resample(const QImage &source, const QSize &size, Resample method)
{
    if (source.isNull() || size.isEmpty()) {
        return QImage();
    }
    const QImage src = source.format() == QImage::Format_ARGB32_Premultiplied ? source : source.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    if (size == src.size()) {
        return src.copy();
    }
    if (method == Resample::Nearest) {
        return nearest(src, size);
    }
    const qint64 hFirst = static_cast<qint64>(size.width()) * src.height();
    const qint64 vFirst = static_cast<qint64>(src.width()) * size.height();
    if (hFirst <= vFirst) {
        const QImage h = size.width() == src.width() ? src : horizontal(src, size.width(), method);
        return vertical(h, size.height(), method, true);
    }
    const QImage v = size.height() == src.height() ? src : vertical(src, size.height(), method, false);
    QImage out = horizontal(v, size.width(), method);
    parallelRange(out.height(), 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            quint32 *px = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < out.width(); ++x) {
                const quint32 p = px[x];
                const quint32 al = p >> 24;
                px[x] = (al << 24) | (std::min((p >> 16) & 0xff, al) << 16) | (std::min((p >> 8) & 0xff, al) << 8) | std::min(p & 0xff, al);
            }
        }
    });
    return out;
}

QImage transformImage(const QImage &source, const QTransform &transform, const QSize &outSize, Resample method)
{
    if (source.isNull() || outSize.isEmpty()) {
        return QImage();
    }
    bool invertible = false;
    QTransform inv = transform.inverted(&invertible);
    if (!invertible) {
        QImage empty(outSize, QImage::Format_ARGB32_Premultiplied);
        empty.fill(Qt::transparent);
        return empty;
    }
    QImage src = source.format() == QImage::Format_ARGB32_Premultiplied ? source : source.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    const QPointF c(src.width() * 0.5, src.height() * 0.5);
    const QPointF c0 = transform.map(c);
    const QPointF cx = transform.map(c + QPointF(1, 0));
    const QPointF cy = transform.map(c + QPointF(0, 1));
    const double jx = std::hypot(cx.x() - c0.x(), cx.y() - c0.y());
    const double jy = std::hypot(cy.x() - c0.x(), cy.y() - c0.y());
    const double s = std::min(jx, jy);
    if (method != Resample::Nearest && s < 0.5 && s > 0.0) {
        const double f = std::min(1.0, s * 1.25);
        const QSize small(std::max(1, static_cast<int>(std::lround(src.width() * f))), std::max(1, static_cast<int>(std::lround(src.height() * f))));
        const double fx = static_cast<double>(small.width()) / src.width();
        const double fy = static_cast<double>(small.height()) / src.height();
        src = resample(src, small, Resample::Bilinear);
        inv = inv * QTransform::fromScale(fx, fy);
    }
    QImage out(outSize, QImage::Format_ARGB32_Premultiplied);
    const double m11 = inv.m11();
    const double m12 = inv.m12();
    const double m13 = inv.m13();
    const double m21 = inv.m21();
    const double m22 = inv.m22();
    const double m23 = inv.m23();
    const double m31 = inv.m31();
    const double m32 = inv.m32();
    const double m33 = inv.m33();
    parallelRange(outSize.height(), 8, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            quint32 *d = reinterpret_cast<quint32 *>(out.scanLine(y));
            const double py = y + 0.5;
            for (int x = 0; x < outSize.width(); ++x) {
                const double px = x + 0.5;
                double sx = m11 * px + m21 * py + m31;
                double sy = m12 * px + m22 * py + m32;
                const double w = m13 * px + m23 * py + m33;
                if (std::abs(w) < 1e-12) {
                    d[x] = 0;
                    continue;
                }
                if (w != 1.0) {
                    sx /= w;
                    sy /= w;
                }
                if (sx < -2.0 || sy < -2.0 || sx > src.width() + 2.0 || sy > src.height() + 2.0) {
                    d[x] = 0;
                    continue;
                }
                d[x] = sampleAt(src, static_cast<float>(sx), static_cast<float>(sy), method);
            }
        }
    });
    return out;
}

}
