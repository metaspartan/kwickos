#include "kwickdeco.h"

#include <KConfigGroup>
#include <KPluginFactory>
#include <KSharedConfig>

#include <QDir>
#include <QFile>
#include <QFont>
#include <QFontMetricsF>
#include <QImage>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QRadialGradient>
#include <QStandardPaths>
#include <QTextStream>
#include <QVariantMap>

#include <algorithm>
#include <cmath>

namespace
{

QString readKwickKey(const QString &fileName, const QString &key)
{
    const QString path = QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation)
        + QStringLiteral("/kwick/") + fileName;
    QFile f(path);
    if (!f.open(QIODevice::ReadOnly | QIODevice::Text)) {
        return {};
    }
    QTextStream in(&f);
    while (!in.atEnd()) {
        const QString line = in.readLine().trimmed();
        const int eq = line.indexOf(QLatin1Char('='));
        if (eq > 0 && line.left(eq).trimmed() == key) {
            return line.mid(eq + 1).trimmed();
        }
    }
    return {};
}

std::shared_ptr<KDecoration3::DecorationShadow> makeShadow(bool active, bool efficient)
{
    const int radius = efficient ? 6 : (active ? 28 : 16);
    const int offsetY = efficient ? 2 : (active ? 8 : 4);
    const int padLeft = radius;
    const int padRight = radius;
    const int padTop = std::max(4, radius - offsetY);
    const int padBottom = radius + offsetY;
    const int innerW = 32;
    const int innerH = 32;
    const int imgW = padLeft + innerW + padRight;
    const int imgH = padTop + innerH + padBottom;

    QImage img(imgW, imgH, QImage::Format_ARGB32_Premultiplied);
    img.fill(Qt::transparent);

    const qreal maxAlpha = efficient ? (active ? 42.0 : 24.0) : (active ? 112.0 : 58.0);
    const qreal cornerR = 10.0;
    const qreal left = padLeft;
    const qreal top = padTop;
    const qreal right = padLeft + innerW;
    const qreal bottom = padTop + innerH;

    for (int y = 0; y < imgH; ++y) {
        QRgb *row = reinterpret_cast<QRgb *>(img.scanLine(y));
        const qreal py = y + 0.5 - offsetY * 0.5;
        for (int x = 0; x < imgW; ++x) {
            const qreal px = x + 0.5;
            const qreal cx = std::clamp(px, left + cornerR, right - cornerR);
            const qreal cy = std::clamp(py, top + cornerR, bottom - cornerR);
            const qreal dx = px - cx;
            const qreal dy = py - cy;
            const qreal dist = std::sqrt(dx * dx + dy * dy) - cornerR;
            if (dist <= 0.0) {
                continue;
            }
            if (dist >= radius) {
                continue;
            }
            const qreal t = 1.0 - dist / static_cast<qreal>(radius);
            const int a = std::clamp(static_cast<int>(std::round(maxAlpha * t * t * t)), 0, 255);
            row[x] = qPremultiply(qRgba(0, 0, 0, a));
        }
    }

    auto shadow = std::make_shared<KDecoration3::DecorationShadow>();
    shadow->setShadow(img);
    shadow->setInnerShadowRect(QRectF(padLeft, padTop, innerW, innerH));
    shadow->setPadding(QMarginsF(padLeft, padTop, padRight, padBottom));
    return shadow;
}

std::shared_ptr<KDecoration3::DecorationShadow> cachedShadow(bool active, bool efficient)
{
    static std::shared_ptr<KDecoration3::DecorationShadow> stdActive;
    static std::shared_ptr<KDecoration3::DecorationShadow> stdInactive;
    static std::shared_ptr<KDecoration3::DecorationShadow> effActive;
    static std::shared_ptr<KDecoration3::DecorationShadow> effInactive;

    auto &slot = efficient ? (active ? effActive : effInactive) : (active ? stdActive : stdInactive);
    if (!slot) {
        slot = makeShadow(active, efficient);
    }
    return slot;
}

}

KwickButton::KwickButton(KDecoration3::DecorationButtonType type, KwickDecoration *decoration, QObject *parent)
    : KDecoration3::DecorationButton(type, decoration, parent)
{
    connect(this, &KDecoration3::DecorationButton::hoveredChanged, decoration, &KwickDecoration::updateGroupHover);
    connect(this, &KDecoration3::DecorationButton::pressedChanged, this, [this]() { update(); });
    connect(this, &KDecoration3::DecorationButton::checkedChanged, this, [this]() { update(); });
}

