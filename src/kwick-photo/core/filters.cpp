#include "filters.h"
#include "parallel.h"

#include <QCoreApplication>
#include <algorithm>
#include <cmath>
#include <map>
#include <random>
#include <vector>

#if defined(__x86_64__) && defined(__GNUC__) && !defined(__clang__)
#define KP_HOT __attribute__((target_clones("avx2", "default")))
#else
#define KP_HOT
#endif

namespace kp {

namespace {

struct Plane {
    uchar *bits = nullptr;
    int width = 0;
    int height = 0;
    qsizetype stride = 0;
    int channels = 4;
    uchar *row(int y) const { return bits + stride * y; }
};

Plane planeOf(QImage &img)
{
    Plane p;
    p.bits = img.bits();
    p.width = img.width();
    p.height = img.height();
    p.stride = img.bytesPerLine();
    p.channels = img.depth() / 8;
    return p;
}

KP_HOT void boxRow(const uchar *src, uchar *dst, int w, int ch, int r, quint32 *sums)
{
    const float inv = 1.0f / static_cast<float>(2 * r + 1);
    for (int c = 0; c < ch; ++c) {
        sums[c] = static_cast<quint32>(src[c]) * static_cast<quint32>(r + 1);
    }
    for (int k = 1; k <= r; ++k) {
        const int x = std::min(k, w - 1);
        for (int c = 0; c < ch; ++c) {
            sums[c] += src[x * ch + c];
        }
    }
    for (int x = 0; x < w; ++x) {
        for (int c = 0; c < ch; ++c) {
            dst[x * ch + c] = static_cast<uchar>(static_cast<float>(sums[c]) * inv + 0.5f);
        }
        const int add = std::min(x + r + 1, w - 1);
        const int sub = std::max(x - r, 0);
        for (int c = 0; c < ch; ++c) {
            sums[c] += static_cast<quint32>(src[add * ch + c]) - static_cast<quint32>(src[sub * ch + c]);
        }
    }
}

void boxH(const Plane &src, const Plane &dst, int r, const std::atomic<bool> *cancel)
{
    if (r <= 0) {
        parallelRange(src.height, 32, [&](int b, int e) {
            for (int y = b; y < e; ++y) {
                std::copy(src.row(y), src.row(y) + src.width * src.channels, dst.row(y));
            }
        }, cancel);
        return;
    }
    parallelRange(src.height, 16, [&](int b, int e) {
        quint32 sums[4];
        for (int y = b; y < e; ++y) {
            boxRow(src.row(y), dst.row(y), src.width, src.channels, r, sums);
        }
    }, cancel);
}

KP_HOT void accumulateAdd(quint32 *sums, const uchar *row, int n)
{
    for (int i = 0; i < n; ++i) {
        sums[i] += row[i];
    }
}

KP_HOT void accumulateStep(quint32 *sums, const uchar *add, const uchar *sub, int n)
{
    for (int i = 0; i < n; ++i) {
        sums[i] += static_cast<quint32>(add[i]) - static_cast<quint32>(sub[i]);
    }
}

KP_HOT void writeAverage(uchar *dst, const quint32 *sums, int n, float inv)
{
    for (int i = 0; i < n; ++i) {
        dst[i] = static_cast<uchar>(static_cast<float>(sums[i]) * inv + 0.5f);
    }
}

void boxV(const Plane &src, const Plane &dst, int r, const std::atomic<bool> *cancel)
{
    if (r <= 0) {
        boxH(src, dst, 0, cancel);
        return;
    }
    const int bytes = src.width * src.channels;
    const int band = 1024;
    const int bands = (bytes + band - 1) / band;
    const float inv = 1.0f / static_cast<float>(2 * r + 1);
    parallelRange(bands, 1, [&](int b, int e) {
        std::vector<quint32> sums(band);
        for (int bi = b; bi < e; ++bi) {
            const int x0 = bi * band;
            const int n = std::min(band, bytes - x0);
            std::fill(sums.begin(), sums.begin() + n, 0u);
            for (int k = -r; k <= r; ++k) {
                accumulateAdd(sums.data(), src.row(std::clamp(k, 0, src.height - 1)) + x0, n);
            }
            for (int y = 0; y < src.height; ++y) {
                writeAverage(dst.row(y) + x0, sums.data(), n, inv);
                const int add = std::min(y + r + 1, src.height - 1);
                const int sub = std::max(y - r, 0);
                accumulateStep(sums.data(), src.row(add) + x0, src.row(sub) + x0, n);
            }
        }
    }, cancel);
}

std::vector<int> boxesForGauss(double sigma, int n)
{
    const double wIdeal = std::sqrt(12.0 * sigma * sigma / n + 1.0);
    int wl = static_cast<int>(std::floor(wIdeal));
    if (wl % 2 == 0) {
        --wl;
    }
    const int wu = wl + 2;
    const double mIdeal = (12.0 * sigma * sigma - n * wl * wl - 4.0 * n * wl - 3.0 * n) / (-4.0 * wl - 4.0);
    const int m = static_cast<int>(std::lround(mIdeal));
    std::vector<int> radii;
    for (int i = 0; i < n; ++i) {
        radii.push_back(((i < m ? wl : wu) - 1) / 2);
    }
    return radii;
}

std::vector<qint32> gaussKernel(double sigma, int &radius)
{
    radius = std::max(1, static_cast<int>(std::ceil(sigma * 3.0)));
    std::vector<double> k(2 * radius + 1);
    double sum = 0.0;
    for (int i = -radius; i <= radius; ++i) {
        k[i + radius] = std::exp(-(i * i) / (2.0 * sigma * sigma));
        sum += k[i + radius];
    }
    std::vector<qint32> out(k.size());
    qint32 total = 0;
    for (size_t i = 0; i < k.size(); ++i) {
        out[i] = static_cast<qint32>(std::lround(k[i] / sum * 65536.0));
        total += out[i];
    }
    out[radius] += 65536 - total;
    return out;
}

void padRow(const uchar *src, uchar *dst, int w, int ch, int pad)
{
    for (int i = 0; i < pad; ++i) {
        std::copy(src, src + ch, dst + static_cast<size_t>(i) * ch);
        std::copy(src + static_cast<size_t>(w - 1) * ch, src + static_cast<size_t>(w) * ch, dst + static_cast<size_t>(pad + w + i) * ch);
    }
    std::copy(src, src + static_cast<size_t>(w) * ch, dst + static_cast<size_t>(pad) * ch);
}

KP_HOT void accumulateWeighted(quint32 *acc, const uchar *src, int n, quint32 w)
{
    for (int i = 0; i < n; ++i) {
        acc[i] += w * src[i];
    }
}

struct Tap {
    int ox;
    int oy;
    quint32 w;
};

QImage convolveSparse(const QImage &src, const std::vector<Tap> &taps, const std::atomic<bool> *cancel)
{
    QImage out(src.size(), src.format());
    const int w = src.width();
    const int h = src.height();
    const int ch = src.depth() / 8;
    const int bytes = w * ch;
    int pad = 0;
    int minOy = 0;
    int maxOy = 0;
    for (const Tap &t : taps) {
        pad = std::max(pad, std::abs(t.ox));
        minOy = std::min(minOy, t.oy);
        maxOy = std::max(maxOy, t.oy);
    }
    parallelRange(h, 8, [&](int b, int e) {
        const int rows = maxOy - minOy + 1;
        std::vector<uchar> padded(static_cast<size_t>(rows) * (w + 2 * pad) * ch);
        std::vector<int> have(rows, -1);
        std::vector<quint32> acc(bytes);
        for (int y = b; y < e; ++y) {
            std::fill(acc.begin(), acc.end(), 0u);
            for (const Tap &t : taps) {
                const int slot = t.oy - minOy;
                const int sy = std::clamp(y + t.oy, 0, h - 1);
                uchar *buf = padded.data() + static_cast<size_t>(slot) * (w + 2 * pad) * ch;
                if (have[slot] != sy) {
                    padRow(src.constScanLine(sy), buf, w, ch, pad);
                    have[slot] = sy;
                }
                accumulateWeighted(acc.data(), buf + static_cast<size_t>(pad + t.ox) * ch, bytes, t.w);
            }
            uchar *dst = out.scanLine(y);
            for (int i = 0; i < bytes; ++i) {
                dst[i] = static_cast<uchar>(std::min<quint32>((acc[i] + 32768) >> 16, 255));
            }
        }
    }, cancel);
    return out;
}

KP_HOT void accumulateWide(quint32 *acc, const quint16 *src, int n, quint32 w)
{
    for (int i = 0; i < n; ++i) {
        acc[i] += (w * src[i] + 128) >> 8;
    }
}

void gaussExact(QImage &img, double sigma, const std::atomic<bool> *cancel)
{
    int radius = 0;
    const std::vector<qint32> kernel = gaussKernel(sigma, radius);
    const Plane p = planeOf(img);
    const int ch = p.channels;
    const int bytes = p.width * ch;
    QImage out(img.size(), img.format());
    const Plane o = planeOf(out);
    const int bandH = 32;
    const int bands = (p.height + bandH - 1) / bandH;
    parallelRange(bands, 1, [&](int b, int e) {
        std::vector<uchar> padded(static_cast<size_t>(p.width + 2 * radius) * ch);
        std::vector<quint32> acc(bytes);
        std::vector<quint16> tmp(static_cast<size_t>(bandH + 2 * radius) * bytes);
        for (int bi = b; bi < e; ++bi) {
            const int y0 = bi * bandH;
            const int y1 = std::min(p.height, y0 + bandH);
            const int ly0 = y0 - radius;
            const int ly1 = y1 + radius;
            for (int ly = ly0; ly < ly1; ++ly) {
                padRow(p.row(std::clamp(ly, 0, p.height - 1)), padded.data(), p.width, ch, radius);
                std::fill(acc.begin(), acc.end(), 0u);
                for (int k = 0; k <= 2 * radius; ++k) {
                    accumulateWeighted(acc.data(), padded.data() + static_cast<size_t>(k) * ch, bytes, static_cast<quint32>(kernel[k]));
                }
                quint16 *row = tmp.data() + static_cast<size_t>(ly - ly0) * bytes;
                for (int i = 0; i < bytes; ++i) {
                    row[i] = static_cast<quint16>(std::min<quint32>((acc[i] + 128) >> 8, 65535));
                }
            }
            for (int y = y0; y < y1; ++y) {
                std::fill(acc.begin(), acc.end(), 0u);
                for (int k = -radius; k <= radius; ++k) {
                    accumulateWide(acc.data(), tmp.data() + static_cast<size_t>(y + k - ly0) * bytes, bytes, static_cast<quint32>(kernel[k + radius]));
                }
                uchar *dst = o.row(y);
                for (int i = 0; i < bytes; ++i) {
                    dst[i] = static_cast<uchar>(std::min<quint32>((acc[i] + 32768) >> 16, 255));
                }
            }
        }
    }, cancel);
    if (!cancelled(cancel)) {
        img = out;
    }
}

void boxPasses(QImage &img, const std::vector<int> &radii, const std::atomic<bool> *cancel)
{
    QImage tmp(img.size(), img.format());
    const Plane a = planeOf(img);
    const Plane t = planeOf(tmp);
    for (int r : radii) {
        if (cancelled(cancel)) {
            return;
        }
        boxH(a, t, r, cancel);
        boxV(t, a, r, cancel);
    }
}

void clampPremultiplied(QImage &img)
{
    parallelRange(img.height(), 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            quint32 *row = reinterpret_cast<quint32 *>(img.scanLine(y));
            for (int x = 0; x < img.width(); ++x) {
                const quint32 p = row[x];
                const quint32 a = p >> 24;
                const quint32 r = std::min((p >> 16) & 0xff, a);
                const quint32 g = std::min((p >> 8) & 0xff, a);
                const quint32 bl = std::min(p & 0xff, a);
                row[x] = (a << 24) | (r << 16) | (g << 8) | bl;
            }
        }
    });
}

