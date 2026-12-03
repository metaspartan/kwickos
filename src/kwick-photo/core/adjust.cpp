#include "adjust.h"

#include <QCoreApplication>
#include <QRgb>
#include <QVariantList>
#include <algorithm>
#include <cmath>

namespace kp {

namespace {

struct KindInfo {
    AdjustKind kind;
    const char *name;
    const char *key;
};

const KindInfo kKinds[] = {
    {AdjustKind::Levels, QT_TRANSLATE_NOOP("Adjust", "Levels"), "levels"},
    {AdjustKind::Curves, QT_TRANSLATE_NOOP("Adjust", "Curves"), "curves"},
    {AdjustKind::HueSaturation, QT_TRANSLATE_NOOP("Adjust", "Hue/Saturation"), "hue-saturation"},
    {AdjustKind::BrightnessContrast, QT_TRANSLATE_NOOP("Adjust", "Brightness/Contrast"), "brightness-contrast"},
    {AdjustKind::ColorBalance, QT_TRANSLATE_NOOP("Adjust", "Color Balance"), "color-balance"},
    {AdjustKind::BlackWhite, QT_TRANSLATE_NOOP("Adjust", "Black & White"), "black-white"},
    {AdjustKind::Invert, QT_TRANSLATE_NOOP("Adjust", "Invert"), "invert"},
    {AdjustKind::Exposure, QT_TRANSLATE_NOOP("Adjust", "Exposure"), "exposure"},
    {AdjustKind::Vibrance, QT_TRANSLATE_NOOP("Adjust", "Vibrance"), "vibrance"},
    {AdjustKind::Posterize, QT_TRANSLATE_NOOP("Adjust", "Posterize"), "posterize"},
    {AdjustKind::Threshold, QT_TRANSLATE_NOOP("Adjust", "Threshold"), "threshold"},
};

inline int clamp255(double v)
{
    return std::clamp(static_cast<int>(std::lround(v)), 0, 255);
}

inline float clamp01(float v)
{
    return std::clamp(v, 0.0f, 1.0f);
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
    const int n = static_cast<int>(uniq.size());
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
        const double h = xs[seg + 1] - xs[seg];
        const double t = (x - xs[seg]) / h;
        const double t2 = t * t;
        const double t3 = t2 * t;
        out[i] = (2 * t3 - 3 * t2 + 1) * ys[seg] + (t3 - 2 * t2 + t) * h * m[seg] + (-2 * t3 + 3 * t2) * ys[seg + 1] + (t3 - t2) * h * m[seg + 1];
    }
    return out;
}

inline double srgbToLinear(double v)
{
    return v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4);
}

inline double linearToSrgb(double v)
{
    if (v <= 0.0) {
        return 0.0;
    }
    return v <= 0.0031308 ? v * 12.92 : 1.055 * std::pow(v, 1.0 / 2.4) - 0.055;
}

inline void rgbToHsl(float r, float g, float b, float &h, float &s, float &l)
{
    const float mx = std::max({r, g, b});
    const float mn = std::min({r, g, b});
    l = (mx + mn) * 0.5f;
    const float d = mx - mn;
    if (d <= 1e-6f) {
        h = 0.0f;
        s = 0.0f;
        return;
    }
    s = l > 0.5f ? d / (2.0f - mx - mn) : d / (mx + mn);
    if (mx == r) {
        h = (g - b) / d + (g < b ? 6.0f : 0.0f);
    } else if (mx == g) {
        h = (b - r) / d + 2.0f;
    } else {
        h = (r - g) / d + 4.0f;
    }
    h /= 6.0f;
}

inline float hueChannel(float p, float q, float t)
{
    if (t < 0.0f) {
        t += 1.0f;
    }
    if (t > 1.0f) {
        t -= 1.0f;
    }
    if (t < 1.0f / 6.0f) {
        return p + (q - p) * 6.0f * t;
    }
    if (t < 0.5f) {
        return q;
    }
    if (t < 2.0f / 3.0f) {
        return p + (q - p) * (2.0f / 3.0f - t) * 6.0f;
    }
    return p;
}

inline void hslToRgb(float h, float s, float l, float &r, float &g, float &b)
{
    if (s <= 1e-6f) {
        r = g = b = l;
        return;
    }
    const float q = l < 0.5f ? l * (1.0f + s) : l + s - l * s;
    const float p = 2.0f * l - q;
    r = hueChannel(p, q, h + 1.0f / 3.0f);
    g = hueChannel(p, q, h);
    b = hueChannel(p, q, h - 1.0f / 3.0f);
}

