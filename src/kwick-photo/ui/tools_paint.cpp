#include "brush.h"
#include <QNativeGestureEvent>
#include <QTouchEvent>

#include "canvasview.h"
#include "core/document.h"
#include "core/selectionops.h"
#include "editor.h"
#include "theme.h"
#include "widgets.h"

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QHBoxLayout>
#include <QLabel>
#include <QPainter>
#include <QSettings>
#include <QTimer>
#include <QtConcurrent/QtConcurrentMap>
#include <cmath>
#include <vector>

namespace kp {

namespace {

QString trp(const char *text)
{
    return QCoreApplication::translate("PaintTools", text);
}

quint32 premul(const QColor &c)
{
    return qPremultiply(c.rgba());
}

void drawSourceMarker(QPainter &p, const QPointF &view, qreal radius)
{
    p.save();
    p.setRenderHint(QPainter::Antialiasing);
    p.setBrush(Qt::NoBrush);
    const qreal r = std::max<qreal>(radius, 4.0);
    p.setPen(QPen(QColor(0, 0, 0, 150), 1.0));
    p.drawEllipse(view, r + 0.5, r + 0.5);
    p.setPen(QPen(QColor(255, 255, 255, 210), 1.0, Qt::DashLine));
    p.drawEllipse(view, r - 0.5, r - 0.5);
    p.setPen(QPen(QColor(255, 255, 255, 230), 1.5));
    p.drawLine(view + QPointF(-6, 0), view + QPointF(6, 0));
    p.drawLine(view + QPointF(0, -6), view + QPointF(0, 6));
    p.restore();
}

class PaintTool : public StrokeTool {
public:
    enum Kind {
        Brush,
        Pencil,
        Eraser,
    };

    PaintTool(Editor *editor, Kind kind, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group,
              const BrushSettings &defaults, int options)
        : StrokeTool(editor, id, name, icon, shortcut, group, defaults, options)
        , m_kind(kind)
    {
    }

protected:
    bool startStroke(const ToolEvent &event) override
    {
        if (!StrokeTool::startStroke(event)) {
            return false;
        }
        m_cov.reset(m_edit.target().size());
        m_erase = m_kind == Eraser && !m_edit.isMask();
        QColor c = m_kind == Eraser ? editor()->background() : editor()->foreground();
        c = m_edit.paintColor(c);
        m_color = premul(c);
        if (m_kind != Eraser) {
            editor()->addRecentColor(editor()->foreground());
        }
        return true;
    }

    void stampDab(const DabPoint &dab, QRect &dirty) override
    {
        const bool aliased = m_kind == Pencil;
        const qreal hard = aliased ? 1.0 : m_s.hardness / 100.0;
        QPointF c = dab.pos;
        if (aliased) {
            const qreal r = radiusFor(dab.pressure);
            if (std::fmod(std::round(r * 2.0), 2.0) != 0.0) {
                c = QPointF(std::floor(c.x()) + 0.5, std::floor(c.y()) + 0.5);
            } else {
                c = QPointF(std::round(c.x()), std::round(c.y()));
            }
        }
        dirty |= m_cov.stamp(c, radiusFor(dab.pressure), hard, flowFor(dab.pressure), aliased);
    }

    void flushDirty(const QRect &dirty) override
    {
        compositeCoverage(m_edit.base(), m_edit.target(), m_cov, dirty, m_s.opacity / 100.0f, m_erase ? PaintMode::Erase : PaintMode::Paint, m_color);
        StrokeTool::flushDirty(dirty);
    }

    void finishStroke() override
    {
        StrokeTool::finishStroke();
        m_cov.release();
    }

    void abortStroke() override
    {
        StrokeTool::abortStroke();
        m_cov.release();
    }

    QCursor cursor() const override { return Qt::CrossCursor; }

private:
    Kind m_kind;
    Coverage m_cov;
    quint32 m_color = 0xff000000u;
    bool m_erase = false;
};

class CloneTool : public StrokeTool {
public:
    CloneTool(Editor *editor, bool heal, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group,
              const BrushSettings &defaults, int options)
        : StrokeTool(editor, id, name, icon, shortcut, group, defaults, options)
        , m_heal(heal)
    {
        QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
        settings.beginGroup(QStringLiteral("tools/") + id);
        m_aligned = settings.value(QStringLiteral("aligned"), true).toBool();
        m_sampleAll = settings.value(QStringLiteral("sampleAll"), false).toBool();
    }

