#pragma once

#include "core/adjust.h"
#include "core/filters.h"
#include "io/imageio.h"

#include <QColor>
#include <QSize>
#include <QString>

class QWidget;

namespace kp {
class Editor;
class Document;
}

namespace kp::dialogs {

struct NewImageSpec {
    QString name;
    QSize size{1920, 1080};
    double dpi = 72.0;
    QColor background = Qt::white;
};

bool newImage(QWidget *parent, NewImageSpec &spec);
void resizeImage(QWidget *parent, Document *doc);
void canvasSize(QWidget *parent, Document *doc);
bool exportOptions(QWidget *parent, Document *doc, const QString &path, io::ExportOptions &options);
void applyFilter(QWidget *parent, Editor *editor, FilterKind kind);
void applyAdjustment(QWidget *parent, Editor *editor, AdjustKind kind);
void growSelection(QWidget *parent, Document *doc, bool shrink);
void featherSelection(QWidget *parent, Document *doc);
void preferences(QWidget *parent);
void about(QWidget *parent);

}
