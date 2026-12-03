#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "adjusteditor.h"

#include "panels_common.h"
#include "theme.h"
#include "widgets.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QSlider>
#include <QSpinBox>
#include <QVBoxLayout>
#include <cmath>
#include <functional>

namespace kp {

namespace {

QColor channelColor(int channel)
{
    switch (channel) {
    case 1: return QColor(232, 72, 72);
    case 2: return QColor(56, 186, 92);
    case 3: return QColor(64, 128, 240);
    default: return Theme::instance()->text();
    }
}

void paintHistogram(QPainter &p, const QRectF &r, const panel::Histogram &h, int channel, const QColor &color)
{
    if (!h.valid) {
        return;
    }
    QPainterPath path;
    path.moveTo(r.left(), r.bottom());
    const auto &bins = h.bins[static_cast<size_t>(channel)];
    const double peak = h.peak[channel];
    for (int i = 0; i < 256; ++i) {
        const double v = std::min(1.0, bins[static_cast<size_t>(i)] / peak);
        const double x = r.left() + (i + 0.5) * r.width() / 256.0;
        path.lineTo(x, r.bottom() - v * r.height() * 0.94);
    }
    path.lineTo(r.right(), r.bottom());
    path.closeSubpath();
    QColor fill = color;
    fill.setAlphaF(Theme::instance()->dark() ? 0.34 : 0.26);
    p.setPen(Qt::NoPen);
    p.setBrush(fill);
    p.drawPath(path);
}

void paintFrame(QPainter &p, const QRectF &r)
{
    Theme *t = Theme::instance();
    p.setPen(Qt::NoPen);
    p.setBrush(t->control());
    p.drawRoundedRect(r, t->radius(), t->radius());
}

class LevelsView : public QWidget {
public:
    LevelsView(Adjustment *adj, const panel::Histogram *hist, std::function<void(bool)> onChange, QWidget *parent)
        : QWidget(parent)
        , m_adj(adj)
        , m_hist(hist)
        , m_onChange(std::move(onChange))
    {
        setMinimumHeight(Theme::instance()->touch() ? 132 : 112);
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
        setCursor(Qt::PointingHandCursor);
    }

    bool thresholdMode = false;

protected:
    QRectF plot() const
    {
        const qreal pad = 8.0;
        return QRectF(pad, 2.0, width() - 2 * pad, height() - (thresholdMode ? 20.0 : 26.0));
    }

    qreal xFor(double v) const
    {
        const QRectF r = plot();
        return r.left() + v / 255.0 * r.width();
    }

    double gammaPos() const
    {
        const double f = std::pow(0.5, std::clamp(m_adj->gamma, 0.01, 9.99));
        return m_adj->inBlack + f * (m_adj->inWhite - m_adj->inBlack);
    }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        Theme *t = Theme::instance();
        const QRectF r = plot();
        paintFrame(p, r);
        paintHistogram(p, r.adjusted(1, 1, -1, -1), *m_hist, 0, t->text());
        const qreal ty = r.bottom() + 4.0;
        if (thresholdMode) {
            const qreal x = xFor(m_adj->threshold);
            p.setPen(QPen(t->accent(), 1.5));
            p.drawLine(QPointF(x, r.top()), QPointF(x, r.bottom()));
            triangle(p, x, ty, t->accent(), t->accent());
            return;
        }
        QLinearGradient g(r.left(), 0, r.right(), 0);
        g.setColorAt(0, Qt::black);
        g.setColorAt(1, Qt::white);
        p.setPen(Qt::NoPen);
        p.setBrush(g);
        p.drawRoundedRect(QRectF(r.left(), ty, r.width(), 5), 2, 2);
        triangle(p, xFor(m_adj->inBlack), ty + 6, QColor(20, 20, 22), t->separator().darker(200));
        triangle(p, xFor(gammaPos()), ty + 6, QColor(140, 140, 144), t->separator().darker(200));
        triangle(p, xFor(m_adj->inWhite), ty + 6, QColor(252, 252, 252), QColor(120, 120, 124));
    }

