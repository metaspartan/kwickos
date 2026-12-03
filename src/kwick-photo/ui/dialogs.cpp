#include "dialogs.h"

#include <QNativeGestureEvent>
#include <QTouchEvent>

#include "adjusteditor.h"
#include "canvasview.h"
#include "core/blend.h"
#include "core/document.h"
#include "core/resample.h"
#include "editor.h"
#include "ops.h"
#include "theme.h"
#include "widgets.h"

#include <QApplication>
#include <QButtonGroup>
#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QFutureWatcher>
#include <QGridLayout>
#include <QImageReader>
#include <QLabel>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QPointer>
#include <QPushButton>
#include <QSettings>
#include <QSpinBox>
#include <QTemporaryDir>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWheelEvent>
#include <QtConcurrent/QtConcurrentMap>
#include <QtConcurrent/QtConcurrentRun>
#include <atomic>
#include <cmath>
#include <functional>
#include <memory>

namespace kp::dialogs {

namespace {

QSettings settings()
{
    return QSettings(QStringLiteral("kwickos"), QStringLiteral("kwick-photo"));
}

QString formatBytes(qint64 bytes)
{
    const double b = double(bytes);
    if (b >= 1024.0 * 1024.0 * 1024.0) {
        return QCoreApplication::translate("Dialogs", "%1 GB").arg(b / (1024.0 * 1024.0 * 1024.0), 0, 'f', 2);
    }
    if (b >= 1024.0 * 1024.0) {
        return QCoreApplication::translate("Dialogs", "%1 MB").arg(b / (1024.0 * 1024.0), 0, 'f', 1);
    }
    if (b >= 1024.0) {
        return QCoreApplication::translate("Dialogs", "%1 KB").arg(b / 1024.0, 0, 'f', 0);
    }
    return QCoreApplication::translate("Dialogs", "%1 bytes").arg(bytes);
}

QString sizeSummary(const QSize &s)
{
    return QCoreApplication::translate("Dialogs", "%1 × %2 px · %3").arg(s.width()).arg(s.height()).arg(formatBytes(qint64(s.width()) * s.height() * 4));
}

void setupDialog(QDialog *dlg, const QString &title)
{
    dlg->setWindowTitle(title);
    dlg->setModal(true);
    dlg->setSizeGripEnabled(false);
}

QVBoxLayout *mainLayout(QDialog *dlg)
{
    auto *l = new QVBoxLayout(dlg);
    const int m = Theme::instance()->touch() ? 20 : 16;
    l->setContentsMargins(m, m, m, m);
    l->setSpacing(Theme::instance()->touch() ? 16 : 12);
    return l;
}

QFormLayout *formLayout()
{
    auto *f = new QFormLayout;
    f->setContentsMargins(0, 0, 0, 0);
    f->setHorizontalSpacing(12);
    f->setVerticalSpacing(Theme::instance()->touch() ? 12 : 8);
    f->setLabelAlignment(Qt::AlignRight | Qt::AlignVCenter);
    f->setFieldGrowthPolicy(QFormLayout::FieldsStayAtSizeHint);
    return f;
}

QDialogButtonBox *buttons(QDialog *dlg, const QString &okText = QString())
{
    auto *box = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, dlg);
    if (!okText.isEmpty()) {
        box->button(QDialogButtonBox::Ok)->setText(okText);
    }
    box->button(QDialogButtonBox::Ok)->setDefault(true);
    if (Theme::instance()->touch()) {
        for (QAbstractButton *b : box->buttons()) {
            b->setMinimumHeight(Theme::instance()->target());
        }
    }
    QObject::connect(box, &QDialogButtonBox::accepted, dlg, &QDialog::accept);
    QObject::connect(box, &QDialogButtonBox::rejected, dlg, &QDialog::reject);
    return box;
}

QDoubleSpinBox *numberBox(double min, double max, double value, int decimals, const QString &suffix = QString())
{
    auto *s = new QDoubleSpinBox;
    s->setRange(min, max);
    s->setDecimals(decimals);
    s->setValue(value);
    s->setSuffix(suffix);
    s->setKeyboardTracking(false);
    s->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
    s->setMinimumWidth(Theme::instance()->touch() ? 120 : 96);
    if (Theme::instance()->touch()) {
        s->setMinimumHeight(Theme::instance()->target());
    }
    return s;
}

double unitFactor(int unit, double dpi)
{
    switch (unit) {
    case 1:
        return dpi;
    case 2:
        return dpi / 2.54;
    case 3:
        return dpi / 25.4;
    default:
        return 1.0;
    }
}

QStringList unitNames()
{
    return {QCoreApplication::translate("Dialogs", "Pixels"), QCoreApplication::translate("Dialogs", "Inches"), QCoreApplication::translate("Dialogs", "Centimeters"),
            QCoreApplication::translate("Dialogs", "Millimeters")};
}

QImage mixWithSelection(const QImage &src, const QImage &result, const QImage &selection)
{
    if (selection.isNull() || result.isNull() || selection.size() != src.size() || result.size() != src.size()) {
        return result;
    }
    QImage out = src.copy();
    const int w = out.width();
    for (int y = 0; y < out.height(); ++y) {
        lerpSpan(reinterpret_cast<quint32 *>(out.scanLine(y)), reinterpret_cast<const quint32 *>(result.constScanLine(y)), w, 255, selection.constScanLine(y));
    }
    return out;
}

QBrush checker()
{
    QPixmap pm(16, 16);
    const bool dark = Theme::instance()->dark();
    pm.fill(dark ? QColor(0x3a, 0x3a, 0x3c) : Qt::white);
    QPainter p(&pm);
    const QColor b = dark ? QColor(0x2c, 0x2c, 0x2e) : QColor(0xe4, 0xe4, 0xe7);
    p.fillRect(0, 0, 8, 8, b);
    p.fillRect(8, 8, 8, 8, b);
    return QBrush(pm);
}

class PreviewSquare : public QWidget {
public:
    explicit PreviewSquare(QWidget *parent)
        : QWidget(parent)
    {
        const int s = Theme::instance()->touch() ? 240 : 220;
        setFixedSize(s, s);
        setCursor(Qt::OpenHandCursor);
        setToolTip(QCoreApplication::translate("Dialogs", "Drag to look around, scroll to zoom"));
    }

    void setImage(const QImage &image)
    {
        m_image = image;
        if (!m_centerSet && !image.isNull()) {
            m_center = QPointF(image.width() / 2.0, image.height() / 2.0);
        }
        update();
    }

    void setCenter(const QPointF &c)
    {
        m_center = c;
        m_centerSet = true;
        update();
    }

protected:
    void paintEvent(QPaintEvent *) override
    {
        QPainter p(this);
        p.setRenderHint(QPainter::Antialiasing);
        const qreal r = Theme::instance()->radius() + 1;
        QPainterPath clip;
        clip.addRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), r, r);
        p.setClipPath(clip);
        p.fillRect(rect(), checker());
        if (!m_image.isNull()) {
            const qreal z = m_zoom;
            const QRectF src(m_center.x() - width() / (2 * z), m_center.y() - height() / (2 * z), width() / z, height() / z);
            p.setRenderHint(QPainter::SmoothPixmapTransform, z < 1.0);
            p.drawImage(QRectF(rect()), m_image, src);
        }
        p.setClipping(false);
        p.setPen(QPen(Theme::instance()->separator(), 1.0));
        p.setBrush(Qt::NoBrush);
        p.drawRoundedRect(QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5), r, r);
        if (!qFuzzyCompare(m_zoom, 1.0)) {
            p.setPen(Theme::instance()->secondaryText());
            p.drawText(rect().adjusted(8, 6, -8, -6), Qt::AlignRight | Qt::AlignBottom, QStringLiteral("%1%").arg(qRound(m_zoom * 100)));
        }
    }

    void mousePressEvent(QMouseEvent *e) override
    {
        m_drag = e->position();
        m_dragCenter = m_center;
        setCursor(Qt::ClosedHandCursor);
    }

    void mouseMoveEvent(QMouseEvent *e) override
    {
        if (e->buttons() & Qt::LeftButton) {
            m_center = m_dragCenter - (e->position() - m_drag) / m_zoom;
            m_centerSet = true;
            update();
        }
    }

    void mouseReleaseEvent(QMouseEvent *) override { setCursor(Qt::OpenHandCursor); }

    void wheelEvent(QWheelEvent *e) override
    {
        const qreal steps = e->angleDelta().y() / 120.0;
        m_zoom = std::clamp(m_zoom * std::pow(2.0, steps * 0.5), 0.25, 8.0);
        if (std::fabs(m_zoom - 1.0) < 0.08) {
            m_zoom = 1.0;
        }
        update();
    }