    void press(const ToolEvent &event) override
    {
        if (event.modifiers & Qt::AltModifier) {
            m_source = event.pos;
            m_hasSource = true;
            m_offsetSet = false;
            editor()->status(trp("Source set. Paint to copy from it."));
            refresh();
            return;
        }
        if (!m_hasSource && event.button == Qt::LeftButton) {
            editor()->status(trp("Alt-click to choose where to copy from"));
            return;
        }
        StrokeTool::press(event);
    }

    void hover(const ToolEvent &event) override
    {
        StrokeTool::hover(event);
        refresh();
    }

    void documentChanged() override
    {
        m_hasSource = false;
        m_offsetSet = false;
    }

    void paintOverlay(QPainter &painter, const QTransform &docToView) override
    {
        if (!m_hasSource || !canvas()) {
            return;
        }
        QPointF src = m_source;
        if (m_stroking || (m_aligned && m_offsetSet)) {
            src = m_hover + QPointF(m_offset);
        }
        drawSourceMarker(painter, docToView.map(src), brushRadius() * canvas()->zoom());
    }

protected:
    bool altSamples() const override { return false; }

    bool startStroke(const ToolEvent &event) override
    {
        if (!StrokeTool::startStroke(event)) {
            return false;
        }
        if (!m_aligned || !m_offsetSet) {
            m_offset = (m_source - event.pos).toPoint();
            m_offsetSet = true;
        }
        if (m_sampleAll && canvas() && !m_edit.isMask()) {
            m_sourceImage = canvas()->merged().copy();
        } else {
            m_sourceImage = m_edit.base();
        }
        m_cov.reset(m_edit.target().size());
        m_blur = std::max(2, int(std::lround(m_s.size / 6.0)));
        return true;
    }

    void stampDab(const DabPoint &dab, QRect &dirty) override
    {
        dirty |= m_cov.stamp(dab.pos, radiusFor(dab.pressure), m_s.hardness / 100.0, flowFor(dab.pressure), false);
    }

    void flushDirty(const QRect &dirty) override
    {
        if (m_heal) {
            const QRect r = dirty.intersected(m_edit.base().rect());
            const QImage patch = healPatch(m_sourceImage, m_offset, m_edit.base(), r, m_blur);
            compositeCoverage(m_edit.base(), m_edit.target(), m_cov, r, m_s.opacity / 100.0f, PaintMode::Source, 0, &patch, -r.topLeft());
        } else {
            compositeCoverage(m_edit.base(), m_edit.target(), m_cov, dirty, m_s.opacity / 100.0f, PaintMode::Source, 0, &m_sourceImage, m_offset);
        }
        StrokeTool::flushDirty(dirty);
    }

    void finishStroke() override
    {
        StrokeTool::finishStroke();
        m_cov.release();
        m_sourceImage = QImage();
    }

    void abortStroke() override
    {
        StrokeTool::abortStroke();
        m_cov.release();
        m_sourceImage = QImage();
    }

    void addExtraOptions(QWidget *parent, QHBoxLayout *layout) override
    {
        layout->addWidget(separatorLine(parent));
        auto *aligned = new QCheckBox(trp("Aligned"), parent);
        aligned->setChecked(m_aligned);
        aligned->setToolTip(trp("Keep the same distance to the source between strokes"));
        connect(aligned, &QCheckBox::toggled, this, [this](bool on) {
            m_aligned = on;
            m_offsetSet = false;
            persist();
        });
        layout->addWidget(aligned);
        layout->addWidget(caption(trp("Sample"), parent));
        auto *sample = comboBox({trp("Current Layer"), trp("All Layers")}, parent);
        sample->setCurrentIndex(m_sampleAll ? 1 : 0);
        connect(sample, &QComboBox::currentIndexChanged, this, [this](int i) {
            m_sampleAll = i == 1;
            persist();
        });
        layout->addWidget(sample);
    }

private:
    void persist() const
    {
        QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
        settings.beginGroup(QStringLiteral("tools/") + id());
        settings.setValue(QStringLiteral("aligned"), m_aligned);
        settings.setValue(QStringLiteral("sampleAll"), m_sampleAll);
    }

    bool m_heal;
    bool m_aligned = true;
    bool m_sampleAll = false;
    bool m_hasSource = false;
    bool m_offsetSet = false;
    QPointF m_source;
    QPoint m_offset;
    QImage m_sourceImage;
    Coverage m_cov;
    int m_blur = 4;
};

class SmudgeTool : public StrokeTool {
public:
    using StrokeTool::StrokeTool;

protected:
    bool startStroke(const ToolEvent &event) override
    {
        if (!StrokeTool::startStroke(event)) {
            return false;
        }
        m_carry.clear();
        return true;
    }

