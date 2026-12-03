#include "editor.h"

#include "canvasview.h"
#include "core/document.h"
#include "tool.h"

#include <QKeySequence>
#include <QSet>
#include <QWidget>

namespace kp {

namespace {
Editor *g_editor = nullptr;
}

Editor::Editor(QObject *parent)
    : QObject(parent)
{
    g_editor = this;
}

Editor::~Editor()
{
    if (g_editor == this) {
        g_editor = nullptr;
    }
}

Editor *Editor::instance()
{
    return g_editor;
}

void Editor::setCurrent(Document *document, CanvasView *canvas)
{
    if (m_document == document && m_canvas == canvas) {
        return;
    }
    if (m_tool && m_tool->hasPendingEdit()) {
        m_tool->commit();
    }
    m_document = document;
    m_canvas = canvas;
    for (Tool *t : m_tools) {
        t->documentChanged();
    }
    Q_EMIT documentChanged(document);
}

void Editor::setForeground(const QColor &color)
{
    if (color == m_fg) {
        return;
    }
    m_fg = color;
    Q_EMIT colorsChanged();
}

void Editor::setBackground(const QColor &color)
{
    if (color == m_bg) {
        return;
    }
    m_bg = color;
    Q_EMIT colorsChanged();
}

void Editor::swapColors()
{
    std::swap(m_fg, m_bg);
    Q_EMIT colorsChanged();
}

void Editor::resetColors()
{
    m_fg = Qt::black;
    m_bg = Qt::white;
    Q_EMIT colorsChanged();
}

void Editor::addRecentColor(const QColor &color)
{
    m_recent.removeAll(color);
    m_recent.prepend(color);
    while (m_recent.size() > 12) {
        m_recent.removeLast();
    }
    Q_EMIT colorsChanged();
}

Tool *Editor::toolById(const QString &id) const
{
    for (Tool *t : m_tools) {
        if (t->id() == id) {
            return t;
        }
    }
    return nullptr;
}

void Editor::addTool(Tool *tool)
{
    tool->setParent(this);
    m_tools.append(tool);
}

void Editor::setTool(Tool *tool)
{
    if (tool == m_tool) {
        return;
    }
    if (m_tool) {
        if (m_tool->hasPendingEdit()) {
            m_tool->commit();
        }
        m_tool->deactivate();
    }
    m_tool = tool;
    if (m_tool) {
        m_tool->activate();
    }
    if (m_canvas) {
        m_canvas->update();
    }
    Q_EMIT toolChanged(tool);
}

void Editor::setTool(const QString &id)
{
    if (Tool *t = toolById(id)) {
        setTool(t);
    }
}

void Editor::status(const QString &message, int timeout)
{
    Q_EMIT statusMessage(message, timeout);
}

bool Editor::ensureEditablePixels(bool allowMask)
{
    Document *doc = m_document;
    if (!doc) {
        return false;
    }
    LayerPtr layer = doc->active();
    if (!layer) {
        status(tr("Add a layer to paint on"));
        return false;
    }
    if (allowMask && layer->editingMask && layer->hasMask()) {
        if (doc->isEffectivelyLocked(layer)) {
            status(tr("The layer “%1” is locked").arg(layer->name));
            return false;
        }
        return true;
    }
    if (!layer->isPixel()) {
        status(layer->isGroup() ? tr("Select a pixel layer: groups can't be painted on") : tr("Select a pixel layer: adjustment layers can't be painted on"));
        return false;
    }
    if (doc->isEffectivelyLocked(layer)) {
        status(tr("The layer “%1” is locked").arg(layer->name));
        return false;
    }
    if (!doc->isEffectivelyVisible(layer)) {
        status(tr("The layer “%1” is hidden").arg(layer->name));
        return false;
    }
    return true;
}

QString Editor::nextLayerName(const QString &base) const
{
    QSet<QString> names;
    if (m_document) {
        for (const LayerPtr &l : m_document->layersTopDown()) {
            names.insert(l->name);
        }
    }
    for (int i = 1;; ++i) {
        const QString name = QStringLiteral("%1 %2").arg(base).arg(i);
        if (!names.contains(name)) {
            return name;
        }
    }
}

}
