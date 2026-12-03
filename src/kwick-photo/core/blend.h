#pragma once

#include <QByteArray>
#include <QList>
#include <QString>
#include <QtGlobal>

namespace kp {

enum class BlendMode : int {
    Normal,
    Darken,
    Multiply,
    ColorBurn,
    LinearBurn,
    Lighten,
    Screen,
    ColorDodge,
    Add,
    Overlay,
    SoftLight,
    HardLight,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Difference,
    Exclusion,
    Subtract,
    Divide,
    Hue,
    Saturation,
    Color,
    Luminosity,
    PassThrough,
};

QString blendModeName(BlendMode mode);
QList<BlendMode> layerBlendModes();
QByteArray blendModeKey(BlendMode mode);
BlendMode blendModeFromKey(const QByteArray &key, BlendMode fallback = BlendMode::Normal);
QString blendModeOra(BlendMode mode);
BlendMode blendModeFromOra(const QString &op, BlendMode fallback = BlendMode::Normal);
QByteArray blendModePsd(BlendMode mode);
BlendMode blendModeFromPsd(const QByteArray &key, BlendMode fallback = BlendMode::Normal);

void blendSpan(quint32 *dst, const quint32 *src, int count, BlendMode mode, int opacity, const quint8 *mask);
void blendSpanKeepAlpha(quint32 *dst, const quint32 *src, int count, BlendMode mode, int opacity, const quint8 *mask);
void lerpSpan(quint32 *dst, const quint32 *src, int count, int opacity, const quint8 *mask);

}