KDecoration3::DecorationButton *KwickButton::create(KDecoration3::DecorationButtonType type, KDecoration3::Decoration *decoration, QObject *parent)
{
    auto *deco = qobject_cast<KwickDecoration *>(decoration);
    if (!deco) {
        return nullptr;
    }
    return new KwickButton(type, deco, parent);
}

void KwickButton::paint(QPainter *painter, const QRectF &repaintArea)
{
    Q_UNUSED(repaintArea)
    if (!isVisible()) {
        return;
    }
    auto *deco = qobject_cast<KwickDecoration *>(decoration());
    if (!deco) {
        return;
    }
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);
    if (deco->isRedmond()) {
        paintRedmond(painter, geometry());
    } else {
        paintCupertino(painter, geometry());
    }
    painter->restore();
}

void KwickButton::paintCupertino(QPainter *painter, const QRectF &r)
{
    auto *deco = qobject_cast<KwickDecoration *>(decoration());
    const bool active = deco->window()->isActive();
    const bool light = deco->isLight();
    const bool groupHot = deco->isLeftGroupHovered() || isHovered() || isPressed();
    const bool trafficType = type() == KDecoration3::DecorationButtonType::Close
        || type() == KDecoration3::DecorationButtonType::Minimize
        || type() == KDecoration3::DecorationButtonType::Maximize;

    if (!trafficType) {
        const QColor fg = active
            ? (light ? QColor(45, 45, 50) : QColor(220, 220, 226))
            : (light ? QColor(145, 145, 152) : QColor(110, 110, 118));
        if (isHovered() || isPressed()) {
            const qreal d = deco->isTouch() ? 22.0 : 18.0;
            const QRectF pill(r.center().x() - d * 0.5, r.center().y() - d * 0.5, d, d);
            painter->setPen(Qt::NoPen);
            painter->setBrush(light ? QColor(0, 0, 0, isPressed() ? 28 : 16) : QColor(255, 255, 255, isPressed() ? 36 : 20));
            painter->drawEllipse(pill);
        }
        paintGenericGlyph(painter, r, fg);
        return;
    }

    const qreal d = deco->isTouch() ? 14.0 : 12.0;
    const QRectF dot(r.center().x() - d * 0.5, r.center().y() - d * 0.5, d, d);

    QColor fill;
    QColor rim;
    QColor glyph;

    if (!isEnabled()) {
        fill = light ? QColor(214, 214, 218) : QColor(62, 62, 68);
        rim = light ? QColor(196, 196, 202) : QColor(76, 76, 84);
    } else if (!active && !groupHot) {
        fill = light ? QColor(208, 208, 213) : QColor(72, 72, 78);
        rim = light ? QColor(188, 188, 194) : QColor(88, 88, 96);
    } else {
        switch (type()) {
        case KDecoration3::DecorationButtonType::Close:
            fill = isPressed() ? QColor(191, 71, 65) : QColor(255, 95, 87);
            rim = QColor(224, 68, 62);
            glyph = QColor(77, 0, 0, 220);
            break;
        case KDecoration3::DecorationButtonType::Minimize:
            fill = isPressed() ? QColor(191, 141, 34) : QColor(254, 188, 46);
            rim = QColor(222, 161, 35);
            glyph = QColor(92, 59, 0, 220);
            break;
        case KDecoration3::DecorationButtonType::Maximize:
            fill = isPressed() ? QColor(30, 150, 48) : QColor(40, 200, 64);
            rim = QColor(26, 171, 41);
            glyph = QColor(0, 77, 0, 220);
            break;
        default:
            break;
        }
    }

    painter->setPen(QPen(rim, 0.6));
    painter->setBrush(fill);
    painter->drawEllipse(dot);

    if (isEnabled() && groupHot && glyph.isValid()) {
        const QPointF c = dot.center();
        const qreal half = d * 0.23;
        if (type() == KDecoration3::DecorationButtonType::Close) {
            QPen p(glyph, 1.35, Qt::SolidLine, Qt::RoundCap);
            painter->setPen(p);
            painter->drawLine(QPointF(c.x() - half, c.y() - half), QPointF(c.x() + half, c.y() + half));
            painter->drawLine(QPointF(c.x() + half, c.y() - half), QPointF(c.x() - half, c.y() + half));
        } else if (type() == KDecoration3::DecorationButtonType::Minimize) {
            QPen p(glyph, 1.45, Qt::SolidLine, Qt::RoundCap);
            painter->setPen(p);
            painter->drawLine(QPointF(c.x() - half - 0.4, c.y()), QPointF(c.x() + half + 0.4, c.y()));
        } else if (type() == KDecoration3::DecorationButtonType::Maximize) {
            painter->setPen(Qt::NoPen);
            painter->setBrush(glyph);
            const qreal s = d * 0.25;
            if (isChecked()) {
                QPainterPath t1;
                t1.moveTo(c.x() - 0.5, c.y() - 0.5);
                t1.lineTo(c.x() - s - 0.6, c.y() - 0.5);
                t1.lineTo(c.x() - 0.5, c.y() - s - 0.6);
                t1.closeSubpath();
                QPainterPath t2;
                t2.moveTo(c.x() + 0.5, c.y() + 0.5);
                t2.lineTo(c.x() + s + 0.6, c.y() + 0.5);
                t2.lineTo(c.x() + 0.5, c.y() + s + 0.6);
                t2.closeSubpath();
                painter->drawPath(t1);
                painter->drawPath(t2);
            } else {
                QPainterPath t1;
                t1.moveTo(c.x() - s, c.y() - s);
                t1.lineTo(c.x() + s * 0.45, c.y() - s);
                t1.lineTo(c.x() - s, c.y() + s * 0.45);
                t1.closeSubpath();
                QPainterPath t2;
                t2.moveTo(c.x() + s, c.y() + s);
                t2.lineTo(c.x() - s * 0.45, c.y() + s);
                t2.lineTo(c.x() + s, c.y() - s * 0.45);
                t2.closeSubpath();
                painter->drawPath(t1);
                painter->drawPath(t2);
            }
        }
    }
}