inline float luma(float r, float g, float b)
{
    return 0.299f * r + 0.587f * g + 0.114f * b;
}

QVariantList pointList(const QList<QPointF> &pts)
{
    QVariantList list;
    for (const QPointF &p : pts) {
        list.append(QVariant(QVariantList{p.x(), p.y()}));
    }
    return list;
}

QList<QPointF> pointsFrom(const QVariant &v)
{
    QList<QPointF> pts;
    for (const QVariant &item : v.toList()) {
        const QVariantList xy = item.toList();
        if (xy.size() >= 2) {
            pts.append(QPointF(xy[0].toDouble(), xy[1].toDouble()));
        }
    }
    return pts;
}

QVariantList doubles(const double *v, int n)
{
    QVariantList list;
    for (int i = 0; i < n; ++i) {
        list.append(v[i]);
    }
    return list;
}

}

QString adjustmentName(AdjustKind kind)
{
    for (const KindInfo &k : kKinds) {
        if (k.kind == kind) {
            return QCoreApplication::translate("Adjust", k.name);
        }
    }
    return QString();
}

QByteArray adjustmentKey(AdjustKind kind)
{
    for (const KindInfo &k : kKinds) {
        if (k.kind == kind) {
            return QByteArray(k.key);
        }
    }
    return QByteArray("none");
}

AdjustKind adjustmentFromKey(const QByteArray &key)
{
    for (const KindInfo &k : kKinds) {
        if (key == k.key) {
            return k.kind;
        }
    }
    return AdjustKind::None;
}

QList<AdjustKind> adjustmentKinds()
{
    QList<AdjustKind> list;
    for (const KindInfo &k : kKinds) {
        list.append(k.kind);
    }
    return list;
}

Adjustment Adjustment::defaults(AdjustKind kind)
{
    Adjustment a;
    a.kind = kind;
    if (kind == AdjustKind::Curves) {
        for (auto &c : a.curves) {
            c = {QPointF(0, 0), QPointF(255, 255)};
        }
    }
    if (kind == AdjustKind::HueSaturation) {
        a.colorize = false;
    }
    return a;
}

QVariantMap Adjustment::toMap() const
{
    QVariantMap m;
    m.insert(QStringLiteral("kind"), QString::fromLatin1(adjustmentKey(kind)));
    m.insert(QStringLiteral("in-black"), inBlack);
    m.insert(QStringLiteral("in-white"), inWhite);
    m.insert(QStringLiteral("gamma"), gamma);
    m.insert(QStringLiteral("out-black"), outBlack);
    m.insert(QStringLiteral("out-white"), outWhite);
    QVariantList cv;
    for (const auto &c : curves) {
        cv.append(QVariant(pointList(c)));
    }
    m.insert(QStringLiteral("curves"), cv);
    m.insert(QStringLiteral("hue"), hue);
    m.insert(QStringLiteral("saturation"), saturation);
    m.insert(QStringLiteral("lightness"), lightness);
    m.insert(QStringLiteral("colorize"), colorize);
    m.insert(QStringLiteral("brightness"), brightness);
    m.insert(QStringLiteral("contrast"), contrast);
    QVariantList bal;
    for (const auto &row : balance) {
        bal.append(QVariant(doubles(row.data(), 3)));
    }
    m.insert(QStringLiteral("balance"), bal);
    m.insert(QStringLiteral("preserve-luminosity"), preserveLuminosity);
    m.insert(QStringLiteral("mix"), doubles(mix.data(), 6));
    m.insert(QStringLiteral("exposure"), exposure);
    m.insert(QStringLiteral("offset"), offset);
    m.insert(QStringLiteral("exposure-gamma"), exposureGamma);
    m.insert(QStringLiteral("vibrance"), vibrance);
    m.insert(QStringLiteral("vibrance-saturation"), vibranceSaturation);
    m.insert(QStringLiteral("levels"), levels);
    m.insert(QStringLiteral("threshold"), threshold);
    return m;
}

