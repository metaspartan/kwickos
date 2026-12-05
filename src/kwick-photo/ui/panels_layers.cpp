#include <QHash>
#include <QNativeGestureEvent>
#include <QTouchEvent>
#include "canvasview.h"
#include "core/document.h"
#include "core/document.h"
#include "editor.h"
#include "ops.h"
#include "panels.h"
#include "panels_common.h"
#include "theme.h"
#include "widgets.h"

#include <QAbstractScrollArea>
#include <QApplication>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QHBoxLayout>
#include <QHash>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QScrollBar>
#include <QSlider>
#include <QTimer>
#include <QVBoxLayout>
#include <functional>

namespace kp {

namespace {

struct Row {
    LayerPtr layer;
    int depth = 0;
};

struct Thumb {
    qint64 key = 0;
    QImage image;
};

enum class Hit {
    None,
    Eye,
    Chevron,
    Thumb,
    Mask,
    Name,
};

class LayerList : public QAbstractScrollArea {
public:
    explicit LayerList(Editor *editor, QWidget *parent)
        : QAbstractScrollArea(parent)
        , m_editor(editor)
    {
        setObjectName(QStringLiteral("LayerList"));
        setFrameShape(QFrame::NoFrame);
        setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        viewport()->setMouseTracking(true);
        viewport()->setAutoFillBackground(false);
        setFocusPolicy(Qt::StrongFocus);
        m_thumbTimer.setSingleShot(true);
        m_thumbTimer.setInterval(220);
        connect(&m_thumbTimer, &QTimer::timeout, this, [this] {
            refreshThumbs(false);
            viewport()->update();
        });
    }

    std::function<void(const QPoint &, const LayerPtr &)> onContextMenu;

    void setDocument(Document *doc)
    {
        m_doc = doc;
        m_thumbs.clear();
        m_masks.clear();
        cancelRename();
        rebuild();
    }

    void rebuild()
    {
        m_rows.clear();
        if (m_doc) {
            collect(m_doc->root(), 0);
        }
        refreshThumbs(true);
        updateScroll();
        viewport()->update();
    }

    void pixelsChanged()
    {
        if (!isVisible()) {
            m_thumbsDirty = true;
            return;
        }
        m_thumbTimer.start();
    }

    void ensureActiveVisible()
    {
        if (!m_doc) {
            return;
        }
        for (int i = 0; i < m_rows.size(); ++i) {
            if (m_rows.at(i).layer == m_doc->active()) {
                const int top = i * rowH();
                if (top < verticalScrollBar()->value()) {
                    verticalScrollBar()->setValue(top);
                } else if (top + rowH() > verticalScrollBar()->value() + viewport()->height()) {
                    verticalScrollBar()->setValue(top + rowH() - viewport()->height());
                }
                break;
            }
        }
        viewport()->update();
    }

    void startRename(const LayerPtr &layer)
    {
        if (!layer || !m_doc) {
            return;
        }
        int index = -1;
        for (int i = 0; i < m_rows.size(); ++i) {
            if (m_rows.at(i).layer == layer) {
                index = i;
            }
        }
        if (index < 0) {
            return;
        }
        cancelRename();
        const QRect nr = nameRect(index).toRect();
        m_rename = new QLineEdit(viewport());
        m_rename->setText(layer->name);
        m_rename->selectAll();
        m_rename->setGeometry(nr.adjusted(-4, std::max(0, nr.height() / 2 - 14), 4, -std::max(0, nr.height() / 2 - 14)));
        m_rename->show();
        m_rename->setFocus();
        const quint64 uid = layer->uid;
        connect(m_rename, &QLineEdit::editingFinished, this, [this, uid] {
            if (!m_rename) {
                return;
            }
            const QString text = m_rename->text().trimmed();
            QLineEdit *edit = m_rename;
            m_rename = nullptr;
            edit->deleteLater();
            LayerPtr target = m_doc ? m_doc->findUid(uid) : nullptr;
            if (target && !text.isEmpty() && text != target->name) {
                ops::rename(m_doc, target, text);
            }
            setFocus();
        });
    }

protected:
    int rowH() const { return Theme::instance()->rowHeight(); }
    int eyeW() const { return Theme::instance()->touch() ? Theme::instance()->target() : 30; }
    QSize thumbSize() const { return Theme::instance()->touch() ? QSize(48, 36) : QSize(40, 30); }

    void collect(const LayerPtr &group, int depth)
    {
        for (auto it = group->children.rbegin(); it != group->children.rend(); ++it) {
            m_rows.append({*it, depth});
            if ((*it)->isGroup() && (*it)->expanded) {
                collect(*it, depth + 1);
            }
        }
    }

