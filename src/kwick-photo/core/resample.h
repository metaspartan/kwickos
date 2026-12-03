#pragma once

#include <QImage>
#include <QSize>
#include <QString>
#include <QTransform>

namespace kp {

enum class Resample : int {
    Nearest,
    Bilinear,
    Bicubic,
    Lanczos,
};

QString resampleName(Resample method);

QImage resample(const QImage &source, const QSize &size, Resample method);

QImage transformImage(const QImage &source, const QTransform &transform, const QSize &outSize, Resample method);

}
