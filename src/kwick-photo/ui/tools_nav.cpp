#include "canvasview.h"
#include "core/document.h"
#include "editor.h"
#include "ops.h"
#include "theme.h"
#include "tools.h"
#include "widgets.h"

#include <QCheckBox>
#include <QComboBox>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QSettings>
#include <cmath>
#include <cstring>

namespace kp {

namespace {

QSettings settings()
{
    return QSettings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
}

QImage shifted(const QImage &src, const QPoint &offset, uint fill)
{
    QImage out(src.size(), src.format());
    out.fill(fill);
    const QRect dst = QRect(offset, src.size()).intersected(out.rect());
    if (dst.isEmpty()) {
        return out;
    }
    const int bpp = src.depth() / 8;
    for (int y = dst.top(); y <= dst.bottom(); ++y) {
        std::memcpy(out.scanLine(y) + dst.left() * bpp, src.constScanLine(y - offset.y()) + (dst.left() - offset.x()) * bpp, static_cast<size_t>(dst.width()) * bpp);
    }
    return out;
}

void collectPixelLayers(const LayerPtr &layer, QList<LayerPtr> &out)
{
    if (layer->isGroup()) {
        for (const LayerPtr &c : layer->children) {
            collectPixelLayers(c, out);
        }
    } else {
        out.append(layer);
    }
}

class MoveTool : public Tool {
public:
    explicit MoveTool(Editor *editor)
        : Tool(editor, QStringLiteral("move"), QObject::tr("Move"), QStringLiteral("move"), QKeySequence(Qt::Key_V), QStringLiteral("move"))
    {
        m_autoSelect = settings().value(QStringLiteral("tools/move/autoSelect"), false).toBool();
    }

    QCursor cursor() const override { return Qt::SizeAllCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        auto *auto_ = new QCheckBox(QObject::tr("Auto-select layer"), w);
        auto_->setChecked(m_autoSelect);
        QObject::connect(auto_, &QCheckBox::toggled, this, [this](bool on) {
            m_autoSelect = on;
            settings().setValue(QStringLiteral("tools/move/autoSelect"), on);
        });
        l->addWidget(auto_);
        l->addWidget(separatorLine(w));
        auto addButton = [&](const QString &icon, const QString &tip, auto fn) {
            auto *b = new IconButton(icon, tip, w);
            QObject::connect(b, &QToolButton::clicked, this, fn);
            l->addWidget(b);
        };
        addButton(QStringLiteral("flip-h"), QObject::tr("Flip Layer Horizontally"), [this] { if (doc()) { ops::flipLayer(doc(), Qt::Horizontal); } });
        addButton(QStringLiteral("flip-v"), QObject::tr("Flip Layer Vertically"), [this] { if (doc()) { ops::flipLayer(doc(), Qt::Vertical); } });
        addButton(QStringLiteral("rotate-left"), QObject::tr("Rotate Layer 90° Counterclockwise"), [this] { if (doc()) { ops::rotateLayer(doc(), -90); } });
        addButton(QStringLiteral("rotate-right"), QObject::tr("Rotate Layer 90° Clockwise"), [this] { if (doc()) { ops::rotateLayer(doc(), 90); } });
        l->addWidget(separatorLine(w));
        l->addWidget(caption(QObject::tr("Drag to move · Shift locks the axis · Arrow keys nudge"), w));
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        Document *d = doc();
        if (!d || e.button != Qt::LeftButton) {
            return;
        }
        if (m_autoSelect) {
            pickLayerAt(e.pos);
        }
        LayerPtr layer = d->active();
        if (!layer) {
            return;
        }
        if (d->isEffectivelyLocked(layer)) {
            editor()->status(QObject::tr("The layer “%1” is locked").arg(layer->name));
            return;
        }
        m_layer = layer;
        m_start = e.pos;
        m_offset = QPoint();
        m_dragging = true;
        m_floating = QImage();
        m_targets.clear();
        if (d->hasSelection() && layer->isPixel() && !layer->editingMask) {
            const QImage &sel = d->selection();
            m_selBounds = d->selectionBounds();
            m_floating = layer->image.copy(m_selBounds);
            QImage hole = layer->image.copy();
            for (int y = m_selBounds.top(); y <= m_selBounds.bottom(); ++y) {
                const uchar *s = sel.constScanLine(y);
                quint32 *h = reinterpret_cast<quint32 *>(hole.scanLine(y));
                quint32 *f = reinterpret_cast<quint32 *>(m_floating.scanLine(y - m_selBounds.top()));
                for (int x = m_selBounds.left(); x <= m_selBounds.right(); ++x) {
                    const quint32 k = s[x];
                    const quint32 v = h[x];
                    quint32 keep = 0;
                    quint32 take = 0;
                    for (int sh = 0; sh < 32; sh += 8) {
                        const quint32 c = (v >> sh) & 0xff;
                        const quint32 t = (c * k + 127) / 255;
                        take |= t << sh;
                        keep |= (c - t) << sh;
                    }
                    h[x] = keep;
                    f[x - m_selBounds.left()] = take;
                }
            }
            m_hole = hole;
            layer->preview = hole;
            d->notifyPixels(m_selBounds);
            m_floatDisplay = m_floating;
        } else {
            collectPixelLayers(layer, m_targets);
        }
    }

