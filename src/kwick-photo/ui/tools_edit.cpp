#include "canvasview.h"
#include "core/blend.h"
#include "core/document.h"
#include "core/resample.h"
#include "core/selectionops.h"
#include "editor.h"
#include "ops.h"
#include "theme.h"
#include "tools.h"
#include "tools_select_draw.h"
#include "widgets.h"

#include <QAbstractTextDocumentLayout>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QFontComboBox>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QPlainTextEdit>
#include <QPointer>
#include <QScrollBar>
#include <QSpinBox>
#include <QTextDocument>
#include <QTextOption>
#include <cmath>

namespace kp {

namespace {

QRect alphaBounds(const QImage &image)
{
    int minX = image.width();
    int minY = image.height();
    int maxX = -1;
    int maxY = -1;
    for (int y = 0; y < image.height(); ++y) {
        const quint32 *row = reinterpret_cast<const quint32 *>(image.constScanLine(y));
        int first = -1;
        for (int x = 0; x < image.width(); ++x) {
            if (row[x] >> 24) {
                first = x;
                break;
            }
        }
        if (first < 0) {
            continue;
        }
        int last = first;
        for (int x = image.width() - 1; x > first; --x) {
            if (row[x] >> 24) {
                last = x;
                break;
            }
        }
        minY = std::min(minY, y);
        maxY = y;
        minX = std::min(minX, first);
        maxX = std::max(maxX, last);
    }
    if (maxX < 0) {
        return QRect();
    }
    return QRect(QPoint(minX, minY), QPoint(maxX, maxY));
}

QPolygonF quadOf(const QRectF &r)
{
    return QPolygonF({r.topLeft(), r.topRight(), r.bottomRight(), r.bottomLeft()});
}

QPointF centroid(const QPolygonF &q)
{
    QPointF c;
    for (const QPointF &p : q) {
        c += p;
    }
    return q.isEmpty() ? c : c / q.size();
}

IconButton *actionButton(const QString &icon, const QString &tip, QWidget *parent)
{
    return new IconButton(icon, tip, parent);
}

class CropTool : public Tool {
public:
    explicit CropTool(Editor *editor)
        : Tool(editor, QStringLiteral("crop"), tr("Crop"), QStringLiteral("crop"), QKeySequence(Qt::Key_C), QStringLiteral("crop"))
    {
        m_aspect = overlay::load(id(), QStringLiteral("aspect"), 0).toInt();
        m_swap = overlay::load(id(), QStringLiteral("swap"), false).toBool();
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        l->addWidget(caption(tr("Aspect"), w));
        auto *combo = comboBox({tr("Free"), tr("Original"), QStringLiteral("1 : 1"), QStringLiteral("4 : 5"), QStringLiteral("5 : 4"), QStringLiteral("3 : 2"), QStringLiteral("2 : 3"),
                                QStringLiteral("4 : 3"), QStringLiteral("16 : 9"), QStringLiteral("9 : 16"), QStringLiteral("2 : 1")},
                               w);
        combo->setCurrentIndex(m_aspect);
        l->addWidget(combo);
        auto *swap = actionButton(QStringLiteral("swap"), tr("Swap Orientation"), w);
        l->addWidget(swap);
        l->addWidget(separatorLine(w));
        m_sizeLabel = caption(QString(), w);
        l->addWidget(m_sizeLabel);
        l->addStretch(1);
        auto *cancelBtn = actionButton(QStringLiteral("close"), tr("Reset Crop (Esc)"), w);
        auto *applyBtn = actionButton(QStringLiteral("check"), tr("Apply Crop (Return)"), w);
        l->addWidget(cancelBtn);
        l->addWidget(applyBtn);
        connect(combo, &QComboBox::currentIndexChanged, this, [this](int i) {
            m_aspect = i;
            overlay::save(id(), QStringLiteral("aspect"), i);
            fitAspect();
        });
        connect(swap, &QToolButton::clicked, this, [this] {
            m_swap = !m_swap;
            overlay::save(id(), QStringLiteral("swap"), m_swap);
            fitAspect();
        });
        connect(cancelBtn, &QToolButton::clicked, this, [this] { cancel(); });
        connect(applyBtn, &QToolButton::clicked, this, [this] { commit(); });
        updateLabel();
        return w;
    }

    void activate() override { reset(); }
    void documentChanged() override { reset(); }

    bool hasPendingEdit() const override
    {
        Document *d = doc();
        return d && pixelRect() != d->bounds();
    }

    void commit() override
    {
        Document *d = doc();
        if (!d) {
            return;
        }
        const QRect r = pixelRect();
        if (!r.isEmpty() && r != d->bounds()) {
            ops::cropTo(d, r);
        }
        reset();
    }

    void cancel() override { reset(); }

    void press(const ToolEvent &e) override
    {
        Document *d = doc();
        if (!d || e.button != Qt::LeftButton) {
            return;
        }
        sync();
        m_press = e.pos;
        m_start = m_rect;
        m_handle = hit(e.viewPos);
        if (m_handle < 0) {
            m_handle = 9;
            m_start = QRectF(e.pos, QSizeF(0, 0));
        }
        m_dragging = true;
    }

    void move(const ToolEvent &e) override
    {
        if (!m_dragging) {
            return;
        }
        Document *d = doc();
        const QPointF pos = canvas() ? canvas()->snap(e.pos) : e.pos;
        const QRectF bounds = QRectF(d->bounds());
        const qreal ratio = aspect();
        if (m_handle == 8) {
            QPointF delta = e.pos - m_press;
            QRectF r = m_start.translated(delta);
            if (r.left() < 0) {
                r.moveLeft(0);
            }
            if (r.top() < 0) {
                r.moveTop(0);
            }
            if (r.right() > bounds.right()) {
                r.moveRight(bounds.right());
            }
            if (r.bottom() > bounds.bottom()) {
                r.moveBottom(bounds.bottom());
            }
            m_rect = r;
        } else if (m_handle == 9) {
            QPointF a = m_press;
            QPointF b = QPointF(std::clamp(pos.x(), 0.0, bounds.right()), std::clamp(pos.y(), 0.0, bounds.bottom()));
            qreal dx = b.x() - a.x();
            qreal dy = b.y() - a.y();
            if (ratio > 0) {
                if (std::fabs(dx) / ratio > std::fabs(dy)) {
                    dy = std::copysign(std::fabs(dx) / ratio, dy == 0 ? 1.0 : dy);
                } else {
                    dx = std::copysign(std::fabs(dy) * ratio, dx == 0 ? 1.0 : dx);
                }
            } else if (e.modifiers & Qt::ShiftModifier) {
                const qreal m = std::max(std::fabs(dx), std::fabs(dy));
                dx = std::copysign(m, dx == 0 ? 1.0 : dx);
                dy = std::copysign(m, dy == 0 ? 1.0 : dy);
            }
            m_rect = QRectF(a, a + QPointF(dx, dy)).normalized().intersected(bounds);
        } else {
            resize(pos, ratio > 0 ? ratio : ((e.modifiers & Qt::ShiftModifier) ? m_start.width() / std::max(1.0, m_start.height()) : 0.0));
            m_rect = m_rect.intersected(bounds);
        }
        updateLabel();
        refresh();
    }

    void release(const ToolEvent &e) override
    {
        Q_UNUSED(e);
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        if (m_rect.width() < 1 || m_rect.height() < 1) {
            reset();
        }
        updateLabel();
        refresh();
    }

    void doubleClick(const ToolEvent &e) override
    {
        if (m_rect.contains(e.pos)) {
            commit();
        }
    }

