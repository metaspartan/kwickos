#pragma once

#include "core/brushengine.h"
#include "tools.h"

#include <QPointer>

class QHBoxLayout;

namespace kp {

class SliderField;

struct BrushSettings {
    int size = 24;
    int hardness = 80;
    int opacity = 100;
    int flow = 100;
    int smoothing = 15;
    int spacing = 10;
    int strength = 50;
    bool pressureSize = true;
    bool pressureOpacity = false;

    void load(const QString &id);
    void save(const QString &id) const;
};

class StrokeTool : public Tool {
    Q_OBJECT
public:
    enum Option {
        OptSize = 1,
        OptHardness = 2,
        OptOpacity = 4,
        OptFlow = 8,
        OptSmoothing = 16,
        OptPressure = 32,
        OptStrength = 64,
    };

    StrokeTool(Editor *editor, const QString &id, const QString &name, const QString &icon, const QKeySequence &shortcut, const QString &group,
               const BrushSettings &defaults, int options);

    void press(const ToolEvent &event) override;
    void move(const ToolEvent &event) override;
    void release(const ToolEvent &event) override;
    void hover(const ToolEvent &event) override;
    bool key(QKeyEvent *event) override;
    qreal brushRadius() const override;
    bool wantsTabletPressure() const override { return true; }
    bool hasPendingEdit() const override { return m_stroking; }
    void commit() override;
    void cancel() override;
    QWidget *createOptions(QWidget *parent) override;

protected:
    virtual bool startStroke(const ToolEvent &event);
    virtual void stampDab(const DabPoint &dab, QRect &dirty) = 0;
    virtual void flushDirty(const QRect &dirty);
    virtual void finishStroke();
    virtual void abortStroke();
    virtual void addExtraOptions(QWidget *parent, QHBoxLayout *layout);
    virtual bool altSamples() const { return true; }
    virtual qreal spacingFactor() const { return m_s.spacing / 100.0; }

    qreal pressureOf(const ToolEvent &event) const;
    qreal radiusFor(qreal pressure) const;
    qreal flowFor(qreal pressure) const;
    void saveSettings() const;
    void processTo(const QPointF &pos, qreal pressure);

    BrushSettings m_s;
    int m_options;
    PixelEdit m_edit;
    DabSpacer m_spacer;
    QPointF m_smoothed;
    QPointF m_raw;
    qreal m_rawPressure = 1.0;
    bool m_stroking = false;
    QPointF m_lastEnd;
    bool m_hasLastEnd = false;
    QPointF m_hover;
    QPointer<SliderField> m_sizeField;
    QPointer<SliderField> m_hardField;
};

}
