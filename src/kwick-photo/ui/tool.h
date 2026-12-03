#pragma once

#include <QCursor>
#include <QKeySequence>
#include <QObject>
#include <QPointF>
#include <QPointer>
#include <QString>
#include <QTransform>

class QPainter;
class QKeyEvent;
class QWidget;

namespace kp {

class Editor;
class Document;
class CanvasView;

struct ToolEvent {
    QPointF pos;
    QPointF viewPos;
    qreal pressure = 1.0;
    qreal tiltX = 0.0;
    qreal tiltY = 0.0;
    qreal rotation = 0.0;
    Qt::KeyboardModifiers modifiers;
    Qt::MouseButtons buttons;
    Qt::MouseButton button = Qt::NoButton;
    bool tablet = false;
    bool touch = false;
    qint64 time = 0;
};

class Tool : public QObject {
    Q_OBJECT
public:
    Tool(Editor *editor, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group);
    ~Tool() override;

    QString id() const { return m_id; }
    QString name() const { return m_name; }
    QString iconName() const { return m_icon; }
    QKeySequence shortcut() const { return m_shortcut; }
    QString group() const { return m_group; }
    QString tip() const;

    virtual void activate() {}
    virtual void deactivate() {}
    virtual void press(const ToolEvent &event) { Q_UNUSED(event); }
    virtual void move(const ToolEvent &event) { Q_UNUSED(event); }
    virtual void release(const ToolEvent &event) { Q_UNUSED(event); }
    virtual void hover(const ToolEvent &event) { Q_UNUSED(event); }
    virtual void doubleClick(const ToolEvent &event) { Q_UNUSED(event); }
    virtual bool key(QKeyEvent *event) { Q_UNUSED(event); return false; }
    virtual void paintOverlay(QPainter &painter, const QTransform &docToView) { Q_UNUSED(painter); Q_UNUSED(docToView); }
    virtual QCursor cursor() const { return Qt::CrossCursor; }
    virtual qreal brushRadius() const { return 0.0; }
    virtual QWidget *createOptions(QWidget *parent);
    virtual bool hasPendingEdit() const { return false; }
    virtual void commit() {}
    virtual void cancel() {}
    virtual bool wantsTabletPressure() const { return false; }
    virtual bool usesSpaceForPan() const { return true; }
    virtual void documentChanged() {}

    QWidget *options(QWidget *parent);

    Editor *editor() const { return m_editor; }
    Document *doc() const;
    CanvasView *canvas() const;
    void refresh() const;

Q_SIGNALS:
    void optionsChanged();
    void cursorChanged();

private:
    Editor *m_editor;
    QString m_id;
    QString m_name;
    QString m_icon;
    QKeySequence m_shortcut;
    QString m_group;
    QPointer<QWidget> m_options;
};

}
