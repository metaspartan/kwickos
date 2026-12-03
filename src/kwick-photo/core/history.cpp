#include "history.h"

#include "document.h"

#include <QDateTime>
#include <algorithm>

namespace kp {

History::History(Document &doc)
    : QObject(nullptr)
    , m_doc(doc)
{
}

void History::push(std::unique_ptr<Command> command)
{
    if (!command) {
        return;
    }
    command->time = QDateTime::currentMSecsSinceEpoch();
    if (m_index < static_cast<int>(m_commands.size())) {
        m_commands.erase(m_commands.begin() + m_index, m_commands.end());
        if (m_clean > m_index) {
            m_clean = -1;
        }
    }
    if (m_index > 0 && m_clean != m_index) {
        Command &last = *m_commands[m_index - 1];
        if (!command->mergeKey().isEmpty() && last.mergeKey() == command->mergeKey() && command->time - last.time < 1500 && last.mergeWith(*command)) {
            last.time = command->time;
            Q_EMIT changed();
            return;
        }
    }
    m_commands.push_back(std::move(command));
    m_index = static_cast<int>(m_commands.size());
    trim();
    Q_EMIT changed();
}

void History::undo()
{
    if (!canUndo()) {
        return;
    }
    --m_index;
    m_commands[m_index]->undo(m_doc);
    Q_EMIT changed();
}

void History::redo()
{
    if (!canRedo()) {
        return;
    }
    m_commands[m_index]->redo(m_doc);
    ++m_index;
    Q_EMIT changed();
}

void History::jumpTo(int index)
{
    index = std::clamp(index, 0, count());
    if (index == m_index) {
        return;
    }
    QSignalBlocker block(this);
    while (m_index > index) {
        --m_index;
        m_commands[m_index]->undo(m_doc);
    }
    while (m_index < index) {
        m_commands[m_index]->redo(m_doc);
        ++m_index;
    }
    block.unblock();
    Q_EMIT changed();
}

QString History::text(int i) const
{
    if (i < 0 || i >= count()) {
        return QString();
    }
    return m_commands[i]->text;
}

QString History::icon(int i) const
{
    if (i < 0 || i >= count()) {
        return QString();
    }
    return m_commands[i]->icon;
}

QString History::undoText() const
{
    return canUndo() ? m_commands[m_index - 1]->text : QString();
}

QString History::redoText() const
{
    return canRedo() ? m_commands[m_index]->text : QString();
}

void History::setClean()
{
    m_clean = m_index;
    Q_EMIT changed();
}

void History::setBudget(qint64 bytes)
{
    m_budget = std::max<qint64>(bytes, 64 * 1024 * 1024);
    trim();
}

qint64 History::usage() const
{
    qint64 total = 0;
    for (const auto &c : m_commands) {
        total += c->cost();
    }
    return total;
}

void History::clear()
{
    m_commands.clear();
    m_index = 0;
    m_clean = 0;
    m_dropped = 0;
    Q_EMIT changed();
}

void History::trim()
{
    qint64 total = usage();
    while (total > m_budget && m_index > 1) {
        total -= m_commands.front()->cost();
        m_commands.erase(m_commands.begin());
        --m_index;
        if (m_clean >= 0) {
            --m_clean;
        }
        ++m_dropped;
    }
}

}
