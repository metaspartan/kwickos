#include "canvasview.h"

#include "core/document.h"
#include "core/selectionops.h"
#include "editor.h"
#include "theme.h"
#include "tool.h"

#include <QDateTime>
#include <QGuiApplication>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QNativeGestureEvent>
#include <QPainter>
#include <QPointingDevice>
#include <QTabletEvent>
#include <QTouchEvent>
#include <QWheelEvent>
#include <QtConcurrent/QtConcurrentMap>
#include <cmath>
#include <cstring>

namespace kp {

namespace {

const qreal kZoomSteps[] = {0.02, 0.03, 0.04, 0.05, 0.0625, 0.0833, 0.1, 0.125, 0.1667, 0.25, 0.3333, 0.5, 0.6667, 1.0,
                            1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0, 64.0};

constexpr qreal kMinZoom = 0.01;
constexpr qreal kMaxZoom = 128.0;

QBrush checkerBrush(bool dark)
{
    static QPixmap light;
    static QPixmap darkPm;
    QPixmap &pm = dark ? darkPm : light;
    if (pm.isNull()) {
        pm = QPixmap(16, 16);
        const QColor a = dark ? QColor(0x3a, 0x3a, 0x3c) : QColor(0xff, 0xff, 0xff);
        const QColor b = dark ? QColor(0x2c, 0x2c, 0x2e) : QColor(0xe4, 0xe4, 0xe7);
        pm.fill(a);
        QPainter p(&pm);
        p.fillRect(0, 0, 8, 8, b);
        p.fillRect(8, 8, 8, 8, b);
    }
    return QBrush(pm);
}

inline quint32 avg4(quint32 a, quint32 b, quint32 c, quint32 d)
{
    const quint32 rb = ((a & 0x00ff00ffu) + (b & 0x00ff00ffu) + (c & 0x00ff00ffu) + (d & 0x00ff00ffu) + 0x00020002u) >> 2;
    const quint32 ag = (((a >> 8) & 0x00ff00ffu) + ((b >> 8) & 0x00ff00ffu) + ((c >> 8) & 0x00ff00ffu) + ((d >> 8) & 0x00ff00ffu) + 0x00020002u) >> 2;
    return (rb & 0x00ff00ffu) | ((ag & 0x00ff00ffu) << 8);
}

}

void RenderCache::reset(const QSize &size)
{
    m_levels.clear();
    QSize s = size;
    QImage base(s, QImage::Format_ARGB32_Premultiplied);
    base.fill(0);
    m_levels.push_back(base);
    while (s.width() > 256 || s.height() > 256) {
        s = QSize((s.width() + 1) / 2, (s.height() + 1) / 2);
        QImage lvl(s, QImage::Format_ARGB32_Premultiplied);
        lvl.fill(0);
        m_levels.push_back(lvl);
    }
    m_dirty = QRegion(QRect(QPoint(0, 0), size));
}

void RenderCache::invalidate(const QRect &rect)
{
    if (m_levels.empty()) {
        return;
    }
    const QRect r = rect.intersected(m_levels.front().rect());
    if (!r.isEmpty()) {
        m_dirty += r;
    }
}

bool RenderCache::flush(const Document &doc)
{
    if (m_dirty.isEmpty() || m_levels.empty()) {
        return false;
    }
    QRegion region = m_dirty;
    m_dirty = QRegion();
    QList<QRect> rects(region.begin(), region.end());
    if (rects.size() > 24) {
        rects = {region.boundingRect()};
    }
    QImage &base = m_levels.front();
    for (const QRect &r : rects) {
        QImage tmp;
        doc.composite(r, tmp);
        const int bpl = r.width() * 4;
        for (int y = 0; y < r.height(); ++y) {
            std::memcpy(base.scanLine(r.y() + y) + r.x() * 4, tmp.constScanLine(y), static_cast<size_t>(bpl));
        }
        QRect lr = r;
        for (int i = 1; i < levels(); ++i) {
            lr = QRect(QPoint(lr.left() / 2, lr.top() / 2), QPoint(lr.right() / 2, lr.bottom() / 2));
            downsample(i, lr);
        }
    }
    return true;
}

void RenderCache::downsample(int level, const QRect &rect)
{
    const QImage &src = m_levels[static_cast<size_t>(level - 1)];
    QImage &dst = m_levels[static_cast<size_t>(level)];
    const QRect r = rect.intersected(dst.rect());
    if (r.isEmpty()) {
        return;
    }
    const int sw = src.width();
    const int sh = src.height();
    auto rowFn = [&](int y) {
        const int y0 = std::min(2 * y, sh - 1);
        const int y1 = std::min(2 * y + 1, sh - 1);
        const quint32 *a = reinterpret_cast<const quint32 *>(src.constScanLine(y0));
        const quint32 *b = reinterpret_cast<const quint32 *>(src.constScanLine(y1));
        quint32 *d = reinterpret_cast<quint32 *>(dst.scanLine(y));
        for (int x = r.left(); x <= r.right(); ++x) {
            const int x0 = std::min(2 * x, sw - 1);
            const int x1 = std::min(2 * x + 1, sw - 1);
            d[x] = avg4(a[x0], a[x1], b[x0], b[x1]);
        }
    };
    if (qint64(r.width()) * r.height() > 200000) {
        QList<int> rows;
        rows.reserve(r.height());
        for (int y = r.top(); y <= r.bottom(); ++y) {
            rows.append(y);
        }
        QtConcurrent::blockingMap(rows, rowFn);
    } else {
        for (int y = r.top(); y <= r.bottom(); ++y) {
            rowFn(y);
        }
    }
}

CanvasView::CanvasView(Editor *editor, Document *document, QWidget *parent)
    : QWidget(parent)
    , m_editor(editor)
    , m_doc(document)
{
    setAttribute(Qt::WA_OpaquePaintEvent);
    setAttribute(Qt::WA_AcceptTouchEvents);
    setAttribute(Qt::WA_TabletTracking);
    setMouseTracking(true);
    setFocusPolicy(Qt::StrongFocus);
    setMinimumSize(200, 160);
    m_cache.reset(document->size());
    m_center = QPointF(document->size().width() / 2.0, document->size().height() / 2.0);
    connect(document, &Document::pixelsChanged, this, &CanvasView::onPixels);
    connect(document, &Document::sizeChanged, this, &CanvasView::onSize);
    connect(document, &Document::selectionChanged, this, &CanvasView::onSelection);
    connect(document, &Document::guidesChanged, this, qOverload<>(&CanvasView::update));
    m_ants.setInterval(Theme::instance()->efficient() ? 280 : 140);
    connect(&m_ants, &QTimer::timeout, this, [this] {
        m_antsPhase = (m_antsPhase + 1) % 8;
        if (!m_selectionPath.isEmpty() && isVisible()) {
            update(docToView().mapRect(m_selectionPath.boundingRect()).toAlignedRect().adjusted(-2, -2, 2, 2));
        }
    });
    if (qGuiApp) {
        connect(qGuiApp, &QGuiApplication::applicationStateChanged, this, [this](Qt::ApplicationState) { syncAnts(); });
    }
    onSelection();
}

CanvasView::~CanvasView() = default;

QTransform CanvasView::docToView() const
{
    QTransform t;
    qreal tx = width() / 2.0;
    qreal ty = height() / 2.0;
    if (qFuzzyIsNull(m_rotation)) {
        tx = std::round(tx - m_center.x() * m_zoom);
        ty = std::round(ty - m_center.y() * m_zoom);
        t.translate(tx, ty);
        t.scale(m_zoom, m_zoom);
        return t;
    }
    t.translate(tx, ty);
    t.rotate(m_rotation);
    t.scale(m_zoom, m_zoom);
    t.translate(-m_center.x(), -m_center.y());
    return t;
}

QTransform CanvasView::viewToDoc() const
{
    return docToView().inverted();
}

QPointF CanvasView::mapToDoc(const QPointF &view) const
{
    return viewToDoc().map(view);
}

QPointF CanvasView::mapToView(const QPointF &doc) const
{
    return docToView().map(doc);
}

void CanvasView::setZoom(qreal zoom, const QPointF &anchor)
{
    zoom = std::clamp(zoom, kMinZoom, kMaxZoom);
    if (qFuzzyCompare(zoom, m_zoom)) {
        return;
    }
    const QPointF docAnchor = mapToDoc(anchor);
    m_zoom = zoom;
    const QPointF after = mapToDoc(anchor);
    m_center += docAnchor - after;
    m_fitted = false;
    clampPan();
    emitView();
}

void CanvasView::setZoom(qreal zoom)
{
    setZoom(zoom, QPointF(width() / 2.0, height() / 2.0));
}

void CanvasView::zoomIn()
{
    for (qreal z : kZoomSteps) {
        if (z > m_zoom * 1.001) {
            setZoom(z);
            return;
        }
    }
    setZoom(kMaxZoom);
}

void CanvasView::zoomOut()
{
    for (int i = int(std::size(kZoomSteps)) - 1; i >= 0; --i) {
        if (kZoomSteps[i] < m_zoom * 0.999) {
            setZoom(kZoomSteps[i]);
            return;
        }
    }
    setZoom(kMinZoom);
}

void CanvasView::fitToWindow()
{
    if (!m_doc) {
        return;
    }
    const QSizeF s = m_doc->size();
    QTransform r;
    r.rotate(m_rotation);
    const QRectF rb = r.mapRect(QRectF(QPointF(0, 0), s));
    const qreal margin = Theme::instance()->touch() ? 28.0 : 36.0;
    const qreal z = std::min((width() - 2 * margin) / rb.width(), (height() - 2 * margin) / rb.height());
    m_zoom = std::clamp(z, kMinZoom, kMaxZoom);
    m_center = QPointF(s.width() / 2.0, s.height() / 2.0);
    m_fitted = true;
    emitView();
}

void CanvasView::actualPixels()
{
    m_zoom = 1.0;
    m_fitted = false;
    clampPan();
    emitView();
}

void CanvasView::setRotation(qreal degrees)
{
    degrees = std::fmod(degrees, 360.0);
    if (degrees > 180.0) {
        degrees -= 360.0;
    }
    if (degrees <= -180.0) {
        degrees += 360.0;
    }
    m_rotation = degrees;
    if (m_fitted) {
        fitToWindow();
        return;
    }
    emitView();
}

void CanvasView::rotateBy(qreal degrees)
{
    setRotation(m_rotation + degrees);
}

void CanvasView::centerOn(const QPointF &docPos)
{
    m_center = docPos;
    m_fitted = false;
    clampPan();
    emitView();
}

QRectF CanvasView::visibleDocRect() const
{
    return viewToDoc().mapRect(QRectF(rect()));
}

void CanvasView::setShowGrid(bool on)
{
    m_grid = on;
    update();
}

void CanvasView::setShowPixelGrid(bool on)
{
    m_pixelGrid = on;
    update();
}

void CanvasView::setShowGuides(bool on)
{
    m_guides = on;
    update();
}

void CanvasView::setSnapping(bool on)
{
    m_snap = on;
}

void CanvasView::setGridSpacing(int px)
{
    m_gridSpacing = std::max(2, px);
    update();
}

QPointF CanvasView::snap(const QPointF &docPos) const
{
    if (!m_snap || !m_doc) {
        return docPos;
    }
    const qreal tol = 7.0 / m_zoom;
    QPointF out = docPos;
    qreal bestX = tol;
    qreal bestY = tol;
    auto tryX = [&](qreal x) {
        const qreal d = std::fabs(docPos.x() - x);
        if (d < bestX) {
            bestX = d;
            out.setX(x);
        }
    };
    auto tryY = [&](qreal y) {
        const qreal d = std::fabs(docPos.y() - y);
        if (d < bestY) {
            bestY = d;
            out.setY(y);
        }
    };
    tryX(0);
    tryX(m_doc->size().width());
    tryX(m_doc->size().width() / 2.0);
    tryY(0);
    tryY(m_doc->size().height());
    tryY(m_doc->size().height() / 2.0);
    if (m_guides) {
        for (int x : m_doc->verticalGuides()) {
            tryX(x);
        }
        for (int y : m_doc->horizontalGuides()) {
            tryY(y);
        }
    }
    if (m_grid) {
        tryX(std::round(docPos.x() / m_gridSpacing) * m_gridSpacing);
        tryY(std::round(docPos.y() / m_gridSpacing) * m_gridSpacing);
    }
    return out;
}

const QImage &CanvasView::merged()
{
    if (m_doc) {
        m_cache.flush(*m_doc);
    }
    return m_cache.full();
}

void CanvasView::setMaskOverlay(bool on)
{
    m_maskOverlay = on;
    update();
}

void CanvasView::updateOverlay()
{
    update();
}

QImage CanvasView::renderThumbnail(const QSize &bound)
{
    if (!m_doc) {
        return QImage();
    }
    m_cache.flush(*m_doc);
    int level = 0;
    while (level + 1 < m_cache.levels() && m_cache.level(level + 1).width() >= bound.width() && m_cache.level(level + 1).height() >= bound.height()) {
        ++level;
    }
    return m_cache.level(level).scaled(bound, Qt::KeepAspectRatio, Qt::SmoothTransformation);
}

void CanvasView::onPixels(const QRect &rect)
{
    m_cache.invalidate(rect);
    const QRect view = docToView().mapRect(QRectF(rect)).toAlignedRect().adjusted(-2, -2, 2, 2);
    update(view);
}

void CanvasView::onSize()
{
    m_cache.reset(m_doc->size());
    if (m_fitted) {
        fitToWindow();
    } else {
        clampPan();
        emitView();
    }
}

void CanvasView::onSelection()
{
    m_selectionPath = m_doc && m_doc->hasSelection() ? maskOutline(m_doc->selection()) : QPainterPath();
    syncAnts();
    update();
}

void CanvasView::syncAnts()
{
    const bool active = !qGuiApp || qGuiApp->applicationState() == Qt::ApplicationActive;
    const bool want = !m_selectionPath.isEmpty() && isVisible() && active && !Theme::instance()->reduceMotion();
    if (!want) {
        m_ants.stop();
        return;
    }
    const int ms = Theme::instance()->efficient() ? 280 : 140;
    if (m_ants.interval() != ms) {
        m_ants.setInterval(ms);
    }
    if (!m_ants.isActive()) {
        m_ants.start();
    }
}

void CanvasView::clampPan()
{
    if (!m_doc) {
        return;
    }
    const QSizeF s = m_doc->size();
    const qreal mx = width() / 2.0 / m_zoom;
    const qreal my = height() / 2.0 / m_zoom;
    m_center.setX(std::clamp(m_center.x(), -mx * 0.8, s.width() + mx * 0.8));
    m_center.setY(std::clamp(m_center.y(), -my * 0.8, s.height() + my * 0.8));
}

void CanvasView::emitView()
{
    update();
    Q_EMIT viewChanged();
    Q_EMIT zoomChanged(m_zoom);
}

Tool *CanvasView::activeTool() const
{
    return m_editor ? m_editor->tool() : nullptr;
}

ToolEvent CanvasView::makeEvent(const QPointF &viewPos, Qt::KeyboardModifiers mods, Qt::MouseButtons buttons, Qt::MouseButton button) const
{
    ToolEvent e;
    e.viewPos = viewPos;
    e.pos = mapToDoc(viewPos);
    e.modifiers = mods;
    e.buttons = buttons;
    e.button = button;
    e.time = QDateTime::currentMSecsSinceEpoch();
    return e;
}

void CanvasView::updateCursor()
{
    if (m_panning) {
        setCursor(Qt::ClosedHandCursor);
        return;
    }
    if (m_space) {
        setCursor(Qt::OpenHandCursor);
        return;
    }
    if (m_dragGuide >= 0 || m_newGuide) {
        setCursor(m_dragGuideOrientation == Qt::Horizontal ? Qt::SplitVCursor : Qt::SplitHCursor);
        return;
    }
    Tool *tool = activeTool();
    if (!tool) {
        setCursor(Qt::ArrowCursor);
        return;
    }
    if (tool->brushRadius() * m_zoom >= 3.0) {
        setCursor(Qt::BlankCursor);
        return;
    }
    setCursor(tool->cursor());
}

void CanvasView::paintChecker(QPainter &p, const QPolygonF &area)
{
    p.save();
    p.setPen(Qt::NoPen);
    p.setBrush(checkerBrush(Theme::instance()->dark()));
    p.setRenderHint(QPainter::Antialiasing, !qFuzzyIsNull(m_rotation));
    p.drawPolygon(area);
    p.restore();
}

void CanvasView::paintImage(QPainter &p, const QRect &exposed)
{
    int level = 0;
    while (level + 1 < m_cache.levels() && m_zoom * std::pow(2.0, level + 1) <= 1.0001) {
        ++level;
    }
    const QImage &img = m_cache.level(level);
    const qreal f = std::pow(2.0, level);
    QTransform lt = QTransform::fromScale(f, f) * docToView();
    const QRectF srcVisible = lt.inverted().mapRect(QRectF(exposed)).adjusted(-2, -2, 2, 2).intersected(QRectF(img.rect()));
    if (srcVisible.isEmpty()) {
        return;
    }
    const QRect src = srcVisible.toAlignedRect().intersected(img.rect());
    const qreal eff = m_zoom * f;
    const bool smooth = eff < 0.999 || (eff < 2.0 && std::fabs(eff - std::round(eff)) > 0.01) || !qFuzzyIsNull(std::fmod(m_rotation, 90.0));
    p.save();
    p.setTransform(lt);
    p.setRenderHint(QPainter::SmoothPixmapTransform, smooth);
    p.drawImage(QRectF(src), img, src);
    p.restore();
}

void CanvasView::paintGrids(QPainter &p)
{
    const QTransform t = docToView();
    const QRectF vis = visibleDocRect().intersected(QRectF(QPointF(0, 0), QSizeF(m_doc->size())));
    if (vis.isEmpty()) {
        return;
    }
    const bool dark = Theme::instance()->dark();
    if (m_pixelGrid && m_zoom >= 8.0) {
        p.save();
        p.setTransform(t);
        QPen pen(dark ? QColor(255, 255, 255, 36) : QColor(0, 0, 0, 30));
        pen.setCosmetic(true);
        pen.setWidthF(1.0);
        p.setPen(pen);
        const int x0 = int(std::floor(vis.left()));
        const int x1 = int(std::ceil(vis.right()));
        const int y0 = int(std::floor(vis.top()));
        const int y1 = int(std::ceil(vis.bottom()));
        QVector<QLineF> lines;
        for (int x = x0; x <= x1; ++x) {
            lines.append(QLineF(x, y0, x, y1));
        }
        for (int y = y0; y <= y1; ++y) {
            lines.append(QLineF(x0, y, x1, y));
        }
        p.drawLines(lines);
        p.restore();
    }
    if (m_grid) {
        p.save();
        p.setTransform(t);
        QPen pen(QColor(0, 140, 255, 90));
        pen.setCosmetic(true);
        p.setPen(pen);
        const int s = m_gridSpacing;
        QVector<QLineF> lines;
        const int x0 = int(std::floor(vis.left() / s)) * s;
        const int y0 = int(std::floor(vis.top() / s)) * s;
        for (int x = x0; x <= vis.right(); x += s) {
            lines.append(QLineF(x, vis.top(), x, vis.bottom()));
        }
        for (int y = y0; y <= vis.bottom(); y += s) {
            lines.append(QLineF(vis.left(), y, vis.right(), y));
        }
        p.drawLines(lines);
        p.restore();
    }
}

void CanvasView::paintGuides(QPainter &p)
{
    if (!m_guides || !m_doc) {
        return;
    }
    const QTransform t = docToView();
    QPen pen(QColor(0, 200, 230));
    pen.setCosmetic(true);
    p.save();
    p.setRenderHint(QPainter::Antialiasing, !qFuzzyIsNull(m_rotation));
    p.setPen(pen);
    const qreal w = m_doc->size().width();
    const qreal h = m_doc->size().height();
    const QRectF vis = visibleDocRect();
    for (int y : m_doc->horizontalGuides()) {
        p.drawLine(t.map(QLineF(std::min(vis.left(), 0.0) - 1e4, y, std::max(vis.right(), w) + 1e4, y)));
    }
    for (int x : m_doc->verticalGuides()) {
        p.drawLine(t.map(QLineF(x, std::min(vis.top(), 0.0) - 1e4, x, std::max(vis.bottom(), h) + 1e4)));
    }
    p.restore();
}

void CanvasView::paintSelection(QPainter &p)
{
    if (m_selectionPath.isEmpty()) {
        return;
    }
    p.save();
    p.setTransform(docToView());
    QPen white(Qt::white);
    white.setCosmetic(true);
    p.setPen(white);
    p.setBrush(Qt::NoBrush);
    p.drawPath(m_selectionPath);
    QPen black(Qt::black);
    black.setCosmetic(true);
    black.setDashPattern({4.0, 4.0});
    black.setDashOffset(m_antsPhase);
    p.setPen(black);
    p.drawPath(m_selectionPath);
    p.restore();
}

void CanvasView::paintBrushCursor(QPainter &p)
{
    Tool *tool = activeTool();
    if (!tool || !m_inside || m_panning || m_space) {
        return;
    }
    const qreal r = tool->brushRadius() * m_zoom;
    if (r < 3.0) {
        return;
    }
    p.save();
    p.setRenderHint(QPainter::Antialiasing);
    p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor(0, 0, 0, 160), 1.0));
    p.drawEllipse(m_hover, r + 0.5, r + 0.5);
    p.setPen(QPen(QColor(255, 255, 255, 220), 1.0));
    p.drawEllipse(m_hover, r - 0.5, r - 0.5);
    p.setPen(QPen(QColor(255, 255, 255, 200), 1.0));
    p.drawLine(m_hover + QPointF(-3, 0), m_hover + QPointF(3, 0));
    p.drawLine(m_hover + QPointF(0, -3), m_hover + QPointF(0, 3));
    p.restore();
}