    void triangle(QPainter &p, qreal x, qreal y, const QColor &fill, const QColor &edge)
    {
        QPolygonF poly;
        const qreal s = Theme::instance()->touch() ? 8.0 : 6.0;
        poly << QPointF(x, y) << QPointF(x - s, y + s * 1.6) << QPointF(x + s, y + s * 1.6);
        p.setPen(QPen(edge, 1.0));
        p.setBrush(fill);
        p.drawPolygon(poly);
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        const qreal x = e->position().x();
        if (thresholdMode) {
            m_drag = 3;
        } else {
            const qreal db = std::fabs(x - xFor(m_adj->inBlack));
            const qreal dg = std::fabs(x - xFor(gammaPos()));
            const qreal dw = std::fabs(x - xFor(m_adj->inWhite));
            if (dg <= db && dg <= dw) {
                m_drag = 1;
            } else if (db <= dw) {
                m_drag = 0;
            } else {
                m_drag = 2;
            }
        }
        dragTo(x, false);
    }

    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (m_drag >= 0) {
            dragTo(e->position().x(), false);
        }
    }

    void mouseReleaseEvent(QMouseEvent *e) override
    {
        if (m_drag >= 0) {
            dragTo(e->position().x(), true);
        }
        m_drag = -1;
    }

    void dragTo(qreal x, bool commit)
    {
        const QRectF r = plot();
        const double v = std::clamp((x - r.left()) / r.width() * 255.0, 0.0, 255.0);
        switch (m_drag) {
        case 0:
            m_adj->inBlack = std::clamp(int(std::lround(v)), 0, m_adj->inWhite - 2);
            break;
        case 1: {
            const double span = std::max(1, m_adj->inWhite - m_adj->inBlack);
            const double f = std::clamp((v - m_adj->inBlack) / span, 0.01, 0.99);
            m_adj->gamma = std::clamp(std::log(f) / std::log(0.5), 0.01, 9.99);
            break;
        }
        case 2:
            m_adj->inWhite = std::clamp(int(std::lround(v)), m_adj->inBlack + 2, 255);
            break;
        case 3:
            m_adj->threshold = std::clamp(int(std::lround(v)), 1, 255);
            break;
        default:
            return;
        }
        update();
        m_onChange(commit);
    }

private:
    Adjustment *m_adj;
    const panel::Histogram *m_hist;
    std::function<void(bool)> m_onChange;
    int m_drag = -1;
};

class CurveView : public QWidget {
public:
    CurveView(Adjustment *adj, const panel::Histogram *hist, std::function<void(bool)> onChange, QWidget *parent)
        : QWidget(parent)
        , m_adj(adj)
        , m_hist(hist)
        , m_onChange(std::move(onChange))
    {
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Preferred);
        setMinimumHeight(180);
        setMouseTracking(true);
    }

    int channel = 0;

    bool hasHeightForWidth() const override { return true; }
    int heightForWidth(int w) const override { return std::clamp(w, 160, 320); }
    QSize sizeHint() const override { return QSize(240, 240); }