void blurImpl(QImage &image, double radius, const std::atomic<bool> *cancel)
{
    if (radius <= 0.0 || image.isNull()) {
        return;
    }
    if (radius <= 3.0) {
        gaussExact(image, radius, cancel);
    } else {
        boxPasses(image, boxesForGauss(radius, 3), cancel);
    }
}

QImage prepared(const QImage &source)
{
    if (source.format() == QImage::Format_ARGB32_Premultiplied) {
        QImage copy = source;
        copy.detach();
        return copy;
    }
    return source.convertToFormat(QImage::Format_ARGB32_Premultiplied);
}

inline quint32 sampleBilinear(const QImage &img, float fx, float fy)
{
    const int w = img.width();
    const int h = img.height();
    fx = std::clamp(fx, 0.0f, static_cast<float>(w - 1));
    fy = std::clamp(fy, 0.0f, static_cast<float>(h - 1));
    const int x0 = static_cast<int>(fx);
    const int y0 = static_cast<int>(fy);
    const int x1 = std::min(x0 + 1, w - 1);
    const int y1 = std::min(y0 + 1, h - 1);
    const float tx = fx - x0;
    const float ty = fy - y0;
    const quint32 *r0 = reinterpret_cast<const quint32 *>(img.constScanLine(y0));
    const quint32 *r1 = reinterpret_cast<const quint32 *>(img.constScanLine(y1));
    const quint32 p[4] = {r0[x0], r0[x1], r1[x0], r1[x1]};
    const float w4[4] = {(1 - tx) * (1 - ty), tx * (1 - ty), (1 - tx) * ty, tx * ty};
    quint32 out = 0;
    for (int s = 0; s < 32; s += 8) {
        float v = 0.0f;
        for (int i = 0; i < 4; ++i) {
            v += w4[i] * static_cast<float>((p[i] >> s) & 0xff);
        }
        out |= static_cast<quint32>(std::clamp(v + 0.5f, 0.0f, 255.0f)) << s;
    }
    return out;
}