void CanvasView::paintEvent(QPaintEvent *event)
{
    QPainter p(this);
    Theme *theme = Theme::instance();
    p.fillRect(event->rect(), theme->canvasBackground());
    if (!m_doc) {
        return;
    }
    m_cache.flush(*m_doc);
    const QTransform t = docToView();
    const QRectF docRect(QPointF(0, 0), QSizeF(m_doc->size()));
    const QPolygonF area = t.map(docRect);
    if (!area.boundingRect().intersects(QRectF(event->rect()))) {
        paintGuides(p);
        if (Tool *tool = activeTool()) {
            tool->paintOverlay(p, t);
        }
        return;
    }
    p.save();
    if (theme->efficient()) {
        p.setPen(QPen(QColor(0, 0, 0, theme->dark() ? 80 : 36), 1.0));
        p.setBrush(Qt::NoBrush);
        p.drawPolygon(area);
    } else {
        p.setRenderHint(QPainter::Antialiasing);
        QColor shadow(0, 0, 0, theme->dark() ? 90 : 40);
        for (int i = 1; i <= 3; ++i) {
            shadow.setAlpha((theme->dark() ? 34 : 14) / i);
            p.setPen(QPen(shadow, i * 2.0));
            p.setBrush(Qt::NoBrush);
            p.drawPolygon(area.translated(0, i * 0.6));
        }
    }
    p.restore();
    paintChecker(p, area);
    p.save();
    QPainterPath clip;
    clip.addPolygon(area);
    if (!qFuzzyIsNull(m_rotation)) {
        p.setClipPath(clip, Qt::IntersectClip);
    }
    paintImage(p, event->rect());
    p.restore();
    paintGrids(p);
    paintGuides(p);
    paintSelection(p);
    if (Tool *tool = activeTool()) {
        tool->paintOverlay(p, t);
    }
    paintBrushCursor(p);
}

