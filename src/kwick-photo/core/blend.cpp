#include "blend.h"

#include <QCoreApplication>
#include <algorithm>
#include <cmath>

namespace kp {

namespace {

struct ModeInfo {
    BlendMode mode;
    const char *name;
    const char *key;
    const char *ora;
    const char *psd;
};

const ModeInfo kModes[] = {
    {BlendMode::Normal, QT_TRANSLATE_NOOP("Blend", "Normal"), "normal", "svg:src-over", "norm"},
    {BlendMode::Darken, QT_TRANSLATE_NOOP("Blend", "Darken"), "darken", "svg:darken", "dark"},
    {BlendMode::Multiply, QT_TRANSLATE_NOOP("Blend", "Multiply"), "multiply", "svg:multiply", "mul "},
    {BlendMode::ColorBurn, QT_TRANSLATE_NOOP("Blend", "Color Burn"), "color-burn", "svg:color-burn", "idiv"},
    {BlendMode::LinearBurn, QT_TRANSLATE_NOOP("Blend", "Linear Burn"), "linear-burn", "kwickphoto:linear-burn", "lbrn"},
    {BlendMode::Lighten, QT_TRANSLATE_NOOP("Blend", "Lighten"), "lighten", "svg:lighten", "lite"},
    {BlendMode::Screen, QT_TRANSLATE_NOOP("Blend", "Screen"), "screen", "svg:screen", "scrn"},
    {BlendMode::ColorDodge, QT_TRANSLATE_NOOP("Blend", "Color Dodge"), "color-dodge", "svg:color-dodge", "div "},
    {BlendMode::Add, QT_TRANSLATE_NOOP("Blend", "Add"), "add", "svg:plus", "lddg"},
    {BlendMode::Overlay, QT_TRANSLATE_NOOP("Blend", "Overlay"), "overlay", "svg:overlay", "over"},
    {BlendMode::SoftLight, QT_TRANSLATE_NOOP("Blend", "Soft Light"), "soft-light", "svg:soft-light", "sLit"},
    {BlendMode::HardLight, QT_TRANSLATE_NOOP("Blend", "Hard Light"), "hard-light", "svg:hard-light", "hLit"},
    {BlendMode::VividLight, QT_TRANSLATE_NOOP("Blend", "Vivid Light"), "vivid-light", "kwickphoto:vivid-light", "vLit"},
    {BlendMode::LinearLight, QT_TRANSLATE_NOOP("Blend", "Linear Light"), "linear-light", "kwickphoto:linear-light", "lLit"},
    {BlendMode::PinLight, QT_TRANSLATE_NOOP("Blend", "Pin Light"), "pin-light", "kwickphoto:pin-light", "pLit"},
    {BlendMode::HardMix, QT_TRANSLATE_NOOP("Blend", "Hard Mix"), "hard-mix", "kwickphoto:hard-mix", "hMix"},
    {BlendMode::Difference, QT_TRANSLATE_NOOP("Blend", "Difference"), "difference", "svg:difference", "diff"},
    {BlendMode::Exclusion, QT_TRANSLATE_NOOP("Blend", "Exclusion"), "exclusion", "svg:exclusion", "smud"},
    {BlendMode::Subtract, QT_TRANSLATE_NOOP("Blend", "Subtract"), "subtract", "kwickphoto:subtract", "fsub"},
    {BlendMode::Divide, QT_TRANSLATE_NOOP("Blend", "Divide"), "divide", "kwickphoto:divide", "fdiv"},
    {BlendMode::Hue, QT_TRANSLATE_NOOP("Blend", "Hue"), "hue", "svg:hue", "hue "},
    {BlendMode::Saturation, QT_TRANSLATE_NOOP("Blend", "Saturation"), "saturation", "svg:saturation", "sat "},
    {BlendMode::Color, QT_TRANSLATE_NOOP("Blend", "Color"), "color", "svg:color", "colr"},
    {BlendMode::Luminosity, QT_TRANSLATE_NOOP("Blend", "Luminosity"), "luminosity", "svg:luminosity", "lum "},
    {BlendMode::PassThrough, QT_TRANSLATE_NOOP("Blend", "Pass Through"), "pass-through", "svg:src-over", "pass"},
};

const ModeInfo &info(BlendMode mode)
{
    for (const ModeInfo &m : kModes) {
        if (m.mode == mode) {
            return m;
        }
    }
    return kModes[0];
}

inline float lum(float r, float g, float b)
{
    return 0.3f * r + 0.59f * g + 0.11f * b;
}

inline void clipColor(float &r, float &g, float &b)
{
    const float l = lum(r, g, b);
    const float n = std::min({r, g, b});
    const float x = std::max({r, g, b});
    if (n < 0.0f) {
        const float d = l - n;
        if (d > 1e-6f) {
            r = l + (r - l) * l / d;
            g = l + (g - l) * l / d;
            b = l + (b - l) * l / d;
        } else {
            r = g = b = l;
        }
    }
    if (x > 1.0f) {
        const float d = x - l;
        if (d > 1e-6f) {
            r = l + (r - l) * (1.0f - l) / d;
            g = l + (g - l) * (1.0f - l) / d;
            b = l + (b - l) * (1.0f - l) / d;
        } else {
            r = g = b = l;
        }
    }
}

inline void setLum(float &r, float &g, float &b, float l)
{
    const float d = l - lum(r, g, b);
    r += d;
    g += d;
    b += d;
    clipColor(r, g, b);
}

inline float sat(float r, float g, float b)
{
    return std::max({r, g, b}) - std::min({r, g, b});
}

inline void setSat(float &r, float &g, float &b, float s)
{
    float *c[3] = {&r, &g, &b};
    std::sort(c, c + 3, [](float *a, float *b) { return *a < *b; });
    float &cmin = *c[0];
    float &cmid = *c[1];
    float &cmax = *c[2];
    if (cmax > cmin) {
        cmid = (cmid - cmin) * s / (cmax - cmin);
        cmax = s;
    } else {
        cmid = 0.0f;
        cmax = 0.0f;
    }
    cmin = 0.0f;
}

inline float colorBurn(float b, float s)
{
    if (b >= 1.0f) {
        return 1.0f;
    }
    if (s <= 0.0f) {
        return 0.0f;
    }
    return 1.0f - std::min(1.0f, (1.0f - b) / s);
}

inline float colorDodge(float b, float s)
{
    if (b <= 0.0f) {
        return 0.0f;
    }
    if (s >= 1.0f) {
        return 1.0f;
    }
    return std::min(1.0f, b / (1.0f - s));
}

inline float screenF(float b, float s)
{
    return b + s - b * s;
}

inline float hardLight(float b, float s)
{
    return s <= 0.5f ? b * 2.0f * s : screenF(b, 2.0f * s - 1.0f);
}

template<BlendMode M>
inline float sep(float b, float s)
{
    if constexpr (M == BlendMode::Darken) {
        return std::min(b, s);
    } else if constexpr (M == BlendMode::Multiply) {
        return b * s;
    } else if constexpr (M == BlendMode::ColorBurn) {
        return colorBurn(b, s);
    } else if constexpr (M == BlendMode::LinearBurn) {
        return std::max(0.0f, b + s - 1.0f);
    } else if constexpr (M == BlendMode::Lighten) {
        return std::max(b, s);
    } else if constexpr (M == BlendMode::Screen) {
        return screenF(b, s);
    } else if constexpr (M == BlendMode::ColorDodge) {
        return colorDodge(b, s);
    } else if constexpr (M == BlendMode::Add) {
        return std::min(1.0f, b + s);
    } else if constexpr (M == BlendMode::Overlay) {
        return hardLight(s, b);
    } else if constexpr (M == BlendMode::SoftLight) {
        if (s <= 0.5f) {
            return b - (1.0f - 2.0f * s) * b * (1.0f - b);
        }
        const float d = b <= 0.25f ? ((16.0f * b - 12.0f) * b + 4.0f) * b : std::sqrt(b);
        return b + (2.0f * s - 1.0f) * (d - b);
    } else if constexpr (M == BlendMode::HardLight) {
        return hardLight(b, s);
    } else if constexpr (M == BlendMode::VividLight) {
        return s <= 0.5f ? colorBurn(b, 2.0f * s) : colorDodge(b, 2.0f * (s - 0.5f));
    } else if constexpr (M == BlendMode::LinearLight) {
        return std::clamp(b + 2.0f * s - 1.0f, 0.0f, 1.0f);
    } else if constexpr (M == BlendMode::PinLight) {
        return s <= 0.5f ? std::min(b, 2.0f * s) : std::max(b, 2.0f * s - 1.0f);
    } else if constexpr (M == BlendMode::HardMix) {
        return b + s >= 1.0f ? 1.0f : 0.0f;
    } else if constexpr (M == BlendMode::Difference) {
        return std::fabs(b - s);
    } else if constexpr (M == BlendMode::Exclusion) {
        return b + s - 2.0f * b * s;
    } else if constexpr (M == BlendMode::Subtract) {
        return std::max(0.0f, b - s);
    } else if constexpr (M == BlendMode::Divide) {
        if (s <= 0.0f) {
            return b <= 0.0f ? 0.0f : 1.0f;
        }
        return std::min(1.0f, b / s);
    } else {
        return s;
    }
}

template<BlendMode M>
inline void mix(float br, float bg, float bb, float sr, float sg, float sb, float &rr, float &rg, float &rb)
{
    if constexpr (M == BlendMode::Hue) {
        rr = sr;
        rg = sg;
        rb = sb;
        setSat(rr, rg, rb, sat(br, bg, bb));
        setLum(rr, rg, rb, lum(br, bg, bb));
    } else if constexpr (M == BlendMode::Saturation) {
        rr = br;
        rg = bg;
        rb = bb;
        setSat(rr, rg, rb, sat(sr, sg, sb));
        setLum(rr, rg, rb, lum(br, bg, bb));
    } else if constexpr (M == BlendMode::Color) {
        rr = sr;
        rg = sg;
        rb = sb;
        setLum(rr, rg, rb, lum(br, bg, bb));
    } else if constexpr (M == BlendMode::Luminosity) {
        rr = br;
        rg = bg;
        rb = bb;
        setLum(rr, rg, rb, lum(sr, sg, sb));
    } else {
        rr = sep<M>(br, sr);
        rg = sep<M>(bg, sg);
        rb = sep<M>(bb, sb);
    }
}

constexpr float kInv255 = 1.0f / 255.0f;

inline quint32 pack(float a, float r, float g, float b)
{
    const auto q = [](float v) { return static_cast<quint32>(std::clamp(v * 255.0f + 0.5f, 0.0f, 255.0f)); };
    const quint32 qa = q(a);
    quint32 qr = q(r);
    quint32 qg = q(g);
    quint32 qb = q(b);
    qr = std::min(qr, qa);
    qg = std::min(qg, qa);
    qb = std::min(qb, qa);
    return (qa << 24) | (qr << 16) | (qg << 8) | qb;
}

inline quint32 byteMul(quint32 x, quint32 a)
{
    quint32 t = (x & 0xff00ff) * a;
    t = (t + ((t >> 8) & 0xff00ff) + 0x800080) >> 8;
    t &= 0xff00ff;
    x = ((x >> 8) & 0xff00ff) * a;
    x = (x + ((x >> 8) & 0xff00ff) + 0x800080);
    x &= 0xff00ff00;
    return x | t;
}

inline quint32 mul255(quint32 a, quint32 b)
{
    const quint32 t = a * b + 128;
    return (t + (t >> 8)) >> 8;
}

void normalSpan(quint32 *dst, const quint32 *src, int count, int opacity, const quint8 *mask)
{
    for (int i = 0; i < count; ++i) {
        quint32 s = src[i];
        if (s == 0) {
            continue;
        }
        quint32 k = static_cast<quint32>(opacity);
        if (mask) {
            k = mul255(k, mask[i]);
        }
        if (k == 0) {
            continue;
        }
        if (k != 255) {
            s = byteMul(s, k);
        }
        const quint32 sa = s >> 24;
        if (sa == 255) {
            dst[i] = s;
        } else {
            dst[i] = s + byteMul(dst[i], 255 - sa);
        }
    }
}

template<BlendMode M>
void modeSpan(quint32 *dst, const quint32 *src, int count, int opacity, const quint8 *mask)
{
    const float op = static_cast<float>(opacity) * kInv255;
    for (int i = 0; i < count; ++i) {
        const quint32 s = src[i];
        const quint32 sa8 = s >> 24;
        if (sa8 == 0) {
            continue;
        }
        float k = op;
        if (mask) {
            if (mask[i] == 0) {
                continue;
            }
            k *= static_cast<float>(mask[i]) * kInv255;
        }
        const quint32 d = dst[i];
        const quint32 da8 = d >> 24;
        const float sa = static_cast<float>(sa8) * kInv255;
        const float inv = 1.0f / static_cast<float>(sa8);
        const float sr = static_cast<float>((s >> 16) & 0xff) * inv;
        const float sg = static_cast<float>((s >> 8) & 0xff) * inv;
        const float sb = static_cast<float>(s & 0xff) * inv;
        const float as = sa * k;
        if (da8 == 0) {
            dst[i] = pack(as, sr * as, sg * as, sb * as);
            continue;
        }
        const float ab = static_cast<float>(da8) * kInv255;
        const float dinv = 1.0f / static_cast<float>(da8);
        const float br = static_cast<float>((d >> 16) & 0xff) * dinv;
        const float bg = static_cast<float>((d >> 8) & 0xff) * dinv;
        const float bb = static_cast<float>(d & 0xff) * dinv;
        float rr;
        float rg;
        float rb;
        mix<M>(br, bg, bb, sr, sg, sb, rr, rg, rb);
        const float cr = (1.0f - ab) * sr + ab * rr;
        const float cg = (1.0f - ab) * sg + ab * rg;
        const float cb = (1.0f - ab) * sb + ab * rb;
        const float keep = (1.0f - as) * ab;
        dst[i] = pack(as + keep, as * cr + keep * br, as * cg + keep * bg, as * cb + keep * bb);
    }
}

template<BlendMode M>
void keepAlphaSpan(quint32 *dst, const quint32 *src, int count, int opacity, const quint8 *mask)
{
    const float op = static_cast<float>(opacity) * kInv255;
    for (int i = 0; i < count; ++i) {
        const quint32 d = dst[i];
        const quint32 da8 = d >> 24;
        if (da8 == 0) {
            continue;
        }
        float k = op;
        if (mask) {
            if (mask[i] == 0) {
                continue;
            }
            k *= static_cast<float>(mask[i]) * kInv255;
        }
        const quint32 s = src[i];
        const quint32 sa8 = s >> 24;
        if (sa8 == 0) {
            continue;
        }
        const float ab = static_cast<float>(da8) * kInv255;
        const float dinv = 1.0f / static_cast<float>(da8);
        const float br = static_cast<float>((d >> 16) & 0xff) * dinv;
        const float bg = static_cast<float>((d >> 8) & 0xff) * dinv;
        const float bb = static_cast<float>(d & 0xff) * dinv;
        const float sinv = 1.0f / static_cast<float>(sa8);
        const float sr = static_cast<float>((s >> 16) & 0xff) * sinv;
        const float sg = static_cast<float>((s >> 8) & 0xff) * sinv;
        const float sb = static_cast<float>(s & 0xff) * sinv;
        float rr;
        float rg;
        float rb;
        mix<M>(br, bg, bb, sr, sg, sb, rr, rg, rb);
        const float ka = k * static_cast<float>(sa8) * kInv255;
        rr = br + (rr - br) * ka;
        rg = bg + (rg - bg) * ka;
        rb = bb + (rb - bb) * ka;
        dst[i] = pack(ab, rr * ab, rg * ab, rb * ab);
    }
}

using SpanFn = void (*)(quint32 *, const quint32 *, int, int, const quint8 *);

template<template<BlendMode> class F>
SpanFn pick(BlendMode mode)
{
    switch (mode) {
    case BlendMode::Darken: return F<BlendMode::Darken>::fn;
    case BlendMode::Multiply: return F<BlendMode::Multiply>::fn;
    case BlendMode::ColorBurn: return F<BlendMode::ColorBurn>::fn;
    case BlendMode::LinearBurn: return F<BlendMode::LinearBurn>::fn;
    case BlendMode::Lighten: return F<BlendMode::Lighten>::fn;
    case BlendMode::Screen: return F<BlendMode::Screen>::fn;
    case BlendMode::ColorDodge: return F<BlendMode::ColorDodge>::fn;
    case BlendMode::Add: return F<BlendMode::Add>::fn;
    case BlendMode::Overlay: return F<BlendMode::Overlay>::fn;
    case BlendMode::SoftLight: return F<BlendMode::SoftLight>::fn;
    case BlendMode::HardLight: return F<BlendMode::HardLight>::fn;
    case BlendMode::VividLight: return F<BlendMode::VividLight>::fn;
    case BlendMode::LinearLight: return F<BlendMode::LinearLight>::fn;
    case BlendMode::PinLight: return F<BlendMode::PinLight>::fn;
    case BlendMode::HardMix: return F<BlendMode::HardMix>::fn;
    case BlendMode::Difference: return F<BlendMode::Difference>::fn;
    case BlendMode::Exclusion: return F<BlendMode::Exclusion>::fn;
    case BlendMode::Subtract: return F<BlendMode::Subtract>::fn;
    case BlendMode::Divide: return F<BlendMode::Divide>::fn;
    case BlendMode::Hue: return F<BlendMode::Hue>::fn;
    case BlendMode::Saturation: return F<BlendMode::Saturation>::fn;
    case BlendMode::Color: return F<BlendMode::Color>::fn;
    case BlendMode::Luminosity: return F<BlendMode::Luminosity>::fn;
    default: return F<BlendMode::Normal>::fn;
    }
}

template<BlendMode M>
struct ModeFn {
    static void fn(quint32 *d, const quint32 *s, int n, int o, const quint8 *m) { modeSpan<M>(d, s, n, o, m); }
};

template<BlendMode M>
struct KeepFn {
    static void fn(quint32 *d, const quint32 *s, int n, int o, const quint8 *m) { keepAlphaSpan<M>(d, s, n, o, m); }
};

}

QString blendModeName(BlendMode mode)
{
    return QCoreApplication::translate("Blend", info(mode).name);
}

QList<BlendMode> layerBlendModes()
{
    QList<BlendMode> modes;
    for (const ModeInfo &m : kModes) {
        if (m.mode != BlendMode::PassThrough) {
            modes.append(m.mode);
        }
    }
    return modes;
}

QByteArray blendModeKey(BlendMode mode)
{
    return QByteArray(info(mode).key);
}

BlendMode blendModeFromKey(const QByteArray &key, BlendMode fallback)
{
    for (const ModeInfo &m : kModes) {
        if (key == m.key) {
            return m.mode;
        }
    }
    return fallback;
}

QString blendModeOra(BlendMode mode)
{
    return QString::fromLatin1(info(mode).ora);
}

BlendMode blendModeFromOra(const QString &op, BlendMode fallback)
{
    if (op.isEmpty()) {
        return fallback;
    }
    if (op == QLatin1String("svg:src-over")) {
        return BlendMode::Normal;
    }
    for (const ModeInfo &m : kModes) {
        if (op == QLatin1String(m.ora)) {
            return m.mode;
        }
    }
    static const struct {
        const char *op;
        BlendMode mode;
    } extra[] = {
        {"krita:linear_burn", BlendMode::LinearBurn}, {"krita:vivid_light", BlendMode::VividLight},
        {"krita:linear_light", BlendMode::LinearLight}, {"krita:pin_light", BlendMode::PinLight},
        {"krita:hard_mix", BlendMode::HardMix}, {"krita:subtract", BlendMode::Subtract},
        {"krita:divide", BlendMode::Divide}, {"svg:add", BlendMode::Add},
    };
    for (const auto &e : extra) {
        if (op == QLatin1String(e.op)) {
            return e.mode;
        }
    }
    return fallback;
}

QByteArray blendModePsd(BlendMode mode)
{
    return QByteArray(info(mode).psd);
}

BlendMode blendModeFromPsd(const QByteArray &key, BlendMode fallback)
{
    for (const ModeInfo &m : kModes) {
        if (key == m.psd) {
            return m.mode;
        }
    }
    if (key == "lgCl" || key == "dkCl") {
        return key == "lgCl" ? BlendMode::Lighten : BlendMode::Darken;
    }
    if (key == "diss") {
        return BlendMode::Normal;
    }
    return fallback;
}

void blendSpan(quint32 *dst, const quint32 *src, int count, BlendMode mode, int opacity, const quint8 *mask)
{
    opacity = std::clamp(opacity, 0, 255);
    if (opacity == 0 || count <= 0) {
        return;
    }
    if (mode == BlendMode::Normal || mode == BlendMode::PassThrough) {
        normalSpan(dst, src, count, opacity, mask);
        return;
    }
    pick<ModeFn>(mode)(dst, src, count, opacity, mask);
}

void blendSpanKeepAlpha(quint32 *dst, const quint32 *src, int count, BlendMode mode, int opacity, const quint8 *mask)
{
    opacity = std::clamp(opacity, 0, 255);
    if (opacity == 0 || count <= 0) {
        return;
    }
    if (mode == BlendMode::Normal || mode == BlendMode::PassThrough) {
        if (opacity == 255 && !mask) {
            for (int i = 0; i < count; ++i) {
                if (dst[i] >> 24) {
                    dst[i] = src[i];
                }
            }
            return;
        }
        lerpSpan(dst, src, count, opacity, mask);
        return;
    }
    pick<KeepFn>(mode)(dst, src, count, opacity, mask);
}

void lerpSpan(quint32 *dst, const quint32 *src, int count, int opacity, const quint8 *mask)
{
    opacity = std::clamp(opacity, 0, 255);
    for (int i = 0; i < count; ++i) {
        quint32 k = static_cast<quint32>(opacity);
        if (mask) {
            k = mul255(k, mask[i]);
        }
        if (k == 0) {
            continue;
        }
        if (k == 255) {
            dst[i] = src[i];
            continue;
        }
        dst[i] = byteMul(src[i], k) + byteMul(dst[i], 255 - k);
    }
}

}