    void move(const ToolEvent &e) override
    {
        if (!m_dragging || !m_layer || !doc()) {
            return;
        }
        QPointF delta = e.pos - m_start;
        if (e.modifiers & Qt::ShiftModifier) {
            if (std::fabs(delta.x()) > std::fabs(delta.y())) {
                delta.setY(0);
            } else {
                delta.setX(0);
            }
        }
        const QPoint off(int(std::lround(delta.x())), int(std::lround(delta.y())));
        if (off == m_offset) {
            return;
        }
        const QPoint old = m_offset;
        m_offset = off;
        if (!m_floating.isNull()) {
            const QRect a = m_selBounds.translated(old);
            const QRect b = m_selBounds.translated(m_offset);
            CanvasView *c = canvas();
            if (c) {
                c->update(c->docToView().mapRect(QRectF(a | b)).toAlignedRect().adjusted(-3, -3, 3, 3));
            }
            return;
        }
        for (const LayerPtr &l : m_targets) {
            l->previewOffset = m_offset;
        }
        QRect dirty = contentBounds().translated(old) | contentBounds().translated(m_offset);
        doc()->notifyPixels(dirty);
    }

    void release(const ToolEvent &e) override
    {
        Q_UNUSED(e);
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        Document *d = doc();
        if (!d || !m_layer) {
            return;
        }
        if (!m_floating.isNull()) {
            const DocState before = [&] {
                const QImage keepPreview = m_layer->preview;
                m_layer->preview = QImage();
                DocState s = d->captureState();
                m_layer->preview = keepPreview;
                return s;
            }();
            m_layer->preview = QImage();
            if (m_offset.isNull()) {
                d->notifyPixels(m_selBounds);
                m_floating = QImage();
                return;
            }
            QImage result = m_hole;
            const QRect dst = m_selBounds.translated(m_offset).intersected(d->bounds());
            for (int y = dst.top(); y <= dst.bottom(); ++y) {
                quint32 *r = reinterpret_cast<quint32 *>(result.scanLine(y));
                const quint32 *f = reinterpret_cast<const quint32 *>(m_floating.constScanLine(y - m_offset.y() - m_selBounds.top()));
                blendSpan(r + dst.left(), f + (dst.left() - m_offset.x() - m_selBounds.left()), dst.width(), BlendMode::Normal, 255, nullptr);
            }
            m_layer->image = result;
            d->setSelectionSilently(shifted(d->selection(), m_offset, 0));
            d->notifyStructure();
            d->commitState(before, QObject::tr("Move Selection"), QStringLiteral("move"));
            m_floating = QImage();
            m_hole = QImage();
            return;
        }
        if (m_offset.isNull()) {
            return;
        }
        commitOffset(m_offset, QString());
    }