    void updateScroll()
    {
        const int total = int(m_rows.size()) * rowH() + 4;
        verticalScrollBar()->setRange(0, std::max(0, total - viewport()->height()));
        verticalScrollBar()->setPageStep(viewport()->height());
        verticalScrollBar()->setSingleStep(rowH() / 2);
    }

    void resizeEvent(QResizeEvent *e) override
    {
        QAbstractScrollArea::resizeEvent(e);
        updateScroll();
    }

    void scrollContentsBy(int, int) override
    {
        cancelRename();
        viewport()->update();
    }

    QRectF rowRect(int i) const { return QRectF(2, i * rowH() - verticalScrollBar()->value() + 2, viewport()->width() - 4, rowH() - 2); }

    qreal indentX(int i) const { return rowRect(i).left() + eyeW() + m_rows.at(i).depth * (Theme::instance()->touch() ? 18 : 14); }

    QRectF chevronRect(int i) const
    {
        const QRectF r = rowRect(i);
        return QRectF(indentX(i), r.top(), 16, r.height());
    }

    QRectF thumbRect(int i) const
    {
        const QRectF r = rowRect(i);
        const QSize ts = thumbSize();
        return QRectF(indentX(i) + 16, r.center().y() - ts.height() / 2.0, ts.width(), ts.height());
    }

    QRectF maskRect(int i) const
    {
        const QRectF t = thumbRect(i);
        return t.translated(t.width() + 6, 0);
    }

    QRectF nameRect(int i) const
    {
        const QRectF r = rowRect(i);
        const LayerPtr &l = m_rows.at(i).layer;
        const qreal left = (l->hasMask() ? maskRect(i).right() : thumbRect(i).right()) + 9;
        return QRectF(left, r.top(), r.right() - left - 26, r.height());
    }

    int rowAt(const QPointF &pos) const
    {
        const int i = int((pos.y() + verticalScrollBar()->value() - 2) / rowH());
        return i >= 0 && i < m_rows.size() ? i : -1;
    }

    Hit hitAt(int i, const QPointF &pos) const
    {
        if (i < 0) {
            return Hit::None;
        }
        const QRectF r = rowRect(i);
        if (pos.x() < r.left() + eyeW()) {
            return Hit::Eye;
        }
        if (m_rows.at(i).layer->isGroup() && chevronRect(i).adjusted(-4, 0, 2, 0).contains(pos)) {
            return Hit::Chevron;
        }
        if (m_rows.at(i).layer->hasMask() && maskRect(i).adjusted(-2, -4, 2, 4).contains(pos)) {
            return Hit::Mask;
        }
        if (thumbRect(i).adjusted(-2, -4, 2, 4).contains(pos)) {
            return Hit::Thumb;
        }
        return Hit::Name;
    }

    void refreshThumbs(bool all)
    {
        if (!m_doc) {
            return;
        }
        const qreal dpr = devicePixelRatioF();
        const QSize bound = (QSizeF(thumbSize()) * dpr).toSize();
        for (const Row &row : m_rows) {
            const Layer &l = *row.layer;
            if (l.isPixel() && !l.image.isNull()) {
                Thumb &t = m_thumbs[l.uid];
                if (all || t.key != l.image.cacheKey() || t.image.isNull()) {
                    if (t.key != l.image.cacheKey() || t.image.isNull()) {
                        t.image = panel::fastThumbnail(l.image, bound);
                        t.image.setDevicePixelRatio(dpr);
                        t.key = l.image.cacheKey();
                    }
                }
            }
            if (l.hasMask()) {
                Thumb &t = m_masks[l.uid];
                if (t.key != l.mask.cacheKey() || t.image.isNull()) {
                    QImage reduced = l.mask.scaled(l.mask.size().scaled(bound * 2, Qt::KeepAspectRatio), Qt::IgnoreAspectRatio, Qt::FastTransformation);
                    t.image = reduced.scaled(bound, Qt::KeepAspectRatio, Qt::SmoothTransformation);
                    t.image.setDevicePixelRatio(dpr);
                    t.key = l.mask.cacheKey();
                }
            }
        }
    }

    void paintThumbFrame(QPainter &p, const QRectF &box, bool ring)
    {
        Theme *t = Theme::instance();
        if (ring) {
            p.setPen(QPen(t->layout() == Layout::Cupertino ? t->accentText() : t->accent(), 2.0));
            p.setBrush(Qt::NoBrush);
            p.drawRoundedRect(box.adjusted(-2, -2, 2, 2), 4, 4);
        } else {
            p.setPen(QPen(t->separator(), 1.0));
            p.setBrush(Qt::NoBrush);
            p.drawRoundedRect(box.adjusted(-0.5, -0.5, 0.5, 0.5), 3, 3);
        }
    }

