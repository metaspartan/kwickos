#pragma once

#include <QColor>
#include <QFrame>
#include <QList>
#include <QStringList>
#include <QToolButton>
#include <QWidget>

class QSlider;
class QSpinBox;
class QDoubleSpinBox;
class QLabel;
class QButtonGroup;
class QHBoxLayout;
class QComboBox;

namespace kp {

class SliderField : public QWidget {
    Q_OBJECT
public:
    SliderField(const QString &label, int minimum, int maximum, int value, const QString &suffix = QString(), QWidget *parent = nullptr);
    int value() const;
    void setValue(int value);
    void setRange(int minimum, int maximum);
    void setCompact(bool compact);
    void setSliderWidth(int width);
    QSlider *slider() const { return m_slider; }

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

public:
    QSpinBox *spin() const { return m_spin; }

Q_SIGNALS:
    void valueChanged(int value);
    void editingFinished();

private:
    QLabel *m_label;
    QSlider *m_slider;
    QSpinBox *m_spin;
    QPointF m_scrubStart;
    int m_scrubValue = 0;
    bool m_scrubbing = false;
};

class DoubleSliderField : public QWidget {
    Q_OBJECT
public:
    DoubleSliderField(const QString &label, double minimum, double maximum, double value, int decimals, const QString &suffix = QString(), QWidget *parent = nullptr);
    double value() const;
    void setValue(double value);
    void setSliderWidth(int width);
    void setCompact(bool compact);

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

Q_SIGNALS:
    void valueChanged(double value);
    void editingFinished();

private:
    QLabel *m_label;
    QSlider *m_slider;
    QDoubleSpinBox *m_spin;
    double m_scale;
    QPointF m_scrubStart;
    double m_scrubValue = 0.0;
    bool m_scrubbing = false;
};

class IconButton : public QToolButton {
    Q_OBJECT
public:
    IconButton(const QString &icon, const QString &tip, QWidget *parent = nullptr, bool checkable = false);
    void setIconName(const QString &icon);

protected:
    bool event(QEvent *event) override;

private:
    QString m_icon;
};

class Segmented : public QWidget {
    Q_OBJECT
public:
    Segmented(const QStringList &labels, const QStringList &icons, QWidget *parent = nullptr);
    int current() const { return m_current; }
    void setCurrent(int index);
    void setToolTips(const QStringList &tips);

Q_SIGNALS:
    void changed(int index);

protected:
    void paintEvent(QPaintEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    QSize sizeHint() const override;
    QSize minimumSizeHint() const override;
    bool event(QEvent *event) override;

private:
    QRectF segmentRect(int i) const;
    int segmentAt(const QPoint &pos) const;

    QStringList m_labels;
    QStringList m_icons;
    QStringList m_tips;
    int m_current = 0;
};

class ColorButton : public QToolButton {
    Q_OBJECT
public:
    explicit ColorButton(const QColor &color, QWidget *parent = nullptr);
    QColor color() const { return m_color; }
    void setColor(const QColor &color);
    void setAlphaEnabled(bool on) { m_alpha = on; }

Q_SIGNALS:
    void colorChanged(const QColor &color);

protected:
    void paintEvent(QPaintEvent *event) override;

private:
    QColor m_color;
    bool m_alpha = false;
};

QFrame *separatorLine(QWidget *parent, Qt::Orientation orientation = Qt::Vertical);
QLabel *caption(const QString &text, QWidget *parent);
QHBoxLayout *optionsLayout(QWidget *widget);
QComboBox *comboBox(const QStringList &items, QWidget *parent);

}
