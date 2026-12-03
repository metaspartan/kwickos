#include "../mesh.h"

#include <KIO/ThumbnailCreator>
#include <KPluginFactory>

#include <algorithm>

class ModelThumbnail : public KIO::ThumbnailCreator
{
    Q_OBJECT

public:
    ModelThumbnail(QObject *parent, const QVariantList &args)
        : KIO::ThumbnailCreator(parent, args)
    {
    }

    KIO::ThumbnailResult create(const KIO::ThumbnailRequest &request) override
    {
        if (!request.url().isLocalFile()) {
            return KIO::ThumbnailResult::fail();
        }
        const KwickMesh::Mesh mesh = KwickMesh::load(request.url().toLocalFile());
        if (!mesh.valid()) {
            return KIO::ThumbnailResult::fail();
        }
        const int edge = std::clamp(std::min(request.targetSize().width(), request.targetSize().height()), 16, 1024);
        const QImage image = KwickMesh::render(mesh, edge, edge);
        return image.isNull() ? KIO::ThumbnailResult::fail() : KIO::ThumbnailResult::pass(image);
    }
};

K_PLUGIN_CLASS_WITH_JSON(ModelThumbnail, "modelthumbnail.json")

#include "modelthumbnail.moc"
