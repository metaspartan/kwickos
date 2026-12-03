#include "canvasview.h"
#include "core/document.h"
#include "core/filters.h"
#include "core/selectionops.h"
#include "editor.h"
#include "ops.h"
#include "theme.h"
#include "tools.h"
#include "tools_select_draw.h"
#include "widgets.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QElapsedTimer>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QPainter>
#include <QPainterPath>
#include <QTimer>
#include <cmath>
#include <cstring>

namespace kp {

namespace {

QImage shiftMask(const QImage &mask, const QPoint &offset)
{
    QImage out(mask.size(), QImage::Format_Grayscale8);
    out.fill(0);
    const int w = mask.width();
    const int h = mask.height();
    const int x0 = std::max(0, offset.x());
    const int x1 = std::min(w, w + offset.x());
    if (x1 <= x0) {
        return out;
    }
    for (int y = 0; y < h; ++y) {
        const int sy = y - offset.y();
        if (sy < 0 || sy >= h) {
            continue;
        }
        std::memcpy(out.scanLine(y) + x0, mask.constScanLine(sy) + (x0 - offset.x()), static_cast<size_t>(x1 - x0));
    }
    return out;
}

class SelectTool : public Tool {
public:
    SelectTool(Editor *editor, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group, bool canMove, bool feather)
        : Tool(editor, id, name, icon, shortcut, group)
        , m_canMove(canMove)
        , m_hasFeather(feather)
    {
        m_mode = overlay::load(id, QStringLiteral("mode"), 0).toInt();
        m_feather = overlay::load(id, QStringLiteral("feather"), 0).toInt();
        m_antialias = overlay::load(id, QStringLiteral("antialias"), true).toBool();
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

protected:
    int effectiveMode(Qt::KeyboardModifiers mods) const
    {
        const bool shift = mods & Qt::ShiftModifier;
        const bool alt = mods & Qt::AltModifier;
        if (shift && alt) {
            return 3;
        }
        if (shift) {
            return 1;
        }
        if (alt) {
            return 2;
        }
        return m_mode;
    }

    void addModeOptions(QHBoxLayout *l, QWidget *parent)
    {
        auto *seg = new Segmented({tr("New"), tr("Add"), tr("Subtract"), tr("Intersect")}, {}, parent);
        seg->setToolTips({tr("Replace the selection"), tr("Add to the selection (Shift)"), tr("Subtract from the selection (Alt)"),
                          tr("Intersect with the selection (Shift+Alt)")});
        seg->setCurrent(m_mode);
        connect(seg, &Segmented::changed, this, [this](int i) {
            m_mode = i;
            overlay::save(id(), QStringLiteral("mode"), i);
        });
        l->addWidget(seg);
        if (m_hasFeather) {
            l->addWidget(separatorLine(parent));
            auto *feather = new SliderField(tr("Feather"), 0, 250, m_feather, tr(" px"), parent);
            feather->setSliderWidth(Theme::instance()->touch() ? 120 : 90);
            connect(feather, &SliderField::valueChanged, this, [this](int v) {
                m_feather = v;
                overlay::save(id(), QStringLiteral("feather"), v);
            });
            l->addWidget(feather);
            auto *aa = new QCheckBox(tr("Anti-alias"), parent);
            aa->setChecked(m_antialias);
            connect(aa, &QCheckBox::toggled, this, [this](bool on) {
                m_antialias = on;
                overlay::save(id(), QStringLiteral("antialias"), on);
            });
            l->addWidget(aa);
        }
    }

    bool beginMove(const ToolEvent &e)
    {
        Document *d = doc();
        if (!m_canMove || !d || !d->hasSelection() || e.modifiers != Qt::NoModifier || m_mode != 0) {
            return false;
        }
        const QPoint p(int(std::floor(e.pos.x())), int(std::floor(e.pos.y())));
        if (!d->selection().rect().contains(p) || d->selection().constScanLine(p.y())[p.x()] < 128) {
            return false;
        }
        m_moving = true;
        m_moveStart = e.pos;
        m_moveOffset = QPoint();
        m_movePath = maskOutline(d->selection());
        return true;
    }

    void updateMove(const ToolEvent &e)
    {
        QPointF delta = e.pos - m_moveStart;
        if (e.modifiers & Qt::ShiftModifier) {
            if (std::fabs(delta.x()) > std::fabs(delta.y())) {
                delta.setY(0);
            } else {
                delta.setX(0);
            }
        }
        m_moveOffset = QPoint(int(std::lround(delta.x())), int(std::lround(delta.y())));
        refresh();
    }

    void endMove()
    {
        m_moving = false;
        Document *d = doc();
        if (d && d->hasSelection() && !m_moveOffset.isNull()) {
            d->changeSelection(shiftMask(d->selection(), m_moveOffset), tr("Move Selection"));
        }
        m_movePath = QPainterPath();
        m_moveOffset = QPoint();
        refresh();
    }

    void paintMove(QPainter &p, const QTransform &t)
    {
        if (m_moving && !m_movePath.isEmpty()) {
            overlay::ants(p, t.map(m_movePath.translated(m_moveOffset)));
        }
    }

    void apply(QImage mask, int mode, const QString &text, bool useFeather)
    {
        Document *d = doc();
        if (!d) {
            return;
        }
        if (useFeather && m_hasFeather && m_feather > 0) {
            mask = featherMask(mask, m_feather);
        }
        ops::combineSelection(d, mask, mode, text);
    }

    void deselectIfNew(int mode)
    {
        Document *d = doc();
        if (mode == 0 && d && d->hasSelection()) {
            ops::deselect(d);
        }
    }

    bool m_canMove;
    bool m_hasFeather;
    int m_mode = 0;
    int m_feather = 0;
    bool m_antialias = true;
    bool m_moving = false;
    QPointF m_moveStart;
    QPoint m_moveOffset;
    QPainterPath m_movePath;
};

class MarqueeTool : public SelectTool {
public:
    MarqueeTool(Editor *editor, bool ellipse)
        : SelectTool(editor, ellipse ? QStringLiteral("marquee-ellipse") : QStringLiteral("marquee-rect"), ellipse ? tr("Ellipse Select") : tr("Rectangle Select"),
                     ellipse ? QStringLiteral("marquee-ellipse") : QStringLiteral("marquee-rect"), QKeySequence(Qt::Key_M), QStringLiteral("marquee"), true, true)
        , m_ellipse(ellipse)
    {
        m_style = overlay::load(id(), QStringLiteral("style"), 0).toInt();
        m_fixedW = overlay::load(id(), QStringLiteral("width"), 1.0).toDouble();
        m_fixedH = overlay::load(id(), QStringLiteral("height"), 1.0).toDouble();
    }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        addModeOptions(l, w);
        l->addWidget(separatorLine(w));
        l->addWidget(caption(tr("Style"), w));
        auto *style = comboBox({tr("Normal"), tr("Fixed Ratio"), tr("Fixed Size")}, w);
        style->setCurrentIndex(m_style);
        l->addWidget(style);
        auto *fw = new QDoubleSpinBox(w);
        auto *fh = new QDoubleSpinBox(w);
        auto *wl = caption(tr("W"), w);
        auto *hl = caption(tr("H"), w);
        for (QDoubleSpinBox *s : {fw, fh}) {
            s->setRange(0.01, 100000);
            s->setDecimals(2);
            s->setKeyboardTracking(false);
            s->setFixedWidth(Theme::instance()->touch() ? 96 : 76);
        }
        fw->setValue(m_fixedW);
        fh->setValue(m_fixedH);
        l->addWidget(wl);
        l->addWidget(fw);
        l->addWidget(hl);
        l->addWidget(fh);
        auto sync = [this, fw, fh, wl, hl] {
            const bool on = m_style != 0;
            for (QWidget *x : std::initializer_list<QWidget *>{fw, fh, wl, hl}) {
                x->setEnabled(on);
            }
            fw->setDecimals(m_style == 2 ? 0 : 2);
            fh->setDecimals(m_style == 2 ? 0 : 2);
            fw->setSuffix(m_style == 2 ? tr(" px") : QString());
            fh->setSuffix(m_style == 2 ? tr(" px") : QString());
        };
        sync();
        connect(style, &QComboBox::currentIndexChanged, this, [this, sync, fw, fh](int i) {
            m_style = i;
            overlay::save(id(), QStringLiteral("style"), i);
            if (i == 2 && fw->value() < 2 && fh->value() < 2) {
                fw->setValue(512);
                fh->setValue(512);
            }
            sync();
        });
        connect(fw, &QDoubleSpinBox::valueChanged, this, [this](double v) {
            m_fixedW = v;
            overlay::save(id(), QStringLiteral("width"), v);
        });
        connect(fh, &QDoubleSpinBox::valueChanged, this, [this](double v) {
            m_fixedH = v;
            overlay::save(id(), QStringLiteral("height"), v);
        });
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        if (!doc() || e.button != Qt::LeftButton) {
            return;
        }
        if (beginMove(e)) {
            return;
        }
        m_pressMode = effectiveMode(e.modifiers);
        m_start = canvas() ? canvas()->snap(e.pos) : e.pos;
        m_end = m_start;
        m_pressView = e.viewPos;
        m_dragging = true;
        m_moved = m_style == 2;
        m_mods = e.modifiers;
        refresh();
    }