private:
    QImage m_image;
    QPointF m_center;
    bool m_centerSet = false;
    qreal m_zoom = 1.0;
    QPointF m_drag;
    QPointF m_dragCenter;
};

struct PreviewOut {
    int gen = 0;
    QImage raw;
    QImage mixed;
};

class PreviewRunner {
public:
    using Compute = std::function<QImage(const QImage &, const std::atomic<bool> *)>;

    PreviewRunner(QObject *owner, Document *doc, const LayerPtr &layer, std::function<void(bool busy)> onState)
        : m_doc(doc)
        , m_layer(layer)
        , m_onState(std::move(onState))
    {
        m_source = layer->image;
        m_selection = doc->selection();
        m_timer = new QTimer(owner);
        m_timer->setSingleShot(true);
        m_watcher = new QFutureWatcher<PreviewOut>(owner);
        QObject::connect(m_timer, &QTimer::timeout, owner, [this] { start(); });
        QObject::connect(m_watcher, &QFutureWatcher<PreviewOut>::finished, owner, [this] { finished(); });
    }

    ~PreviewRunner()
    {
        if (m_cancel) {
            m_cancel->store(true);
        }
        clear();
    }

    void request(Compute compute, int delay)
    {
        m_compute = std::move(compute);
        ++m_gen;
        m_ready = false;
        if (m_cancel) {
            m_cancel->store(true);
        }
        if (m_onState) {
            m_onState(true);
        }
        m_timer->start(delay);
    }

    void setEnabled(bool on)
    {
        m_enabled = on;
        if (!m_layer || !m_doc) {
            return;
        }
        if (on && m_ready) {
            m_layer->preview = m_mixed;
        } else {
            m_layer->preview = QImage();
        }
        m_doc->notifyPixels(m_doc->bounds());
    }

    void clear()
    {
        if (m_layer && !m_layer->preview.isNull()) {
            m_layer->preview = QImage();
            if (m_doc) {
                m_doc->notifyPixels(m_doc->bounds());
            }
        }
    }

    QImage result()
    {
        if (m_ready) {
            return m_raw;
        }
        if (m_cancel) {
            m_cancel->store(true);
        }
        m_timer->stop();
        if (!m_compute) {
            return QImage();
        }
        QApplication::setOverrideCursor(Qt::WaitCursor);
        QImage out = m_compute(m_source, nullptr);
        QApplication::restoreOverrideCursor();
        return out;
    }

    const QImage &source() const { return m_source; }
    const QImage &mixed() const { return m_mixed; }
    bool ready() const { return m_ready; }

private:
    void start()
    {
        if (!m_compute) {
            return;
        }
        auto cancel = std::make_shared<std::atomic<bool>>(false);
        m_cancel = cancel;
        const int gen = m_gen;
        const Compute compute = m_compute;
        const QImage src = m_source;
        const QImage sel = m_selection;
        m_watcher->setFuture(QtConcurrent::run([compute, src, sel, cancel, gen]() {
            PreviewOut out;
            out.gen = gen;
            out.raw = compute(src, cancel.get());
            if (cancel->load() || out.raw.isNull()) {
                out.raw = QImage();
                return out;
            }
            out.mixed = mixWithSelection(src, out.raw, sel);
            return out;
        }));
    }

    void finished()
    {
        const PreviewOut out = m_watcher->result();
        if (out.gen != m_gen) {
            if (!m_timer->isActive() && !m_watcher->isRunning()) {
                start();
            }
            return;
        }
        if (out.raw.isNull()) {
            return;
        }
        m_raw = out.raw;
        m_mixed = out.mixed;
        m_ready = true;
        if (m_enabled && m_layer && m_doc) {
            m_layer->preview = m_mixed;
            m_doc->notifyPixels(m_doc->bounds());
        }
        if (m_onState) {
            m_onState(false);
        }
    }

    QPointer<Document> m_doc;
    LayerPtr m_layer;
    std::function<void(bool)> m_onState;
    QImage m_source;
    QImage m_selection;
    QTimer *m_timer = nullptr;
    QFutureWatcher<PreviewOut> *m_watcher = nullptr;
    std::shared_ptr<std::atomic<bool>> m_cancel;
    Compute m_compute;
    int m_gen = 0;
    bool m_ready = false;
    bool m_enabled = true;
    QImage m_raw;
    QImage m_mixed;
};

QPointF canvasCenter(Editor *editor, const QSize &size)
{
    if (editor->canvas()) {
        const QPointF c = editor->canvas()->visibleDocRect().center();
        return QPointF(std::clamp(c.x(), 0.0, double(size.width())), std::clamp(c.y(), 0.0, double(size.height())));
    }
    return QPointF(size.width() / 2.0, size.height() / 2.0);
}

qint64 systemMemoryMB()
{
    QFile f(QStringLiteral("/proc/meminfo"));
    if (f.open(QIODevice::ReadOnly)) {
        const QList<QByteArray> lines = f.readAll().split('\n');
        for (const QByteArray &line : lines) {
            if (line.startsWith("MemTotal:")) {
                const QList<QByteArray> parts = line.simplified().split(' ');
                if (parts.size() >= 2) {
                    return parts.at(1).toLongLong() / 1024;
                }
            }
        }
    }
    return 8192;
}

}