    void hover(const ToolEvent &e) override
    {
        const int h = hit(e.viewPos);
        static const Qt::CursorShape shapes[] = {Qt::SizeFDiagCursor, Qt::SizeVerCursor, Qt::SizeBDiagCursor, Qt::SizeHorCursor,
                                                 Qt::SizeFDiagCursor, Qt::SizeVerCursor, Qt::SizeBDiagCursor, Qt::SizeHorCursor};
        if (canvas()) {
            if (h >= 0 && h < 8) {
                canvas()->setCursor(shapes[h]);
            } else if (h == 8) {
                canvas()->setCursor(Qt::SizeAllCursor);
            } else {
                canvas()->setCursor(Qt::CrossCursor);
            }
        }
    }

    bool key(QKeyEvent *event) override
    {
        if (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter) {
            commit();
            return true;
        }
        if (event->key() == Qt::Key_Escape) {
            cancel();
            return true;
        }
        return false;
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        Document *d = doc();
        if (!d || !canvas()) {
            return;
        }
        sync();
        const QPolygonF quad = t.map(quadOf(m_rect));
        QPainterPath outside;
        outside.addPolygon(t.map(QRectF(QPointF(0, 0), QSizeF(d->size())).united(QRectF(m_rect))));
        outside.closeSubpath();
        QPainterPath inside;
        inside.addPolygon(quad);
        inside.closeSubpath();
        p.save();
        p.setRenderHint(QPainter::Antialiasing);
        p.fillPath(outside.subtracted(inside), QColor(0, 0, 0, 153));
        if (m_dragging) {
            QPen thirds(QColor(255, 255, 255, 140), 1.0);
            p.setPen(thirds);
            for (int i = 1; i < 3; ++i) {
                const qreal f = i / 3.0;
                p.drawLine(t.map(QLineF(m_rect.left() + m_rect.width() * f, m_rect.top(), m_rect.left() + m_rect.width() * f, m_rect.bottom())));
                p.drawLine(t.map(QLineF(m_rect.left(), m_rect.top() + m_rect.height() * f, m_rect.right(), m_rect.top() + m_rect.height() * f)));
            }
        }
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(QColor(0, 0, 0, 120), 3.0));
        p.drawPolygon(quad);
        p.setPen(QPen(QColor(255, 255, 255, 240), 1.2));
        p.drawPolygon(quad);
        p.restore();
        const QList<QPointF> hs = handles();
        for (const QPointF &h : hs) {
            overlay::handle(p, t.map(h));
        }
        if (m_dragging) {
            const QRect r = pixelRect();
            overlay::bubble(p, t.map(m_rect.bottomRight()), QStringLiteral("%1 × %2").arg(r.width()).arg(r.height()), QRectF(canvas()->rect()));
        }
    }

private:
    void sync()
    {
        Document *d = doc();
        if (d && d->size() != m_size) {
            reset();
        }
    }

    void reset()
    {
        Document *d = doc();
        m_dragging = false;
        if (d) {
            m_size = d->size();
            m_rect = QRectF(d->bounds());
            if (aspect() > 0) {
                fitAspect();
            }
        } else {
            m_size = QSize();
            m_rect = QRectF();
        }
        updateLabel();
        refresh();
    }

    qreal aspect() const
    {
        static const qreal ratios[] = {0.0, -1.0, 1.0, 4.0 / 5.0, 5.0 / 4.0, 3.0 / 2.0, 2.0 / 3.0, 4.0 / 3.0, 16.0 / 9.0, 9.0 / 16.0, 2.0};
        qreal r = ratios[std::clamp(m_aspect, 0, 10)];
        if (r < 0) {
            Document *d = doc();
            r = d && d->size().height() > 0 ? double(d->size().width()) / d->size().height() : 0.0;
        }
        if (r > 0 && m_swap) {
            r = 1.0 / r;
        }
        return r;
    }

    void fitAspect()
    {
        Document *d = doc();
        const qreal r = aspect();
        if (!d || r <= 0) {
            refresh();
            return;
        }
        const QRectF b = QRectF(d->bounds());
        const QPointF c = m_rect.isEmpty() ? b.center() : m_rect.center();
        qreal w = m_rect.isEmpty() ? b.width() : m_rect.width();
        qreal h = w / r;
        if (h > b.height()) {
            h = b.height();
            w = h * r;
        }
        if (w > b.width()) {
            w = b.width();
            h = w / r;
        }
        QRectF n(c.x() - w / 2, c.y() - h / 2, w, h);
        if (n.left() < 0) {
            n.moveLeft(0);
        }
        if (n.top() < 0) {
            n.moveTop(0);
        }
        if (n.right() > b.right()) {
            n.moveRight(b.right());
        }
        if (n.bottom() > b.bottom()) {
            n.moveBottom(b.bottom());
        }
        m_rect = n;
        updateLabel();
        refresh();
    }

    QRect pixelRect() const
    {
        Document *d = doc();
        if (!d) {
            return QRect();
        }
        const QRect r(QPoint(int(std::lround(m_rect.left())), int(std::lround(m_rect.top()))), QPoint(int(std::lround(m_rect.right())) - 1, int(std::lround(m_rect.bottom())) - 1));
        return r.intersected(d->bounds());
    }

    QList<QPointF> handles() const
    {
        const QRectF r = m_rect;
        return {r.topLeft(), QPointF(r.center().x(), r.top()), r.topRight(), QPointF(r.right(), r.center().y()),
                r.bottomRight(), QPointF(r.center().x(), r.bottom()), r.bottomLeft(), QPointF(r.left(), r.center().y())};
    }

    int hit(const QPointF &view) const
    {
        if (!canvas()) {
            return -1;
        }
        const QTransform t = canvas()->docToView();
        const QList<QPointF> hs = handles();
        for (int i = 0; i < hs.size(); ++i) {
            if (QLineF(t.map(hs.at(i)), view).length() <= overlay::hitSize()) {
                return i;
            }
        }
        if (t.map(quadOf(m_rect)).containsPoint(view, Qt::OddEvenFill)) {
            return 8;
        }
        return -1;
    }

    void resize(const QPointF &pos, qreal ratio)
    {
        const QRectF s = m_start;
        qreal l = s.left();
        qreal t = s.top();
        qreal r = s.right();
        qreal b = s.bottom();
        const bool moveL = m_handle == 0 || m_handle == 6 || m_handle == 7;
        const bool moveR = m_handle == 2 || m_handle == 3 || m_handle == 4;
        const bool moveT = m_handle == 0 || m_handle == 1 || m_handle == 2;
        const bool moveB = m_handle == 4 || m_handle == 5 || m_handle == 6;
        if (moveL) {
            l = std::min(pos.x(), r - 1);
        }
        if (moveR) {
            r = std::max(pos.x(), l + 1);
        }
        if (moveT) {
            t = std::min(pos.y(), b - 1);
        }
        if (moveB) {
            b = std::max(pos.y(), t + 1);
        }
        if (ratio > 0) {
            const bool corner = (moveL || moveR) && (moveT || moveB);
            if (corner) {
                const qreal w = r - l;
                const qreal h = w / ratio;
                if (moveT) {
                    t = b - h;
                } else {
                    b = t + h;
                }
            } else if (moveL || moveR) {
                const qreal h = (r - l) / ratio;
                const qreal cy = s.center().y();
                t = cy - h / 2;
                b = cy + h / 2;
            } else {
                const qreal w = (b - t) * ratio;
                const qreal cx = s.center().x();
                l = cx - w / 2;
                r = cx + w / 2;
            }
        }
        m_rect = QRectF(QPointF(l, t), QPointF(r, b)).normalized();
    }

    void updateLabel()
    {
        if (m_sizeLabel) {
            const QRect r = pixelRect();
            m_sizeLabel->setText(r.isEmpty() ? QString() : QStringLiteral("%1 × %2 px").arg(r.width()).arg(r.height()));
        }
    }