    void move(const ToolEvent &e) override
    {
        if (m_moving) {
            updateMove(e);
            return;
        }
        if (!m_dragging) {
            return;
        }
        m_end = canvas() ? canvas()->snap(e.pos) : e.pos;
        m_mods = e.modifiers;
        m_cursorView = e.viewPos;
        if (QLineF(e.viewPos, m_pressView).length() >= 3.0) {
            m_moved = true;
        }
        refresh();
    }

    void release(const ToolEvent &e) override
    {
        if (m_moving) {
            endMove();
            return;
        }
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        m_end = canvas() ? canvas()->snap(e.pos) : e.pos;
        if (!m_moved) {
            deselectIfNew(m_pressMode);
            refresh();
            return;
        }
        const QRectF r = currentRect();
        if (r.width() < 0.5 || r.height() < 0.5) {
            deselectIfNew(m_pressMode);
            refresh();
            return;
        }
        QPainterPath path;
        if (m_ellipse) {
            path.addEllipse(r);
        } else {
            path.addRect(r);
        }
        apply(pathToMask(doc()->size(), path, m_antialias), m_pressMode, m_ellipse ? tr("Ellipse Select") : tr("Rectangle Select"), true);
        refresh();
    }

    bool key(QKeyEvent *event) override
    {
        if (event->key() == Qt::Key_Escape && (m_dragging || m_moving)) {
            m_dragging = false;
            m_moving = false;
            m_movePath = QPainterPath();
            refresh();
            return true;
        }
        return false;
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        paintMove(p, t);
        if (!m_dragging || !m_moved) {
            return;
        }
        const QRectF r = currentRect();
        QPainterPath path;
        if (m_ellipse) {
            path.addEllipse(r);
        } else {
            path.addRect(r);
        }
        overlay::ants(p, t.map(path));
        if (canvas()) {
            overlay::bubble(p, m_cursorView.isNull() ? t.map(r.bottomRight()) : m_cursorView,
                            QStringLiteral("%1 × %2").arg(int(std::lround(r.width()))).arg(int(std::lround(r.height()))), QRectF(canvas()->rect()));
        }
    }

private:
    QRectF currentRect() const
    {
        const bool shift = m_mods & Qt::ShiftModifier;
        const bool alt = m_mods & Qt::AltModifier;
        if (m_style == 2) {
            const qreal w = std::max(1.0, std::round(m_fixedW));
            const qreal h = std::max(1.0, std::round(m_fixedH));
            if (alt) {
                return QRectF(m_end.x() - w / 2.0, m_end.y() - h / 2.0, w, h);
            }
            return QRectF(std::round(m_end.x()), std::round(m_end.y()), w, h);
        }
        qreal dx = m_end.x() - m_start.x();
        qreal dy = m_end.y() - m_start.y();
        if (m_style == 1) {
            const qreal ratio = m_fixedW / std::max(0.01, m_fixedH);
            if (std::fabs(dx) / ratio > std::fabs(dy)) {
                dy = std::copysign(std::fabs(dx) / ratio, dy == 0 ? 1.0 : dy);
            } else {
                dx = std::copysign(std::fabs(dy) * ratio, dx == 0 ? 1.0 : dx);
            }
        } else if (shift && m_moved) {
            const qreal d = std::max(std::fabs(dx), std::fabs(dy));
            dx = std::copysign(d, dx == 0 ? 1.0 : dx);
            dy = std::copysign(d, dy == 0 ? 1.0 : dy);
        }
        QRectF r;
        if (alt) {
            r = QRectF(m_start.x() - dx, m_start.y() - dy, 2 * dx, 2 * dy).normalized();
        } else {
            r = QRectF(m_start, QPointF(m_start.x() + dx, m_start.y() + dy)).normalized();
        }
        if (!m_ellipse) {
            r = QRectF(QPointF(std::round(r.left()), std::round(r.top())), QPointF(std::round(r.right()), std::round(r.bottom())));
        }
        return r;
    }

