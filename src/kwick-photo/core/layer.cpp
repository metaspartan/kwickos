#include "layer.h"

#include <atomic>

namespace kp {

quint64 Layer::nextUid()
{
    static std::atomic<quint64> counter{1};
    return counter.fetch_add(1);
}

LayerPtr Layer::pixel(const QSize &size, const QString &name)
{
    auto layer = std::make_shared<Layer>();
    layer->kind = LayerKind::Pixel;
    layer->name = name;
    layer->image = QImage(size, QImage::Format_ARGB32_Premultiplied);
    layer->image.fill(Qt::transparent);
    layer->uid = nextUid();
    return layer;
}

LayerPtr Layer::group(const QString &name)
{
    auto layer = std::make_shared<Layer>();
    layer->kind = LayerKind::Group;
    layer->name = name;
    layer->mode = BlendMode::PassThrough;
    layer->uid = nextUid();
    return layer;
}

LayerPtr Layer::adjustmentLayer(const Adjustment &adjustment, const QString &name)
{
    auto layer = std::make_shared<Layer>();
    layer->kind = LayerKind::Adjustment;
    layer->name = name;
    layer->adjustment = adjustment;
    layer->uid = nextUid();
    return layer;
}

LayerPtr Layer::clone() const
{
    auto copy = std::make_shared<Layer>(*this);
    copy->uid = nextUid();
    copy->preview = QImage();
    copy->previewOffset = QPoint();
    copy->children.clear();
    for (const LayerPtr &child : children) {
        copy->children.push_back(child->clone());
    }
    return copy;
}

qint64 Layer::byteCost() const
{
    qint64 total = image.sizeInBytes() + mask.sizeInBytes();
    for (const LayerPtr &child : children) {
        total += child->byteCost();
    }
    return total;
}

}
