#pragma once

#include "core/layer.h"
#include "tool.h"

#include <QImage>
#include <QRect>
#include <QString>

namespace kp {

class Editor;
class Document;

void registerNavigationTools(Editor *editor);
void registerSelectionTools(Editor *editor);
void registerPaintTools(Editor *editor);
void registerEditTools(Editor *editor);

class PixelEdit {
public:
    bool begin(Editor *editor, const QString &text, const QString &icon, bool allowMask = true);
    bool active() const { return m_layer != nullptr; }
    QImage &target();
    const QImage &base() const { return m_base; }
    bool isMask() const { return m_mask; }
    LayerPtr layer() const { return m_layer; }
    Document *document() const { return m_doc; }
    void finishRect(const QRect &rect);
    void restoreRect(const QRect &rect);
    void touch(const QRect &rect);
    void commit();
    void cancel();
    QRect dirty() const { return m_dirty; }
    QColor paintColor(const QColor &color) const;

private:
    Document *m_doc = nullptr;
    LayerPtr m_layer;
    bool m_mask = false;
    QImage m_base;
    QImage m_work;
    QRect m_dirty;
    QString m_text;
    QString m_icon;
};

QColor sampleColor(Editor *editor, const QPointF &docPos, bool merged, int radius);

}
