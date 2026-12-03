#include "widgets.h"

#include "theme.h"

#include <QColorDialog>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QEvent>
#include <QHBoxLayout>
#include <QLabel>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QSlider>
#include <QSpinBox>
#include <QToolTip>
#include <QHelpEvent>
#include <cmath>

namespace kp {

SliderField::SliderField(const QString &label, int minimum, int maximum, int value, const QString &suffix, QWidget *parent)
    : QWidget(parent)
{
    auto *l = new QHBoxLayout(this);
    l->setContentsMargins(0, 0, 0, 0);
    l->setSpacing(6);
    m_label = new QLabel(label, this);
    m_label->setObjectName(QStringLiteral("Caption"));
    m_slider = new QSlider(Qt::Horizontal, this);
    m_slider->setRange(minimum, maximum);
    m_slider->setValue(value);
    m_slider->setFixedWidth(Theme::instance()->touch() ? 140 : 96);
    m_spin = new QSpinBox(this);
    m_spin->setRange(minimum, maximum);
    m_spin->setValue(value);
    m_spin->setSuffix(suffix);
    m_spin->setButtonSymbols(QAbstractSpinBox::NoButtons);
    m_spin->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    m_spin->setKeyboardTracking(false);
    m_spin->setFixedWidth(m_spin->fontMetrics().horizontalAdvance(QString::number(maximum) + suffix) + 22);
    if (label.isEmpty()) {
        m_label->hide();
    }
    l->addWidget(m_label);
    l->addWidget(m_slider);
    l->addWidget(m_spin);
    connect(m_slider, &QSlider::valueChanged, this, [this](int v) {
        const QSignalBlocker b(m_spin);
        m_spin->setValue(v);
        Q_EMIT valueChanged(v);
    });
    connect(m_slider, &QSlider::sliderReleased, this, &SliderField::editingFinished);
    connect(m_spin, &QSpinBox::valueChanged, this, [this](int v) {
        const QSignalBlocker b(m_slider);
        m_slider->setValue(v);
        Q_EMIT valueChanged(v);
        Q_EMIT editingFinished();
    });
}

int SliderField::value() const
{
    return m_slider->value();
}

void SliderField::setValue(int value)
{
    const QSignalBlocker a(m_slider);
    const QSignalBlocker b(m_spin);
    m_slider->setValue(value);
    m_spin->setValue(value);
}

void SliderField::setRange(int minimum, int maximum)
{
    m_slider->setRange(minimum, maximum);
    m_spin->setRange(minimum, maximum);
}

void SliderField::setCompact(bool compact)
{
    m_slider->setVisible(!compact);
    m_label->setCursor(compact ? Qt::SizeHorCursor : Qt::ArrowCursor);
    m_label->setToolTip(compact ? tr("Drag left or right to change") : QString());
    m_spin->setFrame(!compact);
    if (compact) {
        m_label->installEventFilter(this);
        m_label->show();
    } else {
        m_label->removeEventFilter(this);
    }
}

bool SliderField::eventFilter(QObject *watched, QEvent *event)
{
    if (watched != m_label) {
        return QWidget::eventFilter(watched, event);
    }
    if (event->type() == QEvent::MouseButtonPress) {
        auto *me = static_cast<QMouseEvent *>(event);
        m_scrubbing = true;
        m_scrubStart = me->globalPosition();
        m_scrubValue = value();
        return true;
    }
    if (event->type() == QEvent::MouseMove && m_scrubbing) {
        auto *me = static_cast<QMouseEvent *>(event);
        const double range = m_slider->maximum() - m_slider->minimum();
        const double perPx = std::max(range / 240.0, 1.0 / 3.0);
        const int v = std::clamp(int(std::lround(m_scrubValue + (me->globalPosition().x() - m_scrubStart.x()) * perPx)), m_slider->minimum(), m_slider->maximum());
        if (v != value()) {
            m_slider->setValue(v);
        }
        return true;
    }
    if (event->type() == QEvent::MouseButtonRelease && m_scrubbing) {
        m_scrubbing = false;
        Q_EMIT editingFinished();
        return true;
    }
    return QWidget::eventFilter(watched, event);
}

void SliderField::setSliderWidth(int width)
{
    m_slider->setFixedWidth(width);
}

DoubleSliderField::DoubleSliderField(const QString &label, double minimum, double maximum, double value, int decimals, const QString &suffix, QWidget *parent)
    : QWidget(parent)
    , m_scale(std::pow(10.0, decimals))
{
    auto *l = new QHBoxLayout(this);
    l->setContentsMargins(0, 0, 0, 0);
    l->setSpacing(6);
    m_label = new QLabel(label, this);
    m_label->setObjectName(QStringLiteral("Caption"));
    m_slider = new QSlider(Qt::Horizontal, this);
    m_slider->setRange(int(std::lround(minimum * m_scale)), int(std::lround(maximum * m_scale)));
    m_slider->setValue(int(std::lround(value * m_scale)));
    m_slider->setFixedWidth(Theme::instance()->touch() ? 140 : 96);
    m_spin = new QDoubleSpinBox(this);
    m_spin->setRange(minimum, maximum);
    m_spin->setDecimals(decimals);
    m_spin->setSingleStep(1.0 / m_scale);
    m_spin->setValue(value);
    m_spin->setSuffix(suffix);
    m_spin->setButtonSymbols(QAbstractSpinBox::NoButtons);
    m_spin->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    m_spin->setKeyboardTracking(false);
    m_spin->setFixedWidth(m_spin->fontMetrics().horizontalAdvance(QString::number(maximum, 'f', decimals) + suffix) + 24);
    if (label.isEmpty()) {
        m_label->hide();
    }
    l->addWidget(m_label);
    l->addWidget(m_slider);
    l->addWidget(m_spin);
    connect(m_slider, &QSlider::valueChanged, this, [this](int v) {
        const QSignalBlocker b(m_spin);
        m_spin->setValue(v / m_scale);
        Q_EMIT valueChanged(v / m_scale);
    });
    connect(m_slider, &QSlider::sliderReleased, this, &DoubleSliderField::editingFinished);
    connect(m_spin, &QDoubleSpinBox::valueChanged, this, [this](double v) {
        const QSignalBlocker b(m_slider);
        m_slider->setValue(int(std::lround(v * m_scale)));
        Q_EMIT valueChanged(v);
        Q_EMIT editingFinished();
    });
}

double DoubleSliderField::value() const
{
    return m_spin->value();
}

void DoubleSliderField::setValue(double value)
{
    const QSignalBlocker a(m_slider);
    const QSignalBlocker b(m_spin);
    m_spin->setValue(value);
    m_slider->setValue(int(std::lround(value * m_scale)));
}

void DoubleSliderField::setSliderWidth(int width)
{
    m_slider->setFixedWidth(width);
}

void DoubleSliderField::setCompact(bool compact)
{
    m_slider->setVisible(!compact);
    m_label->setCursor(compact ? Qt::SizeHorCursor : Qt::ArrowCursor);
    m_label->setToolTip(compact ? tr("Drag left or right to change") : QString());
    m_spin->setFrame(!compact);
    if (compact) {
        m_label->installEventFilter(this);
        m_label->show();
    } else {
        m_label->removeEventFilter(this);
    }
}

bool DoubleSliderField::eventFilter(QObject *watched, QEvent *event)
{
    if (watched != m_label) {
        return QWidget::eventFilter(watched, event);
    }
    if (event->type() == QEvent::MouseButtonPress) {
        auto *me = static_cast<QMouseEvent *>(event);
        m_scrubbing = true;
        m_scrubStart = me->globalPosition();
        m_scrubValue = value();
        return true;
    }
    if (event->type() == QEvent::MouseMove && m_scrubbing) {
        auto *me = static_cast<QMouseEvent *>(event);
        const double range = m_spin->maximum() - m_spin->minimum();
        const double v = std::clamp(m_scrubValue + (me->globalPosition().x() - m_scrubStart.x()) * range / 240.0, m_spin->minimum(), m_spin->maximum());
        m_slider->setValue(int(std::lround(v * m_scale)));
        return true;
    }
    if (event->type() == QEvent::MouseButtonRelease && m_scrubbing) {
        m_scrubbing = false;
        Q_EMIT editingFinished();
        return true;
    }
    return QWidget::eventFilter(watched, event);
}

IconButton::IconButton(const QString &icon, const QString &tip, QWidget *parent, bool checkable)
    : QToolButton(parent)
    , m_icon(icon)
{
    setObjectName(QStringLiteral("FlatButton"));
    setToolTip(tip);
    setAccessibleName(tip);
    setCheckable(checkable);
    setAutoRaise(true);
    setFocusPolicy(Qt::TabFocus);
    const int s = Theme::instance()->touch() ? Theme::instance()->target() : 28;
    setFixedSize(s, s);
    setIconSize(QSize(Theme::instance()->iconSize(), Theme::instance()->iconSize()));
    setIcon(Theme::instance()->icon(icon));
}

void IconButton::setIconName(const QString &icon)
{
    m_icon = icon;
    setIcon(Theme::instance()->icon(icon));
}

bool IconButton::event(QEvent *event)
{
    if (event->type() == QEvent::PaletteChange || event->type() == QEvent::StyleChange) {
        setIcon(Theme::instance()->icon(m_icon));
    }
    return QToolButton::event(event);
}

Segmented::Segmented(const QStringList &labels, const QStringList &icons, QWidget *parent)
    : QWidget(parent)
    , m_labels(labels)
    , m_icons(icons)
{
    setFocusPolicy(Qt::TabFocus);
    setAttribute(Qt::WA_Hover);
    setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
}

void Segmented::setCurrent(int index)
{
    if (index == m_current) {
        return;
    }
    m_current = index;
    update();
}

void Segmented::setToolTips(const QStringList &tips)
{
    m_tips = tips;
}

QSize Segmented::sizeHint() const
{
    const int n = std::max<qsizetype>(m_labels.size(), m_icons.size());
    int w = 0;
    QFont bold = font();
    bold.setWeight(QFont::DemiBold);
    const QFontMetrics fm(bold);
    for (int i = 0; i < n; ++i) {
        int sw = 14;
        if (i < m_icons.size() && !m_icons.at(i).isEmpty()) {
            sw += Theme::instance()->iconSize() + 5;
        }
        if (i < m_labels.size() && !m_labels.at(i).isEmpty()) {
            sw += fm.horizontalAdvance(m_labels.at(i)) + 10;
        }
        w += std::max(sw, Theme::instance()->touch() ? 48 : 32);
    }
    const int h = Theme::instance()->touch() ? Theme::instance()->target() : 26;
    return QSize(w + 4, h);
}

QSize Segmented::minimumSizeHint() const
{
    return sizeHint();
}

QRectF Segmented::segmentRect(int i) const
{
    const int n = std::max<int>(1, int(std::max<qsizetype>(m_labels.size(), m_icons.size())));
    const qreal avail = width() - 4.0;
    QList<qreal> need;
    qreal total = 0.0;
    bool fits = true;
    QFont bold = font();
    bold.setWeight(QFont::DemiBold);
    const QFontMetrics fm(bold);
    for (int k = 0; k < n; ++k) {
        qreal sw = 14.0;
        if (k < m_icons.size() && !m_icons.at(k).isEmpty()) {
            sw += Theme::instance()->iconSize() + 5;
        }
        if (k < m_labels.size() && !m_labels.at(k).isEmpty()) {
            sw += fm.horizontalAdvance(m_labels.at(k)) + 10;
        }
        need.append(sw);
        total += sw;
        if (sw > avail / n) {
            fits = false;
        }
    }
    if (fits || total <= 0.0) {
        const qreal w = avail / n;
        return QRectF(2.0 + i * w, 2.0, w, height() - 4.0);
    }
    qreal x = 2.0;
    for (int k = 0; k < i; ++k) {
        x += need.at(k) * avail / total;
    }
    return QRectF(x, 2.0, need.at(i) * avail / total, height() - 4.0);
}

int Segmented::segmentAt(const QPoint &pos) const
{
    const int n = int(std::max<qsizetype>(m_labels.size(), m_icons.size()));
    for (int i = 0; i < n; ++i) {
        if (segmentRect(i).contains(pos)) {
            return i;
        }
    }
    return -1;
}

void Segmented::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    Theme *t = Theme::instance();
    const qreal r = t->radius() + 1;
    QRectF outer = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
    p.setPen(Qt::NoPen);
    p.setBrush(t->control());
    p.drawRoundedRect(outer, r, r);
    const int n = int(std::max<qsizetype>(m_labels.size(), m_icons.size()));
    for (int i = 0; i < n; ++i) {
        const QRectF sr = segmentRect(i);
        const bool on = i == m_current;
        if (on) {
            if (t->layout() == Layout::Cupertino) {
                QColor fill = t->dark() ? QColor(255, 255, 255, 46) : QColor(255, 255, 255);
                p.setBrush(QColor(0, 0, 0, t->dark() ? 0 : 22));
                p.drawRoundedRect(sr.adjusted(0, 0.6, 0, 0.6), r - 1.5, r - 1.5);
                p.setBrush(fill);
                p.drawRoundedRect(sr, r - 1.5, r - 1.5);
            } else {
                p.setBrush(t->selected());
                p.drawRoundedRect(sr, r - 1.5, r - 1.5);
            }
        } else if (i > 0 && i - 1 != m_current) {
            QColor sepc = t->separator();
            p.setPen(QPen(sepc, 1.0));
            p.drawLine(QPointF(sr.left(), sr.top() + 5), QPointF(sr.left(), sr.bottom() - 5));
            p.setPen(Qt::NoPen);
        }
        const QColor fg = on && t->layout() != Layout::Cupertino ? t->accent() : t->text();
        QString label = i < m_labels.size() ? m_labels.at(i) : QString();
        QString icon = i < m_icons.size() ? m_icons.at(i) : QString();
        const int is = t->iconSize();
        int contentW = 0;
        if (!icon.isEmpty()) {
            contentW += is;
        }
        if (!label.isEmpty()) {
            contentW += (icon.isEmpty() ? 0 : 5) + fontMetrics().horizontalAdvance(label);
        }
        qreal x = sr.center().x() - contentW / 2.0;
        if (!icon.isEmpty()) {
            const QPixmap pm = t->pixmap(icon, is, fg);
            p.drawPixmap(QPointF(std::round(x), std::round(sr.center().y() - is / 2.0)), pm);
            x += is + 5;
        }
        if (!label.isEmpty()) {
            QFont f = font();
            if (on) {
                f.setWeight(QFont::DemiBold);
            }
            p.setFont(f);
            p.setPen(fg);
            p.drawText(QRectF(x, sr.top(), sr.right() - x, sr.height()), Qt::AlignVCenter | Qt::AlignLeft, label);
            p.setPen(Qt::NoPen);
        }
    }
}

