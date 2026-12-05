#pragma once

#include <QElapsedTimer>
#include <QImage>
#include <QPainterPath>
#include <QPointer>
#include <QRegion>
#include <QTimer>
#include <QTransform>
#include <QWidget>
#include <vector>

class QGestureEvent;
class QTouchEvent;
class QNativeGestureEvent;

namespace kp {

class Document;
class Editor;
class Tool;
struct ToolEvent;

class RenderCache {
public:
    void reset(const QSize &size);
    void invalidate(const QRect &rect);
    bool flush(const Document &doc);
    const QImage &level(int i) const { return m_levels[static_cast<size_t>(i)]; }
    int levels() const { return static_cast<int>(m_levels.size()); }
    const QImage &full() const { return m_levels.front(); }
    bool dirty() const { return !m_dirty.isEmpty(); }

private:
    void downsample(int level, const QRect &rect);

    std::vector<QImage> m_levels;
    QRegion m_dirty;
};

class CanvasView : public QWidget {
    Q_OBJECT
public:
    CanvasView(Editor *editor, Document *document, QWidget *parent = nullptr);
    ~CanvasView() override;

    Document *document() const { return m_doc; }

    qreal zoom() const { return m_zoom; }
    qreal rotation() const { return m_rotation; }
    QTransform docToView() const;
    QTransform viewToDoc() const;
    QPointF mapToDoc(const QPointF &view) const;
    QPointF mapToView(const QPointF &doc) const;

    void setZoom(qreal zoom, const QPointF &anchor);
    void setZoom(qreal zoom);
    void zoomIn();
    void zoomOut();
    void fitToWindow();
    void actualPixels();
    void setRotation(qreal degrees);
    void rotateBy(qreal degrees);
    void centerOn(const QPointF &docPos);
    QRectF visibleDocRect() const;
    bool isFitted() const { return m_fitted; }

    bool showGrid() const { return m_grid; }
    bool showPixelGrid() const { return m_pixelGrid; }
    bool showGuides() const { return m_guides; }
    bool snapping() const { return m_snap; }
    int gridSpacing() const { return m_gridSpacing; }
    void setShowGrid(bool on);
    void setShowPixelGrid(bool on);
    void setShowGuides(bool on);
    void setSnapping(bool on);
    void setGridSpacing(int px);
    QPointF snap(const QPointF &docPos) const;

    const QImage &merged();
    void setMaskOverlay(bool on);
    bool maskOverlay() const { return m_maskOverlay; }

    void updateOverlay();
    void beginGuideDrag(Qt::Orientation orientation, const QPoint &globalPos);

    QImage renderThumbnail(const QSize &bound);

Q_SIGNALS:
    void viewChanged();
    void cursorMoved(const QPointF &docPos, bool inside);
    void zoomChanged(qreal zoom);

protected:
    void paintEvent(QPaintEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void wheelEvent(QWheelEvent *event) override;
    void tabletEvent(QTabletEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void keyReleaseEvent(QKeyEvent *event) override;
    void leaveEvent(QEvent *event) override;
    void enterEvent(QEnterEvent *event) override;
    void showEvent(QShowEvent *event) override;
    void hideEvent(QHideEvent *event) override;
    bool event(QEvent *event) override;
    void focusOutEvent(QFocusEvent *event) override;

private:
    void onPixels(const QRect &rect);
    void onSize();
    void onSelection();
    void syncAnts();
    void clampPan();
    void emitView();
    ToolEvent makeEvent(const QPointF &viewPos, Qt::KeyboardModifiers mods, Qt::MouseButtons buttons, Qt::MouseButton button) const;
    Tool *activeTool() const;
    void updateCursor();
    void paintChecker(QPainter &p, const QPolygonF &area);
    void paintImage(QPainter &p, const QRect &exposed);
    void paintGrids(QPainter &p);
    void paintGuides(QPainter &p);
    void paintSelection(QPainter &p);
    void paintBrushCursor(QPainter &p);
    int guideAt(const QPointF &viewPos, Qt::Orientation &orientation) const;
    bool handleTouch(QTouchEvent *event);
    void handleNativeGesture(QNativeGestureEvent *event);

    Editor *m_editor;
    QPointer<Document> m_doc;
    RenderCache m_cache;
    qreal m_zoom = 1.0;
    qreal m_rotation = 0.0;
    QPointF m_center;
    bool m_fitted = true;
    bool m_grid = false;
    bool m_pixelGrid = true;
    bool m_guides = true;
    bool m_snap = true;
    int m_gridSpacing = 50;
    bool m_maskOverlay = false;

    bool m_space = false;
    bool m_panning = false;
    QPointF m_panStart;
    QPointF m_panCenter;
    bool m_toolActive = false;
    bool m_tabletActive = false;
    QPointF m_hover;
    bool m_inside = false;

    int m_dragGuide = -1;
    Qt::Orientation m_dragGuideOrientation = Qt::Horizontal;
    bool m_newGuide = false;

    QPainterPath m_selectionPath;
    QTimer m_ants;
    int m_antsPhase = 0;

    bool m_touching = false;
    qreal m_touchStartDistance = 0.0;
    qreal m_touchStartAngle = 0.0;
    qreal m_touchStartZoom = 1.0;
    qreal m_touchStartRotation = 0.0;
    QPointF m_touchStartMid;
    QPointF m_touchStartCenter;
    QPointF m_touchStartDocMid;
    int m_touchPoints = 0;
};

}