    bool m_ellipse;
    int m_style = 0;
    double m_fixedW = 1.0;
    double m_fixedH = 1.0;
    bool m_dragging = false;
    bool m_moved = false;
    int m_pressMode = 0;
    QPointF m_start;
    QPointF m_end;
    QPointF m_pressView;
    QPointF m_cursorView;
    Qt::KeyboardModifiers m_mods;
};

class LassoTool : public SelectTool {
public:
    explicit LassoTool(Editor *editor)
        : SelectTool(editor, QStringLiteral("lasso"), tr("Lasso"), QStringLiteral("lasso"), QKeySequence(Qt::Key_L), QStringLiteral("lasso"), true, true)
    {
    }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        addModeOptions(l, w);
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        if (!doc() || e.button != Qt::LeftButton) {
            return;
        }
        if (beginMove(e)) {
            return;
        }
        m_pressMode = effectiveMode(e.modifiers);
        m_points.clear();
        m_points.append(e.pos);
        m_pressView = e.viewPos;
        m_lastView = e.viewPos;
        m_dragging = true;
    }

    void move(const ToolEvent &e) override
    {
        if (m_moving) {
            updateMove(e);
            return;
        }
        if (!m_dragging) {
            return;
        }
        if (QLineF(e.viewPos, m_lastView).length() >= 1.5) {
            m_points.append(e.pos);
            m_lastView = e.viewPos;
            refresh();
        }
    }