    void paintImageThumb(QPainter &p, const QRectF &box, const QImage &img)
    {
        if (img.isNull()) {
            return;
        }
        const QSizeF s = QSizeF(img.size()) / img.devicePixelRatio();
        const QRectF r(box.center().x() - s.width() / 2.0, box.center().y() - s.height() / 2.0, s.width(), s.height());
        panel::paintChecker(p, r, 4);
        p.drawImage(r, img);
    }

    void paintEvent(QPaintEvent *) override
    {
        QPainter p(viewport());
        p.setRenderHint(QPainter::Antialiasing);
        Theme *t = Theme::instance();
        if (!m_doc) {
            p.setPen(t->secondaryText());
            p.drawText(viewport()->rect(), Qt::AlignCenter, tr("No image open"));
            return;
        }
        const bool cupertino = t->layout() == Layout::Cupertino;
        const qreal rad = t->radius();
        const int first = std::max(0, verticalScrollBar()->value() / rowH());
        const int last = std::min(int(m_rows.size()) - 1, (verticalScrollBar()->value() + viewport()->height()) / rowH() + 1);
        for (int i = first; i <= last; ++i) {
            const Row &row = m_rows.at(i);
            const Layer &l = *row.layer;
            const QRectF r = rowRect(i);
            const bool active = row.layer == m_doc->active();
            const bool hover = i == m_hover && !m_dragging;
            QColor fg = t->text();
            QColor sub = t->secondaryText();
            if (active) {
                if (cupertino) {
                    p.setPen(Qt::NoPen);
                    p.setBrush(t->accent());
                    p.drawRoundedRect(r, rad, rad);
                    fg = t->accentText();
                    sub = t->accentText();
                    sub.setAlphaF(0.78);
                } else {
                    p.setPen(Qt::NoPen);
                    p.setBrush(t->selected());
                    p.drawRoundedRect(r, rad, rad);
                    if (t->layout() == Layout::Redmond) {
                        p.setBrush(t->accent());
                        p.drawRoundedRect(QRectF(r.left() + 1, r.top() + r.height() * 0.28, 3, r.height() * 0.44), 1.5, 1.5);
                    }
                }
            } else if (hover) {
                p.setPen(Qt::NoPen);
                p.setBrush(t->hover());
                p.drawRoundedRect(r, rad, rad);
            }
            const bool shown = m_doc->isEffectivelyVisible(row.layer);
            const int is = t->iconSize();
            const QRectF eye(r.left(), r.top(), eyeW(), r.height());
            QColor eyeColor = l.visible ? fg : sub;
            if (!l.visible) {
                eyeColor.setAlphaF(eyeColor.alphaF() * 0.7);
            }
            p.drawPixmap(QPointF(std::round(eye.center().x() - is / 2.0), std::round(eye.center().y() - is / 2.0)),
                         t->pixmap(l.visible ? QStringLiteral("eye") : QStringLiteral("eye-off"), is, eyeColor));
            p.save();
            if (!shown) {
                p.setOpacity(0.45);
            }
            if (l.isGroup()) {
                const QRectF cr = chevronRect(i);
                const int cs = 14;
                p.drawPixmap(QPointF(std::round(cr.center().x() - cs / 2.0), std::round(cr.center().y() - cs / 2.0)),
                             t->pixmap(l.expanded ? QStringLiteral("chevron-down") : QStringLiteral("chevron-right"), cs, sub));
            }
            const QRectF tb = thumbRect(i);
            const bool editingMask = l.hasMask() && l.editingMask;
            if (l.isPixel()) {
                const auto it = m_thumbs.constFind(l.uid);
                if (it != m_thumbs.constEnd()) {
                    paintImageThumb(p, tb, it->image);
                }
                paintThumbFrame(p, tb, active && !editingMask && l.hasMask());
            } else {
                p.setPen(Qt::NoPen);
                QColor bg = active && cupertino ? QColor(255, 255, 255, 46) : t->control();
                p.setBrush(bg);
                p.drawRoundedRect(tb, 4, 4);
                const int gs = std::min(int(tb.height()) - 8, is + 2);
                p.drawPixmap(QPointF(std::round(tb.center().x() - gs / 2.0), std::round(tb.center().y() - gs / 2.0)),
                             t->pixmap(panel::layerIcon(l), gs, active && cupertino ? t->accentText() : (l.isAdjustment() ? t->accent() : fg)));
                if (active && l.hasMask() && !editingMask) {
                    paintThumbFrame(p, tb, true);
                }
            }
            if (l.hasMask()) {
                const QRectF mr = maskRect(i);
                p.fillRect(mr, Qt::black);
                const auto it = m_masks.constFind(l.uid);
                if (it != m_masks.constEnd()) {
                    const QSizeF s = QSizeF(it->image.size()) / it->image.devicePixelRatio();
                    p.drawImage(QRectF(mr.center().x() - s.width() / 2.0, mr.center().y() - s.height() / 2.0, s.width(), s.height()), it->image);
                }
                paintThumbFrame(p, mr, active && editingMask);
                if (!l.maskEnabled) {
                    p.setPen(QPen(QColor(230, 60, 60), 2.0, Qt::SolidLine, Qt::RoundCap));
                    p.drawLine(mr.topLeft() + QPointF(4, 4), mr.bottomRight() - QPointF(4, 4));
                    p.drawLine(mr.topRight() + QPointF(-4, 4), mr.bottomLeft() + QPointF(4, -4));
                }
            }
            const QRectF nr = nameRect(i);
            QString captionText;
            if (l.mode != BlendMode::Normal && !(l.isGroup() && l.mode == BlendMode::PassThrough)) {
                captionText = blendModeName(l.mode);
            }
            if (l.opacity < 0.999f) {
                const QString op = tr("%1%").arg(std::lround(l.opacity * 100.0f));
                captionText = captionText.isEmpty() ? op : captionText + QStringLiteral(" · ") + op;
            }
            if (editingMask && active) {
                captionText = captionText.isEmpty() ? tr("Editing mask") : tr("Editing mask") + QStringLiteral(" · ") + captionText;
            }
            QFont f = font();
            if (active) {
                f.setWeight(QFont::DemiBold);
            }
            p.setFont(f);
            p.setPen(fg);
            const QFontMetrics fm(f);
            if (captionText.isEmpty()) {
                p.drawText(nr, Qt::AlignVCenter | Qt::AlignLeft, fm.elidedText(l.name, Qt::ElideRight, int(nr.width())));
            } else {
                QFont small = font();
                small.setPointSizeF(std::max(7.0, font().pointSizeF() - 1.5));
                const QFontMetrics sfm(small);
                const qreal total = fm.height() + sfm.height();
                const qreal top = nr.center().y() - total / 2.0;
                p.drawText(QRectF(nr.left(), top, nr.width(), fm.height()), Qt::AlignVCenter | Qt::AlignLeft, fm.elidedText(l.name, Qt::ElideRight, int(nr.width())));
                p.setFont(small);
                p.setPen(sub);
                p.drawText(QRectF(nr.left(), top + fm.height(), nr.width(), sfm.height()), Qt::AlignVCenter | Qt::AlignLeft,
                           sfm.elidedText(captionText, Qt::ElideRight, int(nr.width())));
            }
            if (l.locked || l.alphaLocked) {
                const int ls = std::max(12, is - 4);
                p.drawPixmap(QPointF(std::round(r.right() - ls - 8), std::round(r.center().y() - ls / 2.0)),
                             t->pixmap(l.locked ? QStringLiteral("lock") : QStringLiteral("mask"), ls, sub));
            }
            p.restore();
        }
        if (m_dragging && m_dropRow >= 0) {
            p.setPen(Qt::NoPen);
            if (m_dropInto) {
                p.setPen(QPen(t->accent(), 2.0));
                p.setBrush(Qt::NoBrush);
                p.drawRoundedRect(rowRect(m_dropRow).adjusted(1, 1, -1, -1), rad, rad);
            } else {
                const QRectF r = rowRect(m_dropRow);
                const qreal y = m_dropAbove ? r.top() - 1 : r.bottom() + 1;
                const qreal x = indentX(m_dropRow) + 10;
                p.setBrush(t->accent());
                p.drawRoundedRect(QRectF(x, y - 1.5, r.right() - x - 4, 3), 1.5, 1.5);
                p.drawEllipse(QPointF(x, y), 4, 4);
            }
        }
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        setFocus();
        if (!m_doc) {
            return;
        }
        const QPointF pos = e->position();
        const int i = rowAt(pos);
        m_pressRow = i;
        m_pressPos = pos;
        m_dragging = false;
        if (i < 0) {
            return;
        }
        const LayerPtr layer = m_rows.at(i).layer;
        if (e->button() == Qt::RightButton) {
            m_doc->setActive(layer);
            viewport()->update();
            return;
        }
        if (e->button() != Qt::LeftButton) {
            return;
        }
        switch (hitAt(i, pos)) {
        case Hit::Eye:
            ops::setVisible(m_doc, layer, !layer->visible);
            m_pressRow = -1;
            return;
        case Hit::Chevron:
            ops::setExpanded(m_doc, layer, !layer->expanded);
            m_pressRow = -1;
            return;
        case Hit::Mask:
            if (e->modifiers() & Qt::ShiftModifier) {
                ops::setMaskEnabled(m_doc, layer, !layer->maskEnabled);
            } else {
                m_doc->setActive(layer);
                if (!layer->editingMask) {
                    ops::setEditingMask(m_doc, layer, true);
                }
            }
            viewport()->update();
            return;
        case Hit::Thumb:
            m_doc->setActive(layer);
            if (layer->editingMask) {
                ops::setEditingMask(m_doc, layer, false);
            }
            viewport()->update();
            return;
        default:
            m_doc->setActive(layer);
            viewport()->update();
            return;
        }
    }

