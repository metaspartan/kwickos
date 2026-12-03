#include "document.h"

#include "selectionops.h"

#include <QFileInfo>
#include <QSet>
#include <QThread>
#include <QUuid>
#include <QtConcurrent/QtConcurrentMap>
#include <cstring>

namespace kp {

namespace {

void compositeInto(const Layer &group, const QRect &r, quint32 *buf, qsizetype stride);

void blendPixelLayer(const Layer &layer, const QRect &r, quint32 *buf, qsizetype stride, int opacity)
{
    const QImage &src = layer.preview.isNull() ? layer.image : layer.preview;
    if (src.isNull()) {
        return;
    }
    const QPoint o = layer.previewOffset;
    const bool useMask = layer.hasMask() && layer.maskEnabled && layer.mask.size() == src.size();
    const int w = r.width();
    const int sx0 = r.x() - o.x();
    const int xs = std::max(sx0, 0);
    const int xe = std::min(sx0 + w, src.width());
    if (xe <= xs) {
        return;
    }
    const int dx = xs - sx0;
    for (int row = 0; row < r.height(); ++row) {
        const int sy = r.y() + row - o.y();
        if (sy < 0 || sy >= src.height()) {
            continue;
        }
        const quint32 *s = reinterpret_cast<const quint32 *>(src.constScanLine(sy)) + xs;
        const quint8 *m = useMask ? layer.mask.constScanLine(sy) + xs : nullptr;
        blendSpan(buf + row * stride + dx, s, xe - xs, layer.mode, opacity, m);
    }
}

void applyAdjustmentLayer(const Layer &layer, const QRect &r, quint32 *buf, qsizetype stride, int opacity)
{
    const PreparedAdjustment prepared(layer.adjustment);
    if (prepared.isIdentity() && layer.mode == BlendMode::Normal) {
        return;
    }
    const bool useMask = layer.hasMask() && layer.maskEnabled;
    const int w = r.width();
    std::vector<quint32> tmp(static_cast<size_t>(w));
    for (int row = 0; row < r.height(); ++row) {
        quint32 *d = buf + row * stride;
        prepared.apply(d, tmp.data(), w);
        const int y = r.y() + row;
        const quint8 *m = useMask && y < layer.mask.height() ? layer.mask.constScanLine(y) + r.x() : nullptr;
        blendSpanKeepAlpha(d, tmp.data(), w, layer.mode, opacity, m);
    }
}

void compositeChildGroup(const Layer &child, const QRect &r, quint32 *buf, qsizetype stride, int opacity)
{
    const bool useMask = child.hasMask() && child.maskEnabled;
    const int w = r.width();
    const int h = r.height();
    if (child.mode == BlendMode::PassThrough) {
        if (opacity == 255 && !useMask) {
            compositeInto(child, r, buf, stride);
            return;
        }
        std::vector<quint32> before(static_cast<size_t>(w) * h);
        for (int row = 0; row < h; ++row) {
            std::memcpy(before.data() + static_cast<size_t>(row) * w, buf + row * stride, sizeof(quint32) * w);
        }
        compositeInto(child, r, buf, stride);
        for (int row = 0; row < h; ++row) {
            quint32 *b = before.data() + static_cast<size_t>(row) * w;
            const int y = r.y() + row;
            const quint8 *m = useMask ? child.mask.constScanLine(y) + r.x() : nullptr;
            lerpSpan(b, buf + row * stride, w, opacity, m);
            std::memcpy(buf + row * stride, b, sizeof(quint32) * w);
        }
        return;
    }
    std::vector<quint32> tmp(static_cast<size_t>(w) * h, 0u);
    compositeInto(child, r, tmp.data(), w);
    for (int row = 0; row < h; ++row) {
        const int y = r.y() + row;
        const quint8 *m = useMask ? child.mask.constScanLine(y) + r.x() : nullptr;
        blendSpan(buf + row * stride, tmp.data() + static_cast<size_t>(row) * w, w, child.mode, opacity, m);
    }
}

void compositeInto(const Layer &group, const QRect &r, quint32 *buf, qsizetype stride)
{
    for (const LayerPtr &childPtr : group.children) {
        const Layer &child = *childPtr;
        if (!child.visible) {
            continue;
        }
        const int opacity = std::clamp(static_cast<int>(std::lround(child.opacity * 255.0f)), 0, 255);
        if (opacity == 0) {
            continue;
        }
        switch (child.kind) {
        case LayerKind::Pixel:
            blendPixelLayer(child, r, buf, stride, opacity);
            break;
        case LayerKind::Adjustment:
            applyAdjustmentLayer(child, r, buf, stride, opacity);
            break;
        case LayerKind::Group:
            compositeChildGroup(child, r, buf, stride, opacity);
            break;
        }
    }
}

class StateCommand : public Command {
public:
    StateCommand(DocState before, DocState after)
        : m_before(std::move(before))
        , m_after(std::move(after))
    {
        QSet<qint64> keep;
        collect(m_after.root, keep);
        m_cost = 4096;
        add(m_before.root, keep);
        if (m_before.selection.cacheKey() != m_after.selection.cacheKey()) {
            m_cost += m_before.selection.sizeInBytes() + m_after.selection.sizeInBytes();
        }
    }

