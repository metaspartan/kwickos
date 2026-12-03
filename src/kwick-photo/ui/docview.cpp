#include "docview.h"

#include "canvasview.h"
#include "core/document.h"
#include "theme.h"

#include <QGridLayout>
#include <QMouseEvent>
#include <QPainter>
#include <cmath>

namespace kp {

Ruler::Ruler(Qt::Orientation orientation, CanvasView *canvas, QWidget *parent)
    : QWidget(parent)
    , m_orientation(orientation)
    , m_canvas(canvas)
{
    setAttribute(Qt::WA_OpaquePaintEvent);
    const int s = sizeHint().height();
    if (orientation == Qt::Horizontal) {
        setFixedHeight(s);
        setCursor(Qt::SplitVCursor);
        setToolTip(tr("Drag to create a horizontal guide"));
    } else {
        setFixedWidth(s);
        setCursor(Qt::SplitHCursor);
        setToolTip(tr("Drag to create a vertical guide"));
    }
    connect(canvas, &CanvasView::viewChanged, this, qOverload<>(&QWidget::update));
    connect(canvas, &CanvasView::cursorMoved, this, &Ruler::setCursorPos);
}

QSize Ruler::sizeHint() const
{
    const int s = Theme::instance()->touch() ? 24 : 18;
    return QSize(s, s);
}

void Ruler::setCursorPos(const QPointF &docPos, bool inside)
{
    m_cursor = docPos;
    m_inside = inside || !docPos.isNull();
    update();
}

void Ruler::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    Theme *t = Theme::instance();
    p.fillRect(rect(), t->panel());
    p.setPen(t->separator());
    if (m_orientation == Qt::Horizontal) {
        p.drawLine(0, height() - 1, width(), height() - 1);
    } else {
        p.drawLine(width() - 1, 0, width() - 1, height());
    }
    if (!m_canvas || !m_canvas->document() || !qFuzzyIsNull(std::fmod(m_canvas->rotation(), 360.0))) {
        return;
    }
    const QPoint off = m_canvas->mapTo(parentWidget(), QPoint(0, 0)) - mapTo(parentWidget(), QPoint(0, 0));
    const QTransform tr = m_canvas->docToView();
    const qreal zoom = m_canvas->zoom();
    const qreal minPx = 60.0;
    const qreal steps[] = {1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000, 10000, 20000, 50000};
    qreal major = steps[std::size(steps) - 1];
    for (qreal s : steps) {
        if (s * zoom >= minPx) {
            major = s;
            break;
        }
    }
    const int minor = major >= 10 ? 10 : (major >= 5 ? 5 : 1);
    const qreal minorStep = major / minor;
    QFont f = font();
    f.setPointSizeF(std::max(6.5, f.pointSizeF() * 0.72));
    p.setFont(f);
    QColor tick = t->secondaryText();
    const int len = m_orientation == Qt::Horizontal ? width() : height();
    const int thick = m_orientation == Qt::Horizontal ? height() : width();
    const qreal origin = m_orientation == Qt::Horizontal ? tr.dx() + off.x() : tr.dy() + off.y();
    const qreal startDoc = -origin / zoom;
    const qreal endDoc = (len - origin) / zoom;
    const qreal first = std::floor(startDoc / minorStep) * minorStep;
    for (qreal v = first; v <= endDoc; v += minorStep) {
        const qreal pos = origin + v * zoom;
        const bool isMajor = std::fabs(std::remainder(v, major)) < minorStep * 0.5;
        const bool isHalf = !isMajor && minor >= 10 && std::fabs(std::remainder(v, major / 2.0)) < minorStep * 0.5;
        const int tl = isMajor ? thick - 2 : (isHalf ? thick / 2 : thick / 4);
        p.setPen(tick);
        if (m_orientation == Qt::Horizontal) {
            p.drawLine(QPointF(std::round(pos) + 0.5, thick - tl), QPointF(std::round(pos) + 0.5, thick));
            if (isMajor) {
                p.drawText(QPointF(std::round(pos) + 3, f.pointSizeF() + 3), QString::number(qint64(std::lround(v))));
            }
        } else {
            p.drawLine(QPointF(thick - tl, std::round(pos) + 0.5), QPointF(thick, std::round(pos) + 0.5));
            if (isMajor) {
                p.save();
                p.translate(f.pointSizeF() + 2, std::round(pos) + 3);
                p.rotate(90);
                p.drawText(QPointF(0, 0), QString::number(qint64(std::lround(v))));
                p.restore();
            }
        }
    }
    if (m_inside) {
        p.setPen(QPen(t->accent(), 1.0));
        const qreal pos = origin + (m_orientation == Qt::Horizontal ? m_cursor.x() : m_cursor.y()) * zoom;
        if (m_orientation == Qt::Horizontal) {
            p.drawLine(QPointF(pos, 0), QPointF(pos, thick));
        } else {
            p.drawLine(QPointF(0, pos), QPointF(thick, pos));
        }
    }
}

void Ruler::mousePressEvent(QMouseEvent *event)
{
    if (event->button() == Qt::LeftButton && m_canvas) {
        m_canvas->beginGuideDrag(m_orientation == Qt::Horizontal ? Qt::Horizontal : Qt::Vertical, event->globalPosition().toPoint());
    }
}

DocView::DocView(Editor *editor, Document *document, QWidget *parent)
    : QWidget(parent)
    , m_doc(document)
{
    document->setParent(this);
    m_canvas = new CanvasView(editor, document, this);
    m_hRuler = new Ruler(Qt::Horizontal, m_canvas, this);
    m_vRuler = new Ruler(Qt::Vertical, m_canvas, this);
    m_corner = new QWidget(this);
    m_corner->setFixedSize(m_vRuler->sizeHint().width(), m_hRuler->sizeHint().height());
    m_corner->setAutoFillBackground(true);
    auto *grid = new QGridLayout(this);
    grid->setContentsMargins(0, 0, 0, 0);
    grid->setSpacing(0);
    grid->addWidget(m_corner, 0, 0);
    grid->addWidget(m_hRuler, 0, 1);
    grid->addWidget(m_vRuler, 1, 0);
    grid->addWidget(m_canvas, 1, 1);
    setRulersVisible(false);
}

DocView::~DocView() = default;

void DocView::setRulersVisible(bool on)
{
    m_hRuler->setVisible(on);
    m_vRuler->setVisible(on);
    m_corner->setVisible(on);
}

bool DocView::rulersVisible() const
{
    return m_hRuler->isVisible();
}

}