    void mouseMoveEvent(QMouseEvent *e) override
    {
        const QPointF pos = e->position();
        if (!(e->buttons() & Qt::LeftButton)) {
            const int h = rowAt(pos);
            if (h != m_hover) {
                m_hover = h;
                viewport()->update();
            }
            return;
        }
        if (m_pressRow < 0 || !m_doc) {
            return;
        }
        if (!m_dragging && (pos - m_pressPos).manhattanLength() >= QApplication::startDragDistance()) {
            m_dragging = true;
            m_dragLayer = m_rows.at(m_pressRow).layer;
            viewport()->setCursor(Qt::ClosedHandCursor);
        }
        if (!m_dragging) {
            return;
        }
        if (pos.y() < 8) {
            verticalScrollBar()->setValue(verticalScrollBar()->value() - 8);
        } else if (pos.y() > viewport()->height() - 8) {
            verticalScrollBar()->setValue(verticalScrollBar()->value() + 8);
        }
        computeDrop(pos);
        viewport()->update();
    }

    void computeDrop(const QPointF &pos)
    {
        m_dropRow = -1;
        if (m_rows.isEmpty()) {
            return;
        }
        int i = rowAt(pos);
        if (i < 0) {
            i = pos.y() < 0 ? 0 : int(m_rows.size()) - 1;
            m_dropRow = i;
            m_dropInto = false;
            m_dropAbove = pos.y() < 0 || i == 0 && pos.y() < rowRect(0).center().y();
            if (!validDrop()) {
                m_dropRow = -1;
            }
            return;
        }
        const QRectF r = rowRect(i);
        const qreal f = (pos.y() - r.top()) / r.height();
        m_dropRow = i;
        if (m_rows.at(i).layer->isGroup() && f > 0.28 && f < 0.72) {
            m_dropInto = true;
            m_dropAbove = false;
        } else {
            m_dropInto = false;
            m_dropAbove = f < 0.5;
        }
        if (!validDrop()) {
            m_dropRow = -1;
        }
    }