void CanvasView::resizeEvent(QResizeEvent *event)
{
    QWidget::resizeEvent(event);
    if (m_fitted) {
        fitToWindow();
    } else {
        clampPan();
        emitView();
    }
}

int CanvasView::guideAt(const QPointF &viewPos, Qt::Orientation &orientation) const
{
    if (!m_doc || !m_guides) {
        return -1;
    }
    const QPointF d = mapToDoc(viewPos);
    const qreal tol = 4.0 / m_zoom;
    for (int i = 0; i < m_doc->horizontalGuides().size(); ++i) {
        if (std::fabs(d.y() - m_doc->horizontalGuides().at(i)) <= tol) {
            orientation = Qt::Horizontal;
            return i;
        }
    }
    for (int i = 0; i < m_doc->verticalGuides().size(); ++i) {
        if (std::fabs(d.x() - m_doc->verticalGuides().at(i)) <= tol) {
            orientation = Qt::Vertical;
            return i;
        }
    }
    return -1;
}

void CanvasView::beginGuideDrag(Qt::Orientation orientation, const QPoint &globalPos)
{
    if (!m_doc) {
        return;
    }
    const QPointF d = mapToDoc(mapFromGlobal(globalPos));
    QList<int> &list = orientation == Qt::Horizontal ? m_doc->horizontalGuides() : m_doc->verticalGuides();
    list.append(int(std::lround(orientation == Qt::Horizontal ? d.y() : d.x())));
    m_dragGuide = int(list.size()) - 1;
    m_dragGuideOrientation = orientation;
    m_newGuide = true;
    grabMouse();
    updateCursor();
    update();
}