void KwickButton::paintRedmond(QPainter *painter, const QRectF &r)
{
    auto *deco = qobject_cast<KwickDecoration *>(decoration());
    const bool active = deco->window()->isActive();
    const bool light = deco->isLight();
    const bool closeBtn = type() == KDecoration3::DecorationButtonType::Close;

    if (isEnabled() && (isHovered() || isPressed())) {
        painter->setPen(Qt::NoPen);
        if (closeBtn) {
            painter->setBrush(isPressed() ? QColor(178, 38, 26) : QColor(196, 43, 28));
        } else if (light) {
            painter->setBrush(QColor(0, 0, 0, isPressed() ? 26 : 14));
        } else {
            painter->setBrush(QColor(255, 255, 255, isPressed() ? 32 : 18));
        }
        painter->drawRect(r);
    }

    QColor fg = closeBtn && (isHovered() || isPressed())
        ? QColor(255, 255, 255)
        : (active
            ? (light ? QColor(32, 32, 36) : QColor(232, 232, 238))
            : (light ? QColor(140, 140, 148) : QColor(116, 116, 124)));
    if (!isEnabled()) {
        fg.setAlpha(90);
    }

    const QPointF c = r.center();
    QPen pen(fg, 1.15, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    painter->setPen(pen);
    painter->setBrush(Qt::NoBrush);

    switch (type()) {
    case KDecoration3::DecorationButtonType::Close:
        painter->drawLine(QPointF(c.x() - 4.5, c.y() - 4.5), QPointF(c.x() + 4.5, c.y() + 4.5));
        painter->drawLine(QPointF(c.x() + 4.5, c.y() - 4.5), QPointF(c.x() - 4.5, c.y() + 4.5));
        break;
    case KDecoration3::DecorationButtonType::Minimize:
        painter->drawLine(QPointF(c.x() - 4.5, c.y() + 0.5), QPointF(c.x() + 4.5, c.y() + 0.5));
        break;
    case KDecoration3::DecorationButtonType::Maximize:
        if (isChecked()) {
            painter->drawRect(QRectF(c.x() - 4.5, c.y() - 2.5, 7.0, 7.0));
            painter->drawLine(QPointF(c.x() - 2.5, c.y() - 4.5), QPointF(c.x() + 4.5, c.y() - 4.5));
            painter->drawLine(QPointF(c.x() + 4.5, c.y() - 4.5), QPointF(c.x() + 4.5, c.y() + 2.5));
        } else {
            painter->drawRect(QRectF(c.x() - 4.5, c.y() - 4.5, 9.0, 9.0));
        }
        break;
    default:
        paintGenericGlyph(painter, r, fg);
        break;
    }
}

void KwickButton::paintGenericGlyph(QPainter *painter, const QRectF &r, const QColor &fg)
{
    const QPointF c = r.center();
    QPen pen(fg, 1.25, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    painter->setPen(pen);
    painter->setBrush(Qt::NoBrush);

    switch (type()) {
    case KDecoration3::DecorationButtonType::Menu:
    case KDecoration3::DecorationButtonType::ApplicationMenu:
        painter->drawLine(QPointF(c.x() - 4.5, c.y() - 3.0), QPointF(c.x() + 4.5, c.y() - 3.0));
        painter->drawLine(QPointF(c.x() - 4.5, c.y()), QPointF(c.x() + 4.5, c.y()));
        painter->drawLine(QPointF(c.x() - 4.5, c.y() + 3.0), QPointF(c.x() + 4.5, c.y() + 3.0));
        break;
    case KDecoration3::DecorationButtonType::OnAllDesktops:
        if (isChecked()) {
            painter->setBrush(fg);
        }
        painter->drawEllipse(QRectF(c.x() - 3.2, c.y() - 3.2, 6.4, 6.4));
        break;
    case KDecoration3::DecorationButtonType::KeepAbove:
        painter->drawLine(QPointF(c.x() - 4.0, c.y() + 2.0), QPointF(c.x(), c.y() - 2.5));
        painter->drawLine(QPointF(c.x(), c.y() - 2.5), QPointF(c.x() + 4.0, c.y() + 2.0));
        break;
    case KDecoration3::DecorationButtonType::KeepBelow:
        painter->drawLine(QPointF(c.x() - 4.0, c.y() - 2.0), QPointF(c.x(), c.y() + 2.5));
        painter->drawLine(QPointF(c.x(), c.y() + 2.5), QPointF(c.x() + 4.0, c.y() - 2.0));
        break;
    case KDecoration3::DecorationButtonType::Shade:
        painter->drawLine(QPointF(c.x() - 4.5, c.y() - 3.0), QPointF(c.x() + 4.5, c.y() - 3.0));
        painter->drawLine(QPointF(c.x() - 3.5, c.y() + 2.0), QPointF(c.x(), c.y() - 1.0));
        painter->drawLine(QPointF(c.x(), c.y() - 1.0), QPointF(c.x() + 3.5, c.y() + 2.0));
        break;
    case KDecoration3::DecorationButtonType::ContextHelp:
        painter->drawArc(QRectF(c.x() - 2.6, c.y() - 4.5, 5.2, 5.0), 0, 210 * 16);
        painter->drawLine(QPointF(c.x(), c.y() + 0.5), QPointF(c.x(), c.y() + 2.0));
        painter->drawPoint(QPointF(c.x(), c.y() + 4.2));
        break;
    default:
        break;
    }
}

KwickDecoration::KwickDecoration(QObject *parent, const QVariantList &args)
    : KDecoration3::Decoration(parent, args)
{
    loadTheme(args);
    loadKwickPrefs();
}

void KwickDecoration::loadTheme(const QVariantList &args)
{
    QString theme;
    for (const QVariant &v : args) {
        if (v.canConvert<QVariantMap>()) {
            const QVariantMap map = v.toMap();
            const QString t = map.value(QStringLiteral("theme")).toString();
            if (!t.isEmpty()) {
                theme = t;
                break;
            }
        }
    }
    if (theme.isEmpty()) {
        const auto cfg = KSharedConfig::openConfig(QStringLiteral("kwinrc"));
        const KConfigGroup grp(cfg, QStringLiteral("org.kde.kdecoration2"));
        theme = grp.readEntry(QStringLiteral("theme"), QStringLiteral("KwickCupertino"));
    }
    m_theme = theme;
    m_redmond = theme.contains(QLatin1String("Redmond"), Qt::CaseInsensitive);
    if (theme.contains(QLatin1String("Light"), Qt::CaseInsensitive)) {
        m_light = true;
        m_autoLight = false;
    } else if (theme.contains(QLatin1String("Dark"), Qt::CaseInsensitive)
               || theme.compare(QLatin1String("KwickCupertino"), Qt::CaseInsensitive) == 0
               || theme.compare(QLatin1String("KwickRedmond"), Qt::CaseInsensitive) == 0) {
        m_light = false;
        m_autoLight = false;
    } else {
        m_autoLight = true;
    }
}

void KwickDecoration::loadKwickPrefs()
{
    const QString eff = readKwickKey(QStringLiteral("performance"), QStringLiteral("efficient"));
    const QString ren = readKwickKey(QStringLiteral("performance"), QStringLiteral("render"));
    m_efficient = (eff == QLatin1String("true") || eff == QLatin1String("1") || ren == QLatin1String("software"));

    const QString targets = readKwickKey(QStringLiteral("touch"), QStringLiteral("targets"));
    const QString tablet = readKwickKey(QStringLiteral("touch"), QStringLiteral("tablet"));
    m_touch = (targets == QLatin1String("true") || targets == QLatin1String("on")
               || tablet == QLatin1String("true") || tablet == QLatin1String("on"));
}

qreal KwickDecoration::titleHeight() const
{
    const QFontMetricsF fm(settings()->font());
    const qreal base = m_touch ? 36.0 : (m_redmond ? 32.0 : 30.0);
    return std::max(base, std::ceil(fm.height()) + 12.0);
}

bool KwickDecoration::isMaximizedFlat() const
{
    const auto *w = window();
    return w->isMaximized() || (w->adjacentScreenEdges() != Qt::Edges());
}

QColor KwickDecoration::titleBarColor() const
{
    const bool active = window()->isActive();
    if (m_redmond) {
        if (m_light) {
            return active ? QColor(243, 243, 246) : QColor(232, 232, 236);
        }
        return active ? QColor(32, 32, 36) : QColor(25, 25, 29);
    }
    if (m_light) {
        return active ? QColor(240, 240, 243) : QColor(228, 228, 232);
    }
    return active ? QColor(36, 36, 40) : QColor(27, 27, 31);
}

QColor KwickDecoration::titleTextColor() const
{
    const bool active = window()->isActive();
    if (m_light) {
        return active ? QColor(29, 29, 31) : QColor(134, 134, 139);
    }
    return active ? QColor(234, 234, 239) : QColor(120, 120, 128);
}

bool KwickDecoration::init()
{
    auto *w = window();
    if (m_autoLight) {
        m_light = w->color(KDecoration3::ColorGroup::Active, KDecoration3::ColorRole::TitleBar).lightnessF() > 0.5;
    }

    m_leftButtons = new KDecoration3::DecorationButtonGroup(
        KDecoration3::DecorationButtonGroup::Position::Left, this, &KwickButton::create);
    m_rightButtons = new KDecoration3::DecorationButtonGroup(
        KDecoration3::DecorationButtonGroup::Position::Right, this, &KwickButton::create);

    connect(w, &KDecoration3::DecoratedWindow::widthChanged, this, [this]() {
        updateButtonsGeometry();
        update();
    });
    connect(w, &KDecoration3::DecoratedWindow::activeChanged, this, [this]() {
        updateShadow();
        update();
    });
    connect(w, &KDecoration3::DecoratedWindow::captionChanged, this, [this]() { update(); });
    connect(w, &KDecoration3::DecoratedWindow::maximizedChanged, this, [this]() {
        updateBorders();
        updateButtonsGeometry();
        updateShadow();
        update();
    });
    connect(w, &KDecoration3::DecoratedWindow::adjacentScreenEdgesChanged, this, [this]() {
        updateBorders();
        updateButtonsGeometry();
        updateShadow();
        update();
    });
    connect(w, &KDecoration3::DecoratedWindow::paletteChanged, this, [this]() {
        if (m_autoLight) {
            m_light = window()->color(KDecoration3::ColorGroup::Active, KDecoration3::ColorRole::TitleBar).lightnessF() > 0.5;
            update();
        }
    });

    auto s = settings();
    connect(s.get(), &KDecoration3::DecorationSettings::reconfigured, this, &KwickDecoration::reconfigure);
    connect(s.get(), &KDecoration3::DecorationSettings::fontChanged, this, &KwickDecoration::reconfigure);
    connect(s.get(), &KDecoration3::DecorationSettings::decorationButtonsLeftChanged, this, [this]() {
        updateButtonsGeometry();
        update();
    });
    connect(s.get(), &KDecoration3::DecorationSettings::decorationButtonsRightChanged, this, [this]() {
        updateButtonsGeometry();
        update();
    });

    connect(m_rightButtons, &KDecoration3::DecorationButtonGroup::geometryChanged, this, [this]() {
        const qreal sidePad = m_redmond ? 0.0 : 10.0;
        const qreal rw = m_rightButtons->geometry().width();
        m_rightButtons->setPos(QPointF(std::max(0.0, size().width() - rw - sidePad), 0.0));
    });

    updateBorders();
    updateButtonsGeometry();
    updateShadow();
    return true;
}

void KwickDecoration::reconfigure()
{
    loadTheme({});
    if (m_autoLight) {
        m_light = window()->color(KDecoration3::ColorGroup::Active, KDecoration3::ColorRole::TitleBar).lightnessF() > 0.5;
    }
    loadKwickPrefs();
    updateBorders();
    updateButtonsGeometry();
    updateShadow();
    update();
}

void KwickDecoration::updateBorders()
{
    const qreal th = titleHeight();
    const bool flat = isMaximizedFlat();
    setBorders(QMarginsF(0.0, th, 0.0, 0.0));
    setResizeOnlyBorders(flat ? QMarginsF(0.0, 0.0, 0.0, 0.0) : QMarginsF(6.0, 4.0, 6.0, 6.0));
    setTitleBar(QRectF(0.0, 0.0, size().width(), th));
    setOpaque(flat);
}

void KwickDecoration::updateButtonsGeometry()
{
    const qreal th = titleHeight();
    setTitleBar(QRectF(0.0, 0.0, size().width(), th));

    const qreal btnW = m_redmond ? (m_touch ? 46.0 : 40.0) : (m_touch ? 22.0 : 18.0);
    const qreal spacing = m_redmond ? 0.0 : (m_touch ? 4.0 : 2.0);
    const qreal sidePad = m_redmond ? 0.0 : 10.0;

    if (m_leftButtons) {
        m_leftButtons->setSpacing(spacing);
        for (auto *btn : m_leftButtons->buttons()) {
            btn->setGeometry(QRectF(QPointF(0.0, 0.0), QSizeF(btnW, th)));
        }
        m_leftButtons->setPos(QPointF(sidePad, 0.0));
    }
    if (m_rightButtons) {
        m_rightButtons->setSpacing(spacing);
        for (auto *btn : m_rightButtons->buttons()) {
            btn->setGeometry(QRectF(QPointF(0.0, 0.0), QSizeF(btnW, th)));
        }
        const qreal rw = m_rightButtons->geometry().width();
        m_rightButtons->setPos(QPointF(std::max(0.0, size().width() - rw - sidePad), 0.0));
    }
}

void KwickDecoration::updateShadow()
{
    if (isMaximizedFlat()) {
        setShadow(nullptr);
        return;
    }
    setShadow(cachedShadow(window()->isActive(), m_efficient));
}

void KwickDecoration::updateGroupHover()
{
    bool hot = false;
    if (m_leftButtons) {
        for (const auto *btn : m_leftButtons->buttons()) {
            if (btn->isVisible() && (btn->isHovered() || btn->isPressed())) {
                hot = true;
                break;
            }
        }
    }
    if (hot != m_leftGroupHovered) {
        m_leftGroupHovered = hot;
        if (m_leftButtons) {
            update(m_leftButtons->geometry().adjusted(-4, -4, 4, 4));
        }
    }
}

void KwickDecoration::paint(QPainter *painter, const QRectF &repaintArea)
{
    const qreal th = borderTop();
    const qreal w = size().width();
    if (th <= 0.0 || w <= 0.0) {
        return;
    }

    const QRectF barRect(0.0, 0.0, w, th);
    if (!repaintArea.intersects(barRect)) {
        return;
    }

    const bool flat = isMaximizedFlat();
    const qreal r = flat ? 0.0 : (m_redmond ? 8.0 : 10.0);

    painter->save();
    painter->setRenderHint(QPainter::Antialiasing, true);

    QPainterPath barPath;
    if (r > 0.0) {
        barPath.moveTo(0.0, th);
        barPath.lineTo(0.0, r);
        barPath.quadTo(0.0, 0.0, r, 0.0);
        barPath.lineTo(w - r, 0.0);
        barPath.quadTo(w, 0.0, w, r);
        barPath.lineTo(w, th);
        barPath.closeSubpath();
    } else {
        barPath.addRect(barRect);
    }

    painter->setPen(Qt::NoPen);
    painter->setBrush(titleBarColor());
    painter->drawPath(barPath);

    if (!flat) {
        painter->save();
        painter->setClipPath(barPath);
        const QColor topLine = m_light ? QColor(255, 255, 255, 210) : QColor(255, 255, 255, 22);
        painter->setPen(QPen(topLine, 1.0));
        painter->drawLine(QPointF(0.0, 0.5), QPointF(w, 0.5));
        painter->restore();

        const QColor edge = m_light ? QColor(0, 0, 0, 28) : QColor(255, 255, 255, 30);
        painter->setPen(QPen(edge, 1.0));
        painter->setBrush(Qt::NoBrush);
        QPainterPath rim;
        rim.moveTo(0.5, th);
        rim.lineTo(0.5, r);
        rim.quadTo(0.5, 0.5, r, 0.5);
        rim.lineTo(w - r, 0.5);
        rim.quadTo(w - 0.5, 0.5, w - 0.5, r);
        rim.lineTo(w - 0.5, th);
        painter->drawPath(rim);
    }

    const QColor divider = m_light ? QColor(0, 0, 0, 28) : QColor(0, 0, 0, 115);
    painter->setPen(QPen(divider, 1.0));
    painter->drawLine(QPointF(0.0, th - 0.5), QPointF(w, th - 0.5));

    const qreal leftUsed = m_leftButtons ? (m_leftButtons->geometry().right() + 10.0) : 12.0;
    const qreal rightUsed = m_rightButtons && !m_rightButtons->buttons().isEmpty()
        ? (w - m_rightButtons->geometry().left() + 10.0)
        : 12.0;

    QFont font = settings()->font();
    if (!m_redmond) {
        font.setWeight(QFont::DemiBold);
    }
    painter->setFont(font);
    painter->setPen(titleTextColor());

    QRectF textRect;
    Qt::Alignment align = Qt::AlignVCenter;
    if (m_redmond) {
        textRect = QRectF(leftUsed, 0.0, std::max(0.0, w - leftUsed - rightUsed), th);
        align |= Qt::AlignLeft;
    } else {
        const qreal pad = std::max(leftUsed, rightUsed);
        if (w - 2.0 * pad >= 60.0) {
            textRect = QRectF(pad, 0.0, w - 2.0 * pad, th);
            align |= Qt::AlignHCenter;
        } else {
            textRect = QRectF(leftUsed, 0.0, std::max(0.0, w - leftUsed - rightUsed), th);
            align |= Qt::AlignLeft;
        }
    }

    if (textRect.width() > 8.0) {
        const QFontMetricsF fm(font);
        const QString elided = fm.elidedText(window()->caption(), Qt::ElideRight, textRect.width());
        painter->drawText(textRect, static_cast<int>(align), elided);
    }

    if (m_leftButtons) {
        m_leftButtons->paint(painter, repaintArea);
    }
    if (m_rightButtons) {
        m_rightButtons->paint(painter, repaintArea);
    }

    painter->restore();
}

KwickThemeProvider::KwickThemeProvider(QObject *parent, const QVariantList &args)
    : KDecoration3::DecorationThemeProvider(parent)
{
    Q_UNUSED(args)
}

QList<KDecoration3::DecorationThemeMetaData> KwickThemeProvider::themes() const
{
    auto make = [](const QString &id, const QString &name) {
        KDecoration3::DecorationThemeMetaData m;
        m.setPluginId(QStringLiteral("org.kwickos.deco"));
        m.setThemeName(id);
        m.setVisibleName(name);
        m.setBorderSize(KDecoration3::BorderSize::None);
        return m;
    };
    return {
        make(QStringLiteral("KwickCupertino"), QStringLiteral("KwickOS Cupertino Dark")),
        make(QStringLiteral("KwickCupertinoLight"), QStringLiteral("KwickOS Cupertino Light")),
        make(QStringLiteral("KwickRedmond"), QStringLiteral("KwickOS Redmond Dark")),
        make(QStringLiteral("KwickRedmondLight"), QStringLiteral("KwickOS Redmond Light")),
    };
}

K_PLUGIN_FACTORY_WITH_JSON(KwickDecoFactory, "kwickdeco.json",
    registerPlugin<KwickDecoration>();
    registerPlugin<KwickThemeProvider>();
)

#include "kwickdeco.moc"
