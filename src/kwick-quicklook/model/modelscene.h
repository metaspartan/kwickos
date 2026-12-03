#pragma once

#include "../mesh.h"

#include <QObject>
#include <QPointer>
#include <QQuick3DGeometry>
#include <QQuick3DTextureData>
#include <QRectF>
#include <QUrl>
#include <QVector3D>
#include <QtQml/qqmlregistration.h>

#include <memory>

class ModelScene : public QObject
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(QUrl source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(int status READ status NOTIFY changed)
    Q_PROPERTY(QString error READ error NOTIFY changed)
    Q_PROPERTY(int parts READ parts NOTIFY changed)
    Q_PROPERTY(qint64 triangles READ triangles NOTIFY changed)
    Q_PROPERTY(qint64 vertices READ vertices NOTIFY changed)
    Q_PROPERTY(QVector3D center READ center NOTIFY changed)
    Q_PROPERTY(QVector3D size READ size NOTIFY changed)
    Q_PROPERTY(float radius READ radius NOTIFY changed)
    Q_PROPERTY(float floor READ floor NOTIFY changed)
    Q_PROPERTY(QRectF shadowArea READ shadowArea NOTIFY changed)
    Q_PROPERTY(QString format READ format NOTIFY changed)
    Q_PROPERTY(QString unit READ unit NOTIFY changed)
    Q_PROPERTY(int loadMs READ loadMs NOTIFY changed)

public:
    enum Status { Null, Loading, Ready, Error };
    Q_ENUM(Status)

    explicit ModelScene(QObject *parent = nullptr);
    ~ModelScene() override;

    QUrl source() const { return m_source; }
    void setSource(const QUrl &url);
    int status() const { return m_status; }
    QString error() const { return m_mesh ? m_mesh->error : QString(); }
    int parts() const { return m_mesh && m_status == Ready ? int(m_mesh->parts.size()) : 0; }
    qint64 triangles() const { return m_mesh ? m_mesh->triangles : 0; }
    qint64 vertices() const { return m_mesh ? m_mesh->vertices : 0; }
    QVector3D center() const { return m_mesh ? m_mesh->center() : QVector3D(); }
    QVector3D size() const { return m_mesh ? m_mesh->size() : QVector3D(); }
    float radius() const;
    float floor() const { return m_mesh ? m_mesh->min.y() : 0.0f; }
    QRectF shadowArea() const { return m_shadowArea; }
    QString format() const { return m_mesh ? m_mesh->format : QString(); }
    QString unit() const { return m_mesh ? m_mesh->unit : QString(); }
    int loadMs() const { return m_loadMs; }

    Q_INVOKABLE QColor color(int part) const;
    Q_INVOKABLE float metalness(int part) const;
    Q_INVOKABLE float roughness(int part) const;
    Q_INVOKABLE float opacity(int part) const;
    Q_INVOKABLE bool textured(int part) const;
    Q_INVOKABLE bool vertexColors(int part) const;

    const KwickMesh::Part *part(int index) const;
    QImage shadow() const { return m_shadow; }

Q_SIGNALS:
    void sourceChanged();
    void changed();

private:
    QUrl m_source;
    int m_status = Null;
    int m_serial = 0;
    int m_loadMs = 0;
    std::shared_ptr<KwickMesh::Mesh> m_mesh;
    QImage m_shadow;
    QRectF m_shadowArea;
};

class MeshGeometry : public QQuick3DGeometry
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(ModelScene *scene READ scene WRITE setScene NOTIFY sceneChanged)
    Q_PROPERTY(int part READ part WRITE setPart NOTIFY partChanged)

public:
    explicit MeshGeometry(QQuick3DObject *parent = nullptr);
    ModelScene *scene() const { return m_scene; }
    void setScene(ModelScene *scene);
    int part() const { return m_part; }
    void setPart(int part);

Q_SIGNALS:
    void sceneChanged();
    void partChanged();

private:
    void rebuild();
    QPointer<ModelScene> m_scene;
    int m_part = -1;
    const void *m_built = nullptr;
};

class MeshTexture : public QQuick3DTextureData
{
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(ModelScene *scene READ scene WRITE setScene NOTIFY sceneChanged)
    Q_PROPERTY(int part READ part WRITE setPart NOTIFY partChanged)

public:
    explicit MeshTexture(QQuick3DObject *parent = nullptr);
    ModelScene *scene() const { return m_scene; }
    void setScene(ModelScene *scene);
    int part() const { return m_part; }
    void setPart(int part);

Q_SIGNALS:
    void sceneChanged();
    void partChanged();

private:
    void rebuild();
    QPointer<ModelScene> m_scene;
    int m_part = -2;
};

class StudioProbe : public QQuick3DTextureData
{
    Q_OBJECT
    QML_ELEMENT

public:
    explicit StudioProbe(QQuick3DObject *parent = nullptr);
};
