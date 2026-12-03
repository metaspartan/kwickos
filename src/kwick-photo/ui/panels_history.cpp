#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "core/document.h"
#include "editor.h"
#include "panels.h"
#include "theme.h"
#include "widgets.h"

#include <QFile>
#include <QLabel>
#include <QListWidget>
#include <QLocale>
#include <QPointer>
#include <QVBoxLayout>

namespace kp {

namespace {

bool iconExists(const QString &icon)
{
    return QFile::exists(QStringLiteral(":/kp/icons/%1.svg").arg(icon));
}

class HistoryPanel : public QWidget {
public:
    HistoryPanel(Editor *editor, QWidget *parent)
        : QWidget(parent)
    {
        auto *l = new QVBoxLayout(this);
        l->setContentsMargins(8, 6, 8, 8);
        l->setSpacing(6);
        m_list = new QListWidget(this);
        m_list->setObjectName(QStringLiteral("HistoryList"));
        m_list->setFrameShape(QFrame::NoFrame);
        m_list->setUniformItemSizes(true);
        m_list->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        m_list->setIconSize(QSize(Theme::instance()->iconSize(), Theme::instance()->iconSize()));
        l->addWidget(m_list, 1);
        m_memory = caption(QString(), this);
        m_memory->setWordWrap(true);
        l->addWidget(m_memory);
        connect(m_list, &QListWidget::itemClicked, this, [this](QListWidgetItem *item) {
            if (m_doc) {
                m_doc->history().jumpTo(m_list->row(item));
            }
        });
        connect(editor, &Editor::documentChanged, this, &HistoryPanel::setDocument);
        connect(Theme::instance(), &Theme::changed, this, &HistoryPanel::rebuild);
        setDocument(editor->document());
    }

private:
    void setDocument(Document *doc)
    {
        if (m_doc) {
            disconnect(&m_doc->history(), nullptr, this, nullptr);
        }
        m_doc = doc;
        if (m_doc) {
            connect(&m_doc->history(), &History::changed, this, &HistoryPanel::rebuild);
        }
        rebuild();
    }

    void rebuild()
    {
        const QSignalBlocker block(m_list);
        m_list->clear();
        if (!m_doc) {
            m_memory->setText(QString());
            return;
        }
        Theme *t = Theme::instance();
        History &h = m_doc->history();
        const int rowH = t->touch() ? t->target() : 30;
        auto add = [&](const QString &icon, const QString &text, int row) {
            auto *item = new QListWidgetItem(t->icon(icon), text, m_list);
            item->setSizeHint(QSize(0, rowH));
            if (row > h.index()) {
                QColor c = t->secondaryText();
                c.setAlphaF(0.55);
                item->setForeground(c);
            }
        };
        const QString base = h.baseText().isEmpty() ? tr("Open") : h.baseText();
        add(QStringLiteral("image"), h.dropped() > 0 ? tr("%1 (earlier steps released)").arg(base) : base, 0);
        for (int i = 0; i < h.count(); ++i) {
            const QString icon = h.icon(i);
            add(!icon.isEmpty() && iconExists(icon) ? icon : QStringLiteral("history"), h.text(i), i + 1);
        }
        m_list->setCurrentRow(h.index());
        if (m_list->currentItem()) {
            m_list->scrollToItem(m_list->currentItem());
        }
        const QLocale loc;
        QString text = tr("Undo memory: %1 of %2").arg(loc.formattedDataSize(h.usage(), 1), loc.formattedDataSize(h.budget(), 1));
        if (h.dropped() > 0) {
            text += QLatin1Char('\n') + tr("%n older step(s) released to stay within the limit", nullptr, h.dropped());
        }
        m_memory->setText(text);
    }

    QPointer<Document> m_doc;
    QListWidget *m_list;
    QLabel *m_memory;
};

}

QWidget *createHistoryPanel(Editor *editor, QWidget *parent)
{
    return new HistoryPanel(editor, parent);
}

}
