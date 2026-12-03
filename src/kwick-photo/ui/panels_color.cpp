#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "editor.h"
#include "panels.h"
#include "theme.h"
#include "widgets.h"

#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QRegularExpressionValidator>
#include <QSpinBox>
#include <QVBoxLayout>
#include <cmath>
#include <functional>

namespace kp {

namespace {

class SvSquare : public QWidget {
public:
    explicit SvSquare(QWidget *parent)
        : QWidget(parent)
    {
        setMinimumHeight(Theme::instance()->touch() ? 150 : 118);
        setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Expanding);
        setCursor(Qt::CrossCursor);
    }

    qreal hue = 0.0;
    qreal sat = 0.0;
    qreal val = 0.0;
    std::function<void(bool)> onChange;

protected:
    QRectF area() const { return QRectF(rect()).adjusted(1, 1, -1, -1); }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        const QRectF r = area();
        const qreal rad = Theme::instance()->radius();
        QPainterPath clip;
        clip.addRoundedRect(r, rad, rad);
        p.setClipPath(clip);
        p.fillRect(r, QColor::fromHsvF(std::clamp(hue, 0.0, 1.0), 1.0, 1.0));
        QLinearGradient white(r.topLeft(), r.topRight());
        white.setColorAt(0, QColor(255, 255, 255, 255));
        white.setColorAt(1, QColor(255, 255, 255, 0));
        p.fillRect(r, white);
        QLinearGradient black(r.topLeft(), r.bottomLeft());
        black.setColorAt(0, QColor(0, 0, 0, 0));
        black.setColorAt(1, QColor(0, 0, 0, 255));
        p.fillRect(r, black);
        p.setClipping(false);
        p.setPen(QPen(Theme::instance()->separator(), 1.0));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(r, rad, rad);
        const QPointF c(r.left() + sat * r.width(), r.top() + (1.0 - val) * r.height());
        const qreal ring = Theme::instance()->touch() ? 8.0 : 6.0;
        p.setPen(QPen(QColor(0, 0, 0, 120), 3.0));
        p.drawEllipse(c, ring, ring);
        p.setPen(QPen(Qt::white, 1.8));
        p.drawEllipse(c, ring, ring);
    }

    void pick(const QPointF &pos, bool commit)
    {
        const QRectF r = area();
        sat = std::clamp((pos.x() - r.left()) / r.width(), 0.0, 1.0);
        val = std::clamp(1.0 - (pos.y() - r.top()) / r.height(), 0.0, 1.0);
        update();
        if (onChange) {
            onChange(commit);
        }
    }

    void mousePressEvent(QMouseEvent *e) override { pick(e->position(), false); }
    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (e->buttons() & Qt::LeftButton) {
            pick(e->position(), false);
        }
    }
    void mouseReleaseEvent(QMouseEvent *e) override { pick(e->position(), true); }
};

class HueStrip : public QWidget {
public:
    explicit HueStrip(QWidget *parent)
        : QWidget(parent)
    {
        setFixedHeight(Theme::instance()->touch() ? 26 : 14);
        setCursor(Qt::PointingHandCursor);
    }

    qreal hue = 0.0;
    std::function<void(bool)> onChange;

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        const QRectF r = QRectF(rect()).adjusted(1, 2, -1, -2);
        QLinearGradient g(r.topLeft(), r.topRight());
        for (int i = 0; i <= 12; ++i) {
            g.setColorAt(i / 12.0, QColor::fromHsvF(std::min(i / 12.0, 0.9999), 1.0, 1.0));
        }
        p.setPen(Qt::NoPen);
        p.setBrush(g);
        p.drawRoundedRect(r, r.height() / 2, r.height() / 2);
        const qreal x = r.left() + hue * r.width();
        const qreal rad = r.height() / 2.0 + 2.0;
        p.setBrush(QColor::fromHsvF(std::clamp(hue, 0.0, 0.9999), 1.0, 1.0));
        p.setPen(QPen(QColor(0, 0, 0, 90), 3.0));
        p.drawEllipse(QPointF(x, r.center().y()), rad, rad);
        p.setPen(QPen(Qt::white, 2.0));
        p.drawEllipse(QPointF(x, r.center().y()), rad, rad);
    }

    void pick(qreal x, bool commit)
    {
        const QRectF r = QRectF(rect()).adjusted(1, 2, -1, -2);
        hue = std::clamp((x - r.left()) / r.width(), 0.0, 1.0);
        update();
        if (onChange) {
            onChange(commit);
        }
    }

    void mousePressEvent(QMouseEvent *e) override { pick(e->position().x(), false); }
    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (e->buttons() & Qt::LeftButton) {
            pick(e->position().x(), false);
        }
    }
    void mouseReleaseEvent(QMouseEvent *e) override { pick(e->position().x(), true); }
};

