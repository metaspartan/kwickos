#include "ops.h"

#include "core/document.h"
#include "core/filters.h"
#include "core/selectionops.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QGuiApplication>
#include <QMimeData>
#include <QPainter>
#include <QSet>
#include <functional>
#include <QtConcurrent/QtConcurrentMap>
#include <cstring>

namespace kp::ops {

namespace {

QString tx(const char *text)
{
    return QCoreApplication::translate("Ops", text);
}

struct Edit {
    explicit Edit(Document *d)
        : doc(d)
        , before(d->captureState())
    {
    }
    void commit(const QString &text, const QString &icon = QString(), const QString &key = QString())
    {
        doc->notifyStructure();
        doc->commitState(before, text, icon, key);
    }
    Document *doc;
    DocState before;
};

LayerPtr parentFor(Document *doc, LayerPtr &anchor)
{
    anchor = doc->active();
    LayerPtr parent = anchor ? doc->parentOf(anchor) : nullptr;
    if (!parent) {
        parent = doc->root();
        anchor = nullptr;
    }
    return parent;
}

void insertAboveActive(Document *doc, const LayerPtr &layer)
{
    LayerPtr anchor;
    LayerPtr parent = parentFor(doc, anchor);
    int index = static_cast<int>(parent->children.size());
    if (anchor) {
        index = doc->indexOf(anchor) + 1;
    }
    parent->children.insert(parent->children.begin() + index, layer);
    doc->setActive(layer);
}

bool isDescendant(const LayerPtr &group, const LayerPtr &candidate)
{
    if (!group) {
        return false;
    }
    for (const LayerPtr &c : group->children) {
        if (c == candidate || isDescendant(c, candidate)) {
            return true;
        }
    }
    return false;
}

void forEachLayer(const LayerPtr &group, const std::function<void(const LayerPtr &)> &fn)
{
    for (const LayerPtr &c : group->children) {
        fn(c);
        if (c->isGroup()) {
            forEachLayer(c, fn);
        }
    }
}

QImage blankArgb(const QSize &size)
{
    QImage img(size, QImage::Format_ARGB32_Premultiplied);
    img.fill(0);
    return img;
}

QImage blankMask(const QSize &size, int value)
{
    QImage img(size, QImage::Format_Grayscale8);
    img.fill(value);
    return img;
}

QImage maskFromAlpha(const QImage &image)
{
    QImage m(image.size(), QImage::Format_Grayscale8);
    for (int y = 0; y < image.height(); ++y) {
        const quint32 *s = reinterpret_cast<const quint32 *>(image.constScanLine(y));
        uchar *d = m.scanLine(y);
        for (int x = 0; x < image.width(); ++x) {
            d[x] = uchar(s[x] >> 24);
        }
    }
    return m;
}

void multiplyAlpha(QImage &image, const QImage &mask)
{
    for (int y = 0; y < image.height(); ++y) {
        quint32 *d = reinterpret_cast<quint32 *>(image.scanLine(y));
        const uchar *m = mask.constScanLine(y);
        for (int x = 0; x < image.width(); ++x) {
            const quint32 k = m[x];
            if (k == 255) {
                continue;
            }
            if (k == 0) {
                d[x] = 0;
                continue;
            }
            quint32 v = d[x];
            quint32 out = 0;
            for (int sh = 0; sh < 32; sh += 8) {
                out |= ((((v >> sh) & 0xff) * k + 127) / 255) << sh;
            }
            d[x] = out;
        }
    }
}

QImage scaleMask(const QImage &mask, const QSize &size)
{
    return mask.scaled(size, Qt::IgnoreAspectRatio, Qt::SmoothTransformation).convertToFormat(QImage::Format_Grayscale8);
}

QImage placeImage(const QImage &src, const QSize &size, const QPoint &offset, const QColor &fill)
{
    QImage out(size, src.format());
    if (src.format() == QImage::Format_Grayscale8) {
        out.fill(fill.isValid() ? qGray(fill.rgb()) : 255);
    } else {
        out.fill(fill.isValid() ? qPremultiply(fill.rgba()) : 0u);
    }
    const QRect dst = QRect(offset, src.size()).intersected(out.rect());
    if (dst.isEmpty()) {
        return out;
    }
    const int bpp = src.depth() / 8;
    for (int y = dst.top(); y <= dst.bottom(); ++y) {
        std::memcpy(out.scanLine(y) + dst.left() * bpp, src.constScanLine(y - offset.y()) + (dst.left() - offset.x()) * bpp, static_cast<size_t>(dst.width()) * bpp);
    }
    return out;
}

QImage selectionOrAll(Document *doc)
{
    if (doc->hasSelection()) {
        return doc->selection();
    }
    return blankMask(doc->size(), 255);
}

void notifyAll(Document *doc)
{
    doc->notifyPixels(doc->bounds());
}

}

LayerPtr newLayer(Document *doc, const QString &name)
{
    if (!doc) {
        return nullptr;
    }
    QString n = name;
    if (n.isEmpty()) {
        int i = 1;
        QSet<QString> names;
        for (const LayerPtr &l : doc->layersTopDown()) {
            names.insert(l->name);
        }
        while (names.contains(tx("Layer %1").arg(i))) {
            ++i;
        }
        n = tx("Layer %1").arg(i);
    }
    LayerPtr layer = Layer::pixel(doc->size(), n);
    return insertLayer(doc, layer, tx("New Layer"));
}

LayerPtr insertLayer(Document *doc, const LayerPtr &layer, const QString &text)
{
    if (!doc || !layer) {
        return nullptr;
    }
    Edit e(doc);
    insertAboveActive(doc, layer);
    e.commit(text, QStringLiteral("add"));
    return layer;
}

LayerPtr newGroup(Document *doc)
{
    if (!doc) {
        return nullptr;
    }
    LayerPtr group = Layer::group(tx("Group %1").arg(1));
    int i = 1;
    QSet<QString> names;
    for (const LayerPtr &l : doc->layersTopDown()) {
        names.insert(l->name);
    }
    while (names.contains(tx("Group %1").arg(i))) {
        ++i;
    }
    group->name = tx("Group %1").arg(i);
    return insertLayer(doc, group, tx("New Group"));
}

void groupActive(Document *doc)
{
    if (!doc || !doc->active()) {
        return;
    }
    Edit e(doc);
    LayerPtr layer = doc->active();
    LayerPtr parent = doc->parentOf(layer);
    const int index = doc->indexOf(layer);
    LayerPtr group = Layer::group(tx("Group"));
    int i = 1;
    QSet<QString> names;
    for (const LayerPtr &l : doc->layersTopDown()) {
        names.insert(l->name);
    }
    while (names.contains(tx("Group %1").arg(i))) {
        ++i;
    }
    group->name = tx("Group %1").arg(i);
    parent->children.erase(parent->children.begin() + index);
    group->children.push_back(layer);
    parent->children.insert(parent->children.begin() + index, group);
    doc->setActive(group);
    e.commit(tx("Group Layer"), QStringLiteral("folder"));
}

void ungroup(Document *doc)
{
    if (!doc || !doc->active() || !doc->active()->isGroup()) {
        return;
    }
    Edit e(doc);
    LayerPtr group = doc->active();
    LayerPtr parent = doc->parentOf(group);
    const int index = doc->indexOf(group);
    parent->children.erase(parent->children.begin() + index);
    std::vector<LayerPtr> kids = group->children;
    for (const LayerPtr &k : kids) {
        if (group->opacity < 1.0f) {
            k->opacity *= group->opacity;
        }
        if (!group->visible) {
            k->visible = false;
        }
    }
    parent->children.insert(parent->children.begin() + index, kids.begin(), kids.end());
    doc->setActive(kids.empty() ? nullptr : kids.back());
    e.commit(tx("Ungroup Layers"), QStringLiteral("folder"));
}

LayerPtr duplicate(Document *doc)
{
    if (!doc || !doc->active()) {
        return nullptr;
    }
    Edit e(doc);
    LayerPtr src = doc->active();
    LayerPtr copy = src->clone();
    copy->name = tx("%1 copy").arg(src->name);
    copy->editingMask = false;
    LayerPtr parent = doc->parentOf(src);
    parent->children.insert(parent->children.begin() + doc->indexOf(src) + 1, copy);
    doc->setActive(copy);
    e.commit(tx("Duplicate Layer"), QStringLiteral("duplicate"));
    return copy;
}

void remove(Document *doc)
{
    if (!doc || !doc->active()) {
        return;
    }
    Edit e(doc);
    LayerPtr layer = doc->active();
    LayerPtr parent = doc->parentOf(layer);
    const int index = doc->indexOf(layer);
    parent->children.erase(parent->children.begin() + index);
    LayerPtr next;
    if (!parent->children.empty()) {
        next = parent->children[static_cast<size_t>(std::clamp(index - 1, 0, int(parent->children.size()) - 1))];
    } else if (parent != doc->root()) {
        next = parent;
    } else {
        const QList<LayerPtr> all = doc->layersTopDown();
        next = all.isEmpty() ? nullptr : all.first();
    }
    doc->setActive(next);
    e.commit(tx("Delete Layer"), QStringLiteral("delete"));
}

static void shiftActive(Document *doc, int mode)
{
    if (!doc || !doc->active()) {
        return;
    }
    LayerPtr layer = doc->active();
    LayerPtr parent = doc->parentOf(layer);
    const int index = doc->indexOf(layer);
    const int n = static_cast<int>(parent->children.size());
    int target = index;
    switch (mode) {
    case 0:
        target = index + 1;
        break;
    case 1:
        target = index - 1;
        break;
    case 2:
        target = n - 1;
        break;
    case 3:
        target = 0;
        break;
    }
    if (target < 0 || target >= n || target == index) {
        return;
    }
    Edit e(doc);
    parent->children.erase(parent->children.begin() + index);
    parent->children.insert(parent->children.begin() + target, layer);
    e.commit(mode == 0 || mode == 2 ? tx("Raise Layer") : tx("Lower Layer"), QStringLiteral("layers"));
}

void raise(Document *doc)
{
    shiftActive(doc, 0);
}

void lower(Document *doc)
{
    shiftActive(doc, 1);
}

void toTop(Document *doc)
{
    shiftActive(doc, 2);
}

void toBottom(Document *doc)
{
    shiftActive(doc, 3);
}

bool moveLayer(Document *doc, const LayerPtr &layer, const LayerPtr &newParent, int index)
{
    if (!doc || !layer || !newParent || layer == newParent || isDescendant(layer, newParent)) {
        return false;
    }
    LayerPtr oldParent = doc->parentOf(layer);
    if (!oldParent) {
        return false;
    }
    const int oldIndex = doc->indexOf(layer);
    Edit e(doc);
    oldParent->children.erase(oldParent->children.begin() + oldIndex);
    index = std::clamp(index, 0, int(newParent->children.size()));
    if (oldParent == newParent && index == oldIndex) {
        oldParent->children.insert(oldParent->children.begin() + oldIndex, layer);
        return false;
    }
    newParent->children.insert(newParent->children.begin() + index, layer);
    doc->setActive(layer);
    e.commit(tx("Move Layer"), QStringLiteral("layers"));
    return true;
}

bool canMergeDown(Document *doc)
{
    if (!doc || !doc->active()) {
        return false;
    }
    LayerPtr layer = doc->active();
    const int index = doc->indexOf(layer);
    LayerPtr parent = doc->parentOf(layer);
    if (index <= 0 || !parent) {
        return false;
    }
    LayerPtr below = parent->children[static_cast<size_t>(index - 1)];
    return below->isPixel() && !layer->isGroup();
}

void mergeDown(Document *doc)
{
    if (!canMergeDown(doc)) {
        return;
    }
    Edit e(doc);
    LayerPtr layer = doc->active();
    LayerPtr parent = doc->parentOf(layer);
    const int index = doc->indexOf(layer);
    LayerPtr below = parent->children[static_cast<size_t>(index - 1)];
    auto base = std::make_shared<Layer>(*below);
    base->opacity = 1.0f;
    base->mode = BlendMode::Normal;
    if (base->hasMask() && base->maskEnabled) {
        base->image = base->image.copy();
        multiplyAlpha(base->image, base->mask);
    }
    base->mask = QImage();
    base->visible = true;
    auto top = std::make_shared<Layer>(*layer);
    LayerPtr temp = Layer::group(QStringLiteral("merge"));
    temp->children = {base, top};
    QImage merged;
    compositeGroup(*temp, doc->bounds(), merged);
    below->image = merged;
    below->mask = QImage();
    below->editingMask = false;
    parent->children.erase(parent->children.begin() + index);
    doc->setActive(below);
    e.commit(tx("Merge Down"), QStringLiteral("merge-down"));
}

void mergeVisible(Document *doc)
{
    if (!doc) {
        return;
    }
    Edit e(doc);
    QImage merged = doc->flatten();
    LayerPtr root = doc->root();
    int topIndex = -1;
    std::vector<LayerPtr> kept;
    for (size_t i = 0; i < root->children.size(); ++i) {
        if (root->children[i]->visible) {
            topIndex = static_cast<int>(kept.size());
        } else {
            kept.push_back(root->children[i]);
        }
    }
    LayerPtr layer = Layer::pixel(doc->size(), tx("Merged"));
    layer->image = merged;
    kept.insert(kept.begin() + std::max(0, topIndex), layer);
    root->children = kept;
    doc->setActive(layer);
    e.commit(tx("Merge Visible"), QStringLiteral("merge-down"));
}

void flatten(Document *doc)
{
    if (!doc) {
        return;
    }
    Edit e(doc);
    QImage merged = doc->flatten();
    LayerPtr layer = Layer::pixel(doc->size(), tx("Background"));
    layer->image = merged;
    doc->root()->children = {layer};
    doc->setActive(layer);
    e.commit(tx("Flatten Image"), QStringLiteral("layers"));
}

void setOpacity(Document *doc, const LayerPtr &layer, float opacity)
{
    if (!doc || !layer || qFuzzyCompare(layer->opacity, opacity)) {
        return;
    }
    Edit e(doc);
    layer->opacity = std::clamp(opacity, 0.0f, 1.0f);
    e.commit(tx("Layer Opacity"), QStringLiteral("layers"), QStringLiteral("opacity:%1").arg(layer->uid));
}

void setBlendMode(Document *doc, const LayerPtr &layer, BlendMode mode)
{
    if (!doc || !layer || layer->mode == mode) {
        return;
    }
    Edit e(doc);
    layer->mode = mode;
    e.commit(tx("Blend Mode"), QStringLiteral("layers"));
}

void setVisible(Document *doc, const LayerPtr &layer, bool visible)
{
    if (!doc || !layer || layer->visible == visible) {
        return;
    }
    Edit e(doc);
    layer->visible = visible;
    e.commit(visible ? tx("Show Layer") : tx("Hide Layer"), visible ? QStringLiteral("eye") : QStringLiteral("eye-off"));
}

void setLocked(Document *doc, const LayerPtr &layer, bool locked)
{
    if (!doc || !layer || layer->locked == locked) {
        return;
    }
    Edit e(doc);
    layer->locked = locked;
    e.commit(locked ? tx("Lock Layer") : tx("Unlock Layer"), locked ? QStringLiteral("lock") : QStringLiteral("unlock"));
}

void rename(Document *doc, const LayerPtr &layer, const QString &name)
{
    const QString n = name.trimmed();
    if (!doc || !layer || n.isEmpty() || layer->name == n) {
        return;
    }
    Edit e(doc);
    layer->name = n;
    e.commit(tx("Rename Layer"), QStringLiteral("text"));
}

void setExpanded(Document *doc, const LayerPtr &layer, bool expanded)
{
    if (!doc || !layer) {
        return;
    }
    layer->expanded = expanded;
    Q_EMIT doc->structureChanged();
}

void addMask(Document *doc, bool fromSelection, bool hideAll)
{
    if (!doc || !doc->active() || doc->active()->hasMask()) {
        return;
    }
    Edit e(doc);
    LayerPtr layer = doc->active();
    if (fromSelection && doc->hasSelection()) {
        layer->mask = doc->selection().copy();
    } else {
        layer->mask = blankMask(doc->size(), hideAll ? 0 : 255);
    }
    layer->maskEnabled = true;
    layer->editingMask = true;
    e.commit(tx("Add Layer Mask"), QStringLiteral("mask"));
    Q_EMIT doc->activeChanged();
}

void deleteMask(Document *doc)
{
    if (!doc || !doc->active() || !doc->active()->hasMask()) {
        return;
    }
    Edit e(doc);
    doc->active()->mask = QImage();
    doc->active()->editingMask = false;
    e.commit(tx("Delete Layer Mask"), QStringLiteral("mask"));
    Q_EMIT doc->activeChanged();
}

void applyMask(Document *doc)
{
    if (!doc || !doc->active() || !doc->active()->hasMask() || !doc->active()->isPixel()) {
        return;
    }
    Edit e(doc);
    LayerPtr layer = doc->active();
    QImage img = layer->image.copy();
    multiplyAlpha(img, layer->mask);
    layer->image = img;
    layer->mask = QImage();
    layer->editingMask = false;
    e.commit(tx("Apply Layer Mask"), QStringLiteral("mask"));
    Q_EMIT doc->activeChanged();
}

void setMaskEnabled(Document *doc, const LayerPtr &layer, bool enabled)
{
    if (!doc || !layer || !layer->hasMask() || layer->maskEnabled == enabled) {
        return;
    }
    Edit e(doc);
    layer->maskEnabled = enabled;
    e.commit(enabled ? tx("Enable Layer Mask") : tx("Disable Layer Mask"), QStringLiteral("mask"));
}

void invertMask(Document *doc)
{
    if (!doc || !doc->active() || !doc->active()->hasMask()) {
        return;
    }
    LayerPtr layer = doc->active();
    const QImage before = layer->mask.copy();
    layer->mask = kp::invertMask(layer->mask);
    doc->commitPatch(layer, true, doc->bounds(), before, tx("Invert Layer Mask"), QStringLiteral("invert"));
    notifyAll(doc);
}

void setEditingMask(Document *doc, const LayerPtr &layer, bool editing)
{
    if (!doc || !layer) {
        return;
    }
    const bool want = editing && layer->hasMask();
    if (layer->editingMask == want) {
        return;
    }
    layer->editingMask = want;
    Q_EMIT doc->structureChanged();
    Q_EMIT doc->activeChanged();
}

LayerPtr addAdjustment(Document *doc, AdjustKind kind)
{
    if (!doc) {
        return nullptr;
    }
    Edit e(doc);
    LayerPtr layer = Layer::adjustmentLayer(Adjustment::defaults(kind), adjustmentName(kind));
    if (doc->hasSelection()) {
        layer->mask = doc->selection().copy();
    }
    insertAboveActive(doc, layer);
    e.commit(tx("New %1 Layer").arg(adjustmentName(kind)), QStringLiteral("adjust"));
    return layer;
}

void setAdjustment(Document *doc, const LayerPtr &layer, const Adjustment &adjustment)
{
    if (!doc || !layer || !layer->isAdjustment()) {
        return;
    }
    Edit e(doc);
    layer->adjustment = adjustment;
    e.commit(tx("Edit %1").arg(adjustmentName(adjustment.kind)), QStringLiteral("adjust"), QStringLiteral("adjust:%1").arg(layer->uid));
}

void applyAdjustmentToLayer(Document *doc, const Adjustment &adjustment)
{
    if (!doc || !doc->active() || !doc->active()->isPixel()) {
        return;
    }
    QImage result = doc->active()->image.copy();
    const PreparedAdjustment prepared(adjustment);
    QList<int> rows;
    for (int y = 0; y < result.height(); ++y) {
        rows.append(y);
    }
    QtConcurrent::blockingMap(rows, [&](int y) { prepared.apply(reinterpret_cast<quint32 *>(result.scanLine(y)), result.width()); });
    applyImageToActive(doc, result, adjustmentName(adjustment.kind), QStringLiteral("adjust"));
}

void selectAll(Document *doc)
{
    if (doc) {
        doc->changeSelection(blankMask(doc->size(), 255), tx("Select All"));
    }
}

void deselect(Document *doc)
{
    if (doc && doc->hasSelection()) {
        doc->changeSelection(QImage(), tx("Deselect"));
    }
}

void invertSelection(Document *doc)
{
    if (!doc) {
        return;
    }
    if (!doc->hasSelection()) {
        return;
    }
    doc->changeSelection(kp::invertMask(doc->selection()), tx("Invert Selection"));
}

void growSelection(Document *doc, int pixels)
{
    if (!doc || !doc->hasSelection() || pixels == 0) {
        return;
    }
    doc->changeSelection(growMask(doc->selection(), pixels), pixels > 0 ? tx("Expand Selection") : tx("Shrink Selection"));
}

void featherSelection(Document *doc, double radius)
{
    if (!doc || !doc->hasSelection() || radius <= 0.0) {
        return;
    }
    doc->changeSelection(featherMask(doc->selection(), radius), tx("Feather Selection"));
}

void selectLayerPixels(Document *doc)
{
    if (!doc || !doc->active()) {
        return;
    }
    QImage pixels = doc->layerPixels(doc->active());
    if (pixels.isNull()) {
        return;
    }
    doc->changeSelection(maskFromAlpha(pixels), tx("Select Layer Pixels"));
}

void combineSelection(Document *doc, const QImage &mask, int mode, const QString &text)
{
    if (!doc) {
        return;
    }
    if (mode == 0 || !doc->hasSelection()) {
        if (mode == 2 || mode == 3) {
            if (!doc->hasSelection()) {
                return;
            }
        }
        doc->changeSelection(mask, text);
        return;
    }
    QImage out = doc->selection().copy();
    for (int y = 0; y < out.height(); ++y) {
        uchar *d = out.scanLine(y);
        const uchar *s = mask.isNull() ? nullptr : mask.constScanLine(y);
        for (int x = 0; x < out.width(); ++x) {
            const int b = s ? s[x] : 0;
            switch (mode) {
            case 1:
                d[x] = uchar(std::max<int>(d[x], b));
                break;
            case 2:
                d[x] = uchar(std::min<int>(d[x], 255 - b));
                break;
            case 3:
                d[x] = uchar(std::min<int>(d[x], b));
                break;
            default:
                break;
            }
        }
    }
    doc->changeSelection(out, text);
}

QImage targetImage(Document *doc)
{
    if (!doc || !doc->active()) {
        return QImage();
    }
    LayerPtr layer = doc->active();
    if (layer->editingMask && layer->hasMask()) {
        return layer->mask;
    }
    if (layer->isPixel()) {
        return layer->image;
    }
    return QImage();
}

void fillSelection(Document *doc, const QColor &color)
{
    if (!doc || !doc->active()) {
        return;
    }
    LayerPtr layer = doc->active();
    const bool mask = layer->editingMask && layer->hasMask();
    if (!mask && (!layer->isPixel() || doc->isEffectivelyLocked(layer))) {
        return;
    }
    const QRect bounds = doc->hasSelection() ? doc->selectionBounds() : doc->bounds();
    QImage &target = mask ? layer->mask : layer->image;
    const QImage before = target.copy(bounds);
    const QImage sel = doc->selection();
    const quint32 c = qPremultiply(color.rgba());
    const quint8 g = uchar(qGray(color.rgb()));
    for (int y = bounds.top(); y <= bounds.bottom(); ++y) {
        const uchar *s = sel.isNull() ? nullptr : sel.constScanLine(y);
        if (mask) {
            uchar *d = target.scanLine(y);
            for (int x = bounds.left(); x <= bounds.right(); ++x) {
                const int k = s ? s[x] : 255;
                d[x] = uchar(d[x] + ((int(g) - int(d[x])) * k + 127) / 255);
            }
        } else {
            quint32 *d = reinterpret_cast<quint32 *>(target.scanLine(y));
            const quint32 src = c;
            if (s) {
                blendSpan(d + bounds.left(), std::vector<quint32>(size_t(bounds.width()), src).data(), bounds.width(), BlendMode::Normal, 255, s + bounds.left());
            } else {
                blendSpan(d + bounds.left(), std::vector<quint32>(size_t(bounds.width()), src).data(), bounds.width(), BlendMode::Normal, 255, nullptr);
            }
        }
    }
    doc->commitPatch(layer, mask, bounds, before, tx("Fill"), QStringLiteral("bucket"));
    doc->notifyPixels(bounds);
}

void clearSelection(Document *doc)
{
    if (!doc || !doc->active()) {
        return;
    }
    LayerPtr layer = doc->active();
    const bool mask = layer->editingMask && layer->hasMask();
    if (!mask && (!layer->isPixel() || doc->isEffectivelyLocked(layer))) {
        return;
    }
    const QRect bounds = doc->hasSelection() ? doc->selectionBounds() : doc->bounds();
    QImage &target = mask ? layer->mask : layer->image;
    const QImage before = target.copy(bounds);
    const QImage sel = doc->selection();
    for (int y = bounds.top(); y <= bounds.bottom(); ++y) {
        const uchar *s = sel.isNull() ? nullptr : sel.constScanLine(y);
        if (mask) {
            uchar *d = target.scanLine(y);
            for (int x = bounds.left(); x <= bounds.right(); ++x) {
                const int k = s ? s[x] : 255;
                d[x] = uchar(d[x] - (int(d[x]) * k + 127) / 255);
            }
        } else {
            quint32 *d = reinterpret_cast<quint32 *>(target.scanLine(y));
            for (int x = bounds.left(); x <= bounds.right(); ++x) {
                const quint32 k = s ? 255 - s[x] : 0;
                if (k == 0) {
                    d[x] = 0;
                } else if (k < 255) {
                    const quint32 v = d[x];
                    quint32 out = 0;
                    for (int sh = 0; sh < 32; sh += 8) {
                        out |= ((((v >> sh) & 0xff) * k + 127) / 255) << sh;
                    }
                    d[x] = out;
                }
            }
        }
    }
    doc->commitPatch(layer, mask, bounds, before, tx("Delete"), QStringLiteral("delete"));
    doc->notifyPixels(bounds);
}

QImage selectedPixels(Document *doc, bool merged, QRect *bounds)
{
    if (!doc) {
        return QImage();
    }
    QImage src;
    if (merged) {
        src = doc->flatten();
    } else if (doc->active()) {
        src = doc->layerPixels(doc->active());
    }
    if (src.isNull()) {
        return QImage();
    }
    QRect r = doc->hasSelection() ? doc->selectionBounds() : doc->bounds();
    if (bounds) {
        *bounds = r;
    }
    QImage out = src.copy(r);
    if (doc->hasSelection()) {
        multiplyAlpha(out, doc->selection().copy(r));
    }
    return out;
}

void copy(Document *doc, bool merged)
{
    QRect bounds;
    const QImage pixels = selectedPixels(doc, merged, &bounds);
    if (pixels.isNull()) {
        return;
    }
    auto *data = new QMimeData;
    data->setImageData(pixels.convertToFormat(QImage::Format_ARGB32));
    data->setData(QStringLiteral("application/x-kwickphoto-origin"), QStringLiteral("%1,%2,%3,%4").arg(bounds.x()).arg(bounds.y()).arg(doc->size().width()).arg(doc->size().height()).toLatin1());
    QGuiApplication::clipboard()->setMimeData(data);
}

void cut(Document *doc)
{
    copy(doc, false);
    clearSelection(doc);
}

QImage clipboardImage()
{
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    if (!data || !data->hasImage()) {
        return QImage();
    }
    return qvariant_cast<QImage>(data->imageData());
}

bool pasteInto(Document *doc, const QImage &image, const QString &name)
{
    if (!doc || image.isNull()) {
        return false;
    }
    const QImage src = image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    QPoint at((doc->size().width() - src.width()) / 2, (doc->size().height() - src.height()) / 2);
    const QMimeData *data = QGuiApplication::clipboard()->mimeData();
    if (data && data->hasFormat(QStringLiteral("application/x-kwickphoto-origin"))) {
        const QList<QByteArray> parts = data->data(QStringLiteral("application/x-kwickphoto-origin")).split(',');
        if (parts.size() == 4 && parts[2].toInt() == doc->size().width() && parts[3].toInt() == doc->size().height()) {
            at = QPoint(parts[0].toInt(), parts[1].toInt());
        }
    } else if (doc->hasSelection()) {
        at = doc->selectionBounds().topLeft();
    }
    LayerPtr layer = Layer::pixel(doc->size(), name.isEmpty() ? tx("Pasted Layer") : name);
    layer->image = placeImage(src, doc->size(), at, QColor());
    insertLayer(doc, layer, tx("Paste"));
    return true;
}

void resizeImage(Document *doc, const QSize &size, Resample method)
{
    if (!doc || size.isEmpty() || size == doc->size()) {
        return;
    }
    Edit e(doc);
    const QSize old = doc->size();
    QList<LayerPtr> all;
    forEachLayer(doc->root(), [&](const LayerPtr &l) { all.append(l); });
    for (const LayerPtr &l : all) {
        if (!l->image.isNull()) {
            l->image = resample(l->image, size, method);
        }
        if (!l->mask.isNull()) {
            l->mask = scaleMask(l->mask, size);
        }
    }
    QImage sel = doc->hasSelection() ? scaleMask(doc->selection(), size) : QImage();
    const double sx = double(size.width()) / old.width();
    const double sy = double(size.height()) / old.height();
    for (int &g : doc->verticalGuides()) {
        g = int(std::lround(g * sx));
    }
    for (int &g : doc->horizontalGuides()) {
        g = int(std::lround(g * sy));
    }
    doc->setRoot(doc->root(), size);
    if (e.before.active) {
        doc->setActive(doc->findUid(e.before.active));
    }
    doc->setSelectionSilently(sel);
    e.commit(tx("Resize Image"), QStringLiteral("image"));
}

void resizeCanvas(Document *doc, const QSize &size, const QPoint &offset, const QColor &fill)
{
    if (!doc || size.isEmpty()) {
        return;
    }
    Edit e(doc);
    QList<LayerPtr> all;
    forEachLayer(doc->root(), [&](const LayerPtr &l) { all.append(l); });
    LayerPtr bottom;
    for (const LayerPtr &c : doc->root()->children) {
        if (c->isPixel()) {
            bottom = c;
            break;
        }
    }
    for (const LayerPtr &l : all) {
        if (!l->image.isNull()) {
            l->image = placeImage(l->image, size, offset, l == bottom && fill.isValid() && fill.alpha() > 0 ? fill : QColor(0, 0, 0, 0));
        }
        if (!l->mask.isNull()) {
            l->mask = placeImage(l->mask, size, offset, QColor(255, 255, 255));
        }
    }
    QImage sel = doc->hasSelection() ? placeImage(doc->selection(), size, offset, QColor(0, 0, 0)) : QImage();
    for (int &g : doc->verticalGuides()) {
        g += offset.x();
    }
    for (int &g : doc->horizontalGuides()) {
        g += offset.y();
    }
    doc->setRoot(doc->root(), size);
    if (e.before.active) {
        doc->setActive(doc->findUid(e.before.active));
    }
    doc->setSelectionSilently(sel);
    e.commit(tx("Canvas Size"), QStringLiteral("canvas-size"));
}

void rotateImage(Document *doc, int degrees)
{
    if (!doc) {
        return;
    }
    degrees = ((degrees % 360) + 360) % 360;
    if (degrees == 0) {
        return;
    }
    Edit e(doc);
    QTransform t;
    t.rotate(degrees);
    QList<LayerPtr> all;
    forEachLayer(doc->root(), [&](const LayerPtr &l) { all.append(l); });
    QtConcurrent::blockingMap(all, [&](const LayerPtr &l) {
        if (!l->image.isNull()) {
            l->image = l->image.transformed(t);
        }
        if (!l->mask.isNull()) {
            l->mask = l->mask.transformed(t);
        }
    });
    QImage sel = doc->hasSelection() ? doc->selection().transformed(t) : QImage();
    const QSize old = doc->size();
    const QSize size = degrees == 180 ? old : old.transposed();
    QList<int> h = doc->horizontalGuides();
    QList<int> v = doc->verticalGuides();
    doc->horizontalGuides().clear();
    doc->verticalGuides().clear();
    if (degrees == 90) {
        for (int y : h) {
            doc->verticalGuides().append(old.height() - y);
        }
        for (int x : v) {
            doc->horizontalGuides().append(x);
        }
    } else if (degrees == 270) {
        for (int y : h) {
            doc->verticalGuides().append(y);
        }
        for (int x : v) {
            doc->horizontalGuides().append(old.width() - x);
        }
    } else {
        for (int y : h) {
            doc->horizontalGuides().append(old.height() - y);
        }
        for (int x : v) {
            doc->verticalGuides().append(old.width() - x);
        }
    }
    doc->setRoot(doc->root(), size);
    if (e.before.active) {
        doc->setActive(doc->findUid(e.before.active));
    }
    doc->setSelectionSilently(sel);
    e.commit(degrees == 90 ? tx("Rotate 90° Clockwise") : degrees == 270 ? tx("Rotate 90° Counterclockwise") : tx("Rotate 180°"),
             degrees == 270 ? QStringLiteral("rotate-left") : QStringLiteral("rotate-right"));
}

void flipImage(Document *doc, Qt::Orientation orientation)
{
    if (!doc) {
        return;
    }
    Edit e(doc);
    const bool h = orientation == Qt::Horizontal;
    QList<LayerPtr> all;
    forEachLayer(doc->root(), [&](const LayerPtr &l) { all.append(l); });
    QtConcurrent::blockingMap(all, [&](const LayerPtr &l) {
        if (!l->image.isNull()) {
            l->image = l->image.mirrored(h, !h);
        }
        if (!l->mask.isNull()) {
            l->mask = l->mask.mirrored(h, !h);
        }
    });
    if (doc->hasSelection()) {
        doc->setSelectionSilently(doc->selection().mirrored(h, !h));
    }
    if (h) {
        for (int &g : doc->verticalGuides()) {
            g = doc->size().width() - g;
        }
    } else {
        for (int &g : doc->horizontalGuides()) {
            g = doc->size().height() - g;
        }
    }
    e.commit(h ? tx("Flip Horizontal") : tx("Flip Vertical"), h ? QStringLiteral("flip-h") : QStringLiteral("flip-v"));
}

void flipLayer(Document *doc, Qt::Orientation orientation)
{
    if (!doc || !doc->active() || !doc->active()->isPixel() || doc->isEffectivelyLocked(doc->active())) {
        return;
    }
    Edit e(doc);
    LayerPtr l = doc->active();
    l->image = l->image.mirrored(orientation == Qt::Horizontal, orientation == Qt::Vertical);
    if (l->hasMask()) {
        l->mask = l->mask.mirrored(orientation == Qt::Horizontal, orientation == Qt::Vertical);
    }
    e.commit(orientation == Qt::Horizontal ? tx("Flip Layer Horizontal") : tx("Flip Layer Vertical"), orientation == Qt::Horizontal ? QStringLiteral("flip-h") : QStringLiteral("flip-v"));
}

void rotateLayer(Document *doc, int degrees)
{
    if (!doc || !doc->active() || !doc->active()->isPixel() || doc->isEffectivelyLocked(doc->active())) {
        return;
    }
    Edit e(doc);
    LayerPtr l = doc->active();
    QTransform t;
    t.rotate(degrees);
    const QImage rotated = l->image.transformed(t);
    const QPoint at((doc->size().width() - rotated.width()) / 2, (doc->size().height() - rotated.height()) / 2);
    l->image = placeImage(rotated, doc->size(), at, QColor());
    if (l->hasMask()) {
        l->mask = placeImage(l->mask.transformed(t), doc->size(), at, QColor(255, 255, 255));
    }
    e.commit(tx("Rotate Layer"), degrees < 0 ? QStringLiteral("rotate-left") : QStringLiteral("rotate-right"));
}

void cropTo(Document *doc, const QRect &rect)
{
    if (!doc) {
        return;
    }
    const QRect r = rect.intersected(doc->bounds());
    if (r.isEmpty() || r == doc->bounds()) {
        return;
    }
    Edit e(doc);
    QList<LayerPtr> all;
    forEachLayer(doc->root(), [&](const LayerPtr &l) { all.append(l); });
    for (const LayerPtr &l : all) {
        if (!l->image.isNull()) {
            l->image = l->image.copy(r);
        }
        if (!l->mask.isNull()) {
            l->mask = l->mask.copy(r);
        }
    }
    QImage sel = doc->hasSelection() ? doc->selection().copy(r) : QImage();
    auto shift = [](QList<int> &list, int by, int extent) {
        QList<int> out;
        for (int g : list) {
            const int v = g - by;
            if (v >= 0 && v <= extent) {
                out.append(v);
            }
        }
        list = out;
    };
    shift(doc->verticalGuides(), r.x(), r.width());
    shift(doc->horizontalGuides(), r.y(), r.height());
    doc->setRoot(doc->root(), r.size());
    if (e.before.active) {
        doc->setActive(doc->findUid(e.before.active));
    }
    doc->setSelectionSilently(sel);
    e.commit(tx("Crop"), QStringLiteral("crop"));
}

void cropToSelection(Document *doc)
{
    if (!doc || !doc->hasSelection()) {
        return;
    }
    cropTo(doc, doc->selectionBounds());
}

void trim(Document *doc)
{
    if (!doc) {
        return;
    }
    const QImage flat = doc->flatten();
    const QRect r = maskBounds(maskFromAlpha(flat));
    if (!r.isEmpty()) {
        cropTo(doc, r);
    }
}

void applyImageToActive(Document *doc, const QImage &result, const QString &text, const QString &icon)
{
    if (!doc || !doc->active() || result.isNull()) {
        return;
    }
    LayerPtr layer = doc->active();
    layer->preview = QImage();
    const bool mask = layer->editingMask && layer->hasMask();
    if (!mask && !layer->isPixel()) {
        notifyAll(doc);
        return;
    }
    QImage &target = mask ? layer->mask : layer->image;
    const QRect bounds = doc->hasSelection() ? doc->selectionBounds() : doc->bounds();
    const QImage before = target.copy(bounds);
    const QImage sel = doc->selection();
    const QImage src = result.format() == QImage::Format_ARGB32_Premultiplied ? result : result.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    QList<int> rows;
    for (int y = bounds.top(); y <= bounds.bottom(); ++y) {
        rows.append(y);
    }
    QtConcurrent::blockingMap(rows, [&](int y) {
        const quint32 *s = reinterpret_cast<const quint32 *>(src.constScanLine(y));
        const uchar *m = sel.isNull() ? nullptr : sel.constScanLine(y);
        if (mask) {
            uchar *d = target.scanLine(y);
            for (int x = bounds.left(); x <= bounds.right(); ++x) {
                const int g = qGray(s[x]);
                const int k = m ? m[x] : 255;
                d[x] = uchar(d[x] + ((g - int(d[x])) * k + 127) / 255);
            }
        } else {
            quint32 *d = reinterpret_cast<quint32 *>(target.scanLine(y));
            lerpSpan(d + bounds.left(), s + bounds.left(), bounds.width(), 255, m ? m + bounds.left() : nullptr);
        }
    });
    doc->commitPatch(layer, mask, bounds, before, text, icon);
    doc->notifyPixels(bounds);
}

}
