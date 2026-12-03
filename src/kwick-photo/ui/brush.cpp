#include "brush.h"

#include <QNativeGestureEvent>
#include <QTouchEvent>

#include "canvasview.h"
#include "core/document.h"
#include "editor.h"
#include "theme.h"
#include "widgets.h"

#include <QCheckBox>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QSettings>
#include <cmath>

namespace kp {

void BrushSettings::load(const QString &id)
{
    QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
    settings.beginGroup(QStringLiteral("tools/") + id);
    size = std::clamp(settings.value(QStringLiteral("size"), size).toInt(), 1, 2500);
    hardness = std::clamp(settings.value(QStringLiteral("hardness"), hardness).toInt(), 0, 100);
    opacity = std::clamp(settings.value(QStringLiteral("opacity"), opacity).toInt(), 1, 100);
    flow = std::clamp(settings.value(QStringLiteral("flow"), flow).toInt(), 1, 100);
    smoothing = std::clamp(settings.value(QStringLiteral("smoothing"), smoothing).toInt(), 0, 100);
    strength = std::clamp(settings.value(QStringLiteral("strength"), strength).toInt(), 1, 100);
    pressureSize = settings.value(QStringLiteral("pressureSize"), pressureSize).toBool();
    pressureOpacity = settings.value(QStringLiteral("pressureOpacity"), pressureOpacity).toBool();
}

void BrushSettings::save(const QString &id) const
{
    QSettings settings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
    settings.beginGroup(QStringLiteral("tools/") + id);
    settings.setValue(QStringLiteral("size"), size);
    settings.setValue(QStringLiteral("hardness"), hardness);
    settings.setValue(QStringLiteral("opacity"), opacity);
    settings.setValue(QStringLiteral("flow"), flow);
    settings.setValue(QStringLiteral("smoothing"), smoothing);
    settings.setValue(QStringLiteral("strength"), strength);
    settings.setValue(QStringLiteral("pressureSize"), pressureSize);
    settings.setValue(QStringLiteral("pressureOpacity"), pressureOpacity);
}

StrokeTool::StrokeTool(Editor *editor, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group,
                       const BrushSettings &defaults, int options)
    : Tool(editor, id, name, icon, shortcut, group)
    , m_s(defaults)
    , m_options(options)
{
    m_s.load(id);
}

void StrokeTool::saveSettings() const
{
    m_s.save(id());
}

qreal StrokeTool::pressureOf(const ToolEvent &event) const
{
    if (!event.tablet) {
        return 1.0;
    }
    return std::clamp(event.pressure, 0.0, 1.0);
}

qreal StrokeTool::radiusFor(qreal pressure) const
{
    qreal r = m_s.size / 2.0;
    if ((m_options & OptPressure) && m_s.pressureSize) {
        r *= std::max(0.04, pressure);
    }
    return std::max<qreal>(r, 0.5);
}

qreal StrokeTool::flowFor(qreal pressure) const
{
    qreal f = (m_options & OptFlow) ? m_s.flow / 100.0 : 1.0;
    if ((m_options & OptPressure) && m_s.pressureOpacity) {
        f *= pressure;
    }
    return f;
}

qreal StrokeTool::brushRadius() const
{
    return m_s.size / 2.0;
}

bool StrokeTool::startStroke(const ToolEvent &event)
{
    Q_UNUSED(event);
    return m_edit.begin(editor(), name(), iconName());
}

void StrokeTool::flushDirty(const QRect &dirty)
{
    m_edit.finishRect(dirty);
    m_edit.touch(dirty);
}

void StrokeTool::finishStroke()
{
    m_edit.commit();
}

void StrokeTool::abortStroke()
{
    m_edit.cancel();
}

void StrokeTool::processTo(const QPointF &pos, qreal pressure)
{
    QRect dirty;
    const qreal step = std::max(0.5, spacingFactor() * 2.0 * radiusFor(pressure));
    for (const DabPoint &d : m_spacer.moveTo(pos, pressure, step)) {
        stampDab(d, dirty);
    }
    if (!dirty.isEmpty()) {
        flushDirty(dirty);
    }
}

void StrokeTool::press(const ToolEvent &event)
{
    if (m_stroking) {
        return;
    }
    if (altSamples() && (event.button == Qt::RightButton || (event.modifiers & Qt::AltModifier))) {
        const QColor c = sampleColor(editor(), event.pos, true, 0);
        if (c.isValid() && c.alpha() > 0) {
            QColor opaque = c;
            opaque.setAlpha(255);
            editor()->setForeground(opaque);
        }
        return;
    }
    if (event.button == Qt::RightButton) {
        return;
    }
    if (!startStroke(event)) {
        return;
    }
    m_stroking = true;
    const qreal p = pressureOf(event);
    QRect dirty;
    if ((event.modifiers & Qt::ShiftModifier) && m_hasLastEnd) {
        m_spacer.begin(m_lastEnd, p);
        stampDab(DabPoint{m_lastEnd, p}, dirty);
        if (!dirty.isEmpty()) {
            flushDirty(dirty);
        }
        processTo(event.pos, p);
    } else {
        m_spacer.begin(event.pos, p);
        stampDab(DabPoint{event.pos, p}, dirty);
        if (!dirty.isEmpty()) {
            flushDirty(dirty);
        }
    }
    m_smoothed = event.pos;
    m_raw = event.pos;
    m_rawPressure = p;
    m_hover = event.pos;
}

void StrokeTool::move(const ToolEvent &event)
{
    m_hover = event.pos;
    if (!m_stroking) {
        refresh();
        return;
    }
    const qreal p = pressureOf(event);
    m_raw = event.pos;
    m_rawPressure = p;
    const qreal follow = 1.0 - 0.9 * (m_s.smoothing / 100.0) * ((m_options & OptSmoothing) ? 1.0 : 0.0);
    m_smoothed += (event.pos - m_smoothed) * follow;
    processTo(m_smoothed, p);
}

void StrokeTool::release(const ToolEvent &event)
{
    Q_UNUSED(event);
    if (!m_stroking) {
        return;
    }
    if ((m_options & OptSmoothing) && m_s.smoothing > 0) {
        processTo(m_raw, m_rawPressure);
    }
    m_lastEnd = m_spacer.last();
    m_hasLastEnd = true;
    m_stroking = false;
    finishStroke();
}

void StrokeTool::hover(const ToolEvent &event)
{
    m_hover = event.pos;
}

void StrokeTool::commit()
{
    if (m_stroking) {
        m_stroking = false;
        m_lastEnd = m_spacer.last();
        m_hasLastEnd = true;
        finishStroke();
    }
}

void StrokeTool::cancel()
{
    if (m_stroking) {
        m_stroking = false;
        abortStroke();
    }
}

bool StrokeTool::key(QKeyEvent *event)
{
    const int k = event->key();
    const bool shift = event->modifiers() & Qt::ShiftModifier;
    const bool down = k == Qt::Key_BracketLeft || k == Qt::Key_BraceLeft;
    const bool up = k == Qt::Key_BracketRight || k == Qt::Key_BraceRight;
    if (!down && !up) {
        return false;
    }
    if ((shift || k == Qt::Key_BraceLeft || k == Qt::Key_BraceRight) && (m_options & OptHardness)) {
        m_s.hardness = std::clamp(m_s.hardness + (up ? 10 : -10), 0, 100);
        if (m_hardField) {
            m_hardField->setValue(m_s.hardness);
        }
    } else {
        int s = m_s.size;
        if (up) {
            s = std::max(s + 1, int(std::lround(s * 1.15)));
        } else {
            s = std::min(s - 1, int(std::lround(s / 1.15)));
        }
        m_s.size = std::clamp(s, 1, 2500);
        if (m_sizeField) {
            m_sizeField->setValue(m_s.size);
        }
        Q_EMIT cursorChanged();
    }
    saveSettings();
    refresh();
    return true;
}

void StrokeTool::addExtraOptions(QWidget *parent, QHBoxLayout *layout)
{
    Q_UNUSED(parent);
    Q_UNUSED(layout);
}

QWidget *StrokeTool::createOptions(QWidget *parent)
{
    auto *w = new QWidget(parent);
    QHBoxLayout *l = optionsLayout(w);
    auto field = [&](const QString &label, int minimum, int maximum, int value, const QString &suffix, int *target) {
        auto *f = new SliderField(label, minimum, maximum, value, suffix, w);
        connect(f, &SliderField::valueChanged, this, [this, target](int v) {
            *target = v;
            saveSettings();
            Q_EMIT cursorChanged();
            refresh();
        });
        l->addWidget(f);
        return f;
    };
    if (m_options & OptSize) {
        m_sizeField = field(tr("Size"), 1, 2500, m_s.size, tr(" px"), &m_s.size);
    }
    if (m_options & OptHardness) {
        m_hardField = field(tr("Hardness"), 0, 100, m_s.hardness, QStringLiteral("%"), &m_s.hardness);
    }
    if (m_options & OptStrength) {
        field(tr("Strength"), 1, 100, m_s.strength, QStringLiteral("%"), &m_s.strength);
    }
    if (m_options & OptOpacity) {
        field(tr("Opacity"), 1, 100, m_s.opacity, QStringLiteral("%"), &m_s.opacity);
    }
    if (m_options & OptFlow) {
        field(tr("Flow"), 1, 100, m_s.flow, QStringLiteral("%"), &m_s.flow);
    }
    if (m_options & OptSmoothing) {
        field(tr("Smoothing"), 0, 100, m_s.smoothing, QStringLiteral("%"), &m_s.smoothing);
    }
    if (m_options & OptPressure) {
        l->addWidget(separatorLine(w));
        l->addWidget(caption(tr("Pressure"), w));
        auto *size = new QCheckBox(tr("Size"), w);
        size->setChecked(m_s.pressureSize);
        size->setToolTip(tr("Pen pressure changes the brush size"));
        connect(size, &QCheckBox::toggled, this, [this](bool on) {
            m_s.pressureSize = on;
            saveSettings();
        });
        auto *op = new QCheckBox(tr("Opacity"), w);
        op->setChecked(m_s.pressureOpacity);
        op->setToolTip(tr("Pen pressure changes the paint amount"));
        connect(op, &QCheckBox::toggled, this, [this](bool on) {
            m_s.pressureOpacity = on;
            saveSettings();
        });
        l->addWidget(size);
        l->addWidget(op);
    }
    addExtraOptions(w, l);
    l->addStretch(1);
    return w;
}

}