protected:
    QList<QPointF> &points()
    {
        QList<QPointF> &pts = m_adj->curves[static_cast<size_t>(channel)];
        if (pts.size() < 2) {
            pts = {QPointF(0, 0), QPointF(255, 255)};
        }
        return pts;
    }

    QRectF plot() const
    {
        const qreal s = std::min(width(), height()) - 16.0;
        return QRectF((width() - s) / 2.0, 8.0, s, s);
    }

    QPointF toView(const QPointF &v) const
    {
        const QRectF r = plot();
        return QPointF(r.left() + v.x() / 255.0 * r.width(), r.bottom() - v.y() / 255.0 * r.height());
    }

    QPointF toValue(const QPointF &p) const
    {
        const QRectF r = plot();
        return QPointF((p.x() - r.left()) / r.width() * 255.0, (r.bottom() - p.y()) / r.height() * 255.0);
    }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        Theme *t = Theme::instance();
        const QRectF r = plot();
        paintFrame(p, r);
        paintHistogram(p, r, *m_hist, channel, channelColor(channel));
        QPen grid(t->separator(), 1.0);
        p.setPen(grid);
        for (int i = 1; i < 4; ++i) {
            const qreal x = r.left() + r.width() * i / 4.0;
            const qreal y = r.top() + r.height() * i / 4.0;
            p.drawLine(QPointF(x, r.top()), QPointF(x, r.bottom()));
            p.drawLine(QPointF(r.left(), y), QPointF(r.right(), y));
        }
        QPen diag(t->separator(), 1.0, Qt::DashLine);
        p.setPen(diag);
        p.drawLine(r.bottomLeft(), r.topRight());
        const QList<QPointF> pts = m_adj->curves[static_cast<size_t>(channel)].size() >= 2 ? m_adj->curves[static_cast<size_t>(channel)]
                                                                                        : QList<QPointF>{QPointF(0, 0), QPointF(255, 255)};
        const auto table = panel::curveTable(pts);
        QPainterPath curve;
        for (int i = 0; i < 256; ++i) {
            const QPointF v = toView(QPointF(i, std::clamp(table[static_cast<size_t>(i)], 0.0, 255.0)));
            if (i == 0) {
                curve.moveTo(v);
            } else {
                curve.lineTo(v);
            }
        }
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(channelColor(channel), 2.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
        p.drawPath(curve);
        const qreal rad = t->touch() ? 6.5 : 4.5;
        for (int i = 0; i < pts.size(); ++i) {
            const QPointF v = toView(pts.at(i));
            const bool sel = i == m_selected;
            p.setPen(QPen(sel ? t->accent() : t->text(), 1.5));
            p.setBrush(sel ? t->accent() : t->panel());
            p.drawEllipse(v, rad, rad);
        }
    }

    int hit(const QPointF &pos)
    {
        const QList<QPointF> &pts = points();
        const qreal tol = Theme::instance()->touch() ? 16.0 : 9.0;
        int best = -1;
        qreal bd = tol;
        for (int i = 0; i < pts.size(); ++i) {
            const qreal d = QLineF(toView(pts.at(i)), pos).length();
            if (d <= bd) {
                bd = d;
                best = i;
            }
        }
        return best;
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        QList<QPointF> &pts = points();
        int i = hit(e->position());
        if (i < 0) {
            const QPointF v = toValue(e->position());
            const double x = std::clamp(v.x(), 0.0, 255.0);
            const auto table = panel::curveTable(pts);
            const double y = table[static_cast<size_t>(std::clamp(int(std::lround(x)), 0, 255))];
            int at = 0;
            while (at < pts.size() && pts.at(at).x() < x) {
                ++at;
            }
            if ((at > 0 && std::fabs(pts.at(at - 1).x() - x) < 2.0) || (at < pts.size() && std::fabs(pts.at(at).x() - x) < 2.0)) {
                return;
            }
            pts.insert(at, QPointF(x, y));
            i = at;
            m_onChange(false);
        }
        m_selected = i;
        m_dragging = true;
        m_removing = false;
        update();
    }

    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (!m_dragging) {
            setCursor(hit(e->position()) >= 0 ? Qt::SizeAllCursor : Qt::CrossCursor);
            return;
        }
        QList<QPointF> &pts = points();
        if (m_selected < 0 || m_selected >= pts.size()) {
            return;
        }
        const QRectF r = plot();
        const bool endpoint = m_selected == 0 || m_selected == pts.size() - 1;
        m_removing = !endpoint && pts.size() > 2 && !r.adjusted(-28, -28, 28, 28).contains(e->position());
        QPointF v = toValue(e->position());
        const double lo = m_selected > 0 ? pts.at(m_selected - 1).x() + 1.0 : 0.0;
        const double hi = m_selected + 1 < pts.size() ? pts.at(m_selected + 1).x() - 1.0 : 255.0;
        v.setX(std::clamp(v.x(), lo, hi));
        v.setY(std::clamp(v.y(), 0.0, 255.0));
        pts[m_selected] = QPointF(std::round(v.x()), std::round(v.y()));
        setCursor(m_removing ? Qt::ForbiddenCursor : Qt::SizeAllCursor);
        update();
        m_onChange(false);
    }

    void mouseReleaseEvent(QMouseEvent *) override
    {
        if (!m_dragging) {
            return;
        }
        m_dragging = false;
        QList<QPointF> &pts = points();
        if (m_removing && m_selected > 0 && m_selected < pts.size() - 1) {
            pts.removeAt(m_selected);
            m_selected = -1;
        }
        m_removing = false;
        update();
        m_onChange(true);
    }

    void mouseDoubleClickEvent(QMouseEvent *e) override
    {
        QList<QPointF> &pts = points();
        const int i = hit(e->position());
        if (i > 0 && i < pts.size() - 1) {
            pts.removeAt(i);
            m_selected = -1;
            m_dragging = false;
            update();
            m_onChange(true);
        }
    }