    bool key(QKeyEvent *event) override
    {
        Document *d = doc();
        if (!d || !d->active() || m_dragging) {
            return false;
        }
        QPoint step;
        const int n = event->modifiers() & Qt::ShiftModifier ? 10 : 1;
        switch (event->key()) {
        case Qt::Key_Left:
            step = QPoint(-n, 0);
            break;
        case Qt::Key_Right:
            step = QPoint(n, 0);
            break;
        case Qt::Key_Up:
            step = QPoint(0, -n);
            break;
        case Qt::Key_Down:
            step = QPoint(0, n);
            break;
        default:
            return false;
        }
        if (d->isEffectivelyLocked(d->active())) {
            return true;
        }
        m_layer = d->active();
        m_targets.clear();
        collectPixelLayers(m_layer, m_targets);
        commitOffset(step, QStringLiteral("nudge:%1").arg(m_layer->uid));
        return true;
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        if (m_dragging && !m_floating.isNull()) {
            p.save();
            p.setTransform(t);
            p.setRenderHint(QPainter::SmoothPixmapTransform, t.m11() < 1.0);
            p.drawImage(m_selBounds.topLeft() + m_offset, m_floating);
            p.restore();
        }
    }

    void cancel() override
    {
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        for (const LayerPtr &l : m_targets) {
            l->previewOffset = QPoint();
        }
        if (m_layer) {
            m_layer->preview = QImage();
        }
        m_floating = QImage();
        if (doc()) {
            doc()->notifyPixels(doc()->bounds());
        }
    }

private:
    QRect contentBounds() const
    {
        return doc() ? doc()->bounds() : QRect();
    }

    void commitOffset(const QPoint &offset, const QString &key)
    {
        Document *d = doc();
        for (const LayerPtr &l : m_targets) {
            l->previewOffset = QPoint();
        }
        const DocState before = d->captureState();
        for (const LayerPtr &l : m_targets) {
            if (!l->image.isNull()) {
                l->image = shifted(l->image, offset, 0);
            }
            if (!l->mask.isNull()) {
                l->mask = shifted(l->mask, offset, l->isAdjustment() ? 0 : 255);
            }
        }
        d->notifyStructure();
        d->commitState(before, QObject::tr("Move"), QStringLiteral("move"), key);
    }

    void pickLayerAt(const QPointF &pos)
    {
        Document *d = doc();
        const QPoint p(int(std::floor(pos.x())), int(std::floor(pos.y())));
        if (!d->bounds().contains(p)) {
            return;
        }
        for (const LayerPtr &l : d->layersTopDown()) {
            if (!l->isPixel() || !d->isEffectivelyVisible(l)) {
                continue;
            }
            if (qAlpha(l->image.pixel(p)) > 8) {
                d->setActive(l);
                return;
            }
        }
    }

    bool m_autoSelect = false;
    bool m_dragging = false;
    LayerPtr m_layer;
    QList<LayerPtr> m_targets;
    QPointF m_start;
    QPoint m_offset;
    QImage m_floating;
    QImage m_floatDisplay;
    QImage m_hole;
    QRect m_selBounds;
};

class HandTool : public Tool {
public:
    explicit HandTool(Editor *editor)
        : Tool(editor, QStringLiteral("hand"), QObject::tr("Hand"), QStringLiteral("hand"), QKeySequence(Qt::Key_H), QStringLiteral("hand"))
    {
    }

