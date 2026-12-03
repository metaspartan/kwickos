#pragma once

#include <QImage>
#include <QList>
#include <QString>
#include <atomic>

namespace kp {

enum class FilterKind : int {
    GaussianBlur,
    BoxBlur,
    MotionBlur,
    Sharpen,
    UnsharpMask,
    AddNoise,
    ReduceNoise,
    Pixelate,
    Emboss,
    EdgeDetect,
};

struct FilterSpec {
    FilterKind kind = FilterKind::GaussianBlur;
    double radius = 4.0;
    double amount = 1.0;
    int threshold = 0;
    double angle = 0.0;
    double distance = 20.0;
    bool monochrome = false;
    bool gaussianNoise = true;
    int cellSize = 10;
    double height = 3.0;
    quint32 seed = 1;
};

QString filterName(FilterKind kind);
QList<FilterKind> filterKinds();

QImage applyFilter(const QImage &source, const FilterSpec &spec, const std::atomic<bool> *cancel = nullptr);

void gaussianBlurInPlace(QImage &image, double radius);
void boxBlurInPlace(QImage &image, int radius);
QImage featherMask(const QImage &mask, double radius);

}
