#pragma once

#include <QColor>
#include <QList>
#include <QObject>
#include <QPointer>
#include <QString>

#include "canvasview.h"
#include "core/document.h"

class QMainWindow;
class QWidget;

namespace kp {

class Document;
class CanvasView;
class Tool;
struct Layer;

class Editor : public QObject {
    Q_OBJECT
public:
    explicit Editor(QObject *parent = nullptr);
    ~Editor() override;

    static Editor *instance();

    Document *document() const { return m_document; }
    CanvasView *canvas() const { return m_canvas; }
    void setCurrent(Document *document, CanvasView *canvas);

    QColor foreground() const { return m_fg; }
    QColor background() const { return m_bg; }
    void setForeground(const QColor &color);
    void setBackground(const QColor &color);
    void swapColors();
    void resetColors();
    QList<QColor> recentColors() const { return m_recent; }
    void addRecentColor(const QColor &color);

    QList<Tool *> tools() const { return m_tools; }
    Tool *tool() const { return m_tool; }
    Tool *toolById(const QString &id) const;
    void addTool(Tool *tool);
    void setTool(Tool *tool);
    void setTool(const QString &id);

    QWidget *window() const { return m_window; }
    void setWindow(QWidget *window) { m_window = window; }

    void status(const QString &message, int timeout = 3000);
    bool ensureEditablePixels(bool allowMask = true);
    QString nextLayerName(const QString &base) const;

Q_SIGNALS:
    void documentChanged(Document *document);
    void colorsChanged();
    void toolChanged(Tool *tool);
    void statusMessage(const QString &message, int timeout);
    void adjustmentRequested(int kind);

private:
    QPointer<Document> m_document;
    QPointer<CanvasView> m_canvas;
    QPointer<QWidget> m_window;
    QColor m_fg = Qt::black;
    QColor m_bg = Qt::white;
    QList<QColor> m_recent;
    QList<Tool *> m_tools;
    Tool *m_tool = nullptr;
};

}