class Swatches : public QWidget {
public:
    Swatches(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        const int s = Theme::instance()->touch() ? 52 : 40;
        setFixedSize(s, s);
        setCursor(Qt::PointingHandCursor);
    }

    bool editBackground = false;
    std::function<void()> onTarget;

protected:
    QRectF fgRect() const
    {
        const qreal s = width() * 0.64;
        return QRectF(1, 1, s, s);
    }
    QRectF bgRect() const
    {
        const qreal s = width() * 0.64;
        return QRectF(width() - s - 1, height() - s - 1, s, s);
    }

    void drawSwatch(QPainter &p, const QRectF &r, const QColor &c, bool active)
    {
        Theme *t = Theme::instance();
        const qreal rad = std::max(3, t->radius() - 2);
        p.setPen(QPen(t->panel(), 2.0));
        p.setBrush(c);
        p.drawRoundedRect(r, rad, rad);
        p.setPen(QPen(active ? t->accent() : t->separator().darker(150), active ? 2.0 : 1.0));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(r.adjusted(0.5, 0.5, -0.5, -0.5), rad, rad);
    }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        drawSwatch(p, bgRect(), m_editor->background(), editBackground);
        drawSwatch(p, fgRect(), m_editor->foreground(), !editBackground);
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        const bool fg = fgRect().contains(e->position());
        editBackground = !fg && bgRect().contains(e->position());
        update();
        if (onTarget) {
            onTarget();
        }
    }

private:
    Editor *m_editor;
};

class RecentRow : public QWidget {
public:
    RecentRow(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        setFixedHeight(cell() + 4);
        setCursor(Qt::PointingHandCursor);
        setToolTip(tr("Recent colors"));
    }

    std::function<void(const QColor &)> onPick;

protected:
    int cell() const { return Theme::instance()->touch() ? 26 : 16; }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        Theme *t = Theme::instance();
        const QList<QColor> colors = m_editor->recentColors();
        const int c = cell();
        const int gap = 5;
        for (int i = 0; i < colors.size(); ++i) {
            const QRectF r(1 + i * (c + gap), 2, c, c);
            if (r.right() > width()) {
                break;
            }
            p.setPen(QPen(t->separator().darker(140), 1.0));
            p.setBrush(colors.at(i));
            p.drawRoundedRect(r.adjusted(0.5, 0.5, -0.5, -0.5), 3, 3);
        }
        if (colors.isEmpty()) {
            p.setPen(t->secondaryText());
            p.drawText(rect(), Qt::AlignVCenter | Qt::AlignLeft, tr("Recent colors appear here"));
        }
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        const QList<QColor> colors = m_editor->recentColors();
        const int i = int(e->position().x()) / (cell() + 5);
        if (i >= 0 && i < colors.size() && onPick) {
            onPick(colors.at(i));
        }
    }

private:
    Editor *m_editor;
};