    void stampDab(const DabPoint &dab, QRect &dirty) override
    {
        QImage &img = m_edit.target();
        const qreal radius = radiusFor(dab.pressure);
        const int R = int(std::ceil(radius)) + 1;
        const int cx = int(std::lround(dab.pos.x()));
        const int cy = int(std::lround(dab.pos.y()));
        const int n = 2 * R + 1;
        const QRect area(cx - R, cy - R, n, n);
        const QRect r = area.intersected(img.rect());
        if (r.isEmpty()) {
            return;
        }
        if (m_carry.size() != static_cast<size_t>(n) * n * 4 || m_carryRadius != R) {
            m_carryRadius = R;
            m_carry.assign(static_cast<size_t>(n) * n * 4, -1.0f);
        }
        const float strength = float(m_s.strength / 100.0) * float(flowFor(dab.pressure));
        const float hard = float(m_s.hardness / 100.0);
        for (int y = r.top(); y <= r.bottom(); ++y) {
            quint32 *row = reinterpret_cast<quint32 *>(img.scanLine(y));
            const float dy = float(y - cy);
            for (int x = r.left(); x <= r.right(); ++x) {
                const float dx = float(x - cx);
                const float f = brushFalloff(std::sqrt(dx * dx + dy * dy), float(radius), hard, false);
                float *c = &m_carry[(static_cast<size_t>(y - area.top()) * n + (x - area.left())) * 4];
                const quint32 v = row[x];
                const float cur[4] = {float(v >> 24), float((v >> 16) & 0xff), float((v >> 8) & 0xff), float(v & 0xff)};
                if (c[0] < 0.0f) {
                    for (int k = 0; k < 4; ++k) {
                        c[k] = cur[k];
                    }
                    continue;
                }
                if (f <= 0.0f) {
                    continue;
                }
                const float k = f * strength;
                float out[4];
                for (int i = 0; i < 4; ++i) {
                    out[i] = cur[i] + (c[i] - cur[i]) * k;
                    c[i] = c[i] + (out[i] - c[i]) * (1.0f - strength) * f;
                }
                const quint32 a = quint32(std::clamp(out[0] + 0.5f, 0.0f, 255.0f));
                const auto q = [a](float t) { return std::min(a, quint32(std::clamp(t + 0.5f, 0.0f, 255.0f))); };
                row[x] = (a << 24) | (q(out[1]) << 16) | (q(out[2]) << 8) | q(out[3]);
            }
        }
        dirty |= r;
    }