    QRectF m_rect;
    QRectF m_start;
    QPointF m_press;
    QSize m_size;
    int m_handle = -1;
    bool m_dragging = false;
    int m_aspect = 0;
    bool m_swap = false;
    QPointer<QLabel> m_sizeLabel;
};

class TransformTool : public Tool {
public:
    explicit TransformTool(Editor *editor)
        : Tool(editor, QStringLiteral("transform"), tr("Transform"), QStringLiteral("transform"), QKeySequence(QStringLiteral("Ctrl+T")), QStringLiteral("transform"))
    {
        m_interp = overlay::load(id(), QStringLiteral("interpolation"), 1).toInt();
    }

    QCursor cursor() const override { return Qt::ArrowCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        m_modeSeg = new Segmented({tr("Free"), tr("Skew"), tr("Distort")}, {}, w);
        m_modeSeg->setToolTips({tr("Drag handles to scale, outside to rotate. Ctrl+corner distorts, Ctrl+edge skews"), tr("Edges slide to skew"),
                                tr("Corners move freely for perspective")});
        m_modeSeg->setCurrent(m_mode);
        connect(m_modeSeg, &Segmented::changed, this, [this](int i) { m_mode = i; });
        l->addWidget(m_modeSeg);
        l->addWidget(separatorLine(w));
        auto mk = [w, l](const QString &label, double lo, double hi, const QString &suffix) {
            l->addWidget(caption(label, w));
            auto *s = new QDoubleSpinBox(w);
            s->setRange(lo, hi);
            s->setDecimals(1);
            s->setSuffix(suffix);
            s->setKeyboardTracking(false);
            s->setFixedWidth(Theme::instance()->touch() ? 100 : 80);
            l->addWidget(s);
            return s;
        };
        m_wField = mk(tr("W"), 0.1, 10000.0, QStringLiteral(" %"));
        m_hField = mk(tr("H"), 0.1, 10000.0, QStringLiteral(" %"));
        m_aField = mk(tr("Angle"), -180.0, 180.0, QStringLiteral("°"));
        for (QDoubleSpinBox *s : {m_wField.data(), m_hField.data(), m_aField.data()}) {
            connect(s, &QDoubleSpinBox::valueChanged, this, [this] { fromFields(); });
        }
        l->addWidget(separatorLine(w));
        l->addWidget(caption(tr("Interpolation"), w));
        auto *interp = comboBox({tr("Bilinear"), tr("Bicubic")}, w);
        interp->setCurrentIndex(m_interp);
        connect(interp, &QComboBox::currentIndexChanged, this, [this](int i) {
            m_interp = i;
            overlay::save(id(), QStringLiteral("interpolation"), i);
        });
        l->addWidget(interp);
        l->addStretch(1);
        auto *cancelBtn = actionButton(QStringLiteral("close"), tr("Cancel Transform (Esc)"), w);
        auto *applyBtn = actionButton(QStringLiteral("check"), tr("Apply Transform (Return)"), w);
        l->addWidget(cancelBtn);
        l->addWidget(applyBtn);
        connect(cancelBtn, &QToolButton::clicked, this, [this] { cancel(); });
        connect(applyBtn, &QToolButton::clicked, this, [this] { commit(); });
        updateFields();
        return w;
    }

    void activate() override { begin(); }

    void deactivate() override
    {
        if (m_on) {
            cancel();
        }
    }

    void documentChanged() override
    {
        if (m_on) {
            cancel();
        }
    }

    bool hasPendingEdit() const override { return m_on; }

    void cancel() override
    {
        if (!m_on) {
            return;
        }
        if (m_layer) {
            m_layer->preview = QImage();
        }
        if (m_doc) {
            m_doc->notifyPixels(m_doc->bounds());
        }
        clear();
        refresh();
    }

    void commit() override
    {
        if (!m_on) {
            return;
        }
        if (!m_doc || !m_layer || m_quad == m_origin) {
            cancel();
            return;
        }
        QTransform tr;
        if (!QTransform::quadToQuad(m_origin, m_quad, tr)) {
            cancel();
            return;
        }
        QApplication::setOverrideCursor(Qt::WaitCursor);
        const Resample method = m_interp == 0 ? Resample::Bilinear : Resample::Bicubic;
        const QImage moved = transformImage(m_source, tr, m_doc->size(), method);
        m_layer->preview = QImage();
        const DocState before = m_doc->captureState();
        QImage out;
        if (m_floating) {
            out = m_hole.copy();
            for (int y = 0; y < out.height(); ++y) {
                blendSpan(reinterpret_cast<quint32 *>(out.scanLine(y)), reinterpret_cast<const quint32 *>(moved.constScanLine(y)), out.width(), BlendMode::Normal, 255, nullptr);
            }
            QImage selArgb(m_selection.size(), QImage::Format_ARGB32_Premultiplied);
            for (int y = 0; y < selArgb.height(); ++y) {
                const uchar *s = m_selection.constScanLine(y);
                quint32 *d = reinterpret_cast<quint32 *>(selArgb.scanLine(y));
                for (int x = 0; x < selArgb.width(); ++x) {
                    d[x] = quint32(s[x]) * 0x01010101u;
                }
            }
            const QImage selMoved = transformImage(selArgb, tr, m_doc->size(), Resample::Bilinear);
            QImage mask(m_doc->size(), QImage::Format_Grayscale8);
            for (int y = 0; y < mask.height(); ++y) {
                const quint32 *s = reinterpret_cast<const quint32 *>(selMoved.constScanLine(y));
                uchar *d = mask.scanLine(y);
                for (int x = 0; x < mask.width(); ++x) {
                    d[x] = uchar(s[x] >> 24);
                }
            }
            m_layer->image = out;
            m_doc->setSelectionSilently(mask);
        } else {
            m_layer->image = moved;
        }
        Document *d = m_doc;
        clear();
        d->commitState(before, QObject::tr("Transform"), QStringLiteral("transform"));
        d->notifyPixels(d->bounds());
        QApplication::restoreOverrideCursor();
        refresh();
    }

    void press(const ToolEvent &e) override
    {
        if (e.button != Qt::LeftButton) {
            return;
        }
        if (!m_on && !begin()) {
            return;
        }
        m_press = e.pos;
        m_startQuad = m_quad;
        m_ctrl = e.modifiers & Qt::ControlModifier;
        m_drag = hitTest(e.viewPos, m_index);
        const QPointF c = centroid(m_startQuad);
        m_startAngle = std::atan2(e.pos.y() - c.y(), e.pos.x() - c.x());
    }

    void move(const ToolEvent &e) override
    {
        if (!m_on || m_drag == None) {
            return;
        }
        const bool shift = e.modifiers & Qt::ShiftModifier;
        const bool alt = e.modifiers & Qt::AltModifier;
        QPolygonF q = m_startQuad;
        QPointF delta = e.pos - m_press;
        switch (m_drag) {
        case Move:
            if (shift) {
                if (std::fabs(delta.x()) > std::fabs(delta.y())) {
                    delta.setY(0);
                } else {
                    delta.setX(0);
                }
            }
            q.translate(delta);
            break;
        case Rotate: {
            const QPointF c = centroid(m_startQuad);
            qreal a = std::atan2(e.pos.y() - c.y(), e.pos.x() - c.x()) - m_startAngle;
            if (shift) {
                const qreal base = angleOf(m_startQuad);
                const qreal step = M_PI / 12.0;
                a = std::round((base + a) / step) * step - base;
            }
            QTransform r;
            r.translate(c.x(), c.y());
            r.rotateRadians(a);
            r.translate(-c.x(), -c.y());
            q = r.map(m_startQuad);
            break;
        }
        case Corner:
            if (m_ctrl || m_mode == 2) {
                q[m_index] = m_startQuad[m_index] + delta;
            } else {
                q = scaleQuad(e.pos, true, shift, alt);
            }
            break;
        case Edge:
            if (m_ctrl || m_mode == 1) {
                const int a = m_index;
                const int b = (m_index + 1) % 4;
                QPointF dir = m_startQuad[b] - m_startQuad[a];
                const qreal len = std::hypot(dir.x(), dir.y());
                if (len > 1e-6) {
                    dir /= len;
                    const QPointF d = dir * (delta.x() * dir.x() + delta.y() * dir.y());
                    q[a] = m_startQuad[a] + d;
                    q[b] = m_startQuad[b] + d;
                }
            } else {
                q = scaleQuad(e.pos, false, shift, alt);
            }
            break;
        default:
            break;
        }
        QTransform test;
        if (QTransform::quadToQuad(m_origin, q, test) && test.isInvertible()) {
            m_quad = q;
        }
        updateFields();
        refresh();
    }

