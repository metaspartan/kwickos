#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "adjusteditor.h"
#include "core/document.h"
#include "editor.h"
#include "ops.h"
#include "panels.h"
#include "panels_common.h"
#include "theme.h"
#include "widgets.h"

#include <QGridLayout>
#include <QHBoxLayout>
#include <QLabel>
#include <QPointer>
#include <QPushButton>
#include <QScrollArea>
#include <QTimer>
#include <QVBoxLayout>
#include <cstring>

namespace kp {

namespace {

QImage sampleBelow(Document *doc, const LayerPtr &layer)
{
    if (!doc || !layer) {
        return QImage();
    }
    const QSize size = doc->size();
    const int strips = std::min(size.height(), 96);
    const int step = std::max(1, size.height() / std::max(1, strips));
    const bool was = layer->visible;
    layer->visible = false;
    QImage out(size.width(), (size.height() + step - 1) / step, QImage::Format_ARGB32_Premultiplied);
    QImage row;
    int oy = 0;
    for (int y = step / 2; y < size.height() && oy < out.height(); y += step, ++oy) {
        doc->composite(QRect(0, y, size.width(), 1), row);
        std::memcpy(out.scanLine(oy), row.constScanLine(0), static_cast<size_t>(size.width()) * 4);
    }
    layer->visible = was;
    return out.copy(0, 0, out.width(), std::max(1, oy));
}

QString kindLabel(const Layer &layer)
{
    switch (layer.kind) {
    case LayerKind::Pixel: return QWidget::tr("Pixel layer");
    case LayerKind::Group: return QWidget::tr("Group");
    case LayerKind::Adjustment: return QWidget::tr("Adjustment layer");
    }
    return QString();
}

class PropertiesPanel : public QWidget {
public:
    PropertiesPanel(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        auto *outer = new QVBoxLayout(this);
        outer->setContentsMargins(0, 0, 0, 0);
        m_scroll = new QScrollArea(this);
        m_scroll->setWidgetResizable(true);
        m_scroll->setFrameShape(QFrame::NoFrame);
        m_scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        outer->addWidget(m_scroll);
        m_refresh.setSingleShot(true);
        m_refresh.setInterval(60);
        connect(&m_refresh, &QTimer::timeout, this, &PropertiesPanel::refresh);
        connect(editor, &Editor::documentChanged, this, &PropertiesPanel::setDocument);
        connect(Theme::instance(), &Theme::changed, this, [this] {
            m_uid = 0;
            rebuild();
        });
        setDocument(editor->document());
    }

private:
    void setDocument(Document *doc)
    {
        if (m_doc) {
            disconnect(m_doc, nullptr, this, nullptr);
        }
        m_doc = doc;
        m_uid = 0;
        if (m_doc) {
            connect(m_doc, &Document::activeChanged, this, [this] { m_refresh.start(); });
            connect(m_doc, &Document::structureChanged, this, [this] { m_refresh.start(); });
            connect(m_doc, &Document::sizeChanged, this, [this] { m_refresh.start(); });
        }
        rebuild();
    }

    void refresh()
    {
        LayerPtr layer = m_doc ? m_doc->active() : nullptr;
        const quint64 uid = layer ? layer->uid : 0;
        const bool adj = layer && layer->isAdjustment();
        if (uid == m_uid && adj == m_wasAdjustment && adj && m_editorWidget) {
            if (!(layer->adjustment == m_committed) && !m_live) {
                m_committed = layer->adjustment;
                m_editorWidget->setAdjustment(layer->adjustment);
            }
            return;
        }
        rebuild();
    }