    bool isDescendant(const LayerPtr &ancestor, const LayerPtr &layer) const
    {
        for (const LayerPtr &c : ancestor->children) {
            if (c == layer || isDescendant(c, layer)) {
                return true;
            }
        }
        return false;
    }

    bool validDrop() const
    {
        if (m_dropRow < 0 || !m_dragLayer) {
            return false;
        }
        const LayerPtr target = m_rows.at(m_dropRow).layer;
        if (target == m_dragLayer) {
            return false;
        }
        if (m_dragLayer->isGroup() && isDescendant(m_dragLayer, target)) {
            return false;
        }
        return true;
    }

    void mouseReleaseEvent(QMouseEvent *e) override
    {
        viewport()->unsetCursor();
        if (m_dragging && m_doc && e->button() == Qt::LeftButton) {
            computeDrop(e->position());
            if (m_dropRow >= 0) {
                const LayerPtr target = m_rows.at(m_dropRow).layer;
                LayerPtr parent;
                int index = 0;
                if (m_dropInto) {
                    parent = target;
                    index = int(target->children.size());
                } else {
                    parent = m_doc->parentOf(target);
                    index = m_doc->indexOf(target) + (m_dropAbove ? 1 : 0);
                }
                if (parent) {
                    const LayerPtr oldParent = m_doc->parentOf(m_dragLayer);
                    const int oldIndex = m_doc->indexOf(m_dragLayer);
                    if (oldParent == parent && oldIndex < index) {
                        --index;
                    }
                    if (!(oldParent == parent && oldIndex == index)) {
                        ops::moveLayer(m_doc, m_dragLayer, parent, index);
                    }
                }
            }
        }
        m_dragging = false;
        m_dragLayer.reset();
        m_dropRow = -1;
        m_pressRow = -1;
        viewport()->update();
    }

