#pragma once

#include <QImage>
#include <QList>
#include <QPainterPath>
#include <QPoint>

namespace kp {

QImage magicWand(const QImage &source, const QPoint &seed, int tolerance, bool contiguous, bool antialias);

QImage quickSelect(const QImage &source, const QList<QPoint> &stroke, int radius, int tolerance, const QImage &existing);

QImage pathToMask(const QSize &size, const QPainterPath &path, bool antialias);

QImage growMask(const QImage &mask, int pixels);

QImage invertMask(const QImage &mask);

QRect maskBounds(const QImage &mask);

QPainterPath maskOutline(const QImage &mask);

QImage colorRange(const QImage &source, QRgb color, int tolerance);

}