Adjustment Adjustment::fromMap(const QVariantMap &m)
{
    Adjustment a = defaults(adjustmentFromKey(m.value(QStringLiteral("kind")).toString().toLatin1()));
    auto num = [&m](const char *key, double fallback) {
        const QVariant v = m.value(QLatin1String(key));
        bool ok = false;
        const double d = v.toDouble(&ok);
        return ok ? d : fallback;
    };
    auto flag = [&m](const char *key, bool fallback) {
        const QVariant v = m.value(QLatin1String(key));
        return v.isValid() ? v.toBool() : fallback;
    };
    a.inBlack = static_cast<int>(num("in-black", a.inBlack));
    a.inWhite = static_cast<int>(num("in-white", a.inWhite));
    a.gamma = num("gamma", a.gamma);
    a.outBlack = static_cast<int>(num("out-black", a.outBlack));
    a.outWhite = static_cast<int>(num("out-white", a.outWhite));
    const QVariantList cv = m.value(QStringLiteral("curves")).toList();
    for (int i = 0; i < 4 && i < cv.size(); ++i) {
        a.curves[i] = pointsFrom(cv[i]);
    }
    a.hue = num("hue", a.hue);
    a.saturation = num("saturation", a.saturation);
    a.lightness = num("lightness", a.lightness);
    a.colorize = flag("colorize", a.colorize);
    a.brightness = num("brightness", a.brightness);
    a.contrast = num("contrast", a.contrast);
    const QVariantList bal = m.value(QStringLiteral("balance")).toList();
    for (int r = 0; r < 3 && r < bal.size(); ++r) {
        const QVariantList row = bal[r].toList();
        for (int c = 0; c < 3 && c < row.size(); ++c) {
            a.balance[r][c] = row[c].toDouble();
        }
    }
    a.preserveLuminosity = flag("preserve-luminosity", a.preserveLuminosity);
    const QVariantList mx = m.value(QStringLiteral("mix")).toList();
    for (int i = 0; i < 6 && i < mx.size(); ++i) {
        a.mix[i] = mx[i].toDouble();
    }
    a.exposure = num("exposure", a.exposure);
    a.offset = num("offset", a.offset);
    a.exposureGamma = num("exposure-gamma", a.exposureGamma);
    a.vibrance = num("vibrance", a.vibrance);
    a.vibranceSaturation = num("vibrance-saturation", a.vibranceSaturation);
    a.levels = static_cast<int>(num("levels", a.levels));
    a.threshold = static_cast<int>(num("threshold", a.threshold));
    return a;
}

bool Adjustment::operator==(const Adjustment &o) const
{
    return kind == o.kind && inBlack == o.inBlack && inWhite == o.inWhite && gamma == o.gamma && outBlack == o.outBlack && outWhite == o.outWhite
        && curves == o.curves && hue == o.hue && saturation == o.saturation && lightness == o.lightness && colorize == o.colorize
        && brightness == o.brightness && contrast == o.contrast && balance == o.balance && preserveLuminosity == o.preserveLuminosity && mix == o.mix
        && exposure == o.exposure && offset == o.offset && exposureGamma == o.exposureGamma && vibrance == o.vibrance
        && vibranceSaturation == o.vibranceSaturation && levels == o.levels && threshold == o.threshold;
}

