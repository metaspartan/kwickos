#include "modelscene.h"

#include <QElapsedTimer>
#include <QMetaObject>
#include <QThreadPool>

#include <cmath>

namespace
{
struct Loaded {
    std::shared_ptr<KwickMesh::Mesh> mesh;
    QImage shadow;
    QRectF area;
    int ms = 0;
};
}

ModelScene::ModelScene(QObject *parent)
    : QObject(parent)
{
}

ModelScene::~ModelScene()
{
    ++m_serial;
}

void ModelScene::setSource(const QUrl &url)
{
    if (url == m_source) {
        return;
    }
    m_source = url;
    Q_EMIT sourceChanged();
    const int serial = ++m_serial;
    m_mesh.reset();
    m_shadow = QImage();
    m_shadowArea = QRectF();
    m_status = url.isEmpty() ? Null : Loading;
    Q_EMIT changed();
    if (url.isEmpty()) {
        return;
    }
    const QString path = url.isLocalFile() ? url.toLocalFile() : url.toString();
    QPointer<ModelScene> self(this);
    QThreadPool::globalInstance()->start([self, path, serial]() {
        QElapsedTimer timer;
        timer.start();
        auto loaded = std::make_shared<Loaded>();
        loaded->mesh = std::make_shared<KwickMesh::Mesh>(KwickMesh::load(path));
        if (loaded->mesh->valid()) {
            loaded->shadow = KwickMesh::footprint(*loaded->mesh, 256, &loaded->area);
            KwickMesh::interleave(*loaded->mesh);
        }
        loaded->ms = int(timer.elapsed());
        if (!self) {
            return;
        }
        QMetaObject::invokeMethod(
            self.data(),
            [self, loaded, serial]() {
                if (!self || self->m_serial != serial) {
                    return;
                }
                self->m_mesh = loaded->mesh;
                self->m_shadow = loaded->shadow;
                self->m_shadowArea = loaded->area;
                self->m_loadMs = loaded->ms;
                self->m_status = loaded->mesh->valid() ? Ready : Error;
                Q_EMIT self->changed();
            },
            Qt::QueuedConnection);
    });
}

float ModelScene::radius() const
{
    if (!m_mesh) {
        return 1.0f;
    }
    return std::max(m_mesh->size().length() * 0.5f, 1e-6f);
}

const KwickMesh::Part *ModelScene::part(int index) const
{
    if (!m_mesh || m_status != Ready || index < 0 || index >= int(m_mesh->parts.size())) {
        return nullptr;
    }
    return &m_mesh->parts[size_t(index)];
}

QColor ModelScene::color(int index) const
{
    const KwickMesh::Part *p = part(index);
    return p ? p->color : QColor(206, 208, 214);
}

float ModelScene::metalness(int index) const
{
    const KwickMesh::Part *p = part(index);
    return p ? p->metalness : 0.0f;
}

float ModelScene::roughness(int index) const
{
    const KwickMesh::Part *p = part(index);
    return p ? p->roughness : 0.55f;
}

float ModelScene::opacity(int index) const
{
    const KwickMesh::Part *p = part(index);
    return p ? p->opacity : 1.0f;
}

bool ModelScene::textured(int index) const
{
    const KwickMesh::Part *p = part(index);
    return p && p->hasUv && !p->texture.isNull();
}

bool ModelScene::vertexColors(int index) const
{
    const KwickMesh::Part *p = part(index);
    return p && p->hasColor;
}

MeshGeometry::MeshGeometry(QQuick3DObject *parent)
    : QQuick3DGeometry(parent)
{
}

void MeshGeometry::setScene(ModelScene *scene)
{
    if (m_scene == scene) {
        return;
    }
    if (m_scene) {
        disconnect(m_scene, nullptr, this, nullptr);
    }
    m_scene = scene;
    if (m_scene) {
        connect(m_scene, &ModelScene::changed, this, &MeshGeometry::rebuild);
    }
    Q_EMIT sceneChanged();
    rebuild();
}