bool newImage(QWidget *parent, NewImageSpec &spec)
{
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "New Image"));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/new"));
    QSize px(s.value(QStringLiteral("width"), spec.size.width()).toInt(), s.value(QStringLiteral("height"), spec.size.height()).toInt());
    double dpi = s.value(QStringLiteral("dpi"), spec.dpi).toDouble();
    int unit = s.value(QStringLiteral("unit"), 0).toInt();
    int bgKind = s.value(QStringLiteral("background"), 0).toInt();
    QColor custom = s.value(QStringLiteral("custom"), QColor(Qt::white)).value<QColor>();

    auto *root = mainLayout(&dlg);
    auto *form = formLayout();
    auto *name = new QLineEdit(spec.name.isEmpty() ? QCoreApplication::translate("Dialogs", "Untitled") : spec.name);
    name->setMinimumWidth(260);
    form->addRow(QCoreApplication::translate("Dialogs", "Name"), name);

    struct Preset {
        const char *label;
        int w;
        int h;
        double dpi;
    };
    static const Preset presets[] = {
        {QT_TRANSLATE_NOOP("Dialogs", "Screen (1920 × 1080)"), 1920, 1080, 72},
        {QT_TRANSLATE_NOOP("Dialogs", "4K UHD (3840 × 2160)"), 3840, 2160, 72},
        {QT_TRANSLATE_NOOP("Dialogs", "Square (2048 × 2048)"), 2048, 2048, 72},
        {QT_TRANSLATE_NOOP("Dialogs", "Portrait (1080 × 1350)"), 1080, 1350, 72},
        {QT_TRANSLATE_NOOP("Dialogs", "Story (1080 × 1920)"), 1080, 1920, 72},
        {QT_TRANSLATE_NOOP("Dialogs", "A4 at 300 dpi"), 2480, 3508, 300},
        {QT_TRANSLATE_NOOP("Dialogs", "US Letter at 300 dpi"), 2550, 3300, 300},
        {QT_TRANSLATE_NOOP("Dialogs", "Icon (1024 × 1024)"), 1024, 1024, 72},
    };
    auto *preset = new QComboBox;
    for (const Preset &p : presets) {
        preset->addItem(QCoreApplication::translate("Dialogs", p.label));
    }
    preset->addItem(QCoreApplication::translate("Dialogs", "Custom"));
    form->addRow(QCoreApplication::translate("Dialogs", "Preset"), preset);

    auto *w = numberBox(1, 30000, 1, 0);
    auto *h = numberBox(1, 30000, 1, 0);
    auto *units = new QComboBox;
    units->addItems(unitNames());
    units->setCurrentIndex(unit);
    auto *swap = new IconButton(QStringLiteral("swap"), QCoreApplication::translate("Dialogs", "Swap width and height"));
    auto *sizeRow = new QHBoxLayout;
    sizeRow->setSpacing(6);
    sizeRow->addWidget(w);
    sizeRow->addWidget(new QLabel(QStringLiteral("×")));
    sizeRow->addWidget(h);
    sizeRow->addWidget(units);
    sizeRow->addWidget(swap);
    form->addRow(QCoreApplication::translate("Dialogs", "Size"), sizeRow);
    auto *res = numberBox(1, 4800, dpi, 0, QCoreApplication::translate("Dialogs", " dpi"));
    form->addRow(QCoreApplication::translate("Dialogs", "Resolution"), res);

    auto *bg = new QComboBox;
    bg->addItems({QCoreApplication::translate("Dialogs", "White"), QCoreApplication::translate("Dialogs", "Black"), QCoreApplication::translate("Dialogs", "Transparent"),
                  QCoreApplication::translate("Dialogs", "Custom")});
    bg->setCurrentIndex(std::clamp(bgKind, 0, 3));
    auto *bgColor = new ColorButton(custom);
    bgColor->setAlphaEnabled(true);
    auto *bgRow = new QHBoxLayout;
    bgRow->setSpacing(6);
    bgRow->addWidget(bg);
    bgRow->addWidget(bgColor);
    bgRow->addStretch(1);
    form->addRow(QCoreApplication::translate("Dialogs", "Background"), bgRow);
    root->addLayout(form);
    auto *summary = caption(QString(), &dlg);
    summary->setAlignment(Qt::AlignRight);
    root->addWidget(summary);
    root->addWidget(buttons(&dlg, QCoreApplication::translate("Dialogs", "Create")));

    bool updating = false;
    auto showValues = [&] {
        updating = true;
        const double f = unitFactor(units->currentIndex(), res->value());
        const int dec = units->currentIndex() == 0 ? 0 : 2;
        w->setDecimals(dec);
        h->setDecimals(dec);
        w->setRange(dec ? 0.01 : 1, 30000.0 / f);
        h->setRange(dec ? 0.01 : 1, 30000.0 / f);
        w->setValue(px.width() / f);
        h->setValue(px.height() / f);
        summary->setText(sizeSummary(px));
        bgColor->setEnabled(bg->currentIndex() == 3);
        int match = preset->count() - 1;
        for (int i = 0; i < int(std::size(presets)); ++i) {
            if (presets[i].w == px.width() && presets[i].h == px.height() && qFuzzyCompare(presets[i].dpi, res->value())) {
                match = i;
            }
        }
        preset->setCurrentIndex(match);
        updating = false;
    };
    auto readValues = [&] {
        if (updating) {
            return;
        }
        const double f = unitFactor(units->currentIndex(), res->value());
        px = QSize(std::clamp(int(std::lround(w->value() * f)), 1, 30000), std::clamp(int(std::lround(h->value() * f)), 1, 30000));
        showValues();
    };
    QObject::connect(w, &QDoubleSpinBox::valueChanged, &dlg, readValues);
    QObject::connect(h, &QDoubleSpinBox::valueChanged, &dlg, readValues);
    QObject::connect(units, &QComboBox::currentIndexChanged, &dlg, showValues);
    QObject::connect(res, &QDoubleSpinBox::valueChanged, &dlg, [&] {
        if (units->currentIndex() == 0) {
            showValues();
        } else {
            readValues();
        }
    });
    QObject::connect(bg, &QComboBox::currentIndexChanged, &dlg, showValues);
    QObject::connect(swap, &QToolButton::clicked, &dlg, [&] {
        px = px.transposed();
        showValues();
    });
    QObject::connect(preset, &QComboBox::activated, &dlg, [&](int i) {
        if (i < 0 || i >= int(std::size(presets))) {
            return;
        }
        px = QSize(presets[i].w, presets[i].h);
        updating = true;
        res->setValue(presets[i].dpi);
        updating = false;
        showValues();
    });
    showValues();
    name->selectAll();
    name->setFocus();
    if (dlg.exec() != QDialog::Accepted) {
        return false;
    }
    spec.name = name->text().trimmed();
    spec.size = px;
    spec.dpi = res->value();
    switch (bg->currentIndex()) {
    case 0:
        spec.background = Qt::white;
        break;
    case 1:
        spec.background = Qt::black;
        break;
    case 2:
        spec.background = Qt::transparent;
        break;
    default:
        spec.background = bgColor->color();
        break;
    }
    s.setValue(QStringLiteral("width"), px.width());
    s.setValue(QStringLiteral("height"), px.height());
    s.setValue(QStringLiteral("dpi"), spec.dpi);
    s.setValue(QStringLiteral("unit"), units->currentIndex());
    s.setValue(QStringLiteral("background"), bg->currentIndex());
    s.setValue(QStringLiteral("custom"), bgColor->color());
    return true;
}