    qreal spacingFactor() const override { return 0.08; }
    bool altSamples() const override { return false; }

private:
    std::vector<float> m_carry;
    int m_carryRadius = -1;
};

class FocusTool : public StrokeTool {
public:
    FocusTool(Editor *editor, bool sharpen, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group,
              const BrushSettings &defaults, int options)
        : StrokeTool(editor, id, name, icon, shortcut, group, defaults, options)
        , m_sharpen(sharpen)
    {
    }

protected:
    void stampDab(const DabPoint &dab, QRect &dirty) override
    {
        QImage &img = m_edit.target();
        const qreal radius = radiusFor(dab.pressure);
        const int R = int(std::ceil(radius)) + 1;
        const QPointF c = dab.pos;
        const QRect r = QRect(int(std::floor(c.x())) - R, int(std::floor(c.y())) - R, 2 * R + 2, 2 * R + 2).intersected(img.rect());
        if (r.isEmpty()) {
            return;
        }
        const QRect src = r.adjusted(-1, -1, 1, 1).intersected(img.rect());
        const QImage copy = img.copy(src);
        const float strength = float(m_s.strength / 100.0) * float(flowFor(dab.pressure)) * (m_sharpen ? 0.35f : 0.6f);
        const float hard = float(m_s.hardness / 100.0);
        const int cw = copy.width();
        const int ch = copy.height();
        for (int y = r.top(); y <= r.bottom(); ++y) {
            quint32 *row = reinterpret_cast<quint32 *>(img.scanLine(y));
            const float dy = float(y) + 0.5f - float(c.y());
            const int ly = y - src.top();
            for (int x = r.left(); x <= r.right(); ++x) {
                const float dx = float(x) + 0.5f - float(c.x());
                const float f = brushFalloff(std::sqrt(dx * dx + dy * dy), float(radius), hard, false);
                if (f <= 0.0f) {
                    continue;
                }
                const int lx = x - src.left();
                float sum[4] = {0, 0, 0, 0};
                int cnt = 0;
                for (int oy = -1; oy <= 1; ++oy) {
                    const int yy = std::clamp(ly + oy, 0, ch - 1);
                    const quint32 *cr = reinterpret_cast<const quint32 *>(copy.constScanLine(yy));
                    for (int ox = -1; ox <= 1; ++ox) {
                        const quint32 v = cr[std::clamp(lx + ox, 0, cw - 1)];
                        sum[0] += float(v >> 24);
                        sum[1] += float((v >> 16) & 0xff);
                        sum[2] += float((v >> 8) & 0xff);
                        sum[3] += float(v & 0xff);
                        ++cnt;
                    }
                }
                const quint32 v = reinterpret_cast<const quint32 *>(copy.constScanLine(ly))[lx];
                const float cur[4] = {float(v >> 24), float((v >> 16) & 0xff), float((v >> 8) & 0xff), float(v & 0xff)};
                const float k = f * strength;
                float out[4];
                for (int i = 0; i < 4; ++i) {
                    const float avg = sum[i] / float(cnt);
                    out[i] = m_sharpen ? cur[i] + (cur[i] - avg) * k * 2.0f : cur[i] + (avg - cur[i]) * k;
                }
                if (m_sharpen) {
                    out[0] = cur[0];
                }
                const quint32 a = quint32(std::clamp(out[0] + 0.5f, 0.0f, 255.0f));
                const auto q = [a](float t) { return std::min(a, quint32(std::clamp(t + 0.5f, 0.0f, 255.0f))); };
                row[x] = (a << 24) | (q(out[1]) << 16) | (q(out[2]) << 8) | q(out[3]);
            }
        }
        dirty |= r;
    }

    qreal spacingFactor() const override { return 0.25; }
    bool altSamples() const override { return false; }

private:
    bool m_sharpen;
};

class GradientTool : public Tool {
public:
    enum Type {
        Linear,
        Radial,
        Angle,
        Reflected,
        Diamond,
    };

    GradientTool(Editor *editor)
        : Tool(editor, QStringLiteral("gradient"), trp("Gradient"), QStringLiteral("gradient"), QKeySequence(Qt::Key_G), QStringLiteral("fill"))
    {
        QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
        settings.beginGroup(QStringLiteral("tools/gradient"));
        m_type = std::clamp(settings.value(QStringLiteral("type"), 0).toInt(), 0, 4);
        m_colors = std::clamp(settings.value(QStringLiteral("colors"), 0).toInt(), 0, 2);
        m_reverse = settings.value(QStringLiteral("reverse"), false).toBool();
        m_dither = settings.value(QStringLiteral("dither"), true).toBool();
        m_opacity = std::clamp(settings.value(QStringLiteral("opacity"), 100).toInt(), 1, 100);
        m_timer.setSingleShot(true);
        m_timer.setInterval(12);
        connect(&m_timer, &QTimer::timeout, this, [this] {
            if (m_active) {
                render();
            }
        });
    }

    void press(const ToolEvent &event) override
    {
        if (event.button != Qt::LeftButton || m_active) {
            return;
        }
        if (!m_edit.begin(editor(), name(), iconName())) {
            return;
        }
        m_active = true;
        m_a = event.pos;
        m_b = event.pos;
        QColor fg = m_edit.paintColor(editor()->foreground());
        QColor bg = m_edit.paintColor(editor()->background());
        QColor c0 = fg;
        QColor c1 = bg;
        if (m_colors == 1) {
            c1 = fg;
            c1.setAlpha(0);
        } else if (m_colors == 2) {
            c0 = bg;
            c1 = fg;
        }
        if (m_reverse) {
            std::swap(c0, c1);
        }
        m_c0 = c0;
        m_c1 = c1;
        Document *d = m_edit.document();
        m_region = d->hasSelection() ? d->selectionBounds() : d->bounds();
    }

    void move(const ToolEvent &event) override
    {
        if (!m_active) {
            return;
        }
        m_b = event.pos;
        if (event.modifiers & Qt::ShiftModifier) {
            const QPointF d = m_b - m_a;
            const qreal len = std::hypot(d.x(), d.y());
            const qreal ang = std::round(std::atan2(d.y(), d.x()) / (M_PI / 12.0)) * (M_PI / 12.0);
            m_b = m_a + QPointF(std::cos(ang), std::sin(ang)) * len;
        }
        if (!m_timer.isActive()) {
            m_timer.start();
        }
        refresh();
    }

