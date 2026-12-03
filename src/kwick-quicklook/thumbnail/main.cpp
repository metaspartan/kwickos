#include "../mesh.h"

#include <QCoreApplication>
#include <QImage>
#include <QStringList>
#include <QUrl>

#include <algorithm>
#include <cstdio>

int main(int argc, char **argv)
{
    QCoreApplication app(argc, argv);
    QStringList args = app.arguments().mid(1);
    int size = 256;
    const int at = args.indexOf(QStringLiteral("-s"));
    if (at >= 0 && at + 1 < args.size()) {
        size = std::clamp(args.at(at + 1).toInt(), 16, 2048);
        args.remove(at, 2);
    }
    if (args.size() != 2) {
        std::fprintf(stderr, "Usage: kwick-model-thumbnailer [-s SIZE] INPUT OUTPUT.png\n");
        return 2;
    }
    QString input = args.at(0);
    if (input.contains(QLatin1String("://"))) {
        input = QUrl(input).toLocalFile();
    }
    const KwickMesh::Mesh mesh = KwickMesh::load(input);
    if (!mesh.valid()) {
        std::fprintf(stderr, "%s\n", qPrintable(mesh.error));
        return 1;
    }
    const QImage image = KwickMesh::render(mesh, size, size);
    return !image.isNull() && image.save(args.at(1), "PNG") ? 0 : 1;
}
