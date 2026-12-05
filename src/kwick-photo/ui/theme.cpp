#include "theme.h"

#include <QApplication>
#include <QEvent>
#include <QFile>
#include <QPainter>
#include <QSettings>
#include <QStandardPaths>
#include <QStyle>
#include <QSvgRenderer>
#include <QWidget>

namespace kp {

namespace {

QColor mixColor(const QColor &a, const QColor &b, qreal t)
{
    return QColor::fromRgbF(a.redF() + (b.redF() - a.redF()) * t, a.greenF() + (b.greenF() - a.greenF()) * t, a.blueF() + (b.blueF() - a.blueF()) * t,
                            a.alphaF() + (b.alphaF() - a.alphaF()) * t);
}

}

Theme *Theme::instance()
{
    static Theme *theme = new Theme(qApp);
    return theme;
}

Theme::Theme(QObject *parent)
    : QObject(parent)
{
    detect();
    qApp->installEventFilter(this);
}

void Theme::detect()
{
    const QString forced = qEnvironmentVariable("KWICK_PHOTO_LAYOUT").toLower();
    QString style = QApplication::style() ? QApplication::style()->name().toLower() : QString();
    if (forced == QLatin1String("cupertino") || (forced.isEmpty() && style.contains(QLatin1String("cupertino")))) {
        m_layout = Layout::Cupertino;
    } else if (forced == QLatin1String("redmond") || (forced.isEmpty() && (style.contains(QLatin1String("redmond")) || style.contains(QLatin1String("kwickfluent"))))) {
        m_layout = Layout::Redmond;
    } else {
        m_layout = Layout::Helsinki;
    }
    const QString env = qEnvironmentVariable("KWICK_TOUCH");
    const QString kwickDir = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick");
    if (env == QLatin1String("on") || env == QLatin1String("large")) {
        m_touch = true;
        m_large = env == QLatin1String("large");
    } else if (env == QLatin1String("off")) {
        m_touch = false;
        m_large = false;
    } else {
        QSettings settings(kwickDir + QStringLiteral("/touch"), QSettings::IniFormat);
        const QString targets = settings.value(QStringLiteral("targets"), QStringLiteral("auto")).toString();
        const bool tabletNow = settings.value(QStringLiteral("tabletnow")).toString() == QLatin1String("yes");
        m_touch = targets == QLatin1String("on") || (targets == QLatin1String("auto") && tabletNow);
        m_large = settings.value(QStringLiteral("size")).toString() == QLatin1String("large");
    }
    QSettings perf(kwickDir + QStringLiteral("/performance"), QSettings::IniFormat);
    m_efficient = perf.value(QStringLiteral("efficient")).toString() == QLatin1String("true");
    QSettings a11y(kwickDir + QStringLiteral("/a11y"), QSettings::IniFormat);
    m_reduceMotion = a11y.value(QStringLiteral("motion")).toString() == QLatin1String("reduced");
}

bool Theme::dark() const
{
    const QColor w = qApp->palette().color(QPalette::Window);
    return w.lightnessF() < 0.45;
}

int Theme::target() const
{
    if (!m_touch) {
        return 28;
    }
    return m_large ? 52 : 44;
}

int Theme::toolButton() const
{
    if (!m_touch) {
        return 34;
    }
    return m_large ? 52 : 44;
}

int Theme::iconSize() const
{
    return m_touch ? 22 : 18;
}

int Theme::rowHeight() const
{
    if (!m_touch) {
        return 44;
    }
    return m_large ? 60 : 54;
}

int Theme::radius() const
{
    switch (m_layout) {
    case Layout::Cupertino:
        return 7;
    case Layout::Redmond:
        return 4;
    case Layout::Helsinki:
        return 5;
    }
    return 6;
}

QColor Theme::text() const
{
    return qApp->palette().color(QPalette::WindowText);
}

QColor Theme::secondaryText() const
{
    return mixColor(text(), qApp->palette().color(QPalette::Window), 0.42);
}

QColor Theme::accent() const
{
    return qApp->palette().color(QPalette::Highlight);
}

QColor Theme::accentText() const
{
    return qApp->palette().color(QPalette::HighlightedText);
}

QColor Theme::panel() const
{
    return qApp->palette().color(QPalette::Window);
}

QColor Theme::panelAlt() const
{
    const QColor w = panel();
    return dark() ? w.lighter(112) : w.darker(104);
}

QColor Theme::separator() const
{
    QColor c = text();
    c.setAlphaF(dark() ? 0.14 : 0.12);
    return c;
}

QColor Theme::canvasBackground() const
{
    if (dark()) {
        return mixColor(panel(), QColor(0, 0, 0), 0.38);
    }
    return mixColor(panel(), QColor(0, 0, 0), 0.10);
}

QColor Theme::hover() const
{
    QColor c = text();
    c.setAlphaF(dark() ? 0.10 : 0.07);
    return c;
}

QColor Theme::selected() const
{
    QColor c = accent();
    c.setAlphaF(dark() ? 0.32 : 0.18);
    return c;
}

QColor Theme::control() const
{
    QColor c = text();
    c.setAlphaF(dark() ? 0.12 : 0.08);
    return c;
}

QPixmap Theme::pixmap(const QString &name, int size, const QColor &color) const
{
    QFile file(QStringLiteral(":/kp/icons/%1.svg").arg(name));
    if (!file.open(QIODevice::ReadOnly)) {
        return QPixmap();
    }
    QByteArray svg = file.readAll();
    svg.replace("currentColor", color.name(QColor::HexRgb).toLatin1());
    QSvgRenderer renderer(svg);
    const qreal dpr = qApp->devicePixelRatio();
    QImage img(QSize(size, size) * dpr, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);
    {
        QPainter p(&img);
        p.setRenderHint(QPainter::Antialiasing);
        renderer.render(&p, QRectF(0, 0, img.width(), img.height()));
        if (color.alpha() < 255) {
            p.setCompositionMode(QPainter::CompositionMode_DestinationIn);
            p.fillRect(img.rect(), QColor(0, 0, 0, color.alpha()));
        }
    }
    QPixmap pm = QPixmap::fromImage(img);
    pm.setDevicePixelRatio(dpr);
    return pm;
}

QIcon Theme::icon(const QString &name) const
{
    auto it = m_icons.constFind(name);
    if (it != m_icons.constEnd()) {
        return *it;
    }
    QIcon icon;
    QColor disabled = text();
    disabled.setAlphaF(0.35);
    for (int s : {16, 18, 20, 22, 24, 32}) {
        icon.addPixmap(pixmap(name, s, text()), QIcon::Normal, QIcon::Off);
        icon.addPixmap(pixmap(name, s, m_layout == Layout::Cupertino ? accentText() : accent()), QIcon::Normal, QIcon::On);
        icon.addPixmap(pixmap(name, s, disabled), QIcon::Disabled, QIcon::Off);
        icon.addPixmap(pixmap(name, s, accentText()), QIcon::Selected, QIcon::Off);
        icon.addPixmap(pixmap(name, s, accentText()), QIcon::Selected, QIcon::On);
    }
    m_icons.insert(name, icon);
    return icon;
}

void Theme::refresh()
{
    m_icons.clear();
    detect();
    Q_EMIT changed();
}

bool Theme::eventFilter(QObject *watched, QEvent *event)
{
    if (watched == qApp && (event->type() == QEvent::ApplicationPaletteChange || event->type() == QEvent::StyleChange)) {
        refresh();
    }
    return QObject::eventFilter(watched, event);
}

QString Theme::styleSheet() const
{
    const QString sep = separator().name(QColor::HexArgb);
    const QString hov = hover().name(QColor::HexArgb);
    const QString sel = selected().name(QColor::HexArgb);
    const QString acc = accent().name(QColor::HexRgb);
    const QString accTxt = accentText().name(QColor::HexRgb);
    const QString pan = panel().name(QColor::HexRgb);
    const QString alt = panelAlt().name(QColor::HexRgb);
    const QString sec = secondaryText().name(QColor::HexArgb);
    const int r = radius();
    QString css;
    css += QStringLiteral("QMainWindow::separator { background: %1; width: 1px; height: 1px; }\n").arg(sep);
    css += QStringLiteral("QSplitter::handle { background: %1; }\n").arg(sep);
    css += QStringLiteral("QSplitter::handle:horizontal { width: 1px; }\n");
    css += QStringLiteral("QSplitter::handle:vertical { height: 1px; }\n");
    css += QStringLiteral("#ToolRail { background: %1; border-right: 1px solid %2; }\n").arg(pan, sep);
    css += QStringLiteral("#Sidebar { background: %1; }\n").arg(pan);
    css += QStringLiteral("#OptionsBar { background: %1; border-bottom: 1px solid %2; }\n").arg(pan, sep);
    css += QStringLiteral("#OptionsBar QLabel { color: %1; }\n").arg(sec);
    css += QStringLiteral("#PanelTitle { font-weight: 600; }\n");
    css += QStringLiteral("#Caption { color: %1; }\n").arg(sec);
    css += QStringLiteral("#ToolRail QToolButton { border: none; border-radius: %1px; padding: 0px; background: transparent; }\n").arg(r);
    css += QStringLiteral("#ToolRail QToolButton:hover { background: %1; }\n").arg(hov);
    if (m_layout == Layout::Cupertino) {
        css += QStringLiteral("#ToolRail QToolButton:checked { background: %1; }\n").arg(acc);
    } else {
        css += QStringLiteral("#ToolRail QToolButton:checked { background: %1; }\n").arg(sel);
    }
    css += QStringLiteral("#FlatButton { border: none; border-radius: %1px; padding: 3px; background: transparent; }\n").arg(r);
    css += QStringLiteral("#FlatButton:hover { background: %1; }\n").arg(hov);
    css += QStringLiteral("#FlatButton:checked { background: %1; }\n").arg(sel);
    css += QStringLiteral("#FlatButton:disabled { background: transparent; }\n");
    css += QStringLiteral("#DocTabs::tab { padding: 6px 14px; border: none; border-right: 1px solid %1; background: %2; }\n").arg(sep, alt);
    css += QStringLiteral("#DocTabs::tab:selected { background: %1; }\n").arg(pan);
    css += QStringLiteral("#DocStrip { background: %1; border-bottom: 1px solid %2; }\n").arg(alt, sep);
    css += QStringLiteral("#DocTabs { background: transparent; }\n");
    css += QStringLiteral("QStatusBar { background: %1; border-top: 1px solid %2; }\n").arg(pan, sep);
    css += QStringLiteral("QStatusBar QLabel { color: %1; padding: 0 6px; }\n").arg(sec);
    return css;
}

void Theme::applyTo(QWidget *window)
{
    if (window) {
        window->setStyleSheet(styleSheet());
    }
}

}