    void release(const ToolEvent &event) override
    {
        if (!m_active) {
            return;
        }
        move(event);
        m_timer.stop();
        m_active = false;
        if (QLineF(m_a, m_b).length() < 1.0) {
            m_edit.cancel();
            refresh();
            return;
        }
        render();
        m_edit.commit();
        refresh();
    }

    bool hasPendingEdit() const override { return m_active; }

    void commit() override
    {
        if (m_active) {
            m_timer.stop();
            m_active = false;
            render();
            m_edit.commit();
        }
    }

    void cancel() override
    {
        if (m_active) {
            m_timer.stop();
            m_active = false;
            m_edit.cancel();
            refresh();
        }
    }

    void paintOverlay(QPainter &p, const QTransform &docToView) override
    {
        if (!m_active) {
            return;
        }
        const QPointF a = docToView.map(m_a);
        const QPointF b = docToView.map(m_b);
        p.save();
        p.setRenderHint(QPainter::Antialiasing);
        p.setPen(QPen(QColor(0, 0, 0, 120), 3.0, Qt::SolidLine, Qt::RoundCap));
        p.drawLine(a, b);
        p.setPen(QPen(Qt::white, 1.5, Qt::SolidLine, Qt::RoundCap));
        p.drawLine(a, b);
        for (const auto &[pt, col] : {std::pair{a, m_c0}, std::pair{b, m_c1}}) {
            p.setPen(QPen(Qt::white, 2.0));
            QColor fill = col;
            fill.setAlpha(255);
            p.setBrush(fill);
            p.drawEllipse(pt, 6.0, 6.0);
            p.setPen(QPen(QColor(0, 0, 0, 120), 1.0));
            p.setBrush(Qt::NoBrush);
            p.drawEllipse(pt, 7.5, 7.5);
        }
        p.restore();
    }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        QHBoxLayout *l = optionsLayout(w);
        auto *types = new Segmented({trp("Linear"), trp("Radial"), trp("Angle"), trp("Reflected"), trp("Diamond")}, {}, w);
        types->setCurrent(m_type);
        connect(types, &Segmented::changed, this, [this](int i) {
            m_type = i;
            persist();
        });
        l->addWidget(types);
        l->addWidget(separatorLine(w));
        auto *colors = comboBox({trp("Foreground to Background"), trp("Foreground to Transparent"), trp("Background to Foreground")}, w);
        colors->setCurrentIndex(m_colors);
        connect(colors, &QComboBox::currentIndexChanged, this, [this](int i) {
            m_colors = i;
            persist();
        });
        l->addWidget(colors);
        auto *op = new SliderField(trp("Opacity"), 1, 100, m_opacity, QStringLiteral("%"), w);
        connect(op, &SliderField::valueChanged, this, [this](int v) {
            m_opacity = v;
            persist();
        });
        l->addWidget(op);
        auto *rev = new QCheckBox(trp("Reverse"), w);
        rev->setChecked(m_reverse);
        connect(rev, &QCheckBox::toggled, this, [this](bool on) {
            m_reverse = on;
            persist();
        });
        l->addWidget(rev);
        auto *dither = new QCheckBox(trp("Dither"), w);
        dither->setChecked(m_dither);
        dither->setToolTip(trp("Adds fine noise so smooth gradients don't show bands"));
        connect(dither, &QCheckBox::toggled, this, [this](bool on) {
            m_dither = on;
            persist();
        });
        l->addWidget(dither);
        l->addStretch(1);
        return w;
    }

private:
    void persist() const
    {
        QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
        settings.beginGroup(QStringLiteral("tools/gradient"));
        settings.setValue(QStringLiteral("type"), m_type);
        settings.setValue(QStringLiteral("colors"), m_colors);
        settings.setValue(QStringLiteral("reverse"), m_reverse);
        settings.setValue(QStringLiteral("dither"), m_dither);
        settings.setValue(QStringLiteral("opacity"), m_opacity);
    }