    void release(const ToolEvent &e) override
    {
        Q_UNUSED(e);
        m_drag = None;
    }

    void hover(const ToolEvent &e) override
    {
        if (!m_on || !canvas()) {
            return;
        }
        int idx = 0;
        const int h = hitTest(e.viewPos, idx);
        switch (h) {
        case Move:
            canvas()->setCursor(Qt::SizeAllCursor);
            break;
        case Corner:
            canvas()->setCursor((e.modifiers & Qt::ControlModifier) || m_mode == 2 ? Qt::CrossCursor : (idx % 2 == 0 ? Qt::SizeFDiagCursor : Qt::SizeBDiagCursor));
            break;
        case Edge:
            canvas()->setCursor(idx % 2 == 0 ? Qt::SizeVerCursor : Qt::SizeHorCursor);
            break;
        case Rotate:
            canvas()->setCursor(Qt::PointingHandCursor);
            break;
        default:
            canvas()->setCursor(Qt::ArrowCursor);
            break;
        }
    }

    bool key(QKeyEvent *event) override
    {
        if (!m_on) {
            return false;
        }
        switch (event->key()) {
        case Qt::Key_Return:
        case Qt::Key_Enter:
            commit();
            return true;
        case Qt::Key_Escape:
            cancel();
            return true;
        case Qt::Key_Left:
        case Qt::Key_Right:
        case Qt::Key_Up:
        case Qt::Key_Down: {
            const qreal s = event->modifiers() & Qt::ShiftModifier ? 10.0 : 1.0;
            const QPointF d(event->key() == Qt::Key_Left ? -s : event->key() == Qt::Key_Right ? s : 0.0, event->key() == Qt::Key_Up ? -s : event->key() == Qt::Key_Down ? s : 0.0);
            m_quad.translate(d);
            updateFields();
            refresh();
            return true;
        }
        default:
            return false;
        }
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        if (!m_on || !canvas()) {
            return;
        }
        QTransform tr;
        if (!QTransform::quadToQuad(m_origin, m_quad, tr)) {
            return;
        }
        const qreal z = canvas()->zoom();
        if (m_displayScale < 1.0 && (z * 1.25 > m_displayScale * 1.6 || z * 1.25 < m_displayScale / 2.5)) {
            makeDisplay();
        }
        const QTransform toBounds = QTransform::fromScale(1.0 / m_displayScale, 1.0 / m_displayScale) * QTransform::fromTranslate(m_bounds.left(), m_bounds.top());
        p.save();
        p.setRenderHint(QPainter::SmoothPixmapTransform, true);
        p.setRenderHint(QPainter::Antialiasing, true);
        p.setTransform(toBounds * tr * t);
        p.drawImage(QPointF(0, 0), m_display);
        p.restore();
        const QPolygonF vq = t.map(m_quad);
        QPainterPath path;
        path.addPolygon(vq);
        path.closeSubpath();
        overlay::outline(p, path, Theme::instance()->accent());
        for (int i = 0; i < 4; ++i) {
            overlay::handle(p, vq.at(i));
            overlay::handle(p, (vq.at(i) + vq.at((i + 1) % 4)) / 2.0);
        }
        const QPointF c = centroid(vq);
        p.save();
        p.setRenderHint(QPainter::Antialiasing);
        p.setPen(QPen(QColor(0, 0, 0, 150), 1.0));
        p.setBrush(Qt::NoBrush);
        p.drawEllipse(c, 5.0, 5.0);
        p.setPen(QPen(Qt::white, 1.0));
        p.drawLine(c + QPointF(-3, 0), c + QPointF(3, 0));
        p.drawLine(c + QPointF(0, -3), c + QPointF(0, 3));
        p.restore();
    }

private:
    enum DragKind {
        None,
        Move,
        Corner,
        Edge,
        Rotate,
    };

    static qreal angleOf(const QPolygonF &q)
    {
        return std::atan2(q[1].y() - q[0].y(), q[1].x() - q[0].x());
    }

    bool begin()
    {
        if (m_on) {
            return true;
        }
        Document *d = doc();
        if (!d || !editor()->ensureEditablePixels(false)) {
            return false;
        }
        LayerPtr layer = d->active();
        QRect bounds;
        if (d->hasSelection()) {
            m_selection = d->selection();
            const QImage &img = layer->image;
            m_source = QImage(img.size(), QImage::Format_ARGB32_Premultiplied);
            m_hole = QImage(img.size(), QImage::Format_ARGB32_Premultiplied);
            for (int y = 0; y < img.height(); ++y) {
                const quint32 *s = reinterpret_cast<const quint32 *>(img.constScanLine(y));
                const uchar *m = m_selection.constScanLine(y);
                quint32 *f = reinterpret_cast<quint32 *>(m_source.scanLine(y));
                quint32 *h = reinterpret_cast<quint32 *>(m_hole.scanLine(y));
                for (int x = 0; x < img.width(); ++x) {
                    const quint32 k = m[x];
                    const quint32 v = s[x];
                    if (k == 0) {
                        f[x] = 0;
                        h[x] = v;
                    } else if (k == 255) {
                        f[x] = v;
                        h[x] = 0;
                    } else {
                        quint32 a = 0;
                        quint32 b = 0;
                        for (int sh = 0; sh < 32; sh += 8) {
                            const quint32 c = (v >> sh) & 0xff;
                            const quint32 cf = (c * k + 127) / 255;
                            a |= cf << sh;
                            b |= (c - cf) << sh;
                        }
                        f[x] = a;
                        h[x] = b;
                    }
                }
            }
            m_floating = true;
            bounds = alphaBounds(m_source);
            if (bounds.isEmpty()) {
                bounds = d->selectionBounds();
            }
        } else {
            m_source = layer->image;
            m_hole = QImage(layer->image.size(), QImage::Format_ARGB32_Premultiplied);
            m_hole.fill(0);
            m_floating = false;
            bounds = alphaBounds(m_source);
        }
        if (bounds.isEmpty()) {
            editor()->status(QObject::tr("The layer “%1” is empty: nothing to transform").arg(layer->name));
            m_source = QImage();
            m_hole = QImage();
            m_selection = QImage();
            return false;
        }
        m_doc = d;
        m_layer = layer;
        m_bounds = QRectF(bounds.left(), bounds.top(), bounds.width(), bounds.height());
        m_origin = quadOf(m_bounds);
        m_quad = m_origin;
        m_on = true;
        makeDisplay();
        layer->preview = m_hole;
        d->notifyPixels(bounds);
        updateFields();
        refresh();
        return true;
    }

    void clear()
    {
        m_on = false;
        m_layer.reset();
        m_doc = nullptr;
        m_source = QImage();
        m_hole = QImage();
        m_selection = QImage();
        m_display = QImage();
        m_drag = None;
        updateFields();
    }

