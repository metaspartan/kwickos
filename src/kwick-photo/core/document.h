#pragma once

#include "history.h"
#include "layer.h"

#include <QImage>
#include <QList>
#include <QObject>
#include <QRect>
#include <QSize>
#include <QString>

namespace kp {

struct DocState {
    QSize size;
    LayerPtr root;
    quint64 active = 0;
    QImage selection;
    QList<int> horizontalGuides;
    QList<int> verticalGuides;
};

class Document : public QObject {
    Q_OBJECT
public:
    explicit Document(const QSize &size, QObject *parent = nullptr);
    ~Document() override;

    QSize size() const { return m_size; }
    QRect bounds() const { return QRect(QPoint(0, 0), m_size); }
    LayerPtr root() const { return m_root; }
    void setRoot(const LayerPtr &root, const QSize &size);

    LayerPtr active() const { return m_active; }
    void setActive(const LayerPtr &layer);
    LayerPtr findUid(quint64 uid) const;
    LayerPtr parentOf(const LayerPtr &layer) const;
    int indexOf(const LayerPtr &layer) const;
    QList<LayerPtr> layersTopDown() const;
    int depthOf(const LayerPtr &layer) const;
    bool isEffectivelyVisible(const LayerPtr &layer) const;
    bool isEffectivelyLocked(const LayerPtr &layer) const;
    int pixelLayerCount() const;

    const QImage &selection() const { return m_selection; }
    bool hasSelection() const { return !m_selection.isNull(); }
    QRect selectionBounds() const { return m_selectionBounds; }
    void setSelectionSilently(const QImage &mask);
    void changeSelection(const QImage &mask, const QString &text);

    QList<int> &horizontalGuides() { return m_hGuides; }
    QList<int> &verticalGuides() { return m_vGuides; }
    const QList<int> &horizontalGuides() const { return m_hGuides; }
    const QList<int> &verticalGuides() const { return m_vGuides; }

    double dpi() const { return m_dpi; }
    void setDpi(double dpi) { m_dpi = dpi; }
    QString path() const { return m_path; }
    void setPath(const QString &path);
    QString title() const;
    QByteArray sourceFormat() const { return m_format; }
    void setSourceFormat(const QByteArray &format) { m_format = format; }
    bool isModified() const { return !m_history.isClean(); }
    QString recoveryId() const { return m_recoveryId; }

    History &history() { return m_history; }

    void composite(const QRect &rect, QImage &out) const;
    QImage flatten() const;
    QImage layerPixels(const LayerPtr &layer) const;

    DocState captureState() const;
    void restoreState(const DocState &state);
    void commitState(const DocState &before, const QString &text, const QString &icon = QString(), const QString &mergeKey = QString());
    void commitPatch(const LayerPtr &layer, bool mask, const QRect &rect, const QImage &before, const QString &text, const QString &icon = QString());

    void notifyPixels(const QRect &rect);
    void notifyStructure();

    static LayerPtr snapshotTree(const LayerPtr &layer);

Q_SIGNALS:
    void pixelsChanged(const QRect &rect);
    void structureChanged();
    void activeChanged();
    void selectionChanged();
    void sizeChanged();
    void guidesChanged();
    void titleChanged();

private:
    void updateSelectionBounds();

    QSize m_size;
    LayerPtr m_root;
    LayerPtr m_active;
    QImage m_selection;
    QRect m_selectionBounds;
    QList<int> m_hGuides;
    QList<int> m_vGuides;
    double m_dpi = 72.0;
    QString m_path;
    QByteArray m_format;
    QString m_recoveryId;
    History m_history;
};

void compositeGroup(const Layer &group, const QRect &rect, QImage &out);

}