void Segmented::mousePressEvent(QMouseEvent *event)
{
    const int i = segmentAt(event->position().toPoint());
    if (i >= 0 && i != m_current) {
        m_current = i;
        update();
        Q_EMIT changed(i);
    }
}

bool Segmented::event(QEvent *event)
{
    if (event->type() == QEvent::ToolTip) {
        auto *he = static_cast<QHelpEvent *>(event);
        const int i = segmentAt(he->pos());
        if (i >= 0 && i < m_tips.size()) {
            QToolTip::showText(he->globalPos(), m_tips.at(i), this);
        } else {
            QToolTip::hideText();
        }
        return true;
    }
    if (event->type() == QEvent::KeyPress) {
        auto *ke = static_cast<QKeyEvent *>(event);
        const int n = int(std::max<qsizetype>(m_labels.size(), m_icons.size()));
        if (ke->key() == Qt::Key_Left && m_current > 0) {
            setCurrent(m_current - 1);
            Q_EMIT changed(m_current);
            return true;
        }
        if (ke->key() == Qt::Key_Right && m_current + 1 < n) {
            setCurrent(m_current + 1);
            Q_EMIT changed(m_current);
            return true;
        }
    }
    return QWidget::event(event);
}

ColorButton::ColorButton(const QColor &color, QWidget *parent)
    : QToolButton(parent)
    , m_color(color)
{
    const int s = Theme::instance()->touch() ? Theme::instance()->target() : 26;
    setFixedSize(s + 10, s);
    setCursor(Qt::PointingHandCursor);
    connect(this, &QToolButton::clicked, this, [this] {
        QColorDialog::ColorDialogOptions opts;
        if (m_alpha) {
            opts |= QColorDialog::ShowAlphaChannel;
        }
        const QColor c = QColorDialog::getColor(m_color, window(), tr("Choose a Color"), opts);
        if (c.isValid()) {
            setColor(c);
            Q_EMIT colorChanged(c);
        }
    });
}