void CanvasView::mousePressEvent(QMouseEvent *event)
{
    if (m_tabletActive) {
        event->accept();
        return;
    }
    setFocus(Qt::MouseFocusReason);
    if (event->button() == Qt::MiddleButton || (event->button() == Qt::LeftButton && m_space)) {
        m_panning = true;
        m_panStart = event->position();
        m_panCenter = m_center;
        updateCursor();
        return;
    }
    Tool *tool = activeTool();
    if (event->button() == Qt::LeftButton && tool && tool->id() == QLatin1String("move")) {
        Qt::Orientation o;
        const int g = guideAt(event->position(), o);
        if (g >= 0) {
            m_dragGuide = g;
            m_dragGuideOrientation = o;
            m_newGuide = false;
            updateCursor();
            return;
        }
    }
    if (!tool || m_touching) {
        return;
    }
    if (event->button() != Qt::LeftButton && event->button() != Qt::RightButton) {
        return;
    }
    ToolEvent e = makeEvent(event->position(), event->modifiers(), event->buttons(), event->button());
    if (event->pointingDevice() && event->pointingDevice()->type() == QInputDevice::DeviceType::TouchScreen) {
        e.touch = true;
    }
    m_toolActive = true;
    tool->press(e);
}

void CanvasView::mouseMoveEvent(QMouseEvent *event)
{
    if (m_tabletActive) {
        event->accept();
        return;
    }
    const QPointF old = m_hover;
    m_hover = event->position();
    m_inside = true;
    if (m_doc) {
        const QPointF d = mapToDoc(m_hover);
        Q_EMIT cursorMoved(d, QRectF(QPointF(0, 0), QSizeF(m_doc->size())).contains(d));
    }
    if (m_panning) {
        const QPointF delta = event->position() - m_panStart;
        QTransform r;
        r.rotate(-m_rotation);
        m_center = m_panCenter - r.map(delta) / m_zoom;
        m_fitted = false;
        clampPan();
        emitView();
        return;
    }
    if (m_dragGuide >= 0 && m_doc) {
        const QPointF d = mapToDoc(event->position());
        QList<int> &list = m_dragGuideOrientation == Qt::Horizontal ? m_doc->horizontalGuides() : m_doc->verticalGuides();
        if (m_dragGuide < list.size()) {
            list[m_dragGuide] = int(std::lround(m_dragGuideOrientation == Qt::Horizontal ? d.y() : d.x()));
        }
        update();
        return;
    }
    Tool *tool = activeTool();
    if (tool) {
        ToolEvent e = makeEvent(event->position(), event->modifiers(), event->buttons(), Qt::NoButton);
        if (m_toolActive) {
            tool->move(e);
        } else {
            tool->hover(e);
            Qt::Orientation o;
            if (tool->id() == QLatin1String("move") && guideAt(event->position(), o) >= 0) {
                setCursor(o == Qt::Horizontal ? Qt::SplitVCursor : Qt::SplitHCursor);
            } else {
                updateCursor();
            }
        }
        const qreal r = tool->brushRadius() * m_zoom;
        if (r >= 3.0) {
            const QRectF a(old - QPointF(r + 4, r + 4), QSizeF(2 * r + 8, 2 * r + 8));
            const QRectF b(m_hover - QPointF(r + 4, r + 4), QSizeF(2 * r + 8, 2 * r + 8));
            update(a.toAlignedRect());
            update(b.toAlignedRect());
        }
    }
}