    void makeDisplay()
    {
        const QImage crop = m_source.copy(m_bounds.toAlignedRect());
        const qreal z = canvas() ? canvas()->zoom() : 1.0;
        qreal s = std::clamp(z * 1.25, 1.0 / 32.0, 1.0);
        const qreal maxSide = std::max(crop.width(), crop.height()) * s;
        if (maxSide > 4096.0) {
            s *= 4096.0 / maxSide;
        }
        if (s >= 0.999) {
            m_display = crop;
            m_displayScale = 1.0;
        } else {
            const int w = std::max(1, int(std::lround(crop.width() * s)));
            const int h = std::max(1, int(std::lround(crop.height() * s)));
            m_display = resample(crop, QSize(w, h), Resample::Bilinear);
            m_displayScale = double(w) / crop.width();
        }
    }

    int hitTest(const QPointF &view, int &index) const
    {
        if (!canvas()) {
            return None;
        }
        const QPolygonF vq = canvas()->docToView().map(m_quad);
        const qreal tol = overlay::hitSize();
        for (int i = 0; i < 4; ++i) {
            if (QLineF(vq.at(i), view).length() <= tol) {
                index = i;
                return Corner;
            }
        }
        for (int i = 0; i < 4; ++i) {
            if (QLineF((vq.at(i) + vq.at((i + 1) % 4)) / 2.0, view).length() <= tol) {
                index = i;
                return Edge;
            }
        }
        QPolygonF closed = vq;
        closed.append(vq.first());
        if (closed.containsPoint(view, Qt::OddEvenFill)) {
            return Move;
        }
        return Rotate;
    }

    QPolygonF scaleQuad(const QPointF &pos, bool corner, bool keepAspect, bool fromCenter) const
    {
        QTransform t0;
        if (!QTransform::squareToQuad(m_startQuad, t0)) {
            return m_startQuad;
        }
        bool ok = false;
        const QTransform inv = t0.inverted(&ok);
        if (!ok) {
            return m_startQuad;
        }
        const QPointF m = inv.map(pos);
        static const QPointF corners[] = {QPointF(0, 0), QPointF(1, 0), QPointF(1, 1), QPointF(0, 1)};
        static const QPointF edges[] = {QPointF(0.5, 0), QPointF(1, 0.5), QPointF(0.5, 1), QPointF(0, 0.5)};
        const QPointF c = corner ? corners[m_index] : edges[m_index];
        QPointF anchor = fromCenter ? QPointF(0.5, 0.5) : QPointF(1.0 - c.x(), 1.0 - c.y());
        qreal sx = 1.0;
        qreal sy = 1.0;
        const qreal ex = c.x() - anchor.x();
        const qreal ey = c.y() - anchor.y();
        if (std::fabs(ex) > 1e-9) {
            sx = (m.x() - anchor.x()) / ex;
        }
        if (std::fabs(ey) > 1e-9) {
            sy = (m.y() - anchor.y()) / ey;
        }
        if (corner && keepAspect) {
            const qreal u = std::max(std::fabs(sx), std::fabs(sy));
            sx = std::copysign(u, sx);
            sy = std::copysign(u, sy);
        } else if (!corner) {
            if (std::fabs(ex) < 1e-9) {
                sx = keepAspect ? std::fabs(sy) : 1.0;
            }
            if (std::fabs(ey) < 1e-9) {
                sy = keepAspect ? std::fabs(sx) : 1.0;
            }
        }
        QPolygonF out;
        for (const QPointF &k : corners) {
            out.append(t0.map(QPointF(anchor.x() + (k.x() - anchor.x()) * sx, anchor.y() + (k.y() - anchor.y()) * sy)));
        }
        return out;
    }

    void updateFields()
    {
        if (!m_wField) {
            return;
        }
        const QSignalBlocker a(m_wField);
        const QSignalBlocker b(m_hField);
        const QSignalBlocker c(m_aField);
        const bool on = m_on && m_bounds.width() > 0;
        m_wField->setEnabled(on);
        m_hField->setEnabled(on);
        m_aField->setEnabled(on);
        if (!on) {
            m_wField->setValue(100.0);
            m_hField->setValue(100.0);
            m_aField->setValue(0.0);
            return;
        }
        m_wField->setValue(QLineF(m_quad[0], m_quad[1]).length() / m_bounds.width() * 100.0);
        m_hField->setValue(QLineF(m_quad[0], m_quad[3]).length() / m_bounds.height() * 100.0);
        m_aField->setValue(angleOf(m_quad) * 180.0 / M_PI);
    }

    void fromFields()
    {
        if (!m_on || !m_wField) {
            return;
        }
        const QPointF c = centroid(m_quad);
        const qreal w = m_bounds.width() * m_wField->value() / 100.0;
        const qreal h = m_bounds.height() * m_hField->value() / 100.0;
        QTransform t;
        t.translate(c.x(), c.y());
        t.rotate(m_aField->value());
        m_quad = t.map(quadOf(QRectF(-w / 2, -h / 2, w, h)));
        refresh();
    }

    bool m_on = false;
    QPointer<Document> m_doc;
    LayerPtr m_layer;
    QImage m_source;
    QImage m_hole;
    QImage m_selection;
    QImage m_display;
    qreal m_displayScale = 1.0;
    bool m_floating = false;
    QRectF m_bounds;
    QPolygonF m_origin;
    QPolygonF m_quad;
    QPolygonF m_startQuad;
    QPointF m_press;
    qreal m_startAngle = 0.0;
    int m_drag = None;
    int m_index = 0;
    bool m_ctrl = false;
    int m_mode = 0;
    int m_interp = 1;
    QPointer<Segmented> m_modeSeg;
    QPointer<QDoubleSpinBox> m_wField;
    QPointer<QDoubleSpinBox> m_hField;
    QPointer<QDoubleSpinBox> m_aField;
};

class TextTool : public Tool {
public:
    explicit TextTool(Editor *editor)
        : Tool(editor, QStringLiteral("text"), tr("Text"), QStringLiteral("text"), QKeySequence(Qt::Key_T), QStringLiteral("text"))
    {
        m_family = overlay::load(id(), QStringLiteral("family"), QApplication::font().family()).toString();
        m_size = overlay::load(id(), QStringLiteral("size"), 64).toInt();
        m_bold = overlay::load(id(), QStringLiteral("bold"), false).toBool();
        m_italic = overlay::load(id(), QStringLiteral("italic"), false).toBool();
        m_align = overlay::load(id(), QStringLiteral("align"), 0).toInt();
        m_aa = overlay::load(id(), QStringLiteral("antialias"), true).toBool();
        m_color = editor->foreground();
        connect(editor, &Editor::colorsChanged, this, [this] {
            if (!m_edit) {
                m_color = this->editor()->foreground();
                if (m_colorButton) {
                    m_colorButton->setColor(m_color);
                }
            }
        });
    }

