#pragma once

#include <KDecoration3/DecoratedWindow>
#include <KDecoration3/Decoration>
#include <KDecoration3/DecorationButton>
#include <KDecoration3/DecorationButtonGroup>
#include <KDecoration3/DecorationSettings>
#include <KDecoration3/DecorationShadow>
#include <KDecoration3/DecorationThemeProvider>

#include <QColor>
#include <QList>
#include <QRectF>
#include <QString>
#include <QVariantList>

#include <memory>

class KwickDecoration;

class KwickButton : public KDecoration3::DecorationButton
{
    Q_OBJECT

public:
    explicit KwickButton(KDecoration3::DecorationButtonType type, KwickDecoration *decoration, QObject *parent = nullptr);
    static KDecoration3::DecorationButton *create(KDecoration3::DecorationButtonType type, KDecoration3::Decoration *decoration, QObject *parent);

    void paint(QPainter *painter, const QRectF &repaintArea) override;

private:
    void paintCupertino(QPainter *painter, const QRectF &r);
    void paintRedmond(QPainter *painter, const QRectF &r);
    void paintGenericGlyph(QPainter *painter, const QRectF &r, const QColor &fg);
};

class KwickDecoration : public KDecoration3::Decoration
{
    Q_OBJECT

public:
    explicit KwickDecoration(QObject *parent = nullptr, const QVariantList &args = QVariantList());
    ~KwickDecoration() override = default;

    bool init() override;
    void paint(QPainter *painter, const QRectF &repaintArea) override;

    bool isRedmond() const { return m_redmond; }
    bool isLight() const { return m_light; }
    bool isTouch() const { return m_touch; }
    bool isEfficient() const { return m_efficient; }
    bool isLeftGroupHovered() const { return m_leftGroupHovered; }
    qreal titleHeight() const;
    void updateGroupHover();

private:
    void loadTheme(const QVariantList &args);
    void loadKwickPrefs();
    void reconfigure();
    void updateButtonsGeometry();
    void updateBorders();
    void updateShadow();
    bool isMaximizedFlat() const;
    QColor titleBarColor() const;
    QColor titleTextColor() const;

    QString m_theme;
    bool m_redmond = false;
    bool m_light = false;
    bool m_autoLight = false;
    bool m_touch = false;
    bool m_efficient = false;
    bool m_leftGroupHovered = false;
    KDecoration3::DecorationButtonGroup *m_leftButtons = nullptr;
    KDecoration3::DecorationButtonGroup *m_rightButtons = nullptr;
};

class KwickThemeProvider : public KDecoration3::DecorationThemeProvider
{
    Q_OBJECT

public:
    explicit KwickThemeProvider(QObject *parent = nullptr, const QVariantList &args = QVariantList());
    QList<KDecoration3::DecorationThemeMetaData> themes() const override;
};