inline float lumaOf(quint32 p)
{
    return 0.299f * ((p >> 16) & 0xff) + 0.587f * ((p >> 8) & 0xff) + 0.114f * (p & 0xff);
}

QImage motionBlur(const QImage &src, double angle, double distance, const std::atomic<bool> *cancel)
{
    const int n = std::max(1, static_cast<int>(std::ceil(distance)));
    const double rad = angle * M_PI / 180.0;
    const double dx = std::cos(rad);
    const double dy = -std::sin(rad);
    const double step = n > 1 ? distance / (n - 1) : 0.0;
    const double start = n > 1 ? -distance * 0.5 : 0.0;
    std::map<std::pair<int, int>, double> weights;
    auto snap = [](double v) { return std::abs(v - std::round(v)) < 1e-4 ? std::round(v) : v; };
    for (int i = 0; i < n; ++i) {
        const double t = start + step * i;
        const double px = snap(t * dx);
        const double py = snap(t * dy);
        const int x0 = static_cast<int>(std::floor(px));
        const int y0 = static_cast<int>(std::floor(py));
        const double fx = px - x0;
        const double fy = py - y0;
        const double base = 1.0 / n;
        const double ws[4] = {(1 - fx) * (1 - fy), fx * (1 - fy), (1 - fx) * fy, fx * fy};
        const int ox[4] = {x0, x0 + 1, x0, x0 + 1};
        const int oy[4] = {y0, y0, y0 + 1, y0 + 1};
        for (int k = 0; k < 4; ++k) {
            if (ws[k] > 1e-9) {
                weights[{ox[k], oy[k]}] += ws[k] * base;
            }
        }
    }
    std::vector<Tap> taps;
    quint32 total = 0;
    size_t peak = 0;
    double peakW = -1.0;
    for (const auto &[pos, wv] : weights) {
        const quint32 q = static_cast<quint32>(std::lround(wv * 65536.0));
        if (q == 0) {
            continue;
        }
        if (wv > peakW) {
            peakW = wv;
            peak = taps.size();
        }
        taps.push_back({pos.first, pos.second, q});
        total += q;
    }
    if (taps.empty()) {
        return src.copy();
    }
    taps[peak].w = static_cast<quint32>(static_cast<qint64>(taps[peak].w) + 65536 - static_cast<qint64>(total));
    std::sort(taps.begin(), taps.end(), [](const Tap &a, const Tap &b) { return a.oy < b.oy; });
    return convolveSparse(src, taps, cancel);
}

