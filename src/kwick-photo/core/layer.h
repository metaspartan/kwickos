#pragma once

#include "adjust.h"
#include "blend.h"

#include <QFont>
#include <QImage>
#include <QPoint>
#include <QString>
#include <memory>
#include <vector>

namespace kp {

enum class LayerKind : int {
    Pixel,
    Group,
    Adjustment,
};

struct Layer;
using LayerPtr = std::shared_ptr<Layer>;

struct Layer {
    LayerKind kind = LayerKind::Pixel;
    QString name;
    QImage image;
    QImage mask;
    bool maskEnabled = true;
    float opacity = 1.0f;
    BlendMode mode = BlendMode::Normal;
    bool visible = true;
    bool locked = false;
    bool alphaLocked = false;
    bool expanded = true;
    Adjustment adjustment;
    std::vector<LayerPtr> children;
    quint64 uid = 0;

    QImage preview;
    QPoint previewOffset;
    bool editingMask = false;

    static LayerPtr pixel(const QSize &size, const QString &name);
    static LayerPtr group(const QString &name);
    static LayerPtr adjustmentLayer(const Adjustment &adjustment, const QString &name);
    static quint64 nextUid();

    LayerPtr clone() const;
    bool isGroup() const { return kind == LayerKind::Group; }
    bool isPixel() const { return kind == LayerKind::Pixel; }
    bool isAdjustment() const { return kind == LayerKind::Adjustment; }
    bool hasMask() const { return !mask.isNull(); }
    qint64 byteCost() const;
};

}