    void release(const ToolEvent &e) override
    {
        if (m_moving) {
            endMove();
            return;
        }
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        m_points.append(e.pos);
        if (m_points.size() < 3 || QLineF(e.viewPos, m_pressView).length() < 3.0) {
            deselectIfNew(m_pressMode);
            m_points.clear();
            refresh();
            return;
        }
        QPainterPath path;
        path.addPolygon(m_points);
        path.closeSubpath();
        path.setFillRule(Qt::WindingFill);
        apply(pathToMask(doc()->size(), path, m_antialias), m_pressMode, tr("Lasso"), true);
        m_points.clear();
        refresh();
    }

    bool key(QKeyEvent *event) override
    {
        if (event->key() == Qt::Key_Escape && m_dragging) {
            m_dragging = false;
            m_points.clear();
            refresh();
            return true;
        }
        return false;
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        paintMove(p, t);
        if (!m_dragging || m_points.size() < 2) {
            return;
        }
        QPainterPath path;
        path.addPolygon(t.map(m_points));
        overlay::ants(p, path);
        p.save();
        p.setRenderHint(QPainter::Antialiasing);
        QPen pen(QColor(255, 255, 255, 120), 1.0, Qt::DotLine);
        p.setPen(pen);
        p.drawLine(t.map(m_points.last()), t.map(m_points.first()));
        p.restore();
    }

private:
    QPolygonF m_points;
    bool m_dragging = false;
    int m_pressMode = 0;
    QPointF m_pressView;
    QPointF m_lastView;
};

class PolygonLassoTool : public SelectTool {
public:
    explicit PolygonLassoTool(Editor *editor)
        : SelectTool(editor, QStringLiteral("lasso-polygon"), tr("Polygon Lasso"), QStringLiteral("lasso-polygon"), QKeySequence(Qt::Key_L), QStringLiteral("lasso"), true, true)
    {
    }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        addModeOptions(l, w);
        l->addWidget(separatorLine(w));
        l->addWidget(caption(tr("Click to add points, double-click or press Return to close"), w));
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        if (!doc() || e.button != Qt::LeftButton) {
            return;
        }
        if (m_points.isEmpty()) {
            if (beginMove(e)) {
                return;
            }
            m_pressMode = effectiveMode(e.modifiers);
        } else if (m_points.size() >= 3 && canvas() && QLineF(canvas()->mapToView(m_points.first()), e.viewPos).length() <= overlay::hitSize()) {
            close();
            return;
        }
        QPointF pt = canvas() ? canvas()->snap(e.pos) : e.pos;
        if (!m_points.isEmpty() && (e.modifiers & Qt::ShiftModifier)) {
            pt = constrain(m_points.last(), pt);
        }
        m_points.append(pt);
        m_hover = pt;
        refresh();
    }