void CanvasView::mouseReleaseEvent(QMouseEvent *event)
{
    if (m_tabletActive) {
        event->accept();
        return;
    }
    if (m_panning && (event->button() == Qt::MiddleButton || event->button() == Qt::LeftButton)) {
        m_panning = false;
        updateCursor();
        return;
    }
    if (m_dragGuide >= 0 && m_doc) {
        QList<int> &list = m_dragGuideOrientation == Qt::Horizontal ? m_doc->horizontalGuides() : m_doc->verticalGuides();
        if (!rect().contains(event->position().toPoint()) && m_dragGuide < list.size()) {
            list.removeAt(m_dragGuide);
        } else if (m_dragGuide < list.size()) {
            const int extent = m_dragGuideOrientation == Qt::Horizontal ? m_doc->size().height() : m_doc->size().width();
            if (list[m_dragGuide] < 0 || list[m_dragGuide] > extent) {
                list.removeAt(m_dragGuide);
            }
        }
        if (m_newGuide) {
            releaseMouse();
        }
        m_dragGuide = -1;
        m_newGuide = false;
        Q_EMIT m_doc->guidesChanged();
        updateCursor();
        update();
        return;
    }
    Tool *tool = activeTool();
    if (tool && m_toolActive && (event->button() == Qt::LeftButton || event->button() == Qt::RightButton)) {
        m_toolActive = false;
        tool->release(makeEvent(event->position(), event->modifiers(), event->buttons(), event->button()));
    }
}