    void render()
    {
        if (!m_edit.active() || m_region.isEmpty()) {
            return;
        }
        const QImage &base = m_edit.base();
        QImage &target = m_edit.target();
        const double ax = m_a.x();
        const double ay = m_a.y();
        const double dx = m_b.x() - ax;
        const double dy = m_b.y() - ay;
        const double len2 = std::max(1e-6, dx * dx + dy * dy);
        const double len = std::sqrt(len2);
        const double ux = dx / len;
        const double uy = dy / len;
        const double ang0 = std::atan2(dy, dx);
        const float c0[4] = {float(m_c0.alphaF()), float(m_c0.redF() * m_c0.alphaF()), float(m_c0.greenF() * m_c0.alphaF()), float(m_c0.blueF() * m_c0.alphaF())};
        const float c1[4] = {float(m_c1.alphaF()), float(m_c1.redF() * m_c1.alphaF()), float(m_c1.greenF() * m_c1.alphaF()), float(m_c1.blueF() * m_c1.alphaF())};
        const float opacity = m_opacity / 100.0f;
        const int type = m_type;
        const bool dither = m_dither;
        const QRect region = m_region;
        QList<int> bands;
        for (int y = region.top(); y <= region.bottom(); y += 32) {
            bands.append(y);
        }
        auto fn = [&](int y0) {
            const int y1 = std::min(region.bottom(), y0 + 31);
            for (int y = y0; y <= y1; ++y) {
                const quint32 *b = reinterpret_cast<const quint32 *>(base.constScanLine(y));
                quint32 *d = reinterpret_cast<quint32 *>(target.scanLine(y));
                const double py = y + 0.5 - ay;
                for (int x = region.left(); x <= region.right(); ++x) {
                    const double px = x + 0.5 - ax;
                    double t = 0.0;
                    switch (type) {
                    case Linear:
                        t = (px * dx + py * dy) / len2;
                        break;
                    case Radial:
                        t = std::sqrt(px * px + py * py) / len;
                        break;
                    case Angle: {
                        double a = std::atan2(py, px) - ang0;
                        a = std::fmod(a, 2.0 * M_PI);
                        if (a < 0) {
                            a += 2.0 * M_PI;
                        }
                        t = a / (2.0 * M_PI);
                        break;
                    }
                    case Reflected:
                        t = std::fabs((px * dx + py * dy) / len2);
                        break;
                    case Diamond: {
                        const double u = (px * ux + py * uy) / len;
                        const double v = (-px * uy + py * ux) / len;
                        t = std::fabs(u) + std::fabs(v);
                        break;
                    }
                    }
                    const float tf = float(std::clamp(t, 0.0, 1.0));
                    float noise = 0.0f;
                    if (dither) {
                        quint32 h = quint32(x) * 374761393u + quint32(y) * 668265263u;
                        h = (h ^ (h >> 13)) * 1274126177u;
                        noise = float(h >> 8) / float(1 << 24) - 0.5f;
                    }
                    float s[4];
                    for (int k = 0; k < 4; ++k) {
                        s[k] = (c0[k] + (c1[k] - c0[k]) * tf) * opacity * 255.0f + noise;
                    }
                    const quint32 bv = b[x];
                    const float keep = 1.0f - std::clamp(s[0], 0.0f, 255.0f) / 255.0f;
                    const float oa = std::clamp(s[0] + float(bv >> 24) * keep, 0.0f, 255.0f);
                    const quint32 qa = quint32(oa + 0.5f);
                    const auto q = [qa](float v) { return std::min(qa, quint32(std::clamp(v + 0.5f, 0.0f, 255.0f))); };
                    d[x] = (qa << 24) | (q(s[1] + float((bv >> 16) & 0xff) * keep) << 16) | (q(s[2] + float((bv >> 8) & 0xff) * keep) << 8)
                        | q(s[3] + float(bv & 0xff) * keep);
                }
            }
        };
        QtConcurrent::blockingMap(bands, fn);
        m_edit.finishRect(region);
        m_edit.touch(region);
    }

    PixelEdit m_edit;
    QTimer m_timer;
    bool m_active = false;
    QPointF m_a;
    QPointF m_b;
    QColor m_c0;
    QColor m_c1;
    QRect m_region;
    int m_type = Linear;
    int m_colors = 0;
    bool m_reverse = false;
    bool m_dither = true;
    int m_opacity = 100;
};

class BucketTool : public Tool {
public:
    explicit BucketTool(Editor *editor)
        : Tool(editor, QStringLiteral("bucket"), trp("Paint Bucket"), QStringLiteral("bucket"), QKeySequence(Qt::Key_G), QStringLiteral("fill"))
    {
        QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
        settings.beginGroup(QStringLiteral("tools/bucket"));
        m_tolerance = std::clamp(settings.value(QStringLiteral("tolerance"), 32).toInt(), 0, 255);
        m_opacity = std::clamp(settings.value(QStringLiteral("opacity"), 100).toInt(), 1, 100);
        m_contiguous = settings.value(QStringLiteral("contiguous"), true).toBool();
        m_all = settings.value(QStringLiteral("all"), false).toBool();
        m_antialias = settings.value(QStringLiteral("antialias"), true).toBool();
    }

