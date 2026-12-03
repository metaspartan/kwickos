#pragma once

#include "core/layer.h"

#include <QByteArray>
#include <QColor>
#include <QImage>
#include <QList>
#include <QSize>
#include <QString>
#include <QStringList>

namespace kp::io {

struct LoadedImage {
    QSize size;
    LayerPtr root;
    QString error;
    QByteArray format;
    double dpi = 72.0;
    bool layered = false;
    QList<int> horizontalGuides;
    QList<int> verticalGuides;
};

struct ExportOptions {
    QByteArray format;
    int quality = 90;
    bool lossless = false;
    bool progressive = true;
    bool keepAlpha = true;
    QColor matte = Qt::white;
    double dpi = 72.0;
};

struct SaveDocument {
    QSize size;
    LayerPtr root;
    QImage merged;
    double dpi = 72.0;
    QList<int> horizontalGuides;
    QList<int> verticalGuides;
};

LoadedImage load(const QString &path);
LoadedImage loadFromImage(const QImage &image, const QString &name);

bool saveOra(const QString &path, const SaveDocument &doc, QString *error);
LoadedImage loadOra(const QString &path);
LoadedImage loadPsd(const QString &path);

bool exportImage(const QString &path, const QImage &flattened, const ExportOptions &options, QString *error);

QByteArray formatForPath(const QString &path);
bool formatHasQuality(const QByteArray &format);
bool formatHasLossless(const QByteArray &format);
bool formatHasAlpha(const QByteArray &format);
QList<QByteArray> exportFormats();
QString formatLabel(const QByteArray &format);
QString openDialogFilter();
QStringList openMimeTypes();
QImage readThumbnailOrMerged(const QString &path, const QSize &bound);

}
