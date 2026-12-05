#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "canvasview.h"
#include "core/document.h"
#include "editor.h"
#include "panels.h"
#include "theme.h"
#include "widgets.h"

#include <QHBoxLayout>
#include <QLabel>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QSlider>
#include <QTimer>
#include <QVBoxLayout>
#include <cmath>

namespace kp {

namespace {

constexpr double kMinZoomPct = 1.0;
constexpr double kMaxZoomPct = 6400.0;

class NavigatorView : public QWidget {
public:
    explicit NavigatorView(QWidget *parent)
        : QWidget(parent)
    {
        setMinimumHeight(Theme::instance()->touch() ? 150 : 120);
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
        setCursor(Qt::OpenHandCursor);
        m_timer.setSingleShot(true);
        m_timer.setInterval(200);
        connect(&m_timer, &QTimer::timeout, this, [this] {
            regenerate();
            update();
        });
    }

    void setCanvas(CanvasView *canvas)
    {
        m_canvas = canvas;
        m_thumb = QImage();
        regenerate();
        update();
    }

    void scheduleThumbnail()
    {
        if (!isVisible()) {
            return;
        }
        m_timer.start();
    }

protected:
    QRectF imageRect() const
    {
        if (!m_canvas || !m_canvas->document()) {
            return QRectF();
        }
        const QSizeF s = m_canvas->document()->size();
        const QRectF area = QRectF(rect()).adjusted(6, 6, -6, -6);
        const qreal k = std::min(area.width() / s.width(), area.height() / s.height());
        const QSizeF sz = s * k;
        return QRectF(area.center().x() - sz.width() / 2.0, area.center().y() - sz.height() / 2.0, sz.width(), sz.height());
    }

    void regenerate()
    {
        if (!m_canvas || !isVisible()) {
            return;
        }
        const QRectF r = imageRect();
        if (r.isEmpty()) {
            return;
        }
        const qreal dpr = devicePixelRatioF();
        m_thumb = m_canvas->renderThumbnail((r.size() * dpr).toSize());
        m_thumb.setDevicePixelRatio(dpr);
    }

    void showEvent(QShowEvent *e) override
    {
        QWidget::showEvent(e);
        scheduleThumbnail();
    }

    void resizeEvent(QResizeEvent *e) override
    {
        QWidget::resizeEvent(e);
        scheduleThumbnail();
    }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        Theme *t = Theme::instance();
        const QRectF r = imageRect();
        if (r.isEmpty() || !m_canvas) {
            p.setPen(t->secondaryText());
            p.drawText(rect(), Qt::AlignCenter, tr("No image"));
            return;
        }
        p.save();
        p.setClipRect(r);
        const int cell = 5;
        p.fillRect(r, t->dark() ? QColor(0x3a, 0x3a, 0x3c) : Qt::white);
        const QColor alt = t->dark() ? QColor(0x2c, 0x2c, 0x2e) : QColor(0xe4, 0xe4, 0xe7);
        for (int y = 0; y < int(r.height()) + cell; y += cell) {
            for (int x = (y / cell) % 2 * cell; x < int(r.width()) + cell; x += 2 * cell) {
                p.fillRect(QRectF(r.left() + x, r.top() + y, cell, cell), alt);
            }
        }
        if (!m_thumb.isNull()) {
            p.setRenderHint(QPainter::SmoothPixmapTransform);
            p.drawImage(r, m_thumb);
        }
        p.restore();
        const QSizeF s = m_canvas->document()->size();
        const qreal k = r.width() / s.width();
        QTransform toThumb;
        toThumb.translate(r.left(), r.top());
        toThumb.scale(k, k);
        const QTransform v2d = m_canvas->viewToDoc();
        const QRectF vr = QRectF(m_canvas->rect());
        QPolygonF poly;
        poly << v2d.map(vr.topLeft()) << v2d.map(vr.topRight()) << v2d.map(vr.bottomRight()) << v2d.map(vr.bottomLeft());
        poly = toThumb.map(poly);
        QPainterPath outside;
        outside.addRect(r);
        QPainterPath inside;
        inside.addPolygon(poly);
        inside.closeSubpath();
        p.setPen(Qt::NoPen);
        p.setBrush(QColor(0, 0, 0, t->dark() ? 110 : 70));
        p.drawPath(outside.subtracted(inside));
        p.setClipRect(QRectF(rect()).adjusted(1, 1, -1, -1));
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(t->accent(), 2.0));
        p.drawPolygon(poly);
        p.setPen(QPen(t->separator(), 1.0));
        p.drawRect(r.adjusted(-0.5, -0.5, 0.5, 0.5));
    }