QImage sharpen(const QImage &src, double amount, const std::atomic<bool> *cancel)
{
    QImage out(src.size(), src.format());
    const int w = src.width();
    const int h = src.height();
    const float a = static_cast<float>(amount);
    parallelRange(h, 16, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *up = reinterpret_cast<const quint32 *>(src.constScanLine(std::max(y - 1, 0)));
            const quint32 *mid = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            const quint32 *dn = reinterpret_cast<const quint32 *>(src.constScanLine(std::min(y + 1, h - 1)));
            quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < w; ++x) {
                const quint32 c = mid[x];
                const quint32 l = mid[std::max(x - 1, 0)];
                const quint32 r = mid[std::min(x + 1, w - 1)];
                const quint32 al = c >> 24;
                quint32 res = al << 24;
                for (int s = 0; s < 24; s += 8) {
                    const float v = (1.0f + 4.0f * a) * ((c >> s) & 0xff) - a * (((l >> s) & 0xff) + ((r >> s) & 0xff) + ((up[x] >> s) & 0xff) + ((dn[x] >> s) & 0xff));
                    res |= std::min(al, static_cast<quint32>(std::clamp(v + 0.5f, 0.0f, 255.0f))) << s;
                }
                row[x] = res;
            }
        }
    }, cancel);
    return out;
}