    QCursor cursor() const override { return Qt::IBeamCursor; }
    bool usesSpaceForPan() const override { return !m_edit; }
    bool hasPendingEdit() const override { return !m_edit.isNull(); }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        auto *font = new QFontComboBox(w);
        font->setCurrentFont(QFont(m_family));
        font->setMaximumWidth(Theme::instance()->touch() ? 240 : 190);
        l->addWidget(font);
        auto *bold = new IconButton(QStringLiteral("bold"), tr("Bold"), w, true);
        auto *italic = new IconButton(QStringLiteral("italic"), tr("Italic"), w, true);
        bold->setChecked(m_bold);
        italic->setChecked(m_italic);
        l->addWidget(bold);
        l->addWidget(italic);
        auto *size = new QSpinBox(w);
        size->setRange(4, 2000);
        size->setValue(m_size);
        size->setSuffix(tr(" px"));
        size->setKeyboardTracking(false);
        l->addWidget(caption(tr("Size"), w));
        l->addWidget(size);
        m_colorButton = new ColorButton(m_color, w);
        m_colorButton->setToolTip(tr("Text Color"));
        l->addWidget(m_colorButton);
        auto *align = new Segmented({}, {QStringLiteral("align-left"), QStringLiteral("align-center"), QStringLiteral("align-right")}, w);
        align->setToolTips({tr("Align Left"), tr("Center"), tr("Align Right")});
        align->setCurrent(m_align);
        l->addWidget(align);
        auto *aa = new QCheckBox(tr("Anti-alias"), w);
        aa->setChecked(m_aa);
        l->addWidget(aa);
        l->addStretch(1);
        auto *cancelBtn = actionButton(QStringLiteral("close"), tr("Discard Text (Esc)"), w);
        auto *applyBtn = actionButton(QStringLiteral("check"), tr("Commit Text (Ctrl+Return)"), w);
        l->addWidget(cancelBtn);
        l->addWidget(applyBtn);
        connect(font, &QFontComboBox::currentFontChanged, this, [this](const QFont &f) {
            m_family = f.family();
            overlay::save(id(), QStringLiteral("family"), m_family);
            restyle();
        });
        connect(bold, &QToolButton::toggled, this, [this](bool on) {
            m_bold = on;
            overlay::save(id(), QStringLiteral("bold"), on);
            restyle();
        });
        connect(italic, &QToolButton::toggled, this, [this](bool on) {
            m_italic = on;
            overlay::save(id(), QStringLiteral("italic"), on);
            restyle();
        });
        connect(size, &QSpinBox::valueChanged, this, [this](int v) {
            m_size = v;
            overlay::save(id(), QStringLiteral("size"), v);
            restyle();
        });
        connect(m_colorButton, &ColorButton::colorChanged, this, [this](const QColor &c) {
            m_color = c;
            restyle();
        });
        connect(align, &Segmented::changed, this, [this](int i) {
            m_align = i;
            overlay::save(id(), QStringLiteral("align"), i);
            restyle();
        });
        connect(aa, &QCheckBox::toggled, this, [this](bool on) {
            m_aa = on;
            overlay::save(id(), QStringLiteral("antialias"), on);
            restyle();
        });
        connect(cancelBtn, &QToolButton::clicked, this, [this] { cancel(); });
        connect(applyBtn, &QToolButton::clicked, this, [this] { commit(); });
        return w;
    }

    void press(const ToolEvent &e) override
    {
        if (e.button != Qt::LeftButton || !doc()) {
            return;
        }
        if (m_edit) {
            commit();
            m_swallow = true;
            return;
        }
        m_swallow = false;
        m_pressing = true;
        m_pressDoc = e.pos;
        m_pressView = e.viewPos;
        m_dragDoc = e.pos;
    }

    void move(const ToolEvent &e) override
    {
        if (m_pressing) {
            m_dragDoc = e.pos;
            refresh();
        }
    }

    void release(const ToolEvent &e) override
    {
        if (m_swallow) {
            m_swallow = false;
            return;
        }
        if (!m_pressing) {
            return;
        }
        m_pressing = false;
        if (QLineF(e.viewPos, m_pressView).length() > 8.0) {
            m_anchor = QPointF(std::min(m_pressDoc.x(), e.pos.x()), std::min(m_pressDoc.y(), e.pos.y()));
            m_width = std::fabs(e.pos.x() - m_pressDoc.x());
        } else {
            m_anchor = m_pressDoc;
            m_width = 0.0;
        }
        open();
        refresh();
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        if (m_pressing) {
            QPainterPath path;
            path.addRect(QRectF(m_pressDoc, m_dragDoc).normalized());
            overlay::ants(p, t.map(path));
        }
        if (m_edit) {
            QRectF r = QRectF(m_edit->geometry()).adjusted(-4, -3, 4, 3);
            p.save();
            p.setRenderHint(QPainter::Antialiasing);
            p.setBrush(Qt::NoBrush);
            p.setPen(QPen(QColor(0, 0, 0, 90), 3.0));
            p.drawRoundedRect(r, 3, 3);
            QPen pen(Theme::instance()->accent(), 1.0);
            pen.setDashPattern({3.0, 3.0});
            p.setPen(pen);
            p.drawRoundedRect(r, 3, 3);
            p.restore();
        }
    }

    void commit() override
    {
        if (!m_edit) {
            return;
        }
        const QString text = m_edit->toPlainText();
        Document *d = m_doc;
        closeEditor();
        if (!d || text.trimmed().isEmpty()) {
            refresh();
            return;
        }
        const QFont f = makeFont(1.0);
        const int flags = alignFlag() | (m_width > 0 ? Qt::TextWordWrap : 0);
        const QFontMetricsF fm(f);
        const qreal boxW = m_width > 0 ? m_width : textWidth(fm, text);
        const QRectF box(m_anchor, QSizeF(boxW, 1e6));
        LayerPtr layer = Layer::pixel(d->size(), text.simplified().left(24));
        {
            QPainter p(&layer->image);
            p.setRenderHint(QPainter::TextAntialiasing, m_aa);
            p.setRenderHint(QPainter::Antialiasing, m_aa);
            p.setFont(f);
            p.setPen(m_color);
            p.drawText(box, flags, text);
        }
        ops::insertLayer(d, layer, QObject::tr("Text"));
        refresh();
    }

    void cancel() override
    {
        closeEditor();
        m_pressing = false;
        refresh();
    }

    void deactivate() override { cancel(); }
    void documentChanged() override { cancel(); }

    bool eventFilter(QObject *watched, QEvent *event) override
    {
        if (watched == m_edit && event->type() == QEvent::KeyPress) {
            auto *ke = static_cast<QKeyEvent *>(event);
            if ((ke->key() == Qt::Key_Return || ke->key() == Qt::Key_Enter) && (ke->modifiers() & Qt::ControlModifier)) {
                commit();
                return true;
            }
            if (ke->key() == Qt::Key_Escape) {
                cancel();
                return true;
            }
        }
        if (watched == m_edit && event->type() == QEvent::ShortcutOverride) {
            auto *ke = static_cast<QKeyEvent *>(event);
            if (ke->modifiers() == Qt::NoModifier || ke->modifiers() == Qt::ShiftModifier || ke->key() == Qt::Key_Escape) {
                event->accept();
                return true;
            }
        }
        return Tool::eventFilter(watched, event);
    }

private:
    int alignFlag() const
    {
        return m_align == 1 ? Qt::AlignHCenter : m_align == 2 ? Qt::AlignRight : Qt::AlignLeft;
    }

    QFont makeFont(qreal scale) const
    {
        QFont f(m_family);
        f.setPixelSize(std::max(1, int(std::lround(m_size * scale))));
        f.setBold(m_bold);
        f.setItalic(m_italic);
        f.setStyleStrategy(m_aa ? QFont::PreferAntialias : QFont::NoAntialias);
        return f;
    }

    static qreal textWidth(const QFontMetricsF &fm, const QString &text)
    {
        qreal w = 0.0;
        for (const QString &line : text.split(QLatin1Char('\n'))) {
            w = std::max(w, fm.horizontalAdvance(line));
        }
        return std::max(1.0, std::ceil(w) + 1.0);
    }