PreparedAdjustment::PreparedAdjustment(const Adjustment &adjustment)
    : m_adj(adjustment)
{
    const Adjustment &a = m_adj;
    std::array<double, 256> base{};
    for (int i = 0; i < 256; ++i) {
        base[i] = i;
    }
    std::array<std::array<double, 256>, 3> t{base, base, base};
    switch (a.kind) {
    case AdjustKind::Levels: {
        const double lo = std::clamp(a.inBlack, 0, 254);
        const double hi = std::clamp(a.inWhite, static_cast<int>(lo) + 1, 255);
        const double g = std::clamp(a.gamma, 0.01, 9.99);
        for (int i = 0; i < 256; ++i) {
            const double v = std::clamp((i - lo) / (hi - lo), 0.0, 1.0);
            const double p = std::pow(v, 1.0 / g);
            const double o = a.outBlack + p * (a.outWhite - a.outBlack);
            for (auto &c : t) {
                c[i] = o;
            }
        }
        m_lutOnly = true;
        break;
    }
    case AdjustKind::Curves: {
        const auto master = curveTable(a.curves[0]);
        for (int ch = 0; ch < 3; ++ch) {
            const auto ct = curveTable(a.curves[ch + 1]);
            for (int i = 0; i < 256; ++i) {
                const int mv = clamp255(master[i]);
                t[ch][i] = ct[mv];
            }
        }
        m_lutOnly = true;
        break;
    }
    case AdjustKind::BrightnessContrast: {
        const double b = std::clamp(a.brightness, -150.0, 150.0);
        const double c = std::clamp(a.contrast, -50.0, 100.0);
        const double gb = std::pow(2.0, -b / 100.0);
        const double k = c >= 0.0 ? 1.0 + c / 100.0 * 2.0 : 1.0 + c / 100.0;
        for (int i = 0; i < 256; ++i) {
            double v = std::pow(i / 255.0, gb);
            v = (v - 0.5) * k + 0.5;
            for (auto &ch : t) {
                ch[i] = v * 255.0;
            }
        }
        m_lutOnly = true;
        break;
    }
    case AdjustKind::Invert:
        for (int i = 0; i < 256; ++i) {
            for (auto &ch : t) {
                ch[i] = 255 - i;
            }
        }
        m_lutOnly = true;
        break;
    case AdjustKind::Exposure: {
        const double mul = std::pow(2.0, std::clamp(a.exposure, -20.0, 20.0));
        const double off = std::clamp(a.offset, -0.5, 0.5);
        const double g = std::clamp(a.exposureGamma, 0.01, 9.99);
        for (int i = 0; i < 256; ++i) {
            double v = srgbToLinear(i / 255.0) * mul + off;
            v = v <= 0.0 ? 0.0 : std::pow(v, 1.0 / g);
            for (auto &ch : t) {
                ch[i] = linearToSrgb(v) * 255.0;
            }
        }
        m_lutOnly = true;
        break;
    }
    case AdjustKind::Posterize: {
        const int n = std::clamp(a.levels, 2, 255);
        for (int i = 0; i < 256; ++i) {
            const double q = std::round(i * (n - 1) / 255.0) * 255.0 / (n - 1);
            for (auto &ch : t) {
                ch[i] = q;
            }
        }
        m_lutOnly = true;
        break;
    }
    case AdjustKind::HueSaturation:
        m_identity = !a.colorize && a.hue == 0.0 && a.saturation == 0.0 && a.lightness == 0.0;
        break;
    case AdjustKind::ColorBalance: {
        bool zero = true;
        for (const auto &r : a.balance) {
            for (double v : r) {
                zero = zero && v == 0.0;
            }
        }
        m_identity = zero;
        break;
    }
    case AdjustKind::Vibrance:
        m_identity = a.vibrance == 0.0 && a.vibranceSaturation == 0.0;
        break;
    case AdjustKind::BlackWhite:
    case AdjustKind::Threshold:
        break;
    default:
        m_identity = true;
        break;
    }
    if (m_lutOnly) {
        bool ident = true;
        for (int ch = 0; ch < 3; ++ch) {
            for (int i = 0; i < 256; ++i) {
                m_lut[ch][i] = static_cast<quint8>(clamp255(t[ch][i]));
                ident = ident && m_lut[ch][i] == i;
            }
        }
        m_identity = ident;
    }
}

void PreparedAdjustment::apply(quint32 *pixels, int count) const
{
    apply(pixels, pixels, count);
}