    void press(const ToolEvent &event) override
    {
        if (event.button == Qt::RightButton || (event.modifiers & Qt::AltModifier)) {
            const QColor c = sampleColor(editor(), event.pos, true, 0);
            if (c.isValid() && c.alpha() > 0) {
                QColor o = c;
                o.setAlpha(255);
                editor()->setForeground(o);
            }
            return;
        }
        Document *d = doc();
        if (!d) {
            return;
        }
        const QPoint pt(int(std::floor(event.pos.x())), int(std::floor(event.pos.y())));
        if (!d->bounds().contains(pt)) {
            return;
        }
        PixelEdit edit;
        if (!edit.begin(editor(), name(), iconName())) {
            return;
        }
        const QImage src = (m_all && canvas() && !edit.isMask()) ? canvas()->merged().copy() : edit.base();
        const QImage mask = magicWand(src, pt, m_tolerance, m_contiguous, m_antialias);
        QRect r = maskBounds(mask);
        if (d->hasSelection()) {
            r = r.intersected(d->selectionBounds());
        }
        if (r.isEmpty()) {
            edit.cancel();
            return;
        }
        const QColor color = edit.paintColor(editor()->foreground());
        const quint32 c = premul(color);
        const quint32 ca = c >> 24;
        const quint32 cr = (c >> 16) & 0xff;
        const quint32 cg = (c >> 8) & 0xff;
        const quint32 cb = c & 0xff;
        const quint32 op = quint32(std::lround(m_opacity * 2.55));
        QImage &target = edit.target();
        const QImage &base = edit.base();
        for (int y = r.top(); y <= r.bottom(); ++y) {
            const uchar *m = mask.constScanLine(y);
            const quint32 *b = reinterpret_cast<const quint32 *>(base.constScanLine(y));
            quint32 *t = reinterpret_cast<quint32 *>(target.scanLine(y));
            for (int x = r.left(); x <= r.right(); ++x) {
                const quint32 k = (quint32(m[x]) * op + 127u) / 255u;
                if (k == 0) {
                    continue;
                }
                const quint32 sa = (ca * k + 127u) / 255u;
                const quint32 keep = 255u - sa;
                const quint32 bv = b[x];
                const quint32 oa = std::min(255u, sa + ((bv >> 24) * keep + 127u) / 255u);
                const quint32 orr = std::min(oa, (cr * k + 127u) / 255u + (((bv >> 16) & 0xff) * keep + 127u) / 255u);
                const quint32 og = std::min(oa, (cg * k + 127u) / 255u + (((bv >> 8) & 0xff) * keep + 127u) / 255u);
                const quint32 ob = std::min(oa, (cb * k + 127u) / 255u + ((bv & 0xff) * keep + 127u) / 255u);
                t[x] = (oa << 24) | (orr << 16) | (og << 8) | ob;
            }
        }
        edit.finishRect(r);
        edit.touch(r);
        edit.commit();
        editor()->addRecentColor(editor()->foreground());
    }

    QWidget *createOptions(QWidget *parent) override
    {
        auto *w = new QWidget(parent);
        QHBoxLayout *l = optionsLayout(w);
        auto *tol = new SliderField(trp("Tolerance"), 0, 255, m_tolerance, QString(), w);
        connect(tol, &SliderField::valueChanged, this, [this](int v) {
            m_tolerance = v;
            persist();
        });
        l->addWidget(tol);
        auto *op = new SliderField(trp("Opacity"), 1, 100, m_opacity, QStringLiteral("%"), w);
        connect(op, &SliderField::valueChanged, this, [this](int v) {
            m_opacity = v;
            persist();
        });
        l->addWidget(op);
        l->addWidget(separatorLine(w));
        auto check = [&](const QString &text, bool value, bool *target) {
            auto *c = new QCheckBox(text, w);
            c->setChecked(value);
            connect(c, &QCheckBox::toggled, this, [this, target](bool on) {
                *target = on;
                persist();
            });
            l->addWidget(c);
        };
        check(trp("Contiguous"), m_contiguous, &m_contiguous);
        check(trp("All Layers"), m_all, &m_all);
        check(trp("Anti-alias"), m_antialias, &m_antialias);
        l->addStretch(1);
        return w;
    }

private:
    void persist() const
    {
        QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
        settings.beginGroup(QStringLiteral("tools/bucket"));
        settings.setValue(QStringLiteral("tolerance"), m_tolerance);
        settings.setValue(QStringLiteral("opacity"), m_opacity);
        settings.setValue(QStringLiteral("contiguous"), m_contiguous);
        settings.setValue(QStringLiteral("all"), m_all);
        settings.setValue(QStringLiteral("antialias"), m_antialias);
    }