private:
    Adjustment *m_adj;
    const panel::Histogram *m_hist;
    std::function<void(bool)> m_onChange;
    int m_selected = -1;
    bool m_dragging = false;
    bool m_removing = false;
};

}

struct AdjustmentEditor::Private {
    AdjustmentEditor *q = nullptr;
    Adjustment a;
    QImage source;
    panel::Histogram hist;
    QVBoxLayout *layout = nullptr;
    QWidget *body = nullptr;
    int tone = 1;
    std::vector<std::function<void()>> syncs;
    QList<QWidget *> views;

    void emitChange(bool commit)
    {
        for (QWidget *v : views) {
            v->update();
        }
        Q_EMIT q->changed(a);
        if (commit) {
            Q_EMIT q->committed(a);
        }
    }

    void sync()
    {
        for (auto &f : syncs) {
            f();
        }
        for (QWidget *v : views) {
            v->update();
        }
    }

    void addRow(QVBoxLayout *l, const QString &label, double minimum, double maximum, int decimals, std::function<double()> get, std::function<void(double)> set,
                const QString &suffix = QString())
    {
        auto *row = new QWidget(body);
        auto *v = new QVBoxLayout(row);
        v->setContentsMargins(0, 0, 0, 0);
        v->setSpacing(2);
        auto *top = new QHBoxLayout;
        top->setContentsMargins(0, 0, 0, 0);
        auto *name = new QLabel(label, row);
        top->addWidget(name);
        top->addStretch(1);
        const double scale = std::pow(10.0, decimals);
        auto *spin = new QDoubleSpinBox(row);
        spin->setRange(minimum, maximum);
        spin->setDecimals(decimals);
        spin->setSingleStep(decimals == 0 ? 1.0 : 1.0 / scale * (decimals > 1 ? 10 : 1));
        spin->setSuffix(suffix);
        spin->setButtonSymbols(QAbstractSpinBox::NoButtons);
        spin->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
        spin->setKeyboardTracking(false);
        spin->setFixedWidth(spin->fontMetrics().horizontalAdvance(QString::number(maximum, 'f', decimals) + suffix + QStringLiteral("-")) + 18);
        top->addWidget(spin);
        v->addLayout(top);
        auto *slider = new QSlider(Qt::Horizontal, row);
        slider->setRange(int(std::lround(minimum * scale)), int(std::lround(maximum * scale)));
        if (Theme::instance()->touch()) {
            slider->setMinimumHeight(Theme::instance()->target() - 8);
        }
        v->addWidget(slider);
        l->addWidget(row);
        auto load = [=] {
            const double val = get();
            const QSignalBlocker b1(spin);
            const QSignalBlocker b2(slider);
            spin->setValue(val);
            slider->setValue(int(std::lround(val * scale)));
        };
        load();
        syncs.push_back(load);
        QObject::connect(slider, &QSlider::valueChanged, q, [=, this](int iv) {
            const double val = iv / scale;
            const QSignalBlocker b(spin);
            spin->setValue(val);
            set(val);
            emitChange(false);
        });
        QObject::connect(slider, &QSlider::sliderReleased, q, [this] { emitChange(true); });
        QObject::connect(spin, &QDoubleSpinBox::valueChanged, q, [=, this](double val) {
            const QSignalBlocker b(slider);
            slider->setValue(int(std::lround(val * scale)));
            set(val);
            emitChange(true);
        });
    }