    QCursor cursor() const override { return m_drag ? Qt::ClosedHandCursor : Qt::OpenHandCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        auto add = [&](const QString &icon, const QString &text, auto fn) {
            auto *b = new QToolButton(w);
            b->setText(text);
            b->setIcon(Theme::instance()->icon(icon));
            b->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
            b->setAutoRaise(true);
            QObject::connect(b, &QToolButton::clicked, this, fn);
            l->addWidget(b);
        };
        add(QStringLiteral("fit"), QObject::tr("Fit"), [this] { if (canvas()) { canvas()->fitToWindow(); } });
        add(QStringLiteral("actual-size"), QObject::tr("100%"), [this] { if (canvas()) { canvas()->actualPixels(); } });
        add(QStringLiteral("rotate-left"), QObject::tr("Rotate View Left"), [this] { if (canvas()) { canvas()->rotateBy(-15); } });
        add(QStringLiteral("rotate-right"), QObject::tr("Rotate View Right"), [this] { if (canvas()) { canvas()->rotateBy(15); } });
        add(QStringLiteral("reset-colors"), QObject::tr("Reset Rotation"), [this] { if (canvas()) { canvas()->setRotation(0); } });
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        if (!canvas()) {
            return;
        }
        m_drag = true;
        m_startView = e.viewPos;
        m_startCenter = canvas()->mapToDoc(QPointF(canvas()->width() / 2.0, canvas()->height() / 2.0));
        canvas()->setCursor(Qt::ClosedHandCursor);
    }

    void move(const ToolEvent &e) override
    {
        if (!m_drag || !canvas()) {
            return;
        }
        QTransform r;
        r.rotate(-canvas()->rotation());
        canvas()->centerOn(m_startCenter - r.map(e.viewPos - m_startView) / canvas()->zoom());
    }

    void release(const ToolEvent &) override
    {
        m_drag = false;
        if (canvas()) {
            canvas()->setCursor(Qt::OpenHandCursor);
        }
    }

    void doubleClick(const ToolEvent &) override
    {
        if (canvas()) {
            canvas()->fitToWindow();
        }
    }

private:
    bool m_drag = false;
    QPointF m_startView;
    QPointF m_startCenter;
};

class ZoomTool : public Tool {
public:
    explicit ZoomTool(Editor *editor)
        : Tool(editor, QStringLiteral("zoom"), QObject::tr("Zoom"), QStringLiteral("zoom"), QKeySequence(Qt::Key_Z), QStringLiteral("zoom"))
    {
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        l->addWidget(caption(QObject::tr("Click to zoom in · Alt-click to zoom out · Drag left or right to zoom smoothly"), w));
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        m_start = e.viewPos;
        m_moved = false;
        m_startZoom = canvas() ? canvas()->zoom() : 1.0;
    }

    void move(const ToolEvent &e) override
    {
        if (!canvas()) {
            return;
        }
        const qreal dx = e.viewPos.x() - m_start.x();
        if (std::fabs(dx) > 3) {
            m_moved = true;
        }
        if (m_moved) {
            canvas()->setZoom(m_startZoom * std::pow(2.0, dx / 150.0), m_start);
        }
    }