void resizeImage(QWidget *parent, Document *doc)
{
    if (!doc) {
        return;
    }
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "Resize Image"));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/resize"));
    const QSize old = doc->size();
    QSize px = old;
    auto *root = mainLayout(&dlg);
    auto *form = formLayout();
    auto *w = numberBox(1, 30000, old.width(), 0);
    auto *h = numberBox(1, 30000, old.height(), 0);
    auto *units = new QComboBox;
    units->addItems({QCoreApplication::translate("Dialogs", "Pixels"), QCoreApplication::translate("Dialogs", "Percent")});
    units->setCurrentIndex(s.value(QStringLiteral("unit"), 0).toInt());
    auto *link = new IconButton(QStringLiteral("link"), QCoreApplication::translate("Dialogs", "Keep proportions"), nullptr, true);
    link->setChecked(s.value(QStringLiteral("link"), true).toBool());
    auto *grid = new QGridLayout;
    grid->setHorizontalSpacing(6);
    grid->setVerticalSpacing(8);
    grid->addWidget(w, 0, 0);
    grid->addWidget(h, 1, 0);
    grid->addWidget(link, 0, 1, 2, 1, Qt::AlignVCenter);
    grid->addWidget(units, 0, 2);
    auto *wLabel = new QLabel(QCoreApplication::translate("Dialogs", "Width"));
    auto *hLabel = new QLabel(QCoreApplication::translate("Dialogs", "Height"));
    auto *labels = new QVBoxLayout;
    labels->setSpacing(8);
    labels->addWidget(wLabel, 0, Qt::AlignRight);
    labels->addWidget(hLabel, 0, Qt::AlignRight);
    auto *sizeRow = new QHBoxLayout;
    sizeRow->setSpacing(12);
    sizeRow->addLayout(labels);
    sizeRow->addLayout(grid);
    sizeRow->addStretch(1);
    root->addLayout(sizeRow);

    auto *method = new QComboBox;
    for (Resample m : {Resample::Nearest, Resample::Bilinear, Resample::Bicubic, Resample::Lanczos}) {
        method->addItem(resampleName(m), int(m));
    }
    auto *autoMethod = new QCheckBox(QCoreApplication::translate("Dialogs", "Choose automatically"));
    autoMethod->setChecked(s.value(QStringLiteral("auto"), true).toBool());
    method->setCurrentIndex(s.value(QStringLiteral("method"), int(Resample::Lanczos)).toInt());
    auto *methodRow = new QHBoxLayout;
    methodRow->setSpacing(8);
    methodRow->addWidget(method);
    methodRow->addWidget(autoMethod);
    form->addRow(QCoreApplication::translate("Dialogs", "Resampling"), methodRow);
    auto *res = numberBox(1, 4800, doc->dpi(), 0, QCoreApplication::translate("Dialogs", " dpi"));
    form->addRow(QCoreApplication::translate("Dialogs", "Resolution"), res);
    root->addLayout(form);
    auto *summary = caption(QString(), &dlg);
    summary->setAlignment(Qt::AlignRight);
    root->addWidget(summary);
    root->addWidget(buttons(&dlg, QCoreApplication::translate("Dialogs", "Resize")));

    bool updating = false;
    auto show = [&] {
        updating = true;
        const bool pct = units->currentIndex() == 1;
        w->setDecimals(pct ? 2 : 0);
        h->setDecimals(pct ? 2 : 0);
        w->setRange(pct ? 0.01 : 1, pct ? 30000.0 * 100.0 / old.width() : 30000);
        h->setRange(pct ? 0.01 : 1, pct ? 30000.0 * 100.0 / old.height() : 30000);
        w->setSuffix(pct ? QStringLiteral(" %") : QString());
        h->setSuffix(pct ? QStringLiteral(" %") : QString());
        w->setValue(pct ? px.width() * 100.0 / old.width() : px.width());
        h->setValue(pct ? px.height() * 100.0 / old.height() : px.height());
        if (autoMethod->isChecked()) {
            const bool up = qint64(px.width()) * px.height() > qint64(old.width()) * old.height();
            method->setCurrentIndex(int(up ? Resample::Bicubic : Resample::Lanczos));
        }
        method->setEnabled(!autoMethod->isChecked());
        summary->setText(QCoreApplication::translate("Dialogs", "%1 × %2 px → %3").arg(old.width()).arg(old.height()).arg(sizeSummary(px)));
        updating = false;
    };
    auto fromW = [&] {
        if (updating) {
            return;
        }
        const bool pct = units->currentIndex() == 1;
        const int nw = std::clamp(int(std::lround(pct ? w->value() * old.width() / 100.0 : w->value())), 1, 30000);
        int nh = px.height();
        if (link->isChecked()) {
            nh = std::clamp(int(std::lround(double(nw) * old.height() / old.width())), 1, 30000);
        }
        px = QSize(nw, nh);
        show();
    };
    auto fromH = [&] {
        if (updating) {
            return;
        }
        const bool pct = units->currentIndex() == 1;
        const int nh = std::clamp(int(std::lround(pct ? h->value() * old.height() / 100.0 : h->value())), 1, 30000);
        int nw = px.width();
        if (link->isChecked()) {
            nw = std::clamp(int(std::lround(double(nh) * old.width() / old.height())), 1, 30000);
        }
        px = QSize(nw, nh);
        show();
    };
    QObject::connect(w, &QDoubleSpinBox::valueChanged, &dlg, fromW);
    QObject::connect(h, &QDoubleSpinBox::valueChanged, &dlg, fromH);
    QObject::connect(units, &QComboBox::currentIndexChanged, &dlg, show);
    QObject::connect(autoMethod, &QCheckBox::toggled, &dlg, show);
    QObject::connect(link, &QToolButton::toggled, &dlg, [&](bool on) {
        if (on) {
            fromW();
        }
    });
    show();
    if (dlg.exec() != QDialog::Accepted) {
        return;
    }
    s.setValue(QStringLiteral("unit"), units->currentIndex());
    s.setValue(QStringLiteral("link"), link->isChecked());
    s.setValue(QStringLiteral("auto"), autoMethod->isChecked());
    s.setValue(QStringLiteral("method"), method->currentIndex());
    doc->setDpi(res->value());
    if (px == old) {
        return;
    }
    QApplication::setOverrideCursor(Qt::WaitCursor);
    ops::resizeImage(doc, px, Resample(method->currentData().toInt()));
    QApplication::restoreOverrideCursor();
}