    void move(const ToolEvent &e) override
    {
        if (m_moving) {
            updateMove(e);
            return;
        }
        hover(e);
    }

    void release(const ToolEvent &e) override
    {
        Q_UNUSED(e);
        if (m_moving) {
            endMove();
        }
    }

    void hover(const ToolEvent &e) override
    {
        if (m_points.isEmpty()) {
            return;
        }
        m_hover = canvas() ? canvas()->snap(e.pos) : e.pos;
        if (e.modifiers & Qt::ShiftModifier) {
            m_hover = constrain(m_points.last(), m_hover);
        }
        refresh();
    }

    void doubleClick(const ToolEvent &e) override
    {
        Q_UNUSED(e);
        if (m_points.size() >= 2 && QLineF(m_points.last(), m_points.at(m_points.size() - 2)).length() < 1e-6) {
            m_points.removeLast();
        }
        close();
    }

    bool key(QKeyEvent *event) override
    {
        if (m_points.isEmpty()) {
            return false;
        }
        switch (event->key()) {
        case Qt::Key_Return:
        case Qt::Key_Enter:
            close();
            return true;
        case Qt::Key_Backspace:
        case Qt::Key_Delete:
            m_points.removeLast();
            refresh();
            return true;
        case Qt::Key_Escape:
            cancel();
            return true;
        default:
            return false;
        }
    }

    bool hasPendingEdit() const override { return !m_points.isEmpty(); }
    void commit() override { close(); }
    void cancel() override
    {
        m_points.clear();
        refresh();
    }
    void deactivate() override { cancel(); }
    void documentChanged() override { m_points.clear(); }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        paintMove(p, t);
        if (m_points.isEmpty()) {
            return;
        }
        QPolygonF poly = t.map(m_points);
        QPainterPath path;
        path.addPolygon(poly);
        path.lineTo(t.map(m_hover));
        overlay::ants(p, path);
        p.save();
        p.setRenderHint(QPainter::Antialiasing);
        p.setPen(QPen(QColor(255, 255, 255, 110), 1.0, Qt::DotLine));
        p.drawLine(t.map(m_hover), poly.first());
        p.restore();
        for (int i = 0; i < poly.size(); ++i) {
            overlay::handle(p, poly.at(i), i == 0);
        }
    }

private:
    static QPointF constrain(const QPointF &from, const QPointF &to)
    {
        const QPointF d = to - from;
        const qreal len = std::hypot(d.x(), d.y());
        const qreal ang = std::round(std::atan2(d.y(), d.x()) / (M_PI / 4.0)) * (M_PI / 4.0);
        return from + QPointF(std::cos(ang), std::sin(ang)) * len;
    }

    void close()
    {
        if (m_points.size() >= 3 && doc()) {
            QPainterPath path;
            path.addPolygon(m_points);
            path.closeSubpath();
            apply(pathToMask(doc()->size(), path, m_antialias), m_pressMode, tr("Polygon Lasso"), true);
        }
        m_points.clear();
        refresh();
    }

    QPolygonF m_points;
    QPointF m_hover;
    int m_pressMode = 0;
};