    void mouseDoubleClickEvent(QMouseEvent *e) override
    {
        const int i = rowAt(e->position());
        if (i < 0) {
            return;
        }
        const Hit h = hitAt(i, e->position());
        if (h == Hit::Name) {
            startRename(m_rows.at(i).layer);
        } else if (h == Hit::Thumb && m_rows.at(i).layer->isGroup()) {
            ops::setExpanded(m_doc, m_rows.at(i).layer, !m_rows.at(i).layer->expanded);
        }
    }

    void leaveEvent(QEvent *e) override
    {
        m_hover = -1;
        viewport()->update();
        QAbstractScrollArea::leaveEvent(e);
    }

    void contextMenuEvent(QContextMenuEvent *e) override
    {
        const int i = rowAt(viewport()->mapFrom(this, e->pos()));
        if (onContextMenu) {
            onContextMenu(e->globalPos(), i >= 0 ? m_rows.at(i).layer : nullptr);
        }
    }

    void keyPressEvent(QKeyEvent *e) override
    {
        if (!m_doc) {
            QAbstractScrollArea::keyPressEvent(e);
            return;
        }
        int cur = -1;
        for (int i = 0; i < m_rows.size(); ++i) {
            if (m_rows.at(i).layer == m_doc->active()) {
                cur = i;
            }
        }
        switch (e->key()) {
        case Qt::Key_Delete:
        case Qt::Key_Backspace:
            if (m_doc->active()) {
                ops::remove(m_doc);
            }
            return;
        case Qt::Key_F2:
            startRename(m_doc->active());
            return;
        case Qt::Key_Up:
            if (cur > 0) {
                m_doc->setActive(m_rows.at(cur - 1).layer);
                ensureActiveVisible();
            }
            return;
        case Qt::Key_Down:
            if (cur >= 0 && cur + 1 < m_rows.size()) {
                m_doc->setActive(m_rows.at(cur + 1).layer);
                ensureActiveVisible();
            }
            return;
        case Qt::Key_Escape:
            cancelRename();
            return;
        default:
            break;
        }
        QAbstractScrollArea::keyPressEvent(e);
    }

    void showEvent(QShowEvent *e) override
    {
        QAbstractScrollArea::showEvent(e);
        if (m_thumbsDirty) {
            m_thumbsDirty = false;
            m_thumbTimer.start();
        }
    }