void canvasSize(QWidget *parent, Document *doc)
{
    if (!doc) {
        return;
    }
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "Canvas Size"));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/canvas"));
    const QSize old = doc->size();
    auto *root = mainLayout(&dlg);
    root->addWidget(caption(QCoreApplication::translate("Dialogs", "Current size: %1").arg(sizeSummary(old)), &dlg));
    auto *form = formLayout();
    auto *w = numberBox(-30000, 30000, old.width(), 0);
    auto *h = numberBox(-30000, 30000, old.height(), 0);
    auto *units = new QComboBox;
    units->addItems({QCoreApplication::translate("Dialogs", "Pixels"), QCoreApplication::translate("Dialogs", "Percent")});
    auto *relative = new QCheckBox(QCoreApplication::translate("Dialogs", "Relative"));
    auto *wRow = new QHBoxLayout;
    wRow->setSpacing(6);
    wRow->addWidget(w);
    wRow->addWidget(units);
    form->addRow(QCoreApplication::translate("Dialogs", "Width"), wRow);
    form->addRow(QCoreApplication::translate("Dialogs", "Height"), h);
    form->addRow(QString(), relative);

    auto *anchorBox = new QWidget;
    auto *anchorGrid = new QGridLayout(anchorBox);
    anchorGrid->setContentsMargins(0, 0, 0, 0);
    anchorGrid->setSpacing(2);
    auto *group = new QButtonGroup(&dlg);
    group->setExclusive(true);
    static const char *arrows[] = {"↖", "↑", "↗", "←", "•", "→", "↙", "↓", "↘"};
    const int cell = Theme::instance()->touch() ? Theme::instance()->target() : 28;
    for (int i = 0; i < 9; ++i) {
        auto *b = new QToolButton;
        b->setCheckable(true);
        b->setText(QString::fromUtf8(arrows[i]));
        b->setFixedSize(cell, cell);
        group->addButton(b, i);
        anchorGrid->addWidget(b, i / 3, i % 3);
    }
    group->button(std::clamp(s.value(QStringLiteral("anchor"), 4).toInt(), 0, 8))->setChecked(true);
    form->addRow(QCoreApplication::translate("Dialogs", "Anchor"), anchorBox);
    auto *fill = new QComboBox;
    fill->addItems({QCoreApplication::translate("Dialogs", "Transparent"), QCoreApplication::translate("Dialogs", "White"), QCoreApplication::translate("Dialogs", "Black"),
                    QCoreApplication::translate("Dialogs", "Foreground Color"), QCoreApplication::translate("Dialogs", "Background Color")});
    fill->setCurrentIndex(s.value(QStringLiteral("fill"), 0).toInt());
    form->addRow(QCoreApplication::translate("Dialogs", "Extension"), fill);
    root->addLayout(form);
    auto *summary = caption(QString(), &dlg);
    summary->setAlignment(Qt::AlignRight);
    root->addWidget(summary);
    root->addWidget(buttons(&dlg, QCoreApplication::translate("Dialogs", "Resize Canvas")));

    QSize px = old;
    bool updating = false;
    auto show = [&] {
        updating = true;
        const bool pct = units->currentIndex() == 1;
        const bool rel = relative->isChecked();
        w->setDecimals(pct ? 2 : 0);
        h->setDecimals(pct ? 2 : 0);
        w->setSuffix(pct ? QStringLiteral(" %") : QString());
        h->setSuffix(pct ? QStringLiteral(" %") : QString());
        double vw = px.width();
        double vh = px.height();
        if (rel) {
            vw -= old.width();
            vh -= old.height();
        }
        if (pct) {
            vw = vw * 100.0 / old.width();
            vh = vh * 100.0 / old.height();
        }
        w->setValue(vw);
        h->setValue(vh);
        summary->setText(QCoreApplication::translate("Dialogs", "New size: %1").arg(sizeSummary(px)));
        updating = false;
    };
    auto read = [&] {
        if (updating) {
            return;
        }
        const bool pct = units->currentIndex() == 1;
        const bool rel = relative->isChecked();
        double vw = w->value();
        double vh = h->value();
        if (pct) {
            vw = vw * old.width() / 100.0;
            vh = vh * old.height() / 100.0;
        }
        if (rel) {
            vw += old.width();
            vh += old.height();
        }
        px = QSize(std::clamp(int(std::lround(vw)), 1, 30000), std::clamp(int(std::lround(vh)), 1, 30000));
        show();
    };
    QObject::connect(w, &QDoubleSpinBox::valueChanged, &dlg, read);
    QObject::connect(h, &QDoubleSpinBox::valueChanged, &dlg, read);
    QObject::connect(units, &QComboBox::currentIndexChanged, &dlg, show);
    QObject::connect(relative, &QCheckBox::toggled, &dlg, show);
    show();
    if (dlg.exec() != QDialog::Accepted) {
        return;
    }
    const int anchor = group->checkedId();
    s.setValue(QStringLiteral("anchor"), anchor);
    s.setValue(QStringLiteral("fill"), fill->currentIndex());
    if (px == old) {
        return;
    }
    const int col = anchor % 3;
    const int row = anchor / 3;
    const int dx = px.width() - old.width();
    const int dy = px.height() - old.height();
    const QPoint offset(col == 0 ? 0 : col == 1 ? dx / 2 : dx, row == 0 ? 0 : row == 1 ? dy / 2 : dy);
    QColor color = Qt::transparent;
    switch (fill->currentIndex()) {
    case 1:
        color = Qt::white;
        break;
    case 2:
        color = Qt::black;
        break;
    case 3:
        color = Editor::instance() ? Editor::instance()->foreground() : QColor(Qt::black);
        break;
    case 4:
        color = Editor::instance() ? Editor::instance()->background() : QColor(Qt::white);
        break;
    default:
        break;
    }
    QApplication::setOverrideCursor(Qt::WaitCursor);
    ops::resizeCanvas(doc, px, offset, color);
    QApplication::restoreOverrideCursor();
}

bool exportOptions(QWidget *parent, Document *doc, const QString &path, io::ExportOptions &options)
{
    if (!doc) {
        return false;
    }
    const QByteArray format = io::formatForPath(path);
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "Export as %1").arg(io::formatLabel(format)));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/export/") + QString::fromLatin1(format));
    const int defaultQuality = settings().value(QStringLiteral("prefs/quality"), 90).toInt();

    QApplication::setOverrideCursor(Qt::WaitCursor);
    const QImage flat = doc->flatten();
    QApplication::restoreOverrideCursor();

    auto *root = mainLayout(&dlg);
    auto *top = new QHBoxLayout;
    top->setSpacing(16);
    auto *form = formLayout();
    auto *file = new QLabel(QFileInfo(path).fileName());
    file->setTextInteractionFlags(Qt::TextSelectableByMouse);
    form->addRow(QCoreApplication::translate("Dialogs", "File"), file);
    SliderField *quality = nullptr;
    if (io::formatHasQuality(format)) {
        quality = new SliderField(QString(), 1, 100, s.value(QStringLiteral("quality"), defaultQuality).toInt());
        form->addRow(QCoreApplication::translate("Dialogs", "Quality"), quality);
    }
    QCheckBox *lossless = nullptr;
    if (io::formatHasLossless(format)) {
        lossless = new QCheckBox(QCoreApplication::translate("Dialogs", "Lossless"));
        lossless->setChecked(s.value(QStringLiteral("lossless"), false).toBool());
        form->addRow(QString(), lossless);
    }
    QCheckBox *progressive = nullptr;
    if (format == "jpeg") {
        progressive = new QCheckBox(QCoreApplication::translate("Dialogs", "Progressive"));
        progressive->setChecked(s.value(QStringLiteral("progressive"), true).toBool());
        form->addRow(QString(), progressive);
    }
    QCheckBox *alpha = nullptr;
    if (io::formatHasAlpha(format)) {
        alpha = new QCheckBox(QCoreApplication::translate("Dialogs", "Keep transparency"));
        alpha->setChecked(s.value(QStringLiteral("alpha"), true).toBool());
        form->addRow(QString(), alpha);
    }
    auto *matte = new ColorButton(s.value(QStringLiteral("matte"), QColor(Qt::white)).value<QColor>());
    form->addRow(QCoreApplication::translate("Dialogs", "Matte"), matte);
    auto *res = numberBox(1, 4800, doc->dpi(), 0, QCoreApplication::translate("Dialogs", " dpi"));
    form->addRow(QCoreApplication::translate("Dialogs", "Resolution"), res);
    auto *estimate = caption(QString(), &dlg);
    form->addRow(QCoreApplication::translate("Dialogs", "File size"), estimate);
    top->addLayout(form, 1);

    auto *previewCol = new QVBoxLayout;
    previewCol->setSpacing(6);
    auto *preview = new PreviewSquare(&dlg);
    preview->setImage(flat);
    preview->setCenter(QPointF(flat.width() / 2.0, flat.height() / 2.0));
    previewCol->addWidget(preview);
    auto *previewCaption = caption(QCoreApplication::translate("Dialogs", "Encoded result, actual pixels"), &dlg);
    previewCaption->setAlignment(Qt::AlignCenter);
    previewCol->addWidget(previewCaption);
    previewCol->addStretch(1);
    top->addLayout(previewCol);
    root->addLayout(top);
    root->addWidget(buttons(&dlg, QCoreApplication::translate("Dialogs", "Export")));

    auto collect = [&] {
        io::ExportOptions o;
        o.format = format;
        o.quality = quality ? quality->value() : defaultQuality;
        o.lossless = lossless && lossless->isChecked();
        o.progressive = !progressive || progressive->isChecked();
        o.keepAlpha = alpha && alpha->isChecked();
        o.matte = matte->color();
        o.dpi = res->value();
        return o;
    };

    QTemporaryDir tmp;
    const QString suffix = QFileInfo(path).suffix().isEmpty() ? QString::fromLatin1(format) : QFileInfo(path).suffix();
    int gen = 0;
    struct Estimate {
        int gen = 0;
        qint64 bytes = -1;
        QImage decoded;
    };
    auto *watcher = new QFutureWatcher<Estimate>(&dlg);
    auto *timer = new QTimer(&dlg);
    timer->setSingleShot(true);
    timer->setInterval(250);
    bool pending = false;
    auto launch = [&] {
        if (!tmp.isValid() || flat.isNull()) {
            estimate->setText(QCoreApplication::translate("Dialogs", "Unknown"));
            return;
        }
        if (watcher->isRunning()) {
            pending = true;
            return;
        }
        pending = false;
        const io::ExportOptions o = collect();
        const QString file = tmp.filePath(QStringLiteral("estimate-%1.%2").arg(gen).arg(suffix));
        const int g = gen;
        const QImage img = flat;
        watcher->setFuture(QtConcurrent::run([o, file, g, img]() {
            Estimate e;
            e.gen = g;
            if (io::exportImage(file, img, o, nullptr)) {
                e.bytes = QFileInfo(file).size();
                QImageReader reader(file);
                reader.setAutoTransform(false);
                e.decoded = reader.read();
            }
            QFile::remove(file);
            return e;
        }));
    };
    auto schedule = [&] {
        ++gen;
        estimate->setText(QCoreApplication::translate("Dialogs", "Estimating…"));
        const bool hasAlphaChoice = alpha != nullptr;
        matte->setEnabled(!hasAlphaChoice || !alpha->isChecked());
        if (quality) {
            quality->setEnabled(!lossless || !lossless->isChecked());
        }
        timer->start();
    };
    QObject::connect(timer, &QTimer::timeout, &dlg, launch);
    QObject::connect(watcher, &QFutureWatcher<Estimate>::finished, &dlg, [&] {
        const Estimate e = watcher->result();
        if (e.gen == gen) {
            estimate->setText(e.bytes >= 0 ? QStringLiteral("≈ %1").arg(formatBytes(e.bytes)) : QCoreApplication::translate("Dialogs", "Unavailable"));
            if (!e.decoded.isNull()) {
                preview->setImage(e.decoded.convertToFormat(QImage::Format_ARGB32_Premultiplied));
            }
        }
        if (pending || e.gen != gen) {
            launch();
        }
    });
    if (quality) {
        QObject::connect(quality, &SliderField::valueChanged, &dlg, schedule);
    }
    for (QCheckBox *c : {lossless, progressive, alpha}) {
        if (c) {
            QObject::connect(c, &QCheckBox::toggled, &dlg, schedule);
        }
    }
    QObject::connect(matte, &ColorButton::colorChanged, &dlg, schedule);
    schedule();
    const int result = dlg.exec();
    timer->stop();
    if (watcher->isRunning()) {
        watcher->waitForFinished();
    }
    if (result != QDialog::Accepted) {
        return false;
    }
    options = collect();
    if (quality) {
        s.setValue(QStringLiteral("quality"), quality->value());
    }
    if (lossless) {
        s.setValue(QStringLiteral("lossless"), lossless->isChecked());
    }
    if (progressive) {
        s.setValue(QStringLiteral("progressive"), progressive->isChecked());
    }
    if (alpha) {
        s.setValue(QStringLiteral("alpha"), alpha->isChecked());
    }
    s.setValue(QStringLiteral("matte"), matte->color());
    return true;
}