QImage unsharp(const QImage &src, double radius, double amount, int threshold, const std::atomic<bool> *cancel)
{
    QImage blurred = src.copy();
    blurImpl(blurred, std::max(0.1, radius), cancel);
    if (cancelled(cancel)) {
        return QImage();
    }
    QImage out(src.size(), src.format());
    const float k = static_cast<float>(amount);
    parallelRange(src.height(), 16, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *s = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            const quint32 *bl = reinterpret_cast<const quint32 *>(blurred.constScanLine(y));
            quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < src.width(); ++x) {
                const quint32 al = s[x] >> 24;
                quint32 res = al << 24;
                for (int sh = 0; sh < 24; sh += 8) {
                    const int o = static_cast<int>((s[x] >> sh) & 0xff);
                    const int d = o - static_cast<int>((bl[x] >> sh) & 0xff);
                    int v = o;
                    if (std::abs(d) >= threshold) {
                        v = static_cast<int>(std::lround(o + k * d));
                    }
                    res |= static_cast<quint32>(std::clamp(v, 0, static_cast<int>(al))) << sh;
                }
                row[x] = res;
            }
        }
    }, cancel);
    return out;
}

QImage addNoise(const QImage &src, double amount, bool gaussian, bool mono, quint32 seed, const std::atomic<bool> *cancel)
{
    QImage out = src.copy();
    const float sigma = static_cast<float>(std::clamp(amount, 0.0, 1.0) * 255.0);
    parallelRange(src.height(), 16, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            std::mt19937 rng(seed * 2654435761u ^ static_cast<quint32>(y) * 40503u ^ 0x9e3779b9u);
            std::normal_distribution<float> nd(0.0f, sigma * 0.5f);
            std::uniform_real_distribution<float> ud(-sigma, sigma);
            auto draw = [&]() { return gaussian ? nd(rng) : ud(rng); };
            quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < src.width(); ++x) {
                const quint32 p = row[x];
                const int al = static_cast<int>(p >> 24);
                float n[3];
                n[0] = draw();
                n[1] = mono ? n[0] : draw();
                n[2] = mono ? n[0] : draw();
                if (al == 0) {
                    continue;
                }
                const QRgb u = al == 255 ? p : qUnpremultiply(p);
                const int r = std::clamp(static_cast<int>(std::lround(qRed(u) + n[0])), 0, 255);
                const int g = std::clamp(static_cast<int>(std::lround(qGreen(u) + n[1])), 0, 255);
                const int bl = std::clamp(static_cast<int>(std::lround(qBlue(u) + n[2])), 0, 255);
                row[x] = al == 255 ? qRgba(r, g, bl, 255) : qPremultiply(qRgba(r, g, bl, al));
            }
        }
    }, cancel);
    return out;
}

void boxFloat(const float *src, float *dst, float *tmp, int w, int h, int r)
{
    const float inv = 1.0f / static_cast<float>(2 * r + 1);
    for (int y = 0; y < h; ++y) {
        const float *s = src + static_cast<size_t>(y) * w;
        float *t = tmp + static_cast<size_t>(y) * w;
        float sum = s[0] * (r + 1);
        for (int k = 1; k <= r; ++k) {
            sum += s[std::min(k, w - 1)];
        }
        for (int x = 0; x < w; ++x) {
            t[x] = sum * inv;
            sum += s[std::min(x + r + 1, w - 1)] - s[std::max(x - r, 0)];
        }
    }
    std::vector<float> sums(w, 0.0f);
    for (int k = -r; k <= r; ++k) {
        const float *row = tmp + static_cast<size_t>(std::clamp(k, 0, h - 1)) * w;
        for (int x = 0; x < w; ++x) {
            sums[x] += row[x];
        }
    }
    for (int y = 0; y < h; ++y) {
        float *d = dst + static_cast<size_t>(y) * w;
        const float *add = tmp + static_cast<size_t>(std::min(y + r + 1, h - 1)) * w;
        const float *sub = tmp + static_cast<size_t>(std::max(y - r, 0)) * w;
        for (int x = 0; x < w; ++x) {
            d[x] = sums[x] * inv;
            sums[x] += add[x] - sub[x];
        }
    }
}