QImage sampleSource(Editor *editor, bool all)
{
    Document *d = editor->document();
    CanvasView *c = editor->canvas();
    if (!d || !c) {
        return QImage();
    }
    if (!all && d->active() && d->active()->isPixel()) {
        return d->active()->image;
    }
    return c->merged();
}

class WandTool : public SelectTool {
public:
    explicit WandTool(Editor *editor)
        : SelectTool(editor, QStringLiteral("wand"), tr("Magic Wand"), QStringLiteral("wand"), QKeySequence(Qt::Key_W), QStringLiteral("wand"), false, false)
    {
        m_tolerance = overlay::load(id(), QStringLiteral("tolerance"), 32).toInt();
        m_contiguous = overlay::load(id(), QStringLiteral("contiguous"), true).toBool();
        m_all = overlay::load(id(), QStringLiteral("all"), true).toBool();
    }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        addModeOptions(l, w);
        l->addWidget(separatorLine(w));
        auto *tol = new SliderField(tr("Tolerance"), 0, 255, m_tolerance, QString(), w);
        connect(tol, &SliderField::valueChanged, this, [this](int v) {
            m_tolerance = v;
            overlay::save(id(), QStringLiteral("tolerance"), v);
        });
        l->addWidget(tol);
        auto *aa = new QCheckBox(tr("Anti-alias"), w);
        aa->setChecked(m_antialias);
        connect(aa, &QCheckBox::toggled, this, [this](bool on) {
            m_antialias = on;
            overlay::save(id(), QStringLiteral("antialias"), on);
        });
        l->addWidget(aa);
        auto *cont = new QCheckBox(tr("Contiguous"), w);
        cont->setChecked(m_contiguous);
        connect(cont, &QCheckBox::toggled, this, [this](bool on) {
            m_contiguous = on;
            overlay::save(id(), QStringLiteral("contiguous"), on);
        });
        l->addWidget(cont);
        auto *all = new QCheckBox(tr("Sample All Layers"), w);
        all->setChecked(m_all);
        connect(all, &QCheckBox::toggled, this, [this](bool on) {
            m_all = on;
            overlay::save(id(), QStringLiteral("all"), on);
        });
        l->addWidget(all);
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        Document *d = doc();
        if (!d || e.button != Qt::LeftButton) {
            return;
        }
        const QPoint p(int(std::floor(e.pos.x())), int(std::floor(e.pos.y())));
        const int mode = effectiveMode(e.modifiers);
        if (!d->bounds().contains(p)) {
            deselectIfNew(mode);
            return;
        }
        const QImage src = sampleSource(editor(), m_all);
        if (src.isNull()) {
            return;
        }
        apply(magicWand(src, p, m_tolerance, m_contiguous, m_antialias), mode, tr("Magic Wand"), false);
    }

    QCursor cursor() const override { return Qt::PointingHandCursor; }

private:
    int m_tolerance = 32;
    bool m_contiguous = true;
    bool m_all = true;
};

class QuickSelectTool : public SelectTool {
public:
    explicit QuickSelectTool(Editor *editor)
        : SelectTool(editor, QStringLiteral("quick-select"), tr("Quick Selection"), QStringLiteral("quick-select"), QKeySequence(Qt::Key_W), QStringLiteral("wand"), false, false)
    {
        m_size = overlay::load(id(), QStringLiteral("size"), 30).toInt();
        m_tolerance = overlay::load(id(), QStringLiteral("tolerance"), 40).toInt();
        m_all = overlay::load(id(), QStringLiteral("all"), true).toBool();
        m_timer.setSingleShot(true);
        m_timer.setInterval(30);
        connect(&m_timer, &QTimer::timeout, this, [this] { process(); });
    }