void CanvasView::mouseDoubleClickEvent(QMouseEvent *event)
{
    Tool *tool = activeTool();
    if (tool && event->button() == Qt::LeftButton && !m_space) {
        tool->doubleClick(makeEvent(event->position(), event->modifiers(), event->buttons(), event->button()));
        return;
    }
    QWidget::mouseDoubleClickEvent(event);
}

void CanvasView::tabletEvent(QTabletEvent *event)
{
    Tool *tool = activeTool();
    const QPointF pos = event->position();
    m_hover = pos;
    m_inside = true;
    ToolEvent e = makeEvent(pos, event->modifiers(), event->buttons(), event->button());
    e.pressure = event->pressure();
    e.tiltX = event->xTilt();
    e.tiltY = event->yTilt();
    e.rotation = event->rotation();
    e.tablet = true;
    switch (event->type()) {
    case QEvent::TabletPress:
        if (m_space || event->button() == Qt::MiddleButton) {
            event->ignore();
            return;
        }
        m_tabletActive = true;
        setFocus(Qt::OtherFocusReason);
        if (tool) {
            m_toolActive = true;
            tool->press(e);
        }
        event->accept();
        break;
    case QEvent::TabletMove:
        if (!m_tabletActive) {
            if (tool && !m_toolActive) {
                tool->hover(e);
            }
            event->ignore();
            update();
            return;
        }
        if (tool && m_toolActive) {
            tool->move(e);
        }
        event->accept();
        break;
    case QEvent::TabletRelease:
        if (!m_tabletActive) {
            event->ignore();
            return;
        }
        if (tool && m_toolActive) {
            m_toolActive = false;
            tool->release(e);
        }
        m_tabletActive = false;
        event->accept();
        break;
    default:
        event->ignore();
        break;
    }
    if (m_doc) {
        const QPointF d = mapToDoc(pos);
        Q_EMIT cursorMoved(d, QRectF(QPointF(0, 0), QSizeF(m_doc->size())).contains(d));
    }
}