QImage reduceNoise(const QImage &src, double radius, double amount, const std::atomic<bool> *cancel)
{
    const int r = std::clamp(static_cast<int>(std::lround(radius)), 1, 10);
    const float eps = std::pow(static_cast<float>(std::clamp(amount, 0.0, 1.0)) * 0.12f + 0.002f, 2.0f);
    const int w = src.width();
    const int h = src.height();
    QImage out(src.size(), src.format());
    const int bandH = 128;
    const int bands = (h + bandH - 1) / bandH;
    const int margin = 2 * r + 1;
    parallelRange(bands, 1, [&](int b, int e) {
        for (int bi = b; bi < e; ++bi) {
            const int y0 = bi * bandH;
            const int y1 = std::min(h, y0 + bandH);
            const int ly0 = std::max(0, y0 - margin);
            const int ly1 = std::min(h, y1 + margin);
            const int lh = ly1 - ly0;
            const size_t n = static_cast<size_t>(w) * lh;
            std::vector<float> I(n), II(n), mI(n), mII(n), tmp(n);
            std::vector<float> result[3];
            for (int c = 0; c < 3; ++c) {
                const int sh = 16 - 8 * c;
                for (int y = 0; y < lh; ++y) {
                    const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(ly0 + y));
                    float *ir = I.data() + static_cast<size_t>(y) * w;
                    float *iir = II.data() + static_cast<size_t>(y) * w;
                    for (int x = 0; x < w; ++x) {
                        const float v = static_cast<float>((row[x] >> sh) & 0xff) * (1.0f / 255.0f);
                        ir[x] = v;
                        iir[x] = v * v;
                    }
                }
                boxFloat(I.data(), mI.data(), tmp.data(), w, lh, r);
                boxFloat(II.data(), mII.data(), tmp.data(), w, lh, r);
                for (size_t i = 0; i < n; ++i) {
                    const float var = std::max(0.0f, mII[i] - mI[i] * mI[i]);
                    const float a = var / (var + eps);
                    II[i] = a;
                    mII[i] = mI[i] * (1.0f - a);
                }
                boxFloat(II.data(), II.data(), tmp.data(), w, lh, r);
                boxFloat(mII.data(), mII.data(), tmp.data(), w, lh, r);
                result[c].resize(static_cast<size_t>(w) * (y1 - y0));
                for (int y = y0; y < y1; ++y) {
                    const size_t li = static_cast<size_t>(y - ly0) * w;
                    float *dst = result[c].data() + static_cast<size_t>(y - y0) * w;
                    for (int x = 0; x < w; ++x) {
                        dst[x] = II[li + x] * I[li + x] + mII[li + x];
                    }
                }
            }
            for (int y = y0; y < y1; ++y) {
                const quint32 *srow = reinterpret_cast<const quint32 *>(src.constScanLine(y));
                quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
                const size_t off = static_cast<size_t>(y - y0) * w;
                for (int x = 0; x < w; ++x) {
                    const quint32 al = srow[x] >> 24;
                    quint32 res = al << 24;
                    for (int c = 0; c < 3; ++c) {
                        const quint32 v = static_cast<quint32>(std::clamp(result[c][off + x] * 255.0f + 0.5f, 0.0f, 255.0f));
                        res |= std::min(v, al) << (16 - 8 * c);
                    }
                    row[x] = res;
                }
            }
        }
    }, cancel);
    return out;
}

QImage pixelate(const QImage &src, int cell, const std::atomic<bool> *cancel)
{
    cell = std::max(1, cell);
    QImage out(src.size(), src.format());
    const int w = src.width();
    const int h = src.height();
    const int rows = (h + cell - 1) / cell;
    parallelRange(rows, 1, [&](int b, int e) {
        for (int cy = b; cy < e; ++cy) {
            const int y0 = cy * cell;
            const int y1 = std::min(h, y0 + cell);
            for (int x0 = 0; x0 < w; x0 += cell) {
                const int x1 = std::min(w, x0 + cell);
                quint64 acc[4] = {0, 0, 0, 0};
                for (int y = y0; y < y1; ++y) {
                    const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
                    for (int x = x0; x < x1; ++x) {
                        acc[0] += row[x] >> 24;
                        acc[1] += (row[x] >> 16) & 0xff;
                        acc[2] += (row[x] >> 8) & 0xff;
                        acc[3] += row[x] & 0xff;
                    }
                }
                const quint64 cnt = static_cast<quint64>(x1 - x0) * (y1 - y0);
                const quint32 a = static_cast<quint32>((acc[0] + cnt / 2) / cnt);
                const quint32 r = std::min(a, static_cast<quint32>((acc[1] + cnt / 2) / cnt));
                const quint32 g = std::min(a, static_cast<quint32>((acc[2] + cnt / 2) / cnt));
                const quint32 bl = std::min(a, static_cast<quint32>((acc[3] + cnt / 2) / cnt));
                const quint32 p = (a << 24) | (r << 16) | (g << 8) | bl;
                for (int y = y0; y < y1; ++y) {
                    quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
                    std::fill(row + x0, row + x1, p);
                }
            }
        }
    }, cancel);
    return out;
}

