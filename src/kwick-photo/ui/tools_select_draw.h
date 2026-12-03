#pragma once

#include "theme.h"

#include <QApplication>
#include <QFontMetricsF>
#include <QPainter>
#include <QPainterPath>
#include <QSettings>
#include <QString>
#include <QVariant>
#include <algorithm>

namespace kp::overlay {

inline QString key(const QString &id, const QString &name)
{
    return QStringLiteral("tools/%1/%2").arg(id, name);
}

inline QVariant load(const QString &id, const QString &name, const QVariant &fallback)
{
    QSettings s(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
    return s.value(key(id, name), fallback);
}

inline void save(const QString &id, const QString &name, const QVariant &value)
{
    QSettings s(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
    s.setValue(key(id, name), value);
}

inline void ants(QPainter &p, const QPainterPath &viewPath)
{
    p.save();
    p.setRenderHint(QPainter::Antialiasing);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor(255, 255, 255, 235), 1.0));
    p.drawPath(viewPath);
    QPen black(QColor(0, 0, 0, 220), 1.0);
    black.setDashPattern({4.0, 4.0});
    p.setPen(black);
    p.drawPath(viewPath);
    p.restore();
}

inline void outline(QPainter &p, const QPainterPath &viewPath, const QColor &accent)
{
    p.save();
    p.setRenderHint(QPainter::Antialiasing);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor(0, 0, 0, 110), 3.0));
    p.drawPath(viewPath);
    p.setPen(QPen(accent, 1.25));
    p.drawPath(viewPath);
    p.restore();
}

inline int handleSize()
{
    return Theme::instance()->touch() ? 16 : 9;
}

inline int hitSize()
{
    return Theme::instance()->touch() ? 26 : 10;
}

inline void handle(QPainter &p, const QPointF &c, bool round = false)
{
    const qreal s = handleSize();
    const QRectF r(c.x() - s / 2.0, c.y() - s / 2.0, s, s);
    p.save();
    p.setRenderHint(QPainter::Antialiasing);
    p.setPen(QPen(QColor(0, 0, 0, 150), 1.0));
    p.setBrush(Qt::white);
    if (round) {
        p.drawEllipse(r);
    } else {
        p.drawRoundedRect(r, 2.0, 2.0);
    }
    p.restore();
}

inline void bubble(QPainter &p, const QPointF &anchor, const QString &text, const QRectF &bounds)
{
    p.save();
    p.setRenderHint(QPainter::Antialiasing);
    QFont f = QApplication::font();
    if (f.pointSizeF() > 0) {
        f.setPointSizeF(std::max(8.0, f.pointSizeF() * 0.92));
    }
    f.setWeight(QFont::DemiBold);
    p.setFont(f);
    const QFontMetricsF fm(f);
    const qreal w = fm.horizontalAdvance(text) + 16.0;
    const qreal h = fm.height() + 8.0;
    QPointF tl = anchor + QPointF(16, 16);
    if (tl.x() + w > bounds.right() - 4) {
        tl.setX(anchor.x() - w - 12);
    }
    if (tl.y() + h > bounds.bottom() - 4) {
        tl.setY(anchor.y() - h - 12);
    }
    const QRectF r(tl, QSizeF(w, h));
    p.setPen(Qt::NoPen);
    p.setBrush(QColor(20, 20, 22, 215));
    p.drawRoundedRect(r, h / 2.0, h / 2.0);
    p.setPen(Qt::white);
    p.drawText(r, Qt::AlignCenter, text);
    p.restore();
}

}