void MeshGeometry::setPart(int part)
{
    if (m_part == part) {
        return;
    }
    m_part = part;
    Q_EMIT partChanged();
    rebuild();
}

void MeshGeometry::rebuild()
{
    const KwickMesh::Part *p = m_scene ? m_scene->part(m_part) : nullptr;
    const void *data = p ? static_cast<const void *>(p->vertexData.constData()) : nullptr;
    if (data == m_built) {
        return;
    }
    m_built = data;
    clear();
    if (!p || p->vertexData.isEmpty()) {
        update();
        return;
    }
    setPrimitiveType(QQuick3DGeometry::PrimitiveType::Triangles);
    setStride(p->stride);
    setVertexData(p->vertexData);
    addAttribute(QQuick3DGeometry::Attribute::PositionSemantic, 0, QQuick3DGeometry::Attribute::F32Type);
    addAttribute(QQuick3DGeometry::Attribute::NormalSemantic, 12, QQuick3DGeometry::Attribute::F32Type);
    int offset = 24;
    if (p->hasUv) {
        addAttribute(QQuick3DGeometry::Attribute::TexCoord0Semantic, offset, QQuick3DGeometry::Attribute::F32Type);
        offset += 8;
    }
    if (p->hasColor) {
        addAttribute(QQuick3DGeometry::Attribute::ColorSemantic, offset, QQuick3DGeometry::Attribute::F32Type);
    }
    if (!p->indexData.isEmpty()) {
        setIndexData(p->indexData);
        addAttribute(QQuick3DGeometry::Attribute::IndexSemantic, 0, QQuick3DGeometry::Attribute::U32Type);
    }
    const ModelScene *s = m_scene;
    const QVector3D half = s->size() * 0.5f;
    setBounds(s->center() - half, s->center() + half);
    update();
}

MeshTexture::MeshTexture(QQuick3DObject *parent)
    : QQuick3DTextureData(parent)
{
}

void MeshTexture::setScene(ModelScene *scene)
{
    if (m_scene == scene) {
        return;
    }
    if (m_scene) {
        disconnect(m_scene, nullptr, this, nullptr);
    }
    m_scene = scene;
    if (m_scene) {
        connect(m_scene, &ModelScene::changed, this, &MeshTexture::rebuild);
    }
    Q_EMIT sceneChanged();
    rebuild();
}

void MeshTexture::setPart(int part)
{
    if (m_part == part) {
        return;
    }
    m_part = part;
    Q_EMIT partChanged();
    rebuild();
}

void MeshTexture::rebuild()
{
    QImage image;
    if (m_scene && m_scene->status() == ModelScene::Ready) {
        if (m_part == -1) {
            image = m_scene->shadow();
        } else if (const KwickMesh::Part *p = m_scene->part(m_part)) {
            image = p->texture;
        }
    }
    if (image.isNull()) {
        image = QImage(1, 1, QImage::Format_RGBA8888);
        image.fill(m_part == -1 ? Qt::transparent : Qt::white);
    }
    image = image.convertToFormat(QImage::Format_RGBA8888);
    setSize(image.size());
    setFormat(QQuick3DTextureData::RGBA8);
    setHasTransparency(m_part == -1 || image.hasAlphaChannel());
    setTextureData(QByteArray(reinterpret_cast<const char *>(image.constBits()), image.sizeInBytes()));
}

StudioProbe::StudioProbe(QQuick3DObject *parent)
    : QQuick3DTextureData(parent)
{
    const QImage image = KwickMesh::studioProbe(256, 128);
    setSize(image.size());
    setFormat(QQuick3DTextureData::RGBA32F);
    setHasTransparency(false);
    setTextureData(QByteArray(reinterpret_cast<const char *>(image.constBits()), image.sizeInBytes()));
}