    void cancelRename()
    {
        if (m_rename) {
            QLineEdit *edit = m_rename;
            m_rename = nullptr;
            edit->deleteLater();
        }
    }

private:
    Editor *m_editor;
    QPointer<Document> m_doc;
    QList<Row> m_rows;
    QHash<quint64, Thumb> m_thumbs;
    QHash<quint64, Thumb> m_masks;
    QTimer m_thumbTimer;
    bool m_thumbsDirty = false;
    int m_hover = -1;
    int m_pressRow = -1;
    QPointF m_pressPos;
    bool m_dragging = false;
    LayerPtr m_dragLayer;
    int m_dropRow = -1;
    bool m_dropInto = false;
    bool m_dropAbove = false;
    QPointer<QLineEdit> m_rename;
};

class LayersPanel : public QWidget {
public:
    LayersPanel(Editor *editor, QWidget *parent)
        : QWidget(parent)
        , m_editor(editor)
    {
        auto *l = new QVBoxLayout(this);
        l->setContentsMargins(8, 6, 8, 6);
        l->setSpacing(6);

        auto *top = new QHBoxLayout;
        top->setSpacing(6);
        m_mode = new QComboBox(this);
        m_mode->setToolTip(tr("Blend mode"));
        m_mode->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
        m_mode->setMinimumContentsLength(8);
        top->addWidget(m_mode, 1);
        m_opacity = new SliderField(QString(), 0, 100, 100, QStringLiteral("%"), this);
        m_opacity->setSliderWidth(Theme::instance()->touch() ? 96 : 72);
        m_opacity->setToolTip(tr("Opacity"));
        top->addWidget(m_opacity);
        l->addLayout(top);

        auto *locks = new QHBoxLayout;
        locks->setSpacing(2);
        locks->addWidget(caption(tr("Lock"), this));
        m_lockAlpha = new IconButton(QStringLiteral("mask"), tr("Lock transparent pixels"), this, true);
        m_lockAll = new IconButton(QStringLiteral("lock"), tr("Lock layer"), this, true);
        locks->addWidget(m_lockAlpha);
        locks->addWidget(m_lockAll);
        locks->addStretch(1);
        l->addLayout(locks);

        m_list = new LayerList(editor, this);
        l->addWidget(m_list, 1);

        auto *bar = new QHBoxLayout;
        bar->setSpacing(2);
        auto *add = new IconButton(QStringLiteral("add"), tr("New layer"), this);
        auto *group = new IconButton(QStringLiteral("folder"), tr("New group"), this);
        auto *adjust = new IconButton(QStringLiteral("adjust"), tr("New adjustment layer"), this);
        auto *mask = new IconButton(QStringLiteral("mask"), tr("Add layer mask"), this);
        auto *dup = new IconButton(QStringLiteral("duplicate"), tr("Duplicate layer"), this);
        auto *del = new IconButton(QStringLiteral("delete"), tr("Delete layer"), this);
        m_actions = {add, group, adjust, mask, dup, del};
        bar->addWidget(add);
        bar->addWidget(group);
        bar->addWidget(adjust);
        bar->addWidget(mask);
        bar->addStretch(1);
        bar->addWidget(dup);
        bar->addWidget(del);
        l->addLayout(bar);
        m_maskAdd = mask;
        m_delete = del;
        m_dup = dup;

        auto *adjMenu = new QMenu(this);
        for (AdjustKind k : adjustmentKinds()) {
            if (k == AdjustKind::None) {
                continue;
            }
            QAction *a = adjMenu->addAction(Theme::instance()->icon(panel::adjustmentIcon(k)), adjustmentName(k));
            connect(a, &QAction::triggered, this, [this, k] {
                if (m_doc) {
                    ops::addAdjustment(m_doc, k);
                }
            });
        }
        connect(adjust, &QToolButton::clicked, this, [adjust, adjMenu] { adjMenu->popup(adjust->mapToGlobal(QPoint(0, adjust->height()))); });
        connect(add, &QToolButton::clicked, this, [this] {
            if (m_doc) {
                ops::newLayer(m_doc);
            }
        });
        connect(group, &QToolButton::clicked, this, [this] {
            if (m_doc) {
                ops::newGroup(m_doc);
            }
        });
        connect(mask, &QToolButton::clicked, this, [this] {
            if (m_doc && m_doc->active()) {
                ops::addMask(m_doc, m_doc->hasSelection(), false);
            }
        });
        connect(dup, &QToolButton::clicked, this, [this] {
            if (m_doc) {
                ops::duplicate(m_doc);
            }
        });
        connect(del, &QToolButton::clicked, this, [this] {
            if (m_doc) {
                ops::remove(m_doc);
            }
        });
        connect(m_mode, &QComboBox::activated, this, [this](int i) {
            if (m_doc && m_doc->active()) {
                ops::setBlendMode(m_doc, m_doc->active(), BlendMode(m_mode->itemData(i).toInt()));
            }
        });
        connect(m_opacity, &SliderField::valueChanged, this, [this](int v) {
            if (m_doc && m_doc->active() && !m_syncing) {
                ops::setOpacity(m_doc, m_doc->active(), float(v) / 100.0f);
            }
        });
        connect(m_lockAll, &QToolButton::toggled, this, [this](bool on) {
            if (m_doc && m_doc->active() && !m_syncing) {
                ops::setLocked(m_doc, m_doc->active(), on);
            }
        });
        connect(m_lockAlpha, &QToolButton::toggled, this, [this](bool on) {
            if (m_doc && m_doc->active() && !m_syncing) {
                const DocState before = m_doc->captureState();
                m_doc->active()->alphaLocked = on;
                m_doc->commitState(before, on ? tr("Lock Transparency") : tr("Unlock Transparency"), QStringLiteral("lock"));
                m_doc->notifyStructure();
            }
        });
        m_list->onContextMenu = [this](const QPoint &global, const LayerPtr &layer) { contextMenu(global, layer); };

        m_structure.setSingleShot(true);
        m_structure.setInterval(0);
        connect(&m_structure, &QTimer::timeout, this, [this] {
            m_list->rebuild();
            syncControls();
        });
        connect(editor, &Editor::documentChanged, this, &LayersPanel::setDocument);
        connect(Theme::instance(), &Theme::changed, this, [this] { m_list->rebuild(); });
        setDocument(editor->document());
    }

private:
    void setDocument(Document *doc)
    {
        if (m_doc) {
            disconnect(m_doc, nullptr, this, nullptr);
        }
        m_doc = doc;
        m_list->setDocument(doc);
        if (m_doc) {
            connect(m_doc, &Document::structureChanged, this, [this] { m_structure.start(); });
            connect(m_doc, &Document::activeChanged, this, [this] {
                syncControls();
                m_list->ensureActiveVisible();
            });
            connect(m_doc, &Document::pixelsChanged, this, [this] { m_list->pixelsChanged(); });
        }
        syncControls();
    }