void ColorButton::setColor(const QColor &color)
{
    m_color = color;
    update();
}

void ColorButton::paintEvent(QPaintEvent *)
{
    QPainter p(this);
    p.setRenderHint(QPainter::Antialiasing);
    Theme *t = Theme::instance();
    const QRectF r = QRectF(rect()).adjusted(2.5, 2.5, -2.5, -2.5);
    const qreal rad = t->radius();
    QPainterPath path;
    path.addRoundedRect(r, rad, rad);
    p.setClipPath(path);
    if (m_color.alpha() < 255) {
        for (int y = 0; y < height(); y += 5) {
            for (int x = 0; x < width(); x += 5) {
                p.fillRect(x, y, 5, 5, ((x + y) / 5) % 2 ? QColor(200, 200, 200) : QColor(255, 255, 255));
            }
        }
    }
    p.fillRect(r, m_color);
    p.setClipping(false);
    p.setPen(QPen(t->separator().darker(140), 1.0));
    p.setBrush(Qt::NoBrush);
    p.drawRoundedRect(r, rad, rad);
    if (hasFocus()) {
        p.setPen(QPen(t->accent(), 2.0));
        p.drawRoundedRect(r.adjusted(-1.5, -1.5, 1.5, 1.5), rad + 1, rad + 1);
    }
}

QFrame *separatorLine(QWidget *parent, Qt::Orientation orientation)
{
    auto *f = new QFrame(parent);
    f->setFrameShape(orientation == Qt::Vertical ? QFrame::VLine : QFrame::HLine);
    f->setFrameShadow(QFrame::Plain);
    QPalette pal = f->palette();
    pal.setColor(QPalette::WindowText, Theme::instance()->separator());
    f->setPalette(pal);
    if (orientation == Qt::Vertical) {
        f->setFixedWidth(9);
        f->setFixedHeight(Theme::instance()->touch() ? 28 : 20);
    }
    return f;
}

QLabel *caption(const QString &text, QWidget *parent)
{
    auto *l = new QLabel(text, parent);
    l->setObjectName(QStringLiteral("Caption"));
    return l;
}

QHBoxLayout *optionsLayout(QWidget *widget)
{
    auto *l = new QHBoxLayout(widget);
    l->setContentsMargins(0, 0, 0, 0);
    l->setSpacing(Theme::instance()->touch() ? 12 : 10);
    return l;
}

QComboBox *comboBox(const QStringList &items, QWidget *parent)
{
    auto *c = new QComboBox(parent);
    c->addItems(items);
    return c;
}

}
