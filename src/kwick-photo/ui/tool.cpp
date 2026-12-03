#include "tool.h"

#include "canvasview.h"
#include "editor.h"

#include <QHBoxLayout>
#include <QWidget>

namespace kp {

Tool::Tool(Editor *editor, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group)
    : QObject(editor)
    , m_editor(editor)
    , m_id(id)
    , m_name(name)
    , m_icon(icon)
    , m_shortcut(shortcut)
    , m_group(group)
{
}

Tool::~Tool() = default;

QString Tool::tip() const
{
    if (m_shortcut.isEmpty()) {
        return m_name;
    }
    return QStringLiteral("%1  (%2)").arg(m_name, m_shortcut.toString(QKeySequence::NativeText));
}

QWidget *Tool::createOptions(QWidget *parent)
{
    auto *w = new QWidget(parent);
    auto *l = new QHBoxLayout(w);
    l->setContentsMargins(0, 0, 0, 0);
    l->addStretch(1);
    return w;
}

QWidget *Tool::options(QWidget *parent)
{
    if (!m_options) {
        m_options = createOptions(parent);
    }
    return m_options;
}

Document *Tool::doc() const
{
    return m_editor->document();
}

CanvasView *Tool::canvas() const
{
    return m_editor->canvas();
}

void Tool::refresh() const
{
    if (CanvasView *c = canvas()) {
        c->update();
    }
}

}