void CanvasView::wheelEvent(QWheelEvent *event)
{
    const QPoint pixel = event->pixelDelta();
    const QPoint angle = event->angleDelta();
    if (event->modifiers() & Qt::ControlModifier) {
        qreal steps = 0.0;
        if (!pixel.isNull()) {
            steps = pixel.y() / 120.0;
        } else {
            steps = angle.y() / 120.0;
        }
        const qreal factor = std::pow(1.25, steps);
        setZoom(m_zoom * factor, event->position());
        event->accept();
        return;
    }
    QPointF delta;
    if (!pixel.isNull()) {
        delta = QPointF(pixel);
    } else {
        delta = QPointF(angle) / 120.0 * 60.0;
    }
    if (event->modifiers() & Qt::ShiftModifier && qFuzzyIsNull(delta.x())) {
        delta = QPointF(delta.y(), 0);
    }
    QTransform r;
    r.rotate(-m_rotation);
    m_center -= r.map(delta) / m_zoom;
    m_fitted = false;
    clampPan();
    emitView();
    event->accept();
}

void CanvasView::keyPressEvent(QKeyEvent *event)
{
    Tool *tool = activeTool();
    if (event->key() == Qt::Key_Space && !event->isAutoRepeat() && (!tool || tool->usesSpaceForPan())) {
        m_space = true;
        updateCursor();
        event->accept();
        return;
    }
    if (event->key() == Qt::Key_Space && event->isAutoRepeat()) {
        event->accept();
        return;
    }
    if (tool && tool->key(event)) {
        event->accept();
        update();
        return;
    }
    QWidget::keyPressEvent(event);
}

void CanvasView::keyReleaseEvent(QKeyEvent *event)
{
    if (event->key() == Qt::Key_Space && !event->isAutoRepeat()) {
        m_space = false;
        m_panning = false;
        updateCursor();
        event->accept();
        return;
    }
    QWidget::keyReleaseEvent(event);
}

void CanvasView::leaveEvent(QEvent *event)
{
    m_inside = false;
    Q_EMIT cursorMoved(QPointF(), false);
    update();
    QWidget::leaveEvent(event);
}

void CanvasView::enterEvent(QEnterEvent *event)
{
    m_inside = true;
    updateCursor();
    QWidget::enterEvent(event);
}

void CanvasView::showEvent(QShowEvent *event)
{
    QWidget::showEvent(event);
    syncAnts();
}

void CanvasView::hideEvent(QHideEvent *event)
{
    m_ants.stop();
    QWidget::hideEvent(event);
}

void CanvasView::focusOutEvent(QFocusEvent *event)
{
    m_space = false;
    QWidget::focusOutEvent(event);
}