    void syncControls()
    {
        m_syncing = true;
        const LayerPtr layer = m_doc ? m_doc->active() : nullptr;
        const bool has = layer != nullptr;
        m_mode->setEnabled(has);
        m_opacity->setEnabled(has);
        m_lockAll->setEnabled(has);
        m_lockAlpha->setEnabled(has && layer->isPixel());
        for (QWidget *w : m_actions) {
            w->setEnabled(m_doc != nullptr);
        }
        m_delete->setEnabled(has);
        m_dup->setEnabled(has);
        m_maskAdd->setEnabled(has && !layer->hasMask());
        m_mode->clear();
        if (has) {
            if (layer->isGroup()) {
                m_mode->addItem(blendModeName(BlendMode::PassThrough), int(BlendMode::PassThrough));
                m_mode->insertSeparator(1);
            }
            const QList<BlendMode> modes = layerBlendModes();
            const QList<BlendMode> breaks{BlendMode::Darken, BlendMode::Lighten, BlendMode::Overlay, BlendMode::Difference, BlendMode::Hue};
            for (BlendMode m : modes) {
                if (breaks.contains(m)) {
                    m_mode->insertSeparator(m_mode->count());
                }
                m_mode->addItem(blendModeName(m), int(m));
            }
            const int idx = m_mode->findData(int(layer->mode));
            m_mode->setCurrentIndex(idx >= 0 ? idx : 0);
            m_opacity->setValue(int(std::lround(layer->opacity * 100.0f)));
            m_lockAll->setChecked(layer->locked);
            m_lockAlpha->setChecked(layer->alphaLocked);
        } else {
            m_opacity->setValue(100);
            m_lockAll->setChecked(false);
            m_lockAlpha->setChecked(false);
        }
        m_syncing = false;
    }

    void contextMenu(const QPoint &global, const LayerPtr &layer)
    {
        if (!m_doc) {
            return;
        }
        if (layer) {
            m_doc->setActive(layer);
        }
        Theme *t = Theme::instance();
        QMenu menu(this);
        auto act = [&](const QString &icon, const QString &text, bool enabled, std::function<void()> fn) {
            QAction *a = icon.isEmpty() ? menu.addAction(text) : menu.addAction(t->icon(icon), text);
            a->setEnabled(enabled);
            connect(a, &QAction::triggered, this, fn);
        };
        const LayerPtr active = m_doc->active();
        const bool has = active != nullptr;
        Document *doc = m_doc;
        act(QStringLiteral("add"), tr("New Layer"), true, [doc] { ops::newLayer(doc); });
        act(QStringLiteral("duplicate"), tr("Duplicate"), has, [doc] { ops::duplicate(doc); });
        act(QStringLiteral("delete"), tr("Delete"), has, [doc] { ops::remove(doc); });
        menu.addSeparator();
        act(QStringLiteral("folder"), tr("Group"), has, [doc] { ops::groupActive(doc); });
        act(QString(), tr("Ungroup"), has && active->isGroup(), [doc] { ops::ungroup(doc); });
        act(QStringLiteral("merge-down"), tr("Merge Down"), has && ops::canMergeDown(doc), [doc] { ops::mergeDown(doc); });
        menu.addSeparator();
        act(QStringLiteral("mask"), tr("Add Mask"), has && !active->hasMask(), [doc] { ops::addMask(doc, false, false); });
        act(QString(), tr("Mask from Selection"), has && !active->hasMask() && doc->hasSelection(), [doc] { ops::addMask(doc, true, false); });
        act(QString(), tr("Apply Mask"), has && active->hasMask() && active->isPixel(), [doc] { ops::applyMask(doc); });
        act(QString(), tr("Delete Mask"), has && active->hasMask(), [doc] { ops::deleteMask(doc); });
        act(QStringLiteral("invert"), tr("Invert Mask"), has && active->hasMask(), [doc] { ops::invertMask(doc); });
        menu.addSeparator();
        act(QString(), tr("Rename…"), has, [this, active] { m_list->startRename(active); });
        act(QString(), tr("Flatten Image"), doc->layersTopDown().size() > 1, [doc] { ops::flatten(doc); });
        menu.exec(global);
    }

    Editor *m_editor;
    QPointer<Document> m_doc;
    QComboBox *m_mode;
    SliderField *m_opacity;
    IconButton *m_lockAll;
    IconButton *m_lockAlpha;
    IconButton *m_maskAdd;
    IconButton *m_delete;
    IconButton *m_dup;
    QList<QWidget *> m_actions;
    LayerList *m_list;
    QTimer m_structure;
    bool m_syncing = false;
};

}

QWidget *createLayersPanel(Editor *editor, QWidget *parent)
{
    return new LayersPanel(editor, parent);
}

}
