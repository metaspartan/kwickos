#pragma once

#include <QColor>
#include <QHash>
#include <QIcon>
#include <QObject>
#include <QPalette>
#include <QString>

class QWidget;

namespace kp {

enum class Layout {
    Cupertino,
    Redmond,
    Helsinki,
};

class Theme : public QObject {
    Q_OBJECT
public:
    static Theme *instance();

    Layout layout() const { return m_layout; }
    bool dark() const;
    bool touch() const { return m_touch; }
    bool efficient() const { return m_efficient; }
    bool reduceMotion() const { return m_reduceMotion; }
    int target() const;
    int toolButton() const;
    int iconSize() const;
    int rowHeight() const;
    int radius() const;
    int gap() const { return m_touch ? 10 : 8; }

    QColor text() const;
    QColor secondaryText() const;
    QColor accent() const;
    QColor accentText() const;
    QColor panel() const;
    QColor panelAlt() const;
    QColor separator() const;
    QColor canvasBackground() const;
    QColor hover() const;
    QColor selected() const;
    QColor control() const;

    QIcon icon(const QString &name) const;
    QPixmap pixmap(const QString &name, int size, const QColor &color) const;

    void refresh();
    void applyTo(QWidget *window);
    QString styleSheet() const;

Q_SIGNALS:
    void changed();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    explicit Theme(QObject *parent);
    void detect();

    Layout m_layout = Layout::Helsinki;
    bool m_touch = false;
    bool m_large = false;
    bool m_efficient = false;
    bool m_reduceMotion = false;
    mutable QHash<QString, QIcon> m_icons;
};

}