    qreal brushRadius() const override { return m_size / 2.0; }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        auto *l = optionsLayout(w);
        addModeOptions(l, w);
        l->addWidget(separatorLine(w));
        m_sizeField = new SliderField(tr("Size"), 2, 500, m_size, tr(" px"), w);
        connect(m_sizeField, &SliderField::valueChanged, this, [this](int v) {
            m_size = v;
            overlay::save(id(), QStringLiteral("size"), v);
            refresh();
        });
        l->addWidget(m_sizeField);
        auto *tol = new SliderField(tr("Tolerance"), 0, 255, m_tolerance, QString(), w);
        connect(tol, &SliderField::valueChanged, this, [this](int v) {
            m_tolerance = v;
            overlay::save(id(), QStringLiteral("tolerance"), v);
        });
        l->addWidget(tol);
        auto *all = new QCheckBox(tr("Sample All Layers"), w);
        all->setChecked(m_all);
        connect(all, &QCheckBox::toggled, this, [this](bool on) {
            m_all = on;
            overlay::save(id(), QStringLiteral("all"), on);
        });
        l->addWidget(all);
        l->addStretch(1);
        return w;
    }

    void press(const ToolEvent &e) override
    {
        Document *d = doc();
        if (!d || e.button != Qt::LeftButton) {
            return;
        }
        m_source = sampleSource(editor(), m_all);
        if (m_source.isNull()) {
            return;
        }
        m_pressMode = effectiveMode(e.modifiers);
        if (m_pressMode == 0 && d->hasSelection()) {
            m_pressMode = 1;
        }
        m_working = QImage(d->size(), QImage::Format_Grayscale8);
        m_working.fill(0);
        m_factor = std::max(1, int(std::ceil(std::max(d->size().width(), d->size().height()) / 2048.0)));
        m_display = QImage((d->size().width() + m_factor - 1) / m_factor, (d->size().height() + m_factor - 1) / m_factor, QImage::Format_Indexed8);
        QColor tint = m_pressMode == 2 ? QColor(235, 70, 70) : Theme::instance()->accent();
        QList<QRgb> table;
        table.reserve(256);
        for (int i = 0; i < 256; ++i) {
            const int a = i * 110 / 255;
            table.append(qPremultiply(qRgba(tint.red(), tint.green(), tint.blue(), a)));
        }
        m_display.setColorTable(table);
        m_display.fill(0);
        m_pending.clear();
        m_prevTail = QPoint();
        m_last = QPoint(int(e.pos.x()), int(e.pos.y()));
        m_pending.append(m_last);
        m_active = true;
        m_clock.start();
        process();
    }

    void move(const ToolEvent &e) override
    {
        if (!m_active) {
            return;
        }
        const QPoint p(int(e.pos.x()), int(e.pos.y()));
        if (QLineF(p, m_last).length() < std::max(1.0, m_size / 8.0)) {
            return;
        }
        m_pending.append(p);
        m_last = p;
        if (m_clock.elapsed() >= 25) {
            process();
        } else if (!m_timer.isActive()) {
            m_timer.start();
        }
    }

    void release(const ToolEvent &e) override
    {
        Q_UNUSED(e);
        if (!m_active) {
            return;
        }
        m_timer.stop();
        process();
        m_active = false;
        const QImage result = m_working;
        clear();
        if (maskBounds(result).isEmpty()) {
            refresh();
            return;
        }
        apply(result, m_pressMode, tr("Quick Selection"), false);
        refresh();
    }

    void cancel() override
    {
        m_timer.stop();
        m_active = false;
        clear();
        refresh();
    }

    void deactivate() override { cancel(); }
    void documentChanged() override { cancel(); }

    bool key(QKeyEvent *event) override
    {
        if (event->key() == Qt::Key_BracketLeft || event->key() == Qt::Key_BracketRight) {
            const int step = std::max(1, m_size / 10);
            m_size = std::clamp(m_size + (event->key() == Qt::Key_BracketRight ? step : -step), 2, 500);
            overlay::save(id(), QStringLiteral("size"), m_size);
            if (m_sizeField) {
                m_sizeField->setValue(m_size);
            }
            refresh();
            return true;
        }
        if (event->key() == Qt::Key_Escape && m_active) {
            cancel();
            return true;
        }
        return false;
    }

    void paintOverlay(QPainter &p, const QTransform &t) override
    {
        if (!m_active || m_display.isNull()) {
            return;
        }
        p.save();
        p.setTransform(QTransform::fromScale(m_factor, m_factor) * t);
        p.setRenderHint(QPainter::SmoothPixmapTransform, true);
        const QRectF vis = (QTransform::fromScale(m_factor, m_factor) * t).inverted().mapRect(QRectF(canvas()->rect())).adjusted(-2, -2, 2, 2);
        const QRect src = vis.toAlignedRect().intersected(m_display.rect());
        if (!src.isEmpty()) {
            p.drawImage(QRectF(src), m_display.copy(src).convertToFormat(QImage::Format_ARGB32_Premultiplied), QRectF(0, 0, src.width(), src.height()));
        }
        p.restore();
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

private:
    void clear()
    {
        m_working = QImage();
        m_display = QImage();
        m_source = QImage();
        m_pending.clear();
    }

    void process()
    {
        m_clock.restart();
        if (m_pending.isEmpty() || m_source.isNull() || m_working.isNull()) {
            return;
        }
        QList<QPoint> pts = m_pending;
        m_pending.clear();
        if (!m_prevTail.isNull() && m_active && pts.size() >= 1) {
            pts.prepend(m_prevTail);
        }
        m_prevTail = pts.last();
        const int radius = std::max(1, m_size / 2);
        const int margin = std::clamp(radius * 6, 128, 768);
        QRect bound(pts.first(), QSize(1, 1));
        for (const QPoint &p : pts) {
            bound |= QRect(p, QSize(1, 1));
        }
        const QRect crop = bound.adjusted(-margin, -margin, margin, margin).intersected(m_working.rect());
        if (crop.isEmpty()) {
            return;
        }
        QList<QPoint> local;
        local.reserve(pts.size());
        for (const QPoint &p : pts) {
            local.append(p - crop.topLeft());
        }
        const QImage region = quickSelect(m_source.copy(crop), local, radius, m_tolerance, QImage());
        for (int y = 0; y < crop.height(); ++y) {
            const uchar *s = region.constScanLine(y);
            uchar *d = m_working.scanLine(crop.top() + y) + crop.left();
            for (int x = 0; x < crop.width(); ++x) {
                d[x] = std::max(d[x], s[x]);
            }
        }
        const int f = m_factor;
        const QRect dr(crop.left() / f, crop.top() / f, crop.width() / f + 2, crop.height() / f + 2);
        const QRect drc = dr.intersected(m_display.rect());
        for (int y = drc.top(); y <= drc.bottom(); ++y) {
            const int sy = std::min(m_working.height() - 1, y * f + f / 2);
            const uchar *s = m_working.constScanLine(sy);
            uchar *d = m_display.scanLine(y);
            for (int x = drc.left(); x <= drc.right(); ++x) {
                d[x] = s[std::min(m_working.width() - 1, x * f + f / 2)];
            }
        }
        refresh();
    }

    int m_size = 30;
    int m_tolerance = 40;
    bool m_all = true;
    bool m_active = false;
    int m_pressMode = 1;
    int m_factor = 1;
    QImage m_source;
    QImage m_working;
    QImage m_display;
    QList<QPoint> m_pending;
    QPoint m_last;
    QPoint m_prevTail;
    QTimer m_timer;
    QElapsedTimer m_clock;
    SliderField *m_sizeField = nullptr;
};

}

void registerSelectionTools(Editor *editor)
{
    editor->addTool(new MarqueeTool(editor, false));
    editor->addTool(new MarqueeTool(editor, true));
    editor->addTool(new LassoTool(editor));
    editor->addTool(new PolygonLassoTool(editor));
    editor->addTool(new QuickSelectTool(editor));
    editor->addTool(new WandTool(editor));
}

}