QImage lumaImage(const QImage &src)
{
    QImage g(src.size(), QImage::Format_Grayscale8);
    parallelRange(src.height(), 32, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            uchar *dst = g.scanLine(y);
            for (int x = 0; x < src.width(); ++x) {
                const quint32 p = row[x];
                const quint32 a = p >> 24;
                const QRgb u = a == 255 || a == 0 ? p : qUnpremultiply(p);
                dst[x] = static_cast<uchar>(std::clamp(lumaOf(u) + 0.5f, 0.0f, 255.0f));
            }
        }
    });
    return g;
}

QImage emboss(const QImage &src, double angle, double height, double amount, const std::atomic<bool> *cancel)
{
    const QImage g = lumaImage(src);
    QImage out(src.size(), src.format());
    const float rad = static_cast<float>(angle * M_PI / 180.0);
    const float hh = static_cast<float>(std::max(0.5, height));
    const float dx = std::cos(rad) * hh;
    const float dy = -std::sin(rad) * hh;
    const float k = static_cast<float>(amount);
    const int w = src.width();
    const int h = src.height();
    auto sample = [&](float fx, float fy) {
        fx = std::clamp(fx, 0.0f, static_cast<float>(w - 1));
        fy = std::clamp(fy, 0.0f, static_cast<float>(h - 1));
        const int x0 = static_cast<int>(fx);
        const int y0 = static_cast<int>(fy);
        const int x1 = std::min(x0 + 1, w - 1);
        const int y1 = std::min(y0 + 1, h - 1);
        const float tx = fx - x0;
        const float ty = fy - y0;
        const uchar *r0 = g.constScanLine(y0);
        const uchar *r1 = g.constScanLine(y1);
        return (r0[x0] * (1 - tx) + r0[x1] * tx) * (1 - ty) + (r1[x0] * (1 - tx) + r1[x1] * tx) * ty;
    };
    parallelRange(h, 16, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *srow = reinterpret_cast<const quint32 *>(src.constScanLine(y));
            quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < w; ++x) {
                const float v = 128.0f + k * (sample(x - dx, y - dy) - sample(x + dx, y + dy));
                const int gv = std::clamp(static_cast<int>(std::lround(v)), 0, 255);
                const int al = static_cast<int>(srow[x] >> 24);
                row[x] = qPremultiply(qRgba(gv, gv, gv, al));
            }
        }
    }, cancel);
    return out;
}

QImage edgeDetect(const QImage &src, double amount, const std::atomic<bool> *cancel)
{
    QImage out(src.size(), src.format());
    const int w = src.width();
    const int h = src.height();
    const float k = static_cast<float>(amount);
    parallelRange(h, 16, [&](int b, int e) {
        for (int y = b; y < e; ++y) {
            const quint32 *rows[3] = {
                reinterpret_cast<const quint32 *>(src.constScanLine(std::max(y - 1, 0))),
                reinterpret_cast<const quint32 *>(src.constScanLine(y)),
                reinterpret_cast<const quint32 *>(src.constScanLine(std::min(y + 1, h - 1))),
            };
            quint32 *row = reinterpret_cast<quint32 *>(out.scanLine(y));
            for (int x = 0; x < w; ++x) {
                const int xs[3] = {std::max(x - 1, 0), x, std::min(x + 1, w - 1)};
                const quint32 al = rows[1][x] >> 24;
                quint32 res = al << 24;
                for (int sh = 0; sh < 24; sh += 8) {
                    auto v = [&](int j, int i) { return static_cast<float>((rows[j][xs[i]] >> sh) & 0xff); };
                    const float gx = (v(0, 2) + 2 * v(1, 2) + v(2, 2)) - (v(0, 0) + 2 * v(1, 0) + v(2, 0));
                    const float gy = (v(2, 0) + 2 * v(2, 1) + v(2, 2)) - (v(0, 0) + 2 * v(0, 1) + v(0, 2));
                    const float m = std::sqrt(gx * gx + gy * gy) * 0.25f * k;
                    res |= std::min(al, static_cast<quint32>(std::clamp(m + 0.5f, 0.0f, 255.0f))) << sh;
                }
                row[x] = res;
            }
        }
    }, cancel);
    return out;
}

struct FilterInfo {
    FilterKind kind;
    const char *name;
};

