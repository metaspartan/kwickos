#pragma once

#include <QPointer>
#include <QWidget>

namespace kp {

class Document;
class CanvasView;
class Editor;

class Ruler : public QWidget {
    Q_OBJECT
public:
    Ruler(Qt::Orientation orientation, CanvasView *canvas, QWidget *parent);
    void setCursorPos(const QPointF &docPos, bool inside);

protected:
    void paintEvent(QPaintEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;

public:
    QSize sizeHint() const override;

private:
    Qt::Orientation m_orientation;
    CanvasView *m_canvas;
    QPointF m_cursor;
    bool m_inside = false;
};

class DocView : public QWidget {
    Q_OBJECT
public:
    DocView(Editor *editor, Document *document, QWidget *parent);
    ~DocView() override;

    Document *document() const { return m_doc; }
    CanvasView *canvas() const { return m_canvas; }
    void setRulersVisible(bool on);
    bool rulersVisible() const;

private:
    Document *m_doc;
    CanvasView *m_canvas;
    Ruler *m_hRuler;
    Ruler *m_vRuler;
    QWidget *m_corner;
};

}