    void open()
    {
        CanvasView *c = canvas();
        if (!c || !doc()) {
            return;
        }
        m_doc = doc();
        m_color = m_colorButton ? m_colorButton->color() : editor()->foreground();
        m_edit = new QPlainTextEdit(c);
        m_edit->setFrameShape(QFrame::NoFrame);
        m_edit->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        m_edit->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        m_edit->setLineWrapMode(m_width > 0 ? QPlainTextEdit::WidgetWidth : QPlainTextEdit::NoWrap);
        m_edit->document()->setDocumentMargin(0);
        m_edit->setContentsMargins(0, 0, 0, 0);
        m_edit->viewport()->setAutoFillBackground(false);
        m_edit->setAttribute(Qt::WA_TranslucentBackground);
        m_edit->setStyleSheet(QStringLiteral("QPlainTextEdit { background: transparent; border: none; padding: 0px; }"));
        m_edit->installEventFilter(this);
        connect(m_edit, &QPlainTextEdit::textChanged, this, [this] { place(); });
        m_viewConn = connect(c, &CanvasView::viewChanged, this, [this] { restyle(); });
        restyle();
        m_edit->show();
        m_edit->setFocus(Qt::OtherFocusReason);
    }

    void closeEditor()
    {
        if (m_edit) {
            m_edit->removeEventFilter(this);
            m_edit->hide();
            m_edit->deleteLater();
            m_edit = nullptr;
        }
        disconnect(m_viewConn);
        m_doc = nullptr;
        if (CanvasView *c = canvas()) {
            c->setFocus(Qt::OtherFocusReason);
        }
    }

    void restyle()
    {
        if (!m_edit || !canvas()) {
            return;
        }
        const qreal z = canvas()->zoom();
        m_edit->setFont(makeFont(z));
        QPalette pal = m_edit->palette();
        pal.setColor(QPalette::Text, m_color);
        pal.setColor(QPalette::Base, Qt::transparent);
        m_edit->setPalette(pal);
        QTextOption opt = m_edit->document()->defaultTextOption();
        opt.setAlignment(Qt::Alignment(alignFlag()));
        opt.setWrapMode(m_width > 0 ? QTextOption::WrapAtWordBoundaryOrAnywhere : QTextOption::NoWrap);
        m_edit->document()->setDefaultTextOption(opt);
        place();
        refresh();
    }

    void place()
    {
        if (!m_edit || !canvas()) {
            return;
        }
        const qreal z = canvas()->zoom();
        const QPointF v = canvas()->mapToView(m_anchor);
        const QFontMetricsF fm(makeFont(z));
        const QString text = m_edit->toPlainText();
        const int caretPad = 6;
        int w = m_width > 0 ? int(std::ceil(m_width * z)) : int(std::ceil(textWidth(fm, text.isEmpty() ? QStringLiteral("M") : text))) + caretPad;
        w = std::max(w, 12);
        int lines = std::max(1, m_edit->document()->lineCount());
        if (m_width > 0) {
            m_edit->document()->setTextWidth(w);
            lines = std::max(lines, int(std::ceil(m_edit->document()->documentLayout()->documentSize().height() / std::max(1.0, fm.lineSpacing()))));
        }
        const int h = int(std::ceil(lines * fm.lineSpacing())) + 4;
        m_edit->setGeometry(int(std::lround(v.x())), int(std::lround(v.y())), w, h);
        refresh();
    }

    QPointer<QPlainTextEdit> m_edit;
    QPointer<Document> m_doc;
    QPointer<ColorButton> m_colorButton;
    QMetaObject::Connection m_viewConn;
    QString m_family;
    int m_size = 64;
    bool m_bold = false;
    bool m_italic = false;
    int m_align = 0;
    bool m_aa = true;
    QColor m_color;
    QPointF m_anchor;
    qreal m_width = 0.0;
    bool m_pressing = false;
    bool m_swallow = false;
    QPointF m_pressDoc;
    QPointF m_dragDoc;
    QPointF m_pressView;
};

class ShapeTool : public Tool {
public:
    enum Kind {
        Rect,
        Ellipse,
        Line,
        Polygon,
    };

    ShapeTool(Editor *editor, Kind kind)
        : Tool(editor, idFor(kind), nameFor(kind), idFor(kind), QKeySequence(Qt::Key_U), QStringLiteral("shape"))
        , m_kind(kind)
    {
        m_fill = overlay::load(id(), QStringLiteral("fill"), kind != Line).toBool();
        m_stroke = overlay::load(id(), QStringLiteral("stroke"), kind == Line).toBool();
        m_strokeColor = QColor(overlay::load(id(), QStringLiteral("strokeColor"), QStringLiteral("#000000")).toString());
        m_width = overlay::load(id(), QStringLiteral("width"), kind == Line ? 6 : 4).toInt();
        m_radius = overlay::load(id(), QStringLiteral("radius"), 0).toInt();
        m_sides = overlay::load(id(), QStringLiteral("sides"), 6).toInt();
        m_arrow = overlay::load(id(), QStringLiteral("arrow"), false).toBool();
        connect(editor, &Editor::colorsChanged, this, [this] {
            if (m_fillButton) {
                m_fillButton->setColor(this->editor()->foreground());
            }
        });
    }

    static QString idFor(Kind k)
    {
        switch (k) {
        case Rect:
            return QStringLiteral("shape-rect");
        case Ellipse:
            return QStringLiteral("shape-ellipse");
        case Line:
            return QStringLiteral("shape-line");
        case Polygon:
            return QStringLiteral("shape-polygon");
        }
        return QString();
    }

    static QString nameFor(Kind k)
    {
        switch (k) {
        case Rect:
            return QObject::tr("Rectangle");
        case Ellipse:
            return QObject::tr("Ellipse");
        case Line:
            return QObject::tr("Line");
        case Polygon:
            return QObject::tr("Polygon");
        }
        return QString();
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        auto *fill = new QCheckBox(m_kind == Line ? tr("Color") : tr("Fill"), w);
        fill->setChecked(m_kind == Line ? true : m_fill);
        fill->setEnabled(m_kind != Line);
        m_fillButton = new ColorButton(editor()->foreground(), w);
        m_fillButton->setAlphaEnabled(true);
        m_fillButton->setToolTip(tr("Uses the foreground color"));
        l->addWidget(fill);
        l->addWidget(m_fillButton);
        connect(fill, &QCheckBox::toggled, this, [this](bool on) {
            m_fill = on;
            overlay::save(id(), QStringLiteral("fill"), on);
        });
        connect(m_fillButton, &ColorButton::colorChanged, this, [this](const QColor &c) { editor()->setForeground(c); });
        if (m_kind != Line) {
            l->addWidget(separatorLine(w));
            auto *stroke = new QCheckBox(tr("Stroke"), w);
            stroke->setChecked(m_stroke);
            auto *strokeColor = new ColorButton(m_strokeColor, w);
            strokeColor->setAlphaEnabled(true);
            l->addWidget(stroke);
            l->addWidget(strokeColor);
            connect(stroke, &QCheckBox::toggled, this, [this](bool on) {
                m_stroke = on;
                overlay::save(id(), QStringLiteral("stroke"), on);
            });
            connect(strokeColor, &ColorButton::colorChanged, this, [this](const QColor &c) {
                m_strokeColor = c;
                overlay::save(id(), QStringLiteral("strokeColor"), c.name(QColor::HexArgb));
            });
        }
        auto *width = new SliderField(tr("Width"), 1, 200, m_width, tr(" px"), w);
        width->setSliderWidth(Theme::instance()->touch() ? 110 : 80);
        connect(width, &SliderField::valueChanged, this, [this](int v) {
            m_width = v;
            overlay::save(id(), QStringLiteral("width"), v);
        });
        l->addWidget(width);
        if (m_kind == Rect) {
            auto *radius = new SliderField(tr("Radius"), 0, 1000, m_radius, tr(" px"), w);
            radius->setSliderWidth(Theme::instance()->touch() ? 110 : 80);
            connect(radius, &SliderField::valueChanged, this, [this](int v) {
                m_radius = v;
                overlay::save(id(), QStringLiteral("radius"), v);
            });
            l->addWidget(radius);
        } else if (m_kind == Polygon) {
            auto *sides = new SliderField(tr("Sides"), 3, 64, m_sides, QString(), w);
            sides->setSliderWidth(Theme::instance()->touch() ? 110 : 80);
            connect(sides, &SliderField::valueChanged, this, [this](int v) {
                m_sides = v;
                overlay::save(id(), QStringLiteral("sides"), v);
            });
            l->addWidget(sides);
        } else if (m_kind == Line) {
            auto *arrow = new QCheckBox(tr("Arrowhead"), w);
            arrow->setChecked(m_arrow);
            connect(arrow, &QCheckBox::toggled, this, [this](bool on) {
                m_arrow = on;
                overlay::save(id(), QStringLiteral("arrow"), on);
            });
            l->addWidget(arrow);
        }
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        if (e.button != Qt::LeftButton || !doc()) {
            return;
        }
        m_start = canvas() ? canvas()->snap(e.pos) : e.pos;
        m_end = m_start;
        m_mods = e.modifiers;
        m_dragging = true;
        m_cursorView = e.viewPos;
    }