const FilterInfo kFilters[] = {
    {FilterKind::GaussianBlur, QT_TRANSLATE_NOOP("Filter", "Gaussian Blur")},
    {FilterKind::BoxBlur, QT_TRANSLATE_NOOP("Filter", "Box Blur")},
    {FilterKind::MotionBlur, QT_TRANSLATE_NOOP("Filter", "Motion Blur")},
    {FilterKind::Sharpen, QT_TRANSLATE_NOOP("Filter", "Sharpen")},
    {FilterKind::UnsharpMask, QT_TRANSLATE_NOOP("Filter", "Unsharp Mask")},
    {FilterKind::AddNoise, QT_TRANSLATE_NOOP("Filter", "Add Noise")},
    {FilterKind::ReduceNoise, QT_TRANSLATE_NOOP("Filter", "Reduce Noise")},
    {FilterKind::Pixelate, QT_TRANSLATE_NOOP("Filter", "Pixelate")},
    {FilterKind::Emboss, QT_TRANSLATE_NOOP("Filter", "Emboss")},
    {FilterKind::EdgeDetect, QT_TRANSLATE_NOOP("Filter", "Edge Detect")},
};

}

QString filterName(FilterKind kind)
{
    for (const FilterInfo &f : kFilters) {
        if (f.kind == kind) {
            return QCoreApplication::translate("Filter", f.name);
        }
    }
    return QString();
}

QList<FilterKind> filterKinds()
{
    QList<FilterKind> list;
    for (const FilterInfo &f : kFilters) {
        list.append(f.kind);
    }
    return list;
}

QImage applyFilter(const QImage &source, const FilterSpec &spec, const std::atomic<bool> *cancel)
{
    if (source.isNull()) {
        return QImage();
    }
    QImage src = prepared(source);
    QImage out;
    switch (spec.kind) {
    case FilterKind::GaussianBlur:
        out = std::move(src);
        blurImpl(out, spec.radius, cancel);
        break;
    case FilterKind::BoxBlur:
        out = std::move(src);
        boxPasses(out, {std::max(0, static_cast<int>(std::lround(spec.radius)))}, cancel);
        break;
    case FilterKind::MotionBlur:
        out = motionBlur(src, spec.angle, spec.distance, cancel);
        break;
    case FilterKind::Sharpen:
        out = sharpen(src, spec.amount, cancel);
        break;
    case FilterKind::UnsharpMask:
        out = unsharp(src, spec.radius, spec.amount, spec.threshold, cancel);
        break;
    case FilterKind::AddNoise:
        out = addNoise(src, spec.amount, spec.gaussianNoise, spec.monochrome, spec.seed, cancel);
        break;
    case FilterKind::ReduceNoise:
        out = reduceNoise(src, spec.radius, spec.amount, cancel);
        break;
    case FilterKind::Pixelate:
        out = pixelate(src, spec.cellSize, cancel);
        break;
    case FilterKind::Emboss:
        out = emboss(src, spec.angle, spec.height, spec.amount, cancel);
        break;
    case FilterKind::EdgeDetect:
        out = edgeDetect(src, spec.amount, cancel);
        break;
    }
    if (cancelled(cancel)) {
        return QImage();
    }
    if (spec.kind == FilterKind::GaussianBlur || spec.kind == FilterKind::BoxBlur) {
        clampPremultiplied(out);
    }
    return out;
}

void gaussianBlurInPlace(QImage &image, double radius)
{
    if (image.isNull()) {
        return;
    }
    const int depth = image.depth();
    if (depth != 8 && depth != 32) {
        image = image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    }
    image.detach();
    blurImpl(image, radius, nullptr);
    if (image.format() == QImage::Format_ARGB32_Premultiplied) {
        clampPremultiplied(image);
    }
}

void boxBlurInPlace(QImage &image, int radius)
{
    if (image.isNull() || radius <= 0) {
        return;
    }
    const int depth = image.depth();
    if (depth != 8 && depth != 32) {
        image = image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    }
    image.detach();
    boxPasses(image, {radius}, nullptr);
    if (image.format() == QImage::Format_ARGB32_Premultiplied) {
        clampPremultiplied(image);
    }
}

QImage featherMask(const QImage &mask, double radius)
{
    if (mask.isNull()) {
        return mask;
    }
    QImage out = mask.format() == QImage::Format_Grayscale8 ? mask.copy() : mask.convertToFormat(QImage::Format_Grayscale8);
    if (radius > 0.0) {
        blurImpl(out, radius, nullptr);
    }
    return out;
}

}