    void rebuild()
    {
        LayerPtr layer = m_doc ? m_doc->active() : nullptr;
        m_uid = layer ? layer->uid : 0;
        m_wasAdjustment = layer && layer->isAdjustment();
        m_editorWidget = nullptr;
        auto *page = new QWidget;
        auto *l = new QVBoxLayout(page);
        l->setContentsMargins(10, 8, 10, 10);
        l->setSpacing(10);
        Theme *t = Theme::instance();
        if (!m_doc) {
            l->addWidget(caption(tr("Open or create an image to see its properties."), page));
        } else if (layer && layer->isAdjustment()) {
            buildAdjustment(l, page, layer);
        } else {
            auto *title = new QLabel(tr("Adjustments"), page);
            title->setObjectName(QStringLiteral("PanelTitle"));
            l->addWidget(title);
            auto *hint = caption(tr("Add a non-destructive adjustment layer above the selected layer."), page);
            hint->setWordWrap(true);
            l->addWidget(hint);
            auto *grid = new QGridLayout;
            grid->setSpacing(4);
            const QList<AdjustKind> kinds = adjustmentKinds();
            int i = 0;
            for (AdjustKind k : kinds) {
                if (k == AdjustKind::None) {
                    continue;
                }
                auto *b = new IconButton(panel::adjustmentIcon(k), adjustmentName(k), page);
                const int s = t->touch() ? t->target() : 34;
                b->setFixedSize(s, s);
                connect(b, &QToolButton::clicked, this, [this, k] {
                    if (m_doc) {
                        ops::addAdjustment(m_doc, k);
                    }
                });
                grid->addWidget(b, i / 6, i % 6);
                ++i;
            }
            grid->setColumnStretch(6, 1);
            l->addLayout(grid);
            if (layer) {
                l->addWidget(separatorLine(page, Qt::Horizontal));
                auto *name = new QLabel(layer->name, page);
                name->setObjectName(QStringLiteral("PanelTitle"));
                name->setTextInteractionFlags(Qt::TextSelectableByMouse);
                l->addWidget(name);
                QStringList info;
                info << kindLabel(*layer);
                if (layer->isPixel()) {
                    info << tr("%1 × %2 px").arg(layer->image.width()).arg(layer->image.height());
                } else if (layer->isGroup()) {
                    info << tr("%n layer(s)", nullptr, int(layer->children.size()));
                }
                info << tr("%1, %2% opacity").arg(blendModeName(layer->mode)).arg(std::lround(layer->opacity * 100.0f));
                if (layer->hasMask()) {
                    info << (layer->maskEnabled ? tr("Has a layer mask") : tr("Has a disabled layer mask"));
                }
                if (layer->locked) {
                    info << tr("Locked");
                }
                auto *details = caption(info.join(QLatin1Char('\n')), page);
                details->setWordWrap(true);
                l->addWidget(details);
            }
        }
        l->addStretch(1);
        m_scroll->setWidget(page);
    }

    void buildAdjustment(QVBoxLayout *l, QWidget *page, const LayerPtr &layer)
    {
        Theme *t = Theme::instance();
        auto *head = new QHBoxLayout;
        head->setSpacing(8);
        auto *icon = new QLabel(page);
        icon->setPixmap(t->pixmap(panel::adjustmentIcon(layer->adjustment.kind), t->iconSize(), t->accent()));
        auto *title = new QLabel(adjustmentName(layer->adjustment.kind), page);
        title->setObjectName(QStringLiteral("PanelTitle"));
        auto *reset = new QPushButton(tr("Reset"), page);
        reset->setToolTip(tr("Reset this adjustment to its defaults"));
        head->addWidget(icon);
        head->addWidget(title, 1);
        head->addWidget(reset);
        l->addLayout(head);
        m_committed = layer->adjustment;
        auto *editor = new AdjustmentEditor(layer->adjustment, sampleBelow(m_doc, layer), page);
        m_editorWidget = editor;
        l->addWidget(editor);
        const quint64 uid = layer->uid;
        connect(editor, &AdjustmentEditor::changed, this, [this, uid](const Adjustment &a) {
            LayerPtr target = m_doc ? m_doc->findUid(uid) : nullptr;
            if (!target) {
                return;
            }
            m_live = true;
            target->adjustment = a;
            m_doc->notifyPixels(m_doc->bounds());
        });
        connect(editor, &AdjustmentEditor::committed, this, [this, uid](const Adjustment &a) { commit(uid, a); });
        connect(reset, &QPushButton::clicked, this, [this, uid, editor] {
            LayerPtr target = m_doc ? m_doc->findUid(uid) : nullptr;
            if (!target) {
                return;
            }
            const Adjustment d = Adjustment::defaults(target->adjustment.kind);
            editor->setAdjustment(d);
            commit(uid, d);
        });
    }

    void commit(quint64 uid, const Adjustment &a)
    {
        LayerPtr target = m_doc ? m_doc->findUid(uid) : nullptr;
        m_live = false;
        if (!target) {
            return;
        }
        if (a == m_committed) {
            target->adjustment = a;
            return;
        }
        target->adjustment = m_committed;
        m_committed = a;
        ops::setAdjustment(m_doc, target, a);
    }

    Editor *m_editor;
    QPointer<Document> m_doc;
    QScrollArea *m_scroll;
    QTimer m_refresh;
    quint64 m_uid = 0;
    bool m_wasAdjustment = false;
    bool m_live = false;
    Adjustment m_committed;
    QPointer<AdjustmentEditor> m_editorWidget;
};

}

QWidget *createPropertiesPanel(Editor *editor, QWidget *parent)
{
    return new PropertiesPanel(editor, parent);
}

}
