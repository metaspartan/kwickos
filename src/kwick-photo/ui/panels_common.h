#pragma once

#include "core/adjust.h"
#include "core/layer.h"

#include <QImage>
#include <QPainter>
#include <QString>
#include <array>

namespace kp::panel {

struct Histogram {
    std::array<std::array<int, 256>, 4> bins{};
    int peak[4] = {1, 1, 1, 1};
    bool valid = false;
};

Histogram computeHistogram(const QImage &image);
void paintChecker(QPainter &p, const QRectF &rect, int cell = 4);
QString adjustmentIcon(AdjustKind kind);
QString layerIcon(const Layer &layer);
std::array<double, 256> curveTable(const QList<QPointF> &points);
QImage fastThumbnail(const QImage &image, const QSize &bound);

}