    int m_tolerance = 32;
    int m_opacity = 100;
    bool m_contiguous = true;
    bool m_all = false;
    bool m_antialias = true;
};

}

void registerPaintTools(Editor *editor)
{
    const int paintOpts = StrokeTool::OptSize | StrokeTool::OptHardness | StrokeTool::OptOpacity | StrokeTool::OptFlow | StrokeTool::OptSmoothing | StrokeTool::OptPressure;
    BrushSettings brush;
    editor->addTool(new PaintTool(editor, PaintTool::Brush, QStringLiteral("brush"), trp("Brush"), QStringLiteral("brush"), QKeySequence(Qt::Key_B),
                                  QStringLiteral("brush"), brush, paintOpts));
    BrushSettings pencil;
    pencil.size = 1;
    pencil.hardness = 100;
    pencil.smoothing = 0;
    editor->addTool(new PaintTool(editor, PaintTool::Pencil, QStringLiteral("pencil"), trp("Pencil"), QStringLiteral("pencil"), QKeySequence(Qt::Key_B),
                                  QStringLiteral("brush"), pencil, StrokeTool::OptSize | StrokeTool::OptOpacity | StrokeTool::OptSmoothing | StrokeTool::OptPressure));
    BrushSettings eraser;
    eraser.size = 40;
    eraser.hardness = 70;
    eraser.smoothing = 0;
    editor->addTool(new PaintTool(editor, PaintTool::Eraser, QStringLiteral("eraser"), trp("Eraser"), QStringLiteral("eraser"), QKeySequence(Qt::Key_E),
                                  QStringLiteral("eraser"), eraser, paintOpts));
    BrushSettings clone;
    clone.size = 60;
    clone.hardness = 50;
    clone.smoothing = 0;
    const int cloneOpts = StrokeTool::OptSize | StrokeTool::OptHardness | StrokeTool::OptOpacity | StrokeTool::OptFlow | StrokeTool::OptPressure;
    editor->addTool(new CloneTool(editor, false, QStringLiteral("clone"), trp("Clone Stamp"), QStringLiteral("clone"), QKeySequence(Qt::Key_S), QStringLiteral("clone"),
                                  clone, cloneOpts));
    BrushSettings heal = clone;
    heal.hardness = 30;
    editor->addTool(new CloneTool(editor, true, QStringLiteral("heal"), trp("Healing Brush"), QStringLiteral("heal"), QKeySequence(Qt::Key_J), QStringLiteral("clone"),
                                  heal, StrokeTool::OptSize | StrokeTool::OptHardness | StrokeTool::OptOpacity | StrokeTool::OptPressure));
    BrushSettings retouch;
    retouch.size = 50;
    retouch.hardness = 40;
    retouch.smoothing = 0;
    const int retouchOpts = StrokeTool::OptSize | StrokeTool::OptHardness | StrokeTool::OptStrength | StrokeTool::OptPressure;
    editor->addTool(new SmudgeTool(editor, QStringLiteral("smudge"), trp("Smudge"), QStringLiteral("smudge"), QKeySequence(Qt::Key_R), QStringLiteral("retouch"), retouch,
                                   retouchOpts));
    editor->addTool(new FocusTool(editor, false, QStringLiteral("blur"), trp("Blur"), QStringLiteral("blur"), QKeySequence(Qt::Key_R), QStringLiteral("retouch"), retouch,
                                  retouchOpts));
    editor->addTool(new FocusTool(editor, true, QStringLiteral("sharpen"), trp("Sharpen"), QStringLiteral("sharpen"), QKeySequence(Qt::Key_R), QStringLiteral("retouch"),
                                  retouch, retouchOpts));
    editor->addTool(new GradientTool(editor));
    editor->addTool(new BucketTool(editor));
}

}