    void undo(Document &doc) override { doc.restoreState(m_before); }
    void redo(Document &doc) override { doc.restoreState(m_after); }
    qint64 cost() const override { return m_cost; }
    QString mergeKey() const override { return m_key; }
    bool mergeWith(const Command &next) override
    {
        const auto *other = dynamic_cast<const StateCommand *>(&next);
        if (!other) {
            return false;
        }
        m_after = other->m_after;
        return true;
    }
    void setKey(const QString &key) { m_key = key; }

private:
    static void collect(const LayerPtr &layer, QSet<qint64> &keys)
    {
        if (!layer) {
            return;
        }
        if (!layer->image.isNull()) {
            keys.insert(layer->image.cacheKey());
        }
        if (!layer->mask.isNull()) {
            keys.insert(layer->mask.cacheKey());
        }
        for (const LayerPtr &c : layer->children) {
            collect(c, keys);
        }
    }

    void add(const LayerPtr &layer, const QSet<qint64> &keep)
    {
        if (!layer) {
            return;
        }
        if (!layer->image.isNull() && !keep.contains(layer->image.cacheKey())) {
            m_cost += layer->image.sizeInBytes();
        }
        if (!layer->mask.isNull() && !keep.contains(layer->mask.cacheKey())) {
            m_cost += layer->mask.sizeInBytes();
        }
        for (const LayerPtr &c : layer->children) {
            add(c, keep);
        }
    }

    DocState m_before;
    DocState m_after;
    qint64 m_cost = 0;
    QString m_key;
};

void putRect(QImage &target, const QRect &rect, const QImage &patch)
{
    const QRect r = rect.intersected(target.rect());
    if (r.isEmpty() || patch.isNull()) {
        return;
    }
    const int bpp = target.depth() / 8;
    for (int y = r.top(); y <= r.bottom(); ++y) {
        const uchar *s = patch.constScanLine(y - rect.top()) + (r.left() - rect.left()) * bpp;
        uchar *d = target.scanLine(y) + r.left() * bpp;
        std::memcpy(d, s, static_cast<size_t>(r.width()) * bpp);
    }
}

class PatchCommand : public Command {
public:
    PatchCommand(quint64 uid, bool mask, const QRect &rect, QImage before, QImage after)
        : m_uid(uid)
        , m_mask(mask)
        , m_rect(rect)
        , m_before(std::move(before))
        , m_after(std::move(after))
    {
    }

    void undo(Document &doc) override { apply(doc, m_before); }
    void redo(Document &doc) override { apply(doc, m_after); }
    qint64 cost() const override { return m_before.sizeInBytes() + m_after.sizeInBytes() + 256; }

private:
    void apply(Document &doc, const QImage &patch)
    {
        const LayerPtr layer = doc.findUid(m_uid);
        if (!layer) {
            return;
        }
        QImage &target = m_mask ? layer->mask : layer->image;
        if (target.isNull()) {
            return;
        }
        putRect(target, m_rect, patch);
        doc.notifyPixels(m_rect);
    }

