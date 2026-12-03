#pragma once

#include <QObject>
#include <QString>
#include <memory>
#include <vector>

namespace kp {

class Document;

class Command {
public:
    virtual ~Command() = default;
    virtual void undo(Document &doc) = 0;
    virtual void redo(Document &doc) = 0;
    virtual qint64 cost() const { return 0; }
    virtual bool mergeWith(const Command &next) { Q_UNUSED(next); return false; }
    virtual QString mergeKey() const { return QString(); }

    QString text;
    QString icon;
    qint64 time = 0;
};

class History : public QObject {
    Q_OBJECT
public:
    explicit History(Document &doc);

    void push(std::unique_ptr<Command> command);
    bool canUndo() const { return m_index > 0; }
    bool canRedo() const { return m_index < static_cast<int>(m_commands.size()); }
    void undo();
    void redo();
    void jumpTo(int index);
    int index() const { return m_index; }
    int count() const { return static_cast<int>(m_commands.size()); }
    QString text(int i) const;
    QString icon(int i) const;
    QString undoText() const;
    QString redoText() const;
    bool isClean() const { return m_clean == m_index; }
    void setClean();
    void setBudget(qint64 bytes);
    qint64 budget() const { return m_budget; }
    qint64 usage() const;
    int dropped() const { return m_dropped; }
    void clear();
    QString baseText() const { return m_baseText; }
    void setBaseText(const QString &text) { m_baseText = text; }

Q_SIGNALS:
    void changed();

private:
    void trim();

    Document &m_doc;
    std::vector<std::unique_ptr<Command>> m_commands;
    int m_index = 0;
    int m_clean = 0;
    int m_dropped = 0;
    qint64 m_budget = qint64(2048) * 1024 * 1024;
    QString m_baseText;
};

}
