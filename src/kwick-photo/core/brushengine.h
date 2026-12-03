#pragma once

#include <QImage>
#include <QList>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QSize>
#include <memory>
#include <vector>

namespace kp {

float brushFalloff(float distance, float radius, float hardness, bool aliased);

class Coverage {
public:
    static constexpr int Tile = 256;

    void reset(const QSize &size);
    void release();
    QRect stamp(const QPointF &center, qreal radius, qreal hardness, qreal flow, bool aliased);
    float at(int x, int y) const;
    const quint16 *tile(int tx, int ty) const;
    qint64 bytes() const;
    QSize size() const { return m_size; }

private:
    quint16 *tileFor(int tx, int ty);

    QSize m_size;
    int m_tilesX = 0;
    int m_tilesY = 0;
    std::vector<std::unique_ptr<quint16[]>> m_tiles;
};

enum class PaintMode {
    Paint,
    Erase,
    Source,
};

void compositeCoverage(const QImage &base, QImage &target, const Coverage &coverage, const QRect &rect, float opacity, PaintMode mode, quint32 color,
                       const QImage *source = nullptr, const QPoint &sourceOffset = QPoint());

struct DabPoint {
    QPointF pos;
    qreal pressure = 1.0;
};

class DabSpacer {
public:
    void begin(const QPointF &pos, qreal pressure);
    QList<DabPoint> moveTo(const QPointF &pos, qreal pressure, qreal step);
    QPointF last() const { return m_last; }
    qreal lastPressure() const { return m_lastPressure; }

private:
    QPointF m_last;
    qreal m_lastPressure = 1.0;
    qreal m_carry = 0.0;
};

QImage healPatch(const QImage &source, const QPoint &sourceOffset, const QImage &destination, const QRect &rect, int blurRadius);

}