namespace {

struct FilterControls {
    QList<std::function<void(FilterSpec &)>> readers;
    QList<std::function<void(QSettings &)>> savers;
};

void addDouble(QFormLayout *form, FilterControls &c, QSettings &s, const QString &key, const QString &label, double min, double max, double def, int decimals,
               const QString &suffix, std::function<void(FilterSpec &, double)> set, std::function<void()> changed)
{
    auto *f = new DoubleSliderField(QString(), min, max, std::clamp(s.value(key, def).toDouble(), min, max), decimals, suffix);
    f->setSliderWidth(Theme::instance()->touch() ? 220 : 180);
    form->addRow(label, f);
    QObject::connect(f, &DoubleSliderField::valueChanged, f, [changed](double) { changed(); });
    c.readers.append([f, set](FilterSpec &spec) { set(spec, f->value()); });
    c.savers.append([f, key](QSettings &st) { st.setValue(key, f->value()); });
}

void addCheck(QFormLayout *form, FilterControls &c, QSettings &s, const QString &key, const QString &label, bool def, std::function<void(FilterSpec &, bool)> set,
              std::function<void()> changed)
{
    auto *b = new QCheckBox(label);
    b->setChecked(s.value(key, def).toBool());
    form->addRow(QString(), b);
    QObject::connect(b, &QCheckBox::toggled, b, [changed](bool) { changed(); });
    c.readers.append([b, set](FilterSpec &spec) { set(spec, b->isChecked()); });
    c.savers.append([b, key](QSettings &st) { st.setValue(key, b->isChecked()); });
}

void runPreviewDialog(QWidget *parent, Editor *editor, const QString &title, const QString &historyText, const QString &icon,
                      const std::function<QWidget *(QDialog *, std::function<void()>)> &buildControls, const std::function<PreviewRunner::Compute()> &makeCompute,
                      const std::function<void()> &onAccept)
{
    Document *doc = editor->document();
    if (!doc || !editor->ensureEditablePixels(false)) {
        return;
    }
    LayerPtr layer = doc->active();
    QDialog dlg(parent);
    setupDialog(&dlg, title);
    auto *root = mainLayout(&dlg);
    auto *row = new QHBoxLayout;
    row->setSpacing(16);
    auto *square = new PreviewSquare(&dlg);
    square->setImage(layer->image);
    square->setCenter(canvasCenter(editor, doc->size()));
    auto *left = new QVBoxLayout;
    left->setSpacing(8);
    left->addWidget(square);
    auto *previewBox = new QCheckBox(QCoreApplication::translate("Dialogs", "Preview"));
    previewBox->setChecked(settings().value(QStringLiteral("dialogs/previewOn"), true).toBool());
    auto *busy = caption(QString(), &dlg);
    left->addWidget(previewBox);
    left->addWidget(busy);
    left->addStretch(1);
    row->addLayout(left);

    std::unique_ptr<PreviewRunner> runner;
    auto onState = [&](bool working) {
        busy->setText(working ? QCoreApplication::translate("Dialogs", "Rendering preview…") : QString());
        if (!working && runner && runner->ready()) {
            square->setImage(runner->mixed());
        }
    };
    runner = std::make_unique<PreviewRunner>(&dlg, doc, layer, onState);
    auto changed = [&] {
        runner->request(makeCompute(), 120);
    };
    QWidget *controls = buildControls(&dlg, changed);
    row->addWidget(controls, 1);
    root->addLayout(row);
    root->addWidget(buttons(&dlg, QCoreApplication::translate("Dialogs", "Apply")));
    QObject::connect(previewBox, &QCheckBox::toggled, &dlg, [&](bool on) {
        runner->setEnabled(on);
        square->setImage(on && runner->ready() ? runner->mixed() : runner->source());
        settings().setValue(QStringLiteral("dialogs/previewOn"), on);
    });
    runner->setEnabled(previewBox->isChecked());
    changed();
    const int result = dlg.exec();
    if (result == QDialog::Accepted) {
        onAccept();
        const QImage out = runner->result();
        runner->clear();
        if (!out.isNull()) {
            QApplication::setOverrideCursor(Qt::WaitCursor);
            ops::applyImageToActive(doc, out, historyText, icon);
            QApplication::restoreOverrideCursor();
        }
    }
    runner.reset();
}

}