    void panTo(const QPointF &pos)
    {
        const QRectF r = imageRect();
        if (r.isEmpty() || !m_canvas) {
            return;
        }
        const QSizeF s = m_canvas->document()->size();
        const qreal k = r.width() / s.width();
        m_canvas->centerOn(QPointF((pos.x() - r.left()) / k, (pos.y() - r.top()) / k));
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        setCursor(Qt::ClosedHandCursor);
        panTo(e->position());
    }

    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (e->buttons() & Qt::LeftButton) {
            panTo(e->position());
        }
    }

    void mouseReleaseEvent(QMouseEvent *) override { setCursor(Qt::OpenHandCursor); }

private:
    QPointer<CanvasView> m_canvas;
    QImage m_thumb;
    QTimer m_timer;
};

int sliderFor(double zoom)
{
    const double pct = std::clamp(zoom * 100.0, kMinZoomPct, kMaxZoomPct);
    return int(std::lround(1000.0 * std::log(pct / kMinZoomPct) / std::log(kMaxZoomPct / kMinZoomPct)));
}

double zoomFor(int slider)
{
    return kMinZoomPct * std::pow(kMaxZoomPct / kMinZoomPct, slider / 1000.0) / 100.0;
}

class NavigatorPanel : public QWidget {
public:
    NavigatorPanel(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        auto *l = new QVBoxLayout(this);
        l->setContentsMargins(8, 6, 8, 8);
        l->setSpacing(6);
        m_view = new NavigatorView(this);
        l->addWidget(m_view, 1);
        auto *row = new QHBoxLayout;
        row->setSpacing(4);
        auto *out = new IconButton(QStringLiteral("zoom-out"), tr("Zoom out"), this);
        auto *in = new IconButton(QStringLiteral("zoom-in"), tr("Zoom in"), this);
        m_slider = new QSlider(Qt::Horizontal, this);
        m_slider->setRange(0, 1000);
        m_label = new QLabel(this);
        m_label->setObjectName(QStringLiteral("Caption"));
        m_label->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
        m_label->setMinimumWidth(m_label->fontMetrics().horizontalAdvance(QStringLiteral("6400%")) + 6);
        row->addWidget(out);
        row->addWidget(m_slider, 1);
        row->addWidget(in);
        row->addWidget(m_label);
        l->addLayout(row);
        connect(out, &QToolButton::clicked, this, [this] {
            if (m_canvas) {
                m_canvas->zoomOut();
            }
        });
        connect(in, &QToolButton::clicked, this, [this] {
            if (m_canvas) {
                m_canvas->zoomIn();
            }
        });
        connect(m_slider, &QSlider::valueChanged, this, [this](int v) {
            if (m_canvas && !m_syncing) {
                m_canvas->setZoom(zoomFor(v));
            }
        });
        connect(editor, &Editor::documentChanged, this, [this] { setCanvas(m_editor->canvas()); });
        setCanvas(editor->canvas());
    }

private:
    void setCanvas(CanvasView *canvas)
    {
        if (m_canvas) {
            disconnect(m_canvas, nullptr, this, nullptr);
            if (m_canvas->document()) {
                disconnect(m_canvas->document(), nullptr, this, nullptr);
            }
        }
        m_canvas = canvas;
        m_view->setCanvas(canvas);
        setEnabled(canvas != nullptr);
        if (canvas) {
            connect(canvas, &CanvasView::viewChanged, this, [this] {
                m_view->update();
                sync();
            });
            if (Document *doc = canvas->document()) {
                connect(doc, &Document::pixelsChanged, this, [this] { m_view->scheduleThumbnail(); });
                connect(doc, &Document::sizeChanged, this, [this] { m_view->scheduleThumbnail(); });
            }
        }
        sync();
    }

    void sync()
    {
        m_syncing = true;
        if (m_canvas) {
            m_slider->setValue(sliderFor(m_canvas->zoom()));
            const double pct = m_canvas->zoom() * 100.0;
            m_label->setText(pct < 10.0 ? QStringLiteral("%1%").arg(pct, 0, 'f', 1) : QStringLiteral("%1%").arg(std::lround(pct)));
        } else {
            m_label->setText(QString());
        }
        m_syncing = false;
    }

    Editor *m_editor;
    QPointer<CanvasView> m_canvas;
    NavigatorView *m_view;
    QSlider *m_slider;
    QLabel *m_label;
    bool m_syncing = false;
};

}

QWidget *createNavigatorPanel(Editor *editor, QWidget *parent)
{
    return new NavigatorPanel(editor, parent);
}

}
