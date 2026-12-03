#pragma once

#include <QList>
#include <QPointF>
#include <QString>
#include <QVariantMap>
#include <QtGlobal>
#include <array>

namespace kp {

enum class AdjustKind : int {
    None,
    Levels,
    Curves,
    HueSaturation,
    BrightnessContrast,
    ColorBalance,
    BlackWhite,
    Invert,
    Exposure,
    Vibrance,
    Posterize,
    Threshold,
};

struct Adjustment {
    AdjustKind kind = AdjustKind::None;

    int inBlack = 0;
    int inWhite = 255;
    double gamma = 1.0;
    int outBlack = 0;
    int outWhite = 255;

    std::array<QList<QPointF>, 4> curves;

    double hue = 0.0;
    double saturation = 0.0;
    double lightness = 0.0;
    bool colorize = false;

    double brightness = 0.0;
    double contrast = 0.0;

    std::array<std::array<double, 3>, 3> balance{};
    bool preserveLuminosity = true;

    std::array<double, 6> mix{40.0, 60.0, 40.0, 60.0, 20.0, 80.0};

    double exposure = 0.0;
    double offset = 0.0;
    double exposureGamma = 1.0;

    double vibrance = 0.0;
    double vibranceSaturation = 0.0;

    int levels = 4;
    int threshold = 128;

    QVariantMap toMap() const;
    static Adjustment fromMap(const QVariantMap &map);
    static Adjustment defaults(AdjustKind kind);
    bool operator==(const Adjustment &other) const;
};

QString adjustmentName(AdjustKind kind);
QByteArray adjustmentKey(AdjustKind kind);
AdjustKind adjustmentFromKey(const QByteArray &key);
QList<AdjustKind> adjustmentKinds();

class PreparedAdjustment {
public:
    explicit PreparedAdjustment(const Adjustment &adjustment);
    void apply(quint32 *pixels, int count) const;
    void apply(const quint32 *src, quint32 *dst, int count) const;
    bool isIdentity() const { return m_identity; }

private:
    Adjustment m_adj;
    bool m_identity = false;
    bool m_lutOnly = false;
    std::array<std::array<quint8, 256>, 3> m_lut{};
};

}