class ColorPanel : public QWidget {
public:
    ColorPanel(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        auto *l = new QVBoxLayout(this);
        l->setContentsMargins(10, 8, 10, 8);
        l->setSpacing(7);
        m_sv = new SvSquare(this);
        m_hue = new HueStrip(this);
        l->addWidget(m_sv, 1);
        l->addWidget(m_hue);

        auto *row = new QHBoxLayout;
        row->setSpacing(6);
        m_swatches = new Swatches(editor, this);
        row->addWidget(m_swatches, 0, Qt::AlignTop);
        auto *tools = new QVBoxLayout;
        tools->setSpacing(2);
        auto *swap = new IconButton(QStringLiteral("swap"), tr("Swap colors (X)"), this);
        auto *reset = new IconButton(QStringLiteral("reset-colors"), tr("Default colors (D)"), this);
        tools->addWidget(swap);
        tools->addWidget(reset);
        row->addLayout(tools);
        auto *fields = new QVBoxLayout;
        fields->setSpacing(4);
        m_hex = new QLineEdit(this);
        m_hex->setValidator(new QRegularExpressionValidator(QRegularExpression(QStringLiteral("#?[0-9A-Fa-f]{0,6}")), m_hex));
        m_hex->setAlignment(Qt::AlignCenter);
        m_hex->setToolTip(tr("Hexadecimal color"));
        fields->addWidget(m_hex);
        auto *rgb = new QHBoxLayout;
        rgb->setSpacing(4);
        const QStringList names{tr("R"), tr("G"), tr("B")};
        for (int i = 0; i < 3; ++i) {
            auto *s = new QSpinBox(this);
            s->setRange(0, 255);
            s->setButtonSymbols(QAbstractSpinBox::NoButtons);
            s->setAlignment(Qt::AlignCenter);
            s->setKeyboardTracking(false);
            s->setToolTip(names.at(i));
            s->setPrefix(names.at(i) + QLatin1Char(' '));
            m_rgb[i] = s;
            rgb->addWidget(s);
            connect(s, &QSpinBox::valueChanged, this, [this] {
                if (m_loading) {
                    return;
                }
                apply(QColor(m_rgb[0]->value(), m_rgb[1]->value(), m_rgb[2]->value()), true, true);
            });
        }
        fields->addLayout(rgb);
        row->addLayout(fields, 1);
        l->addLayout(row);
        m_recent = new RecentRow(editor, this);
        l->addWidget(m_recent);

        m_sv->onChange = [this](bool commit) { apply(QColor::fromHsvF(m_hue->hue >= 1.0 ? 0.9999 : m_hue->hue, m_sv->sat, m_sv->val), commit, false); };
        m_hue->onChange = [this](bool commit) {
            m_sv->hue = m_hue->hue;
            m_sv->update();
            apply(QColor::fromHsvF(m_hue->hue >= 1.0 ? 0.9999 : m_hue->hue, m_sv->sat, m_sv->val), commit, false);
        };
        m_swatches->onTarget = [this] { load(); };
        m_recent->onPick = [this](const QColor &c) { apply(c, false, true); };
        connect(m_hex, &QLineEdit::editingFinished, this, [this] {
            QString s = m_hex->text().trimmed();
            if (!s.startsWith(QLatin1Char('#'))) {
                s.prepend(QLatin1Char('#'));
            }
            if (s.size() == 4) {
                s = QStringLiteral("#%1%1%2%2%3%3").arg(s.at(1)).arg(s.at(2)).arg(s.at(3));
            }
            const QColor c(s);
            if (c.isValid()) {
                apply(c, true, true);
            } else {
                load();
            }
        });
        connect(swap, &QToolButton::clicked, editor, &Editor::swapColors);
        connect(reset, &QToolButton::clicked, editor, &Editor::resetColors);
        connect(editor, &Editor::colorsChanged, this, [this] {
            if (!m_applying) {
                load();
            }
            m_swatches->update();
            m_recent->update();
        });
        load();
    }

private:
    QColor current() const { return m_swatches->editBackground ? m_editor->background() : m_editor->foreground(); }

    void apply(const QColor &color, bool commit, bool reloadHsv)
    {
        m_applying = true;
        if (m_swatches->editBackground) {
            m_editor->setBackground(color);
        } else {
            m_editor->setForeground(color);
        }
        if (commit) {
            m_editor->addRecentColor(color);
        }
        m_applying = false;
        if (reloadHsv) {
            load();
        } else {
            loadFields(color);
        }
        m_swatches->update();
    }

    void loadFields(const QColor &c)
    {
        m_loading = true;
        m_hex->setText(c.name(QColor::HexRgb).toUpper());
        m_rgb[0]->setValue(c.red());
        m_rgb[1]->setValue(c.green());
        m_rgb[2]->setValue(c.blue());
        m_loading = false;
    }

    void load()
    {
        const QColor c = current().toHsv();
        qreal h = c.hsvHueF();
        if (h >= 0.0) {
            m_hue->hue = h;
        }
        m_sv->hue = m_hue->hue;
        m_sv->sat = c.hsvSaturationF();
        m_sv->val = c.valueF();
        m_sv->update();
        m_hue->update();
        loadFields(current());
    }

    Editor *m_editor;
    SvSquare *m_sv;
    HueStrip *m_hue;
    Swatches *m_swatches;
    QLineEdit *m_hex;
    QSpinBox *m_rgb[3];
    RecentRow *m_recent;
    bool m_loading = false;
    bool m_applying = false;
};

}

QWidget *createColorPanel(Editor *editor, QWidget *parent)
{
    return new ColorPanel(editor, parent);
}

}
