#pragma once

#include "core/adjust.h"
#include "core/layer.h"
#include "core/resample.h"

#include <QColor>
#include <QImage>
#include <QRect>
#include <QSize>
#include <QString>

namespace kp {
class Document;
}

namespace kp::ops {

LayerPtr newLayer(Document *doc, const QString &name = QString());
LayerPtr insertLayer(Document *doc, const LayerPtr &layer, const QString &text);
LayerPtr newGroup(Document *doc);
void groupActive(Document *doc);
void ungroup(Document *doc);
LayerPtr duplicate(Document *doc);
void remove(Document *doc);
void raise(Document *doc);
void lower(Document *doc);
void toTop(Document *doc);
void toBottom(Document *doc);
bool moveLayer(Document *doc, const LayerPtr &layer, const LayerPtr &newParent, int index);
void mergeDown(Document *doc);
void mergeVisible(Document *doc);
void flatten(Document *doc);
bool canMergeDown(Document *doc);

void setOpacity(Document *doc, const LayerPtr &layer, float opacity);
void setBlendMode(Document *doc, const LayerPtr &layer, BlendMode mode);
void setVisible(Document *doc, const LayerPtr &layer, bool visible);
void setLocked(Document *doc, const LayerPtr &layer, bool locked);
void rename(Document *doc, const LayerPtr &layer, const QString &name);
void setExpanded(Document *doc, const LayerPtr &layer, bool expanded);

void addMask(Document *doc, bool fromSelection, bool hideAll);
void deleteMask(Document *doc);
void applyMask(Document *doc);
void setMaskEnabled(Document *doc, const LayerPtr &layer, bool enabled);
void invertMask(Document *doc);
void setEditingMask(Document *doc, const LayerPtr &layer, bool editing);

LayerPtr addAdjustment(Document *doc, AdjustKind kind);
void setAdjustment(Document *doc, const LayerPtr &layer, const Adjustment &adjustment);
void applyAdjustmentToLayer(Document *doc, const Adjustment &adjustment);

void selectAll(Document *doc);
void deselect(Document *doc);
void invertSelection(Document *doc);
void growSelection(Document *doc, int pixels);
void featherSelection(Document *doc, double radius);
void selectLayerPixels(Document *doc);
void combineSelection(Document *doc, const QImage &mask, int mode, const QString &text);

QImage targetImage(Document *doc);
void fillSelection(Document *doc, const QColor &color);
void clearSelection(Document *doc);
QImage selectedPixels(Document *doc, bool merged, QRect *bounds);
void copy(Document *doc, bool merged);
void cut(Document *doc);
bool pasteInto(Document *doc, const QImage &image, const QString &name);
QImage clipboardImage();

void resizeImage(Document *doc, const QSize &size, Resample method);
void resizeCanvas(Document *doc, const QSize &size, const QPoint &offset, const QColor &fill);
void rotateImage(Document *doc, int degrees);
void flipImage(Document *doc, Qt::Orientation orientation);
void flipLayer(Document *doc, Qt::Orientation orientation);
void rotateLayer(Document *doc, int degrees);
void cropTo(Document *doc, const QRect &rect);
void cropToSelection(Document *doc);
void trim(Document *doc);
void applyImageToActive(Document *doc, const QImage &result, const QString &text, const QString &icon);

}