    void addInt(QVBoxLayout *l, const QString &label, int minimum, int maximum, int *field, const QString &suffix = QString())
    {
        addRow(l, label, minimum, maximum, 0, [field] { return double(*field); }, [field](double v) { *field = int(std::lround(v)); }, suffix);
    }

    void addDouble(QVBoxLayout *l, const QString &label, double minimum, double maximum, int decimals, double *field, const QString &suffix = QString())
    {
        addRow(l, label, minimum, maximum, decimals, [field] { return *field; }, [field](double v) { *field = v; }, suffix);
    }

    QLabel *note(QVBoxLayout *l, const QString &text)
    {
        auto *c = caption(text, body);
        c->setWordWrap(true);
        l->addWidget(c);
        return c;
    }

    void rebuild()
    {
        syncs.clear();
        views.clear();
        if (body) {
            body->deleteLater();
        }
        body = new QWidget(q);
        auto *l = new QVBoxLayout(body);
        l->setContentsMargins(0, 0, 0, 0);
        l->setSpacing(Theme::instance()->touch() ? 12 : 9);
        auto cb = [this](bool commit) {
            sync();
            emitChange(commit);
        };
        switch (a.kind) {
        case AdjustKind::Levels: {
            auto *view = new LevelsView(&a, &hist, cb, body);
            views.append(view);
            l->addWidget(view);
            addInt(l, QObject::tr("Input black"), 0, 253, &a.inBlack);
            addDouble(l, QObject::tr("Gamma"), 0.1, 9.99, 2, &a.gamma);
            addInt(l, QObject::tr("Input white"), 2, 255, &a.inWhite);
            addInt(l, QObject::tr("Output black"), 0, 255, &a.outBlack);
            addInt(l, QObject::tr("Output white"), 0, 255, &a.outWhite);
            break;
        }
        case AdjustKind::Curves: {
            auto *combo = new QComboBox(body);
            combo->addItems({QObject::tr("Master"), QObject::tr("Red"), QObject::tr("Green"), QObject::tr("Blue")});
            auto *top = new QHBoxLayout;
            top->addWidget(caption(QObject::tr("Channel"), body));
            top->addWidget(combo, 1);
            l->addLayout(top);
            auto *view = new CurveView(&a, &hist, cb, body);
            views.append(view);
            l->addWidget(view);
            QObject::connect(combo, &QComboBox::currentIndexChanged, view, [view](int i) {
                view->channel = i;
                view->update();
            });
            note(l, QObject::tr("Click to add a point, drag to shape the curve, double-click or drag a point away to remove it."));
            break;
        }
        case AdjustKind::HueSaturation: {
            addDouble(l, QObject::tr("Hue"), -180, 180, 0, &a.hue, QStringLiteral("°"));
            addDouble(l, QObject::tr("Saturation"), -100, 100, 0, &a.saturation);
            addDouble(l, QObject::tr("Lightness"), -100, 100, 0, &a.lightness);
            auto *colorize = new QCheckBox(QObject::tr("Colorize"), body);
            colorize->setChecked(a.colorize);
            syncs.push_back([this, colorize] {
                const QSignalBlocker b(colorize);
                colorize->setChecked(a.colorize);
            });
            QObject::connect(colorize, &QCheckBox::toggled, q, [this](bool on) {
                a.colorize = on;
                if (on && a.saturation <= 0.0) {
                    a.saturation = 25.0;
                }
                sync();
                emitChange(true);
            });
            l->addWidget(colorize);
            break;
        }
        case AdjustKind::BrightnessContrast:
            addDouble(l, QObject::tr("Brightness"), -150, 150, 0, &a.brightness);
            addDouble(l, QObject::tr("Contrast"), -50, 100, 0, &a.contrast);
            break;
        case AdjustKind::ColorBalance: {
            auto *seg = new Segmented({QObject::tr("Shadows"), QObject::tr("Midtones"), QObject::tr("Highlights")}, {}, body);
            seg->setCurrent(tone);
            l->addWidget(seg);
            const QStringList names{QObject::tr("Cyan – Red"), QObject::tr("Magenta – Green"), QObject::tr("Yellow – Blue")};
            for (int c = 0; c < 3; ++c) {
                addRow(l, names.at(c), -100, 100, 0, [this, c] { return a.balance[static_cast<size_t>(tone)][static_cast<size_t>(c)]; },
                       [this, c](double v) { a.balance[static_cast<size_t>(tone)][static_cast<size_t>(c)] = v; });
            }
            QObject::connect(seg, &Segmented::changed, q, [this](int i) {
                tone = i;
                sync();
            });
            auto *keep = new QCheckBox(QObject::tr("Preserve luminosity"), body);
            keep->setChecked(a.preserveLuminosity);
            syncs.push_back([this, keep] {
                const QSignalBlocker b(keep);
                keep->setChecked(a.preserveLuminosity);
            });
            QObject::connect(keep, &QCheckBox::toggled, q, [this](bool on) {
                a.preserveLuminosity = on;
                emitChange(true);
            });
            l->addWidget(keep);
            break;
        }
        case AdjustKind::BlackWhite: {
            const QStringList names{QObject::tr("Reds"), QObject::tr("Yellows"), QObject::tr("Greens"), QObject::tr("Cyans"), QObject::tr("Blues"), QObject::tr("Magentas")};
            for (int i = 0; i < 6; ++i) {
                addDouble(l, names.at(i), -200, 300, 0, &a.mix[static_cast<size_t>(i)], QStringLiteral("%"));
            }
            break;
        }
        case AdjustKind::Invert:
            note(l, QObject::tr("Inverts every color below this layer. Use the layer's opacity, blend mode or mask to control where and how strongly."));
            break;
        case AdjustKind::Exposure:
            addDouble(l, QObject::tr("Exposure"), -5, 5, 2, &a.exposure, QObject::tr(" EV"));
            addDouble(l, QObject::tr("Offset"), -0.5, 0.5, 3, &a.offset);
            addDouble(l, QObject::tr("Gamma correction"), 0.01, 9.99, 2, &a.exposureGamma);
            break;
        case AdjustKind::Vibrance:
            addDouble(l, QObject::tr("Vibrance"), -100, 100, 0, &a.vibrance);
            addDouble(l, QObject::tr("Saturation"), -100, 100, 0, &a.vibranceSaturation);
            break;
        case AdjustKind::Posterize:
            addInt(l, QObject::tr("Levels"), 2, 64, &a.levels);
            break;
        case AdjustKind::Threshold: {
            auto *view = new LevelsView(&a, &hist, cb, body);
            view->thresholdMode = true;
            views.append(view);
            l->addWidget(view);
            addInt(l, QObject::tr("Threshold level"), 1, 255, &a.threshold);
            break;
        }
        case AdjustKind::None:
            note(l, QObject::tr("No adjustment"));
            break;
        }
        layout->addWidget(body);
    }
};

AdjustmentEditor::AdjustmentEditor(const Adjustment &adjustment, const QImage &histogramSource, QWidget *parent)
    : QWidget(parent)
    , d(new Private)
{
    d->q = this;
    d->a = adjustment;
    d->source = histogramSource;
    d->hist = panel::computeHistogram(histogramSource);
    d->layout = new QVBoxLayout(this);
    d->layout->setContentsMargins(0, 0, 0, 0);
    d->rebuild();
}

AdjustmentEditor::~AdjustmentEditor()
{
    delete d;
}

Adjustment AdjustmentEditor::adjustment() const
{
    return d->a;
}

void AdjustmentEditor::setAdjustment(const Adjustment &adjustment)
{
    const bool sameKind = adjustment.kind == d->a.kind;
    d->a = adjustment;
    if (sameKind) {
        d->sync();
    } else {
        d->rebuild();
    }
}

void AdjustmentEditor::setHistogramSource(const QImage &image)
{
    d->source = image;
    d->hist = panel::computeHistogram(image);
    for (QWidget *v : d->views) {
        v->update();
    }
}

}