void applyFilter(QWidget *parent, Editor *editor, FilterKind kind)
{
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/filter/%1").arg(int(kind)));
    FilterControls controls;
    auto build = [&](QDialog *dlg, std::function<void()> changed) -> QWidget * {
        auto *w = new QWidget(dlg);
        auto *form = formLayout();
        w->setLayout(form);
        switch (kind) {
        case FilterKind::GaussianBlur:
            addDouble(form, controls, s, QStringLiteral("radius"), QCoreApplication::translate("Dialogs", "Radius"), 0.1, 250.0, 4.0, 1, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.radius = v; }, changed);
            break;
        case FilterKind::BoxBlur:
            addDouble(form, controls, s, QStringLiteral("radius"), QCoreApplication::translate("Dialogs", "Radius"), 1.0, 250.0, 4.0, 0, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.radius = v; }, changed);
            break;
        case FilterKind::MotionBlur:
            addDouble(form, controls, s, QStringLiteral("angle"), QCoreApplication::translate("Dialogs", "Angle"), -180.0, 180.0, 0.0, 0, QStringLiteral("°"),
                      [](FilterSpec &f, double v) { f.angle = v; }, changed);
            addDouble(form, controls, s, QStringLiteral("distance"), QCoreApplication::translate("Dialogs", "Distance"), 1.0, 500.0, 20.0, 0, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.distance = v; }, changed);
            break;
        case FilterKind::Sharpen:
            addDouble(form, controls, s, QStringLiteral("amount"), QCoreApplication::translate("Dialogs", "Amount"), 1.0, 300.0, 100.0, 0, QStringLiteral(" %"),
                      [](FilterSpec &f, double v) { f.amount = v / 100.0; }, changed);
            break;
        case FilterKind::UnsharpMask:
            addDouble(form, controls, s, QStringLiteral("amount"), QCoreApplication::translate("Dialogs", "Amount"), 1.0, 500.0, 120.0, 0, QStringLiteral(" %"),
                      [](FilterSpec &f, double v) { f.amount = v / 100.0; }, changed);
            addDouble(form, controls, s, QStringLiteral("radius"), QCoreApplication::translate("Dialogs", "Radius"), 0.1, 250.0, 2.0, 1, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.radius = v; }, changed);
            addDouble(form, controls, s, QStringLiteral("threshold"), QCoreApplication::translate("Dialogs", "Threshold"), 0.0, 255.0, 0.0, 0, QStringLiteral(" levels"),
                      [](FilterSpec &f, double v) { f.threshold = int(std::lround(v)); }, changed);
            break;
        case FilterKind::AddNoise: {
            addDouble(form, controls, s, QStringLiteral("amount"), QCoreApplication::translate("Dialogs", "Amount"), 0.1, 100.0, 10.0, 1, QStringLiteral(" %"),
                      [](FilterSpec &f, double v) { f.amount = v / 100.0; }, changed);
            auto *dist = new QComboBox;
            dist->addItems({QCoreApplication::translate("Dialogs", "Gaussian"), QCoreApplication::translate("Dialogs", "Uniform")});
            dist->setCurrentIndex(s.value(QStringLiteral("uniform"), false).toBool() ? 1 : 0);
            form->addRow(QCoreApplication::translate("Dialogs", "Distribution"), dist);
            QObject::connect(dist, &QComboBox::currentIndexChanged, dist, [changed](int) { changed(); });
            controls.readers.append([dist](FilterSpec &f) { f.gaussianNoise = dist->currentIndex() == 0; });
            controls.savers.append([dist](QSettings &st) { st.setValue(QStringLiteral("uniform"), dist->currentIndex() == 1); });
            addCheck(form, controls, s, QStringLiteral("mono"), QCoreApplication::translate("Dialogs", "Monochromatic"), false,
                     [](FilterSpec &f, bool v) { f.monochrome = v; }, changed);
            break;
        }
        case FilterKind::ReduceNoise:
            addDouble(form, controls, s, QStringLiteral("strength"), QCoreApplication::translate("Dialogs", "Strength"), 1.0, 100.0, 50.0, 0, QStringLiteral(" %"),
                      [](FilterSpec &f, double v) { f.amount = v / 100.0; }, changed);
            addDouble(form, controls, s, QStringLiteral("radius"), QCoreApplication::translate("Dialogs", "Radius"), 1.0, 10.0, 3.0, 0, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.radius = v; }, changed);
            break;
        case FilterKind::Pixelate:
            addDouble(form, controls, s, QStringLiteral("cell"), QCoreApplication::translate("Dialogs", "Cell size"), 2.0, 200.0, 10.0, 0, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.cellSize = int(std::lround(v)); }, changed);
            break;
        case FilterKind::Emboss:
            addDouble(form, controls, s, QStringLiteral("angle"), QCoreApplication::translate("Dialogs", "Angle"), -180.0, 180.0, 135.0, 0, QStringLiteral("°"),
                      [](FilterSpec &f, double v) { f.angle = v; }, changed);
            addDouble(form, controls, s, QStringLiteral("height"), QCoreApplication::translate("Dialogs", "Height"), 1.0, 10.0, 3.0, 0, QStringLiteral(" px"),
                      [](FilterSpec &f, double v) { f.height = v; }, changed);
            addDouble(form, controls, s, QStringLiteral("amount"), QCoreApplication::translate("Dialogs", "Amount"), 1.0, 500.0, 100.0, 0, QStringLiteral(" %"),
                      [](FilterSpec &f, double v) { f.amount = v / 100.0; }, changed);
            break;
        case FilterKind::EdgeDetect:
            addDouble(form, controls, s, QStringLiteral("amount"), QCoreApplication::translate("Dialogs", "Amount"), 1.0, 500.0, 100.0, 0, QStringLiteral(" %"),
                      [](FilterSpec &f, double v) { f.amount = v / 100.0; }, changed);
            break;
        }
        return w;
    };
    auto compute = [&]() -> PreviewRunner::Compute {
        FilterSpec spec;
        spec.kind = kind;
        for (const auto &r : controls.readers) {
            r(spec);
        }
        return [spec](const QImage &src, const std::atomic<bool> *cancel) { return kp::applyFilter(src, spec, cancel); };
    };
    auto accept = [&] {
        for (const auto &sv : controls.savers) {
            sv(s);
        }
    };
    runPreviewDialog(parent, editor, filterName(kind), filterName(kind), QStringLiteral("filter"), build, compute, accept);
}

void applyAdjustment(QWidget *parent, Editor *editor, AdjustKind kind)
{
    Document *doc = editor->document();
    if (!doc || !doc->active() || !doc->active()->isPixel()) {
        editor->ensureEditablePixels(false);
        return;
    }
    Adjustment current = Adjustment::defaults(kind);
    const QImage histogram = doc->active()->image;
    auto build = [&](QDialog *dlg, std::function<void()> changed) -> QWidget * {
        auto *ed = new AdjustmentEditor(current, histogram, dlg);
        ed->setMinimumWidth(Theme::instance()->touch() ? 340 : 300);
        QObject::connect(ed, &AdjustmentEditor::changed, dlg, [&current, changed](const kp::Adjustment &a) {
            current = a;
            changed();
        });
        return ed;
    };
    auto compute = [&]() -> PreviewRunner::Compute {
        const Adjustment a = current;
        return [a](const QImage &src, const std::atomic<bool> *cancel) {
            const PreparedAdjustment prepared(a);
            QImage out(src.size(), QImage::Format_ARGB32_Premultiplied);
            QList<int> bands;
            const int band = 64;
            for (int y = 0; y < src.height(); y += band) {
                bands.append(y);
            }
            const int w = src.width();
            const int h = src.height();
            QtConcurrent::blockingMap(bands, [&](int y0) {
                if (cancel && cancel->load()) {
                    return;
                }
                const int y1 = std::min(h, y0 + band);
                for (int y = y0; y < y1; ++y) {
                    prepared.apply(reinterpret_cast<const quint32 *>(src.constScanLine(y)), reinterpret_cast<quint32 *>(out.scanLine(y)), w);
                }
            });
            if (cancel && cancel->load()) {
                return QImage();
            }
            return out;
        };
    };
    runPreviewDialog(parent, editor, adjustmentName(kind), adjustmentName(kind), QStringLiteral("adjust"), build, compute, [] {});
}

