#pragma once

#include "core/adjust.h"

#include <QImage>
#include <QWidget>

namespace kp {

class AdjustmentEditor : public QWidget {
    Q_OBJECT
public:
    AdjustmentEditor(const Adjustment &adjustment, const QImage &histogramSource, QWidget *parent = nullptr);
    ~AdjustmentEditor() override;

    Adjustment adjustment() const;
    void setAdjustment(const Adjustment &adjustment);
    void setHistogramSource(const QImage &image);

Q_SIGNALS:
    void changed(const kp::Adjustment &adjustment);
    void committed(const kp::Adjustment &adjustment);

private:
    struct Private;
    Private *d;
};

}
