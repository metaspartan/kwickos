#include "canvasview.h"
#include "core/document.h"
#include "editor.h"
#include "tools.h"

#include <cstring>

namespace kp {

namespace {

QImage maskToArgb(const QImage &mask)
{
    QImage out(mask.size(), QImage::Format_ARGB32_Premultiplied);
    for (int y = 0; y < mask.height(); ++y) {
        const uchar *s = mask.constScanLine(y);
        quint32 *d = reinterpret_cast<quint32 *>(out.scanLine(y));
        for (int x = 0; x < mask.width(); ++x) {
            const quint32 v = s[x];
            d[x] = 0xff000000u | (v << 16) | (v << 8) | v;
        }
    }
    return out;
}

}

bool PixelEdit::begin(Editor *editor, const QString &text, const QString &icon, bool allowMask)
{
    cancel();
    if (!editor->ensureEditablePixels(allowMask)) {
        return false;
    }
    m_doc = editor->document();
    m_layer = m_doc->active();
    m_mask = allowMask && m_layer->editingMask && m_layer->hasMask();
    m_text = text;
    m_icon = icon;
    m_dirty = QRect();
    if (m_mask) {
        m_base = maskToArgb(m_layer->mask);
    } else {
        m_base = m_layer->image;
        m_layer->image.detach();
    }
    return true;
}

QImage &PixelEdit::target()
{
    static QImage empty;
    if (!m_layer) {
        return empty;
    }
    if (m_mask) {
        if (m_work.isNull()) {
            m_work = m_base.copy();
        }
        return m_work;
    }
    return m_layer->image;
}

void PixelEdit::finishRect(const QRect &rect)
{
    if (!m_layer) {
        return;
    }
    QImage &img = target();
    const QRect r = rect.intersected(img.rect());
    if (r.isEmpty()) {
        return;
    }
    const QImage &sel = m_doc->selection();
    const bool hasSel = !sel.isNull();
    const bool lockAlpha = !m_mask && m_layer->alphaLocked;
    if (!hasSel && !lockAlpha && !m_mask) {
        return;
    }
    for (int y = r.top(); y <= r.bottom(); ++y) {
        quint32 *d = reinterpret_cast<quint32 *>(img.scanLine(y));
        const quint32 *b = reinterpret_cast<const quint32 *>(m_base.constScanLine(y));
        const uchar *s = hasSel ? sel.constScanLine(y) : nullptr;
        for (int x = r.left(); x <= r.right(); ++x) {
            quint32 v = d[x];
            if (m_mask) {
                const quint32 g = (((v >> 16) & 0xff) * 77 + ((v >> 8) & 0xff) * 151 + (v & 0xff) * 28 + 128) >> 8;
                const quint32 a = v >> 24;
                const quint32 bg = b[x] & 0xff;
                const quint32 gv = (g + bg * (255 - a) / 255);
                v = 0xff000000u | (std::min(gv, 255u) * 0x010101u);
            } else if (lockAlpha) {
                const quint32 ba = b[x] >> 24;
                const quint32 va = v >> 24;
                if (ba == 0) {
                    v = 0;
                } else if (va == 0) {
                    v = b[x];
                } else {
                    const quint32 r8 = std::min(255u, ((v >> 16) & 0xff) * 255 / va);
                    const quint32 g8 = std::min(255u, ((v >> 8) & 0xff) * 255 / va);
                    const quint32 b8 = std::min(255u, (v & 0xff) * 255 / va);
                    v = (ba << 24) | ((r8 * ba / 255) << 16) | ((g8 * ba / 255) << 8) | (b8 * ba / 255);
                }
            }
            if (s) {
                const quint32 k = s[x];
                if (k == 0) {
                    v = b[x];
                } else if (k < 255) {
                    const quint32 o = b[x];
                    quint32 out = 0;
                    for (int sh = 0; sh < 32; sh += 8) {
                        const int cb = int((o >> sh) & 0xff);
                        const int cv = int((v >> sh) & 0xff);
                        out |= quint32(std::clamp(cb + ((cv - cb) * int(k) + 127) / 255, 0, 255)) << sh;
                    }
                    v = out;
                }
            }
            d[x] = v;
        }
    }
}

void PixelEdit::restoreRect(const QRect &rect)
{
    if (!m_layer) {
        return;
    }
    QImage &img = target();
    const QRect r = rect.intersected(img.rect());
    for (int y = r.top(); y <= r.bottom(); ++y) {
        std::memcpy(img.scanLine(y) + r.left() * 4, m_base.constScanLine(y) + r.left() * 4, static_cast<size_t>(r.width()) * 4);
    }
}

void PixelEdit::touch(const QRect &rect)
{
    if (!m_layer) {
        return;
    }
    const QRect r = rect.intersected(m_doc->bounds());
    if (r.isEmpty()) {
        return;
    }
    m_dirty |= r;
    if (m_mask) {
        QImage &w = target();
        for (int y = r.top(); y <= r.bottom(); ++y) {
            const quint32 *s = reinterpret_cast<const quint32 *>(w.constScanLine(y));
            uchar *d = m_layer->mask.scanLine(y);
            for (int x = r.left(); x <= r.right(); ++x) {
                d[x] = uchar(s[x] & 0xff);
            }
        }
    }
    m_doc->notifyPixels(r);
}

void PixelEdit::commit()
{
    if (!m_layer) {
        return;
    }
    if (!m_dirty.isEmpty()) {
        QImage before;
        if (m_mask) {
            before = QImage(m_dirty.size(), QImage::Format_Grayscale8);
            for (int y = 0; y < m_dirty.height(); ++y) {
                const quint32 *s = reinterpret_cast<const quint32 *>(m_base.constScanLine(m_dirty.top() + y)) + m_dirty.left();
                uchar *d = before.scanLine(y);
                for (int x = 0; x < m_dirty.width(); ++x) {
                    d[x] = uchar(s[x] & 0xff);
                }
            }
        } else {
            before = m_base.copy(m_dirty);
        }
        m_doc->commitPatch(m_layer, m_mask, m_dirty, before, m_text, m_icon);
    }
    m_layer.reset();
    m_base = QImage();
    m_work = QImage();
    m_dirty = QRect();
    m_doc = nullptr;
}

void PixelEdit::cancel()
{
    if (!m_layer) {
        return;
    }
    if (!m_dirty.isEmpty()) {
        restoreRect(m_dirty);
        touch(m_dirty);
    }
    m_layer.reset();
    m_base = QImage();
    m_work = QImage();
    m_dirty = QRect();
    m_doc = nullptr;
}

QColor PixelEdit::paintColor(const QColor &color) const
{
    if (!m_mask) {
        return color;
    }
    const int g = qGray(color.rgb());
    return QColor(g, g, g, color.alpha());
}

QColor sampleColor(Editor *editor, const QPointF &docPos, bool merged, int radius)
{
    Document *doc = editor->document();
    CanvasView *canvas = editor->canvas();
    if (!doc || !canvas) {
        return QColor();
    }
    QImage src;
    if (merged) {
        src = canvas->merged();
    } else if (doc->active() && doc->active()->isPixel()) {
        src = doc->active()->image;
    } else {
        src = canvas->merged();
    }
    const QPoint p(int(std::floor(docPos.x())), int(std::floor(docPos.y())));
    if (!src.rect().contains(p)) {
        return QColor();
    }
    double r = 0;
    double g = 0;
    double b = 0;
    double a = 0;
    int n = 0;
    for (int y = p.y() - radius; y <= p.y() + radius; ++y) {
        if (y < 0 || y >= src.height()) {
            continue;
        }
        const quint32 *row = reinterpret_cast<const quint32 *>(src.constScanLine(y));
        for (int x = p.x() - radius; x <= p.x() + radius; ++x) {
            if (x < 0 || x >= src.width()) {
                continue;
            }
            const quint32 v = row[x];
            a += v >> 24;
            r += (v >> 16) & 0xff;
            g += (v >> 8) & 0xff;
            b += v & 0xff;
            ++n;
        }
    }
    if (n == 0 || a <= 0) {
        return QColor(0, 0, 0, 0);
    }
    return QColor(int(std::lround(std::min(255.0, r * 255.0 / a))), int(std::lround(std::min(255.0, g * 255.0 / a))), int(std::lround(std::min(255.0, b * 255.0 / a))),
                  int(std::lround(a / n)));
}

}