void growSelection(QWidget *parent, Document *doc, bool shrink)
{
    if (!doc || !doc->hasSelection()) {
        return;
    }
    QDialog dlg(parent);
    setupDialog(&dlg, shrink ? QCoreApplication::translate("Dialogs", "Shrink Selection") : QCoreApplication::translate("Dialogs", "Expand Selection"));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/grow"));
    auto *root = mainLayout(&dlg);
    auto *form = formLayout();
    auto *amount = new QSpinBox;
    amount->setRange(1, 500);
    amount->setSuffix(QCoreApplication::translate("Dialogs", " px"));
    amount->setValue(s.value(QStringLiteral("pixels"), 4).toInt());
    amount->setMinimumWidth(96);
    form->addRow(shrink ? QCoreApplication::translate("Dialogs", "Shrink by") : QCoreApplication::translate("Dialogs", "Expand by"), amount);
    root->addLayout(form);
    root->addWidget(buttons(&dlg));
    amount->selectAll();
    if (dlg.exec() != QDialog::Accepted) {
        return;
    }
    s.setValue(QStringLiteral("pixels"), amount->value());
    QApplication::setOverrideCursor(Qt::WaitCursor);
    ops::growSelection(doc, shrink ? -amount->value() : amount->value());
    QApplication::restoreOverrideCursor();
}

void featherSelection(QWidget *parent, Document *doc)
{
    if (!doc || !doc->hasSelection()) {
        return;
    }
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "Feather Selection"));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("dialogs/feather"));
    auto *root = mainLayout(&dlg);
    auto *form = formLayout();
    auto *radius = numberBox(0.1, 250.0, s.value(QStringLiteral("radius"), 4.0).toDouble(), 1, QCoreApplication::translate("Dialogs", " px"));
    form->addRow(QCoreApplication::translate("Dialogs", "Radius"), radius);
    root->addLayout(form);
    root->addWidget(buttons(&dlg));
    if (dlg.exec() != QDialog::Accepted) {
        return;
    }
    s.setValue(QStringLiteral("radius"), radius->value());
    QApplication::setOverrideCursor(Qt::WaitCursor);
    ops::featherSelection(doc, radius->value());
    QApplication::restoreOverrideCursor();
}

void preferences(QWidget *parent)
{
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "Settings"));
    QSettings s = settings();
    s.beginGroup(QStringLiteral("prefs"));
    const qint64 ram = systemMemoryMB();
    const int defHistory = int(std::clamp<qint64>(std::min<qint64>(ram / 4, 4096), 256, 16384));
    auto *root = mainLayout(&dlg);
    auto *form = formLayout();
    auto *history = new QSpinBox;
    history->setRange(256, 16384);
    history->setSingleStep(256);
    history->setSuffix(QCoreApplication::translate("Dialogs", " MB"));
    history->setValue(s.value(QStringLiteral("historyMB"), defHistory).toInt());
    history->setMinimumWidth(110);
    form->addRow(QCoreApplication::translate("Dialogs", "Undo memory"), history);
    auto *autosave = new QSpinBox;
    autosave->setRange(0, 60);
    autosave->setSpecialValueText(QCoreApplication::translate("Dialogs", "Off"));
    autosave->setSuffix(QCoreApplication::translate("Dialogs", " min"));
    autosave->setValue(s.value(QStringLiteral("autosaveMinutes"), 2).toInt());
    autosave->setMinimumWidth(110);
    form->addRow(QCoreApplication::translate("Dialogs", "Recovery save every"), autosave);
    auto *quality = new SliderField(QString(), 1, 100, s.value(QStringLiteral("quality"), 90).toInt());
    form->addRow(QCoreApplication::translate("Dialogs", "Default export quality"), quality);
    auto *pixelGrid = new QCheckBox(QCoreApplication::translate("Dialogs", "Show the pixel grid when zoomed in"));
    pixelGrid->setChecked(s.value(QStringLiteral("pixelGrid"), true).toBool());
    form->addRow(QString(), pixelGrid);
    auto *touch = new QComboBox;
    touch->addItems({QCoreApplication::translate("Dialogs", "Follow system"), QCoreApplication::translate("Dialogs", "Always"), QCoreApplication::translate("Dialogs", "Never")});
    const QString t = s.value(QStringLiteral("touch"), QStringLiteral("auto")).toString();
    touch->setCurrentIndex(t == QLatin1String("on") ? 1 : t == QLatin1String("off") ? 2 : 0);
    form->addRow(QCoreApplication::translate("Dialogs", "Touch-size controls"), touch);
    root->addLayout(form);
    root->addWidget(caption(QCoreApplication::translate("Dialogs", "This computer has %1 of memory. Touch-size changes apply after restarting.").arg(formatBytes(ram * 1024 * 1024)), &dlg));
    root->addWidget(buttons(&dlg, QCoreApplication::translate("Dialogs", "Save")));
    if (dlg.exec() != QDialog::Accepted) {
        return;
    }
    s.setValue(QStringLiteral("historyMB"), history->value());
    s.setValue(QStringLiteral("autosaveMinutes"), autosave->value());
    s.setValue(QStringLiteral("quality"), quality->value());
    s.setValue(QStringLiteral("pixelGrid"), pixelGrid->isChecked());
    static const char *touchKeys[] = {"auto", "on", "off"};
    s.setValue(QStringLiteral("touch"), QString::fromLatin1(touchKeys[touch->currentIndex()]));
}

void about(QWidget *parent)
{
    QDialog dlg(parent);
    setupDialog(&dlg, QCoreApplication::translate("Dialogs", "About KwickPhoto"));
    auto *root = mainLayout(&dlg);
    root->setSpacing(10);
    auto *icon = new QLabel;
    QIcon themed = QIcon::fromTheme(QStringLiteral("kwick-photo"));
    QPixmap pm = themed.isNull() ? Theme::instance()->pixmap(QStringLiteral("image"), 96, Theme::instance()->accent()) : themed.pixmap(96, 96);
    icon->setPixmap(pm);
    icon->setAlignment(Qt::AlignCenter);
    root->addWidget(icon);
    auto *name = new QLabel(QStringLiteral("KwickPhoto"));
    QFont f = name->font();
    f.setPointSizeF(f.pointSizeF() * 1.6);
    f.setWeight(QFont::DemiBold);
    name->setFont(f);
    name->setAlignment(Qt::AlignCenter);
    root->addWidget(name);
    auto *version = caption(QCoreApplication::translate("Dialogs", "Version %1").arg(QStringLiteral("1.0")), &dlg);
    version->setAlignment(Qt::AlignCenter);
    root->addWidget(version);
    auto *desc = new QLabel(QCoreApplication::translate("Dialogs", "A fast layered image editor for KwickOS."));
    desc->setAlignment(Qt::AlignCenter);
    desc->setWordWrap(true);
    root->addWidget(desc);
    QStringList labels;
    for (const QByteArray &fmt : io::exportFormats()) {
        labels.append(io::formatLabel(fmt));
    }
    auto *formats = caption(QCoreApplication::translate("Dialogs", "Saves OpenRaster layered files and exports %1. Opens PSD files with their layers.").arg(labels.join(QStringLiteral(", "))), &dlg);
    formats->setWordWrap(true);
    formats->setAlignment(Qt::AlignCenter);
    formats->setMaximumWidth(360);
    root->addWidget(formats);
    auto *license = caption(QCoreApplication::translate("Dialogs", "MIT License · Copyright © 2026 Carsen Klock"), &dlg);
    license->setAlignment(Qt::AlignCenter);
    root->addWidget(license);
    auto *box = new QDialogButtonBox(QDialogButtonBox::Close, &dlg);
    QObject::connect(box, &QDialogButtonBox::rejected, &dlg, &QDialog::reject);
    root->addWidget(box);
    dlg.exec();
}

}