    quint64 m_uid;
    bool m_mask;
    QRect m_rect;
    QImage m_before;
    QImage m_after;
};

void collectTopDown(const LayerPtr &group, QList<LayerPtr> &out)
{
    for (auto it = group->children.rbegin(); it != group->children.rend(); ++it) {
        out.append(*it);
        if ((*it)->isGroup()) {
            collectTopDown(*it, out);
        }
    }
}

LayerPtr findIn(const LayerPtr &group, quint64 uid)
{
    for (const LayerPtr &c : group->children) {
        if (c->uid == uid) {
            return c;
        }
        if (c->isGroup()) {
            if (LayerPtr f = findIn(c, uid)) {
                return f;
            }
        }
    }
    return nullptr;
}

LayerPtr parentIn(const LayerPtr &group, const Layer *layer)
{
    for (const LayerPtr &c : group->children) {
        if (c.get() == layer) {
            return group;
        }
        if (c->isGroup()) {
            if (LayerPtr f = parentIn(c, layer)) {
                return f;
            }
        }
    }
    return nullptr;
}

}

void compositeGroup(const Layer &group, const QRect &rect, QImage &out)
{
    if (out.size() != rect.size() || out.format() != QImage::Format_ARGB32_Premultiplied) {
        out = QImage(rect.size(), QImage::Format_ARGB32_Premultiplied);
    }
    out.fill(0);
    if (rect.isEmpty()) {
        return;
    }
    const qsizetype stride = out.bytesPerLine() / 4;
    quint32 *base = reinterpret_cast<quint32 *>(out.bits());
    const qint64 area = qint64(rect.width()) * rect.height();
    if (area < 96 * 1024) {
        compositeInto(group, rect, base, stride);
        return;
    }
    const int threads = std::max(1, QThread::idealThreadCount());
    const int bandH = std::max(16, static_cast<int>((rect.height() + threads * 4 - 1) / (threads * 4)));
    QList<QRect> bands;
    for (int y = rect.top(); y <= rect.bottom(); y += bandH) {
        bands.append(QRect(rect.left(), y, rect.width(), std::min(bandH, rect.bottom() - y + 1)));
    }
    QtConcurrent::blockingMap(bands, [&](const QRect &band) {
        compositeInto(group, band, base + (band.top() - rect.top()) * stride, stride);
    });
}

Document::Document(const QSize &size, QObject *parent)
    : QObject(parent)
    , m_size(size)
    , m_root(Layer::group(QStringLiteral("Root")))
    , m_history(*this)
{
    m_recoveryId = QUuid::createUuid().toString(QUuid::WithoutBraces);
}

Document::~Document() = default;

void Document::setRoot(const LayerPtr &root, const QSize &size)
{
    m_root = root ? root : Layer::group(QStringLiteral("Root"));
    m_size = size;
    const QList<LayerPtr> all = layersTopDown();
    m_active = nullptr;
    for (const LayerPtr &l : all) {
        if (!l->isGroup()) {
            m_active = l;
            break;
        }
    }
    if (!m_active && !all.isEmpty()) {
        m_active = all.first();
    }
    Q_EMIT sizeChanged();
    Q_EMIT structureChanged();
    Q_EMIT activeChanged();
    Q_EMIT pixelsChanged(bounds());
}

void Document::setActive(const LayerPtr &layer)
{
    if (m_active == layer) {
        return;
    }
    m_active = layer;
    Q_EMIT activeChanged();
}

LayerPtr Document::findUid(quint64 uid) const
{
    return findIn(m_root, uid);
}

LayerPtr Document::parentOf(const LayerPtr &layer) const
{
    if (!layer) {
        return nullptr;
    }
    return parentIn(m_root, layer.get());
}

int Document::indexOf(const LayerPtr &layer) const
{
    const LayerPtr parent = parentOf(layer);
    if (!parent) {
        return -1;
    }
    for (size_t i = 0; i < parent->children.size(); ++i) {
        if (parent->children[i] == layer) {
            return static_cast<int>(i);
        }
    }
    return -1;
}

QList<LayerPtr> Document::layersTopDown() const
{
    QList<LayerPtr> out;
    collectTopDown(m_root, out);
    return out;
}

int Document::depthOf(const LayerPtr &layer) const
{
    int depth = 0;
    LayerPtr p = parentOf(layer);
    while (p && p != m_root) {
        ++depth;
        p = parentOf(p);
    }
    return depth;
}

bool Document::isEffectivelyVisible(const LayerPtr &layer) const
{
    LayerPtr l = layer;
    while (l && l != m_root) {
        if (!l->visible) {
            return false;
        }
        l = parentOf(l);
    }
    return true;
}

bool Document::isEffectivelyLocked(const LayerPtr &layer) const
{
    LayerPtr l = layer;
    while (l && l != m_root) {
        if (l->locked) {
            return true;
        }
        l = parentOf(l);
    }
    return false;
}

int Document::pixelLayerCount() const
{
    int n = 0;
    for (const LayerPtr &l : layersTopDown()) {
        if (l->isPixel()) {
            ++n;
        }
    }
    return n;
}

void Document::updateSelectionBounds()
{
    m_selectionBounds = m_selection.isNull() ? QRect() : maskBounds(m_selection);
    if (!m_selection.isNull() && m_selectionBounds.isEmpty()) {
        m_selection = QImage();
        m_selectionBounds = QRect();
    }
}

void Document::setSelectionSilently(const QImage &mask)
{
    m_selection = mask;
    updateSelectionBounds();
    Q_EMIT selectionChanged();
}

void Document::changeSelection(const QImage &mask, const QString &text)
{
    const DocState before = captureState();
    setSelectionSilently(mask);
    commitState(before, text, QStringLiteral("select"));
}

void Document::setPath(const QString &path)
{
    m_path = path;
    Q_EMIT titleChanged();
}

QString Document::title() const
{
    if (m_path.isEmpty()) {
        return tr("Untitled");
    }
    return QFileInfo(m_path).fileName();
}

void Document::composite(const QRect &rect, QImage &out) const
{
    compositeGroup(*m_root, rect, out);
}

QImage Document::flatten() const
{
    QImage out;
    composite(bounds(), out);
    return out;
}

QImage Document::layerPixels(const LayerPtr &layer) const
{
    if (!layer) {
        return QImage();
    }
    if (layer->isPixel()) {
        return layer->image;
    }
    if (layer->isGroup()) {
        QImage out;
        compositeGroup(*layer, bounds(), out);
        return out;
    }
    return QImage();
}

LayerPtr Document::snapshotTree(const LayerPtr &layer)
{
    if (!layer) {
        return nullptr;
    }
    auto copy = std::make_shared<Layer>(*layer);
    copy->preview = QImage();
    copy->previewOffset = QPoint();
    copy->children.clear();
    for (const LayerPtr &c : layer->children) {
        copy->children.push_back(snapshotTree(c));
    }
    return copy;
}

DocState Document::captureState() const
{
    DocState s;
    s.size = m_size;
    s.root = snapshotTree(m_root);
    s.active = m_active ? m_active->uid : 0;
    s.selection = m_selection;
    s.horizontalGuides = m_hGuides;
    s.verticalGuides = m_vGuides;
    return s;
}

void Document::restoreState(const DocState &state)
{
    const bool resized = state.size != m_size;
    m_size = state.size;
    m_root = snapshotTree(state.root);
    m_active = findUid(state.active);
    if (!m_active) {
        const QList<LayerPtr> all = layersTopDown();
        m_active = all.isEmpty() ? nullptr : all.first();
    }
    m_selection = state.selection;
    updateSelectionBounds();
    m_hGuides = state.horizontalGuides;
    m_vGuides = state.verticalGuides;
    if (resized) {
        Q_EMIT sizeChanged();
    }
    Q_EMIT structureChanged();
    Q_EMIT activeChanged();
    Q_EMIT selectionChanged();
    Q_EMIT guidesChanged();
    Q_EMIT pixelsChanged(bounds());
}

void Document::commitState(const DocState &before, const QString &text, const QString &icon, const QString &mergeKey)
{
    auto cmd = std::make_unique<StateCommand>(before, captureState());
    cmd->text = text;
    cmd->icon = icon;
    cmd->setKey(mergeKey);
    m_history.push(std::move(cmd));
}

void Document::commitPatch(const LayerPtr &layer, bool mask, const QRect &rect, const QImage &before, const QString &text, const QString &icon)
{
    if (!layer || rect.isEmpty()) {
        return;
    }
    const QImage &target = mask ? layer->mask : layer->image;
    const QRect r = rect.intersected(target.rect());
    if (r.isEmpty()) {
        return;
    }
    QImage b = before;
    if (b.size() != r.size()) {
        b = before.copy(r.translated(-rect.topLeft()));
    }
    auto cmd = std::make_unique<PatchCommand>(layer->uid, mask, r, b, target.copy(r));
    cmd->text = text;
    cmd->icon = icon;
    m_history.push(std::move(cmd));
}

void Document::notifyPixels(const QRect &rect)
{
    Q_EMIT pixelsChanged(rect.isNull() ? bounds() : rect.intersected(bounds()));
}

void Document::notifyStructure()
{
    Q_EMIT structureChanged();
    Q_EMIT pixelsChanged(bounds());
}

}
