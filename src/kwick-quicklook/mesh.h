#pragma once

#include <QByteArray>
#include <QColor>
#include <QImage>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QVector3D>

#include <cstdint>
#include <vector>

namespace KwickMesh
{
struct Part {
    std::vector<float> positions;
    std::vector<float> normals;
    std::vector<float> uvs;
    std::vector<float> colors;
    std::vector<uint32_t> indices;
    QColor color = QColor(206, 208, 214);
    float metalness = 0.0f;
    float roughness = 0.55f;
    float opacity = 1.0f;
    QImage texture;
    QString name;

    QByteArray vertexData;
    QByteArray indexData;
    int stride = 0;
    bool hasUv = false;
    bool hasColor = false;
    qint64 vertexCount = 0;

    qint64 triangleCount() const;
};

struct Mesh {
    std::vector<Part> parts;
    QVector3D min;
    QVector3D max;
    qint64 triangles = 0;
    qint64 vertices = 0;
    QString format;
    QString unit;
    QString error;
    bool zUp = false;

    bool valid() const { return error.isEmpty() && triangles > 0; }
    QVector3D size() const { return max - min; }
    QVector3D center() const { return (min + max) * 0.5f; }
};

QStringList mimeTypes();
bool isModel(const QString &path, const QString &mime);
Mesh load(const QString &path);
void interleave(Mesh &mesh);
QImage render(const Mesh &mesh, int width, int height, float yawDegrees = 35.0f, float pitchDegrees = 24.0f);
QImage footprint(const Mesh &mesh, int edge, QRectF *area);
QImage studioProbe(int width, int height);
}