    void release(const ToolEvent &e) override
    {
        if (!canvas() || m_moved) {
            return;
        }
        const bool out = (e.modifiers & Qt::AltModifier) || e.button == Qt::RightButton;
        canvas()->setZoom(canvas()->zoom() * (out ? 0.5 : 2.0), e.viewPos);
    }

private:
    QPointF m_start;
    bool m_moved = false;
    qreal m_startZoom = 1.0;
};

class EyedropperTool : public Tool {
public:
    explicit EyedropperTool(Editor *editor)
        : Tool(editor, QStringLiteral("eyedropper"), QObject::tr("Eyedropper"), QStringLiteral("eyedropper"), QKeySequence(Qt::Key_I), QStringLiteral("eyedropper"))
    {
        QSettings s = settings();
        m_radius = s.value(QStringLiteral("tools/eyedropper/radius"), 0).toInt();
        m_merged = s.value(QStringLiteral("tools/eyedropper/merged"), true).toBool();
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        l->addWidget(caption(QObject::tr("Sample Size"), w));
        auto *size = comboBox({QObject::tr("Point"), QObject::tr("3 × 3 Average"), QObject::tr("5 × 5 Average"), QObject::tr("11 × 11 Average"), QObject::tr("31 × 31 Average")}, w);
        const int radii[] = {0, 1, 2, 5, 15};
        for (int i = 0; i < 5; ++i) {
            if (radii[i] == m_radius) {
                size->setCurrentIndex(i);
            }
        }
        QObject::connect(size, &QComboBox::currentIndexChanged, this, [this](int i) {
            const int r[] = {0, 1, 2, 5, 15};
            m_radius = r[std::clamp(i, 0, 4)];
            settings().setValue(QStringLiteral("tools/eyedropper/radius"), m_radius);
        });
        l->addWidget(size);
        l->addWidget(caption(QObject::tr("Sample"), w));
        auto *src = new Segmented({QObject::tr("Current Layer"), QObject::tr("All Layers")}, {}, w);
        src->setCurrent(m_merged ? 1 : 0);
        QObject::connect(src, &Segmented::changed, this, [this](int i) {
            m_merged = i == 1;
            settings().setValue(QStringLiteral("tools/eyedropper/merged"), m_merged);
        });
        l->addWidget(src);
        l->addWidget(caption(QObject::tr("Alt-click sets the background color"), w));
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        m_active = true;
        m_old = (e.modifiers & Qt::AltModifier) ? editor()->background() : editor()->foreground();
        sample(e);
    }

    void move(const ToolEvent &e) override
    {
        if (m_active) {
            sample(e);
        }
    }

    void release(const ToolEvent &e) override
    {
        if (!m_active) {
            return;
        }
        sample(e);
        m_active = false;
        if (m_color.isValid() && m_color.alpha() > 0) {
            editor()->addRecentColor(m_color);
        }
        refresh();
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        Q_UNUSED(t);
        if (!m_active || !m_color.isValid()) {
            return;
        }
        p.save();
        p.setRenderHint(QPainter::Antialiasing);
        const qreal r = Theme::instance()->touch() ? 64 : 46;
        const QPointF c = m_view + QPointF(0, Theme::instance()->touch() ? -80 : 0);
        QPainterPath ring;
        ring.addEllipse(c, r, r);
        ring.addEllipse(c, r - 14, r - 14);
        p.setPen(Qt::NoPen);
        QPainterPath top;
        top.addRect(QRectF(c.x() - r, c.y() - r, 2 * r, r));
        QPainterPath bottom;
        bottom.addRect(QRectF(c.x() - r, c.y(), 2 * r, r));
        QColor now = m_color;
        now.setAlpha(255);
        QColor was = m_old;
        was.setAlpha(255);
        p.setBrush(now);
        p.drawPath(ring.intersected(top));
        p.setBrush(was);
        p.drawPath(ring.intersected(bottom));
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(QColor(0, 0, 0, 90), 1.0));
        p.drawEllipse(c, r + 0.5, r + 0.5);
        p.setPen(QPen(QColor(255, 255, 255, 160), 1.0));
        p.drawEllipse(c, r - 14.5, r - 14.5);
        p.restore();
    }

private:
    void sample(const ToolEvent &e)
    {
        m_view = e.viewPos;
        const QColor c = sampleColor(editor(), e.pos, m_merged, m_radius);
        if (!c.isValid()) {
            refresh();
            return;
        }
        m_color = c;
        QColor solid = c;
        solid.setAlpha(255);
        if (e.modifiers & Qt::AltModifier) {
            editor()->setBackground(solid);
        } else {
            editor()->setForeground(solid);
        }
        refresh();
    }

    int m_radius = 0;
    bool m_merged = true;
    bool m_active = false;
    QColor m_color;
    QColor m_old;
    QPointF m_view;
};

}

void registerNavigationTools(Editor *editor)
{
    editor->addTool(new MoveTool(editor));
    editor->addTool(new EyedropperTool(editor));
    editor->addTool(new HandTool(editor));
    editor->addTool(new ZoomTool(editor));
}

}