bool CanvasView::handleTouch(QTouchEvent *event)
{
    if (event->device() && event->device()->type() == QInputDevice::DeviceType::TouchPad) {
        return false;
    }
    const QList<QEventPoint> &points = event->points();
    Tool *tool = activeTool();
    int active = 0;
    for (const QEventPoint &pt : points) {
        if (pt.state() != QEventPoint::Released) {
            ++active;
        }
    }
    if (event->type() == QEvent::TouchCancel) {
        if (m_toolActive && tool) {
            tool->cancel();
        }
        m_toolActive = false;
        m_touching = false;
        m_touchPoints = 0;
        return true;
    }
    if (!m_touching && points.size() == 1) {
        const QEventPoint &pt = points.first();
        const QPointF pos = pt.position();
        m_hover = pos;
        ToolEvent e = makeEvent(pos, event->modifiers(), Qt::LeftButton, Qt::LeftButton);
        e.touch = true;
        e.pressure = pt.pressure() > 0.0 && pt.pressure() < 1.0 ? pt.pressure() : 1.0;
        if (m_doc) {
            const QPointF d = mapToDoc(pos);
            Q_EMIT cursorMoved(d, QRectF(QPointF(0, 0), QSizeF(m_doc->size())).contains(d));
        }
        if (pt.state() == QEventPoint::Pressed) {
            setFocus(Qt::OtherFocusReason);
            if (tool) {
                m_toolActive = true;
                tool->press(e);
            }
        } else if (pt.state() == QEventPoint::Released) {
            if (tool && m_toolActive) {
                e.buttons = Qt::NoButton;
                tool->release(e);
            }
            m_toolActive = false;
        } else if (tool && m_toolActive) {
            tool->move(e);
        }
        return true;
    }
    if (event->type() == QEvent::TouchEnd || active < 2) {
        if (event->type() == QEvent::TouchEnd) {
            m_touching = false;
            m_touchPoints = 0;
        } else {
            m_touchPoints = active;
        }
        return true;
    }
    QPointF a;
    QPointF b;
    int found = 0;
    for (const QEventPoint &pt : points) {
        if (pt.state() == QEventPoint::Released) {
            continue;
        }
        if (found == 0) {
            a = pt.position();
        } else if (found == 1) {
            b = pt.position();
            break;
        }
        ++found;
    }
    const QPointF mid = (a + b) / 2.0;
    const qreal dist = std::max<qreal>(1.0, QLineF(a, b).length());
    const qreal ang = QLineF(a, b).angle();
    if (!m_touching || m_touchPoints != active) {
        if (m_toolActive) {
            if (Tool *tool = activeTool()) {
                tool->cancel();
            }
            m_toolActive = false;
        }
        m_touching = true;
        m_touchPoints = active;
        m_touchStartDistance = dist;
        m_touchStartAngle = ang;
        m_touchStartZoom = m_zoom;
        m_touchStartRotation = m_rotation;
        m_touchStartMid = mid;
        m_touchStartDocMid = mapToDoc(mid);
        return true;
    }
    m_zoom = std::clamp(m_touchStartZoom * dist / m_touchStartDistance, kMinZoom, kMaxZoom);
    qreal rot = m_touchStartRotation - (ang - m_touchStartAngle);
    const qreal snapped = std::round(rot / 90.0) * 90.0;
    if (std::fabs(rot - snapped) < 6.0) {
        rot = snapped;
    }
    m_rotation = rot;
    m_fitted = false;
    const QPointF now = mapToDoc(mid);
    m_center += m_touchStartDocMid - now;
    clampPan();
    emitView();
    return true;
}

void CanvasView::handleNativeGesture(QNativeGestureEvent *event)
{
    switch (event->gestureType()) {
    case Qt::ZoomNativeGesture:
        setZoom(m_zoom * (1.0 + event->value()), event->position());
        break;
    case Qt::RotateNativeGesture: {
        const QPointF anchor = event->position();
        const QPointF d = mapToDoc(anchor);
        m_rotation += event->value();
        m_fitted = false;
        m_center += d - mapToDoc(anchor);
        emitView();
        break;
    }
    case Qt::SmartZoomNativeGesture:
        if (m_fitted) {
            setZoom(1.0, event->position());
        } else {
            fitToWindow();
        }
        break;
    case Qt::PanNativeGesture: {
        QTransform r;
        r.rotate(-m_rotation);
        m_center -= r.map(event->delta()) / m_zoom;
        m_fitted = false;
        clampPan();
        emitView();
        break;
    }
    default:
        break;
    }
}

bool CanvasView::event(QEvent *event)
{
    switch (event->type()) {
    case QEvent::TouchBegin:
    case QEvent::TouchUpdate:
    case QEvent::TouchEnd:
    case QEvent::TouchCancel:
        if (handleTouch(static_cast<QTouchEvent *>(event))) {
            event->accept();
            return true;
        }
        return QWidget::event(event);
    case QEvent::NativeGesture:
        handleNativeGesture(static_cast<QNativeGestureEvent *>(event));
        return true;
    case QEvent::ShortcutOverride: {
        auto *ke = static_cast<QKeyEvent *>(event);
        Tool *tool = activeTool();
        if (ke->key() == Qt::Key_Space || (tool && tool->hasPendingEdit() && (ke->key() == Qt::Key_Return || ke->key() == Qt::Key_Enter || ke->key() == Qt::Key_Escape))) {
            event->accept();
            return true;
        }
        break;
    }
    default:
        break;
    }
    return QWidget::event(event);
}

}