    void move(const ToolEvent &e) override
    {
        if (!m_dragging) {
            return;
        }
        m_end = canvas() ? canvas()->snap(e.pos) : e.pos;
        m_mods = e.modifiers;
        m_cursorView = e.viewPos;
        refresh();
    }

    void release(const ToolEvent &e) override
    {
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        m_end = canvas() ? canvas()->snap(e.pos) : e.pos;
        m_mods = e.modifiers;
        Document *d = doc();
        const QRectF r = shapeRect();
        const bool tiny = m_kind == Line ? QLineF(m_start, lineEnd()).length() < 1.0 : (r.width() < 1.0 || r.height() < 1.0);
        if (!d || tiny) {
            refresh();
            return;
        }
        LayerPtr layer = Layer::pixel(d->size(), editor()->nextLayerName(nameFor(m_kind)));
        {
            QPainter p(&layer->image);
            draw(p);
        }
        ops::insertLayer(d, layer, nameFor(m_kind));
        refresh();
    }

    bool key(QKeyEvent *event) override
    {
        if (event->key() == Qt::Key_Escape && m_dragging) {
            m_dragging = false;
            refresh();
            return true;
        }
        return false;
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        if (!m_dragging || !canvas()) {
            return;
        }
        p.save();
        p.setTransform(t, true);
        p.setOpacity(0.9);
        draw(p);
        p.restore();
        QPainterPath outlinePath = m_kind == Line ? QPainterPath() : path();
        if (!outlinePath.isEmpty()) {
            overlay::outline(p, t.map(outlinePath), Theme::instance()->accent());
        }
        QString label;
        if (m_kind == Line) {
            const QLineF ln(m_start, lineEnd());
            label = QStringLiteral("%1 px · %2°").arg(int(std::lround(ln.length()))).arg(int(std::lround(ln.angle())));
        } else {
            const QRectF r = shapeRect();
            label = QStringLiteral("%1 × %2").arg(int(std::lround(r.width()))).arg(int(std::lround(r.height())));
        }
        overlay::bubble(p, m_cursorView, label, QRectF(canvas()->rect()));
    }

private:
    QColor fillColor() const { return editor()->foreground(); }

    QPointF lineEnd() const
    {
        if (!(m_mods & Qt::ShiftModifier)) {
            return m_end;
        }
        const QPointF d = m_end - m_start;
        const qreal len = std::hypot(d.x(), d.y());
        const qreal a = std::round(std::atan2(d.y(), d.x()) / (M_PI / 4.0)) * (M_PI / 4.0);
        return m_start + QPointF(std::cos(a), std::sin(a)) * len;
    }

    QRectF shapeRect() const
    {
        qreal dx = m_end.x() - m_start.x();
        qreal dy = m_end.y() - m_start.y();
        if (m_mods & Qt::ShiftModifier) {
            const qreal m = std::max(std::fabs(dx), std::fabs(dy));
            dx = std::copysign(m, dx == 0 ? 1.0 : dx);
            dy = std::copysign(m, dy == 0 ? 1.0 : dy);
        }
        if (m_mods & Qt::AltModifier) {
            return QRectF(m_start.x() - dx, m_start.y() - dy, 2 * dx, 2 * dy).normalized();
        }
        return QRectF(m_start, m_start + QPointF(dx, dy)).normalized();
    }

    QPainterPath path() const
    {
        QPainterPath path;
        const QRectF r = shapeRect();
        switch (m_kind) {
        case Rect:
            if (m_radius > 0) {
                const qreal rad = std::min<qreal>(m_radius, std::min(r.width(), r.height()) / 2.0);
                path.addRoundedRect(r, rad, rad);
            } else {
                path.addRect(r);
            }
            break;
        case Ellipse:
            path.addEllipse(r);
            break;
        case Polygon: {
            QPolygonF poly;
            const int n = std::clamp(m_sides, 3, 64);
            for (int i = 0; i < n; ++i) {
                const qreal a = -M_PI / 2.0 + 2.0 * M_PI * i / n;
                poly.append(QPointF(r.center().x() + std::cos(a) * r.width() / 2.0, r.center().y() + std::sin(a) * r.height() / 2.0));
            }
            path.addPolygon(poly);
            path.closeSubpath();
            break;
        }
        case Line:
            path.moveTo(m_start);
            path.lineTo(lineEnd());
            break;
        }
        return path;
    }

    void draw(QPainter &p) const
    {
        p.setRenderHint(QPainter::Antialiasing);
        if (m_kind == Line) {
            const QColor c = fillColor();
            QPointF end = lineEnd();
            const QLineF ln(m_start, end);
            QPolygonF head;
            if (m_arrow && ln.length() > 0.5) {
                const qreal size = std::max<qreal>(10.0, m_width * 3.5);
                const QPointF dir = (end - m_start) / ln.length();
                const QPointF normal(-dir.y(), dir.x());
                const QPointF base = end - dir * size;
                head << end << base + normal * size * 0.55 << base - normal * size * 0.55;
                end = end - dir * size * 0.6;
            }
            p.setPen(QPen(c, m_width, Qt::SolidLine, m_arrow ? Qt::FlatCap : Qt::RoundCap, Qt::RoundJoin));
            p.setBrush(Qt::NoBrush);
            p.drawLine(QLineF(m_start, end));
            if (!head.isEmpty()) {
                p.setPen(Qt::NoPen);
                p.setBrush(c);
                p.drawPolygon(head);
            }
            return;
        }
        const QPainterPath shape = path();
        if (m_fill) {
            p.fillPath(shape, fillColor());
        }
        if (m_stroke && m_width > 0) {
            p.strokePath(shape, QPen(m_strokeColor, m_width, Qt::SolidLine, Qt::SquareCap, m_kind == Rect && m_radius == 0 ? Qt::MiterJoin : Qt::RoundJoin));
        }
    }

    Kind m_kind;
    bool m_fill = true;
    bool m_stroke = false;
    QColor m_strokeColor = Qt::black;
    int m_width = 4;
    int m_radius = 0;
    int m_sides = 6;
    bool m_arrow = false;
    bool m_dragging = false;
    QPointF m_start;
    QPointF m_end;
    QPointF m_cursorView;
    Qt::KeyboardModifiers m_mods;
    QPointer<ColorButton> m_fillButton;
};

}

void registerEditTools(Editor *editor)
{
    editor->addTool(new CropTool(editor));
    editor->addTool(new TextTool(editor));
    editor->addTool(new ShapeTool(editor, ShapeTool::Rect));
    editor->addTool(new ShapeTool(editor, ShapeTool::Ellipse));
    editor->addTool(new ShapeTool(editor, ShapeTool::Line));
    editor->addTool(new ShapeTool(editor, ShapeTool::Polygon));
    editor->addTool(new TransformTool(editor));
}

}