void PreparedAdjustment::apply(const quint32 *src, quint32 *dst, int count) const
{
    if (m_identity) {
        if (src != dst) {
            std::copy(src, src + count, dst);
        }
        return;
    }
    const Adjustment &a = m_adj;
    if (m_lutOnly) {
        const quint8 *lr = m_lut[0].data();
        const quint8 *lg = m_lut[1].data();
        const quint8 *lb = m_lut[2].data();
        for (int i = 0; i < count; ++i) {
            const quint32 p = src[i];
            const quint32 al = p >> 24;
            if (al == 255) {
                dst[i] = 0xff000000u | (quint32(lr[(p >> 16) & 0xff]) << 16) | (quint32(lg[(p >> 8) & 0xff]) << 8) | lb[p & 0xff];
            } else if (al == 0) {
                dst[i] = p;
            } else {
                const QRgb u = qUnpremultiply(p);
                dst[i] = qPremultiply(qRgba(lr[qRed(u)], lg[qGreen(u)], lb[qBlue(u)], static_cast<int>(al)));
            }
        }
        return;
    }
    const float hueShift = static_cast<float>(a.hue / 360.0);
    const float satK = static_cast<float>(std::clamp(a.saturation, -100.0, 100.0) / 100.0);
    const float lightK = static_cast<float>(std::clamp(a.lightness, -100.0, 100.0) / 100.0);
    float balance[3][3];
    for (int r = 0; r < 3; ++r) {
        for (int c = 0; c < 3; ++c) {
            balance[r][c] = static_cast<float>(std::clamp(a.balance[r][c], -100.0, 100.0) / 100.0);
        }
    }
    float mixw[6];
    for (int i = 0; i < 6; ++i) {
        mixw[i] = static_cast<float>(a.mix[i] / 100.0);
    }
    const float vib = static_cast<float>(std::clamp(a.vibrance, -100.0, 100.0) / 100.0);
    const float vsat = static_cast<float>(std::clamp(a.vibranceSaturation, -100.0, 100.0) / 100.0);
    const int thr = std::clamp(a.threshold, 0, 255);
    for (int i = 0; i < count; ++i) {
        const quint32 p = src[i];
        const int al = static_cast<int>(p >> 24);
        if (al == 0) {
            dst[i] = p;
            continue;
        }
        const QRgb u = al == 255 ? p : qUnpremultiply(p);
        float r = qRed(u) / 255.0f;
        float g = qGreen(u) / 255.0f;
        float b = qBlue(u) / 255.0f;
        switch (a.kind) {
        case AdjustKind::HueSaturation: {
            float h;
            float s;
            float l;
            rgbToHsl(r, g, b, h, s, l);
            if (a.colorize) {
                h = static_cast<float>(std::fmod(a.hue + 360.0, 360.0) / 360.0);
                s = clamp01((satK + 1.0f) * 0.5f);
                l = luma(r, g, b);
            } else {
                h += hueShift;
                h -= std::floor(h);
                if (satK < 0.0f) {
                    s *= 1.0f + satK;
                } else {
                    s = s + (1.0f - s) * satK * (s > 0.0f ? 1.0f : 0.0f);
                }
            }
            hslToRgb(h, clamp01(s), clamp01(l), r, g, b);
            if (lightK > 0.0f) {
                r += (1.0f - r) * lightK;
                g += (1.0f - g) * lightK;
                b += (1.0f - b) * lightK;
            } else if (lightK < 0.0f) {
                r *= 1.0f + lightK;
                g *= 1.0f + lightK;
                b *= 1.0f + lightK;
            }
            break;
        }
        case AdjustKind::ColorBalance: {
            const float mx = std::max({r, g, b});
            const float mn = std::min({r, g, b});
            const float l = (mx + mn) * 0.5f;
            const float ca = 0.25f;
            const float cb = 0.333f;
            const float scale = 0.7f;
            const float w[3] = {
                clamp01((l - cb) / -ca + 0.5f) * scale,
                clamp01((l - cb) / ca + 0.5f) * clamp01((l + cb - 1.0f) / -ca + 0.5f) * scale,
                clamp01((l + cb - 1.0f) / ca + 0.5f) * scale,
            };
            for (int rg = 0; rg < 3; ++rg) {
                r += balance[rg][0] * w[rg];
                g += balance[rg][1] * w[rg];
                b += balance[rg][2] * w[rg];
            }
            r = clamp01(r);
            g = clamp01(g);
            b = clamp01(b);
            if (a.preserveLuminosity) {
                float h;
                float s;
                float nl;
                rgbToHsl(r, g, b, h, s, nl);
                hslToRgb(h, s, l, r, g, b);
            }
            break;
        }
        case AdjustKind::BlackWhite: {
            float c[3] = {r, g, b};
            int order[3] = {0, 1, 2};
            std::sort(order, order + 3, [&c](int x, int y) { return c[x] < c[y]; });
            const float cmin = c[order[0]];
            const float cmid = c[order[1]];
            const float cmax = c[order[2]];
            const int primary = order[2] == 0 ? 0 : (order[2] == 1 ? 2 : 4);
            const int pair = order[1] + order[2];
            const int secondary = pair == 1 ? 1 : (pair == 3 ? 3 : 5);
            const float v = clamp01(cmin + (cmid - cmin) * mixw[secondary] + (cmax - cmid) * mixw[primary]);
            r = g = b = v;
            break;
        }
        case AdjustKind::Vibrance: {
            const float l = luma(r, g, b);
            const float s = std::max({r, g, b}) - std::min({r, g, b});
            const float k = 1.0f + vsat + vib * (1.0f - s);
            r = clamp01(l + (r - l) * k);
            g = clamp01(l + (g - l) * k);
            b = clamp01(l + (b - l) * k);
            break;
        }
        case AdjustKind::Threshold: {
            const int l = static_cast<int>(std::lround(luma(r, g, b) * 255.0f));
            r = g = b = l >= thr ? 1.0f : 0.0f;
            break;
        }
        default:
            break;
        }
        const int ri = static_cast<int>(clamp01(r) * 255.0f + 0.5f);
        const int gi = static_cast<int>(clamp01(g) * 255.0f + 0.5f);
        const int bi = static_cast<int>(clamp01(b) * 255.0f + 0.5f);
        dst[i] = al == 255 ? qRgba(ri, gi, bi, 255) : qPremultiply(qRgba(ri, gi, bi, al));
    }
}

}
