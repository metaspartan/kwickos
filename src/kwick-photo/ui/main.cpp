#include "editor.h"
#include "mainwindow.h"
#include "theme.h"

#include <QApplication>
#include <QCommandLineParser>
#include <QDir>
#include <QFileInfo>
#include <QIcon>
#include <QPalette>
#include <QSettings>
#include <QStandardPaths>
#include <QTimer>
#include <QUrl>
#include <cstdio>
#include <cstdlib>

namespace {

QColor schemeColor(QSettings &s, const QString &group, const QString &key, const QColor &fallback)
{
    s.beginGroup(group);
    const QStringList parts = s.value(key).toStringList();
    s.endGroup();
    if (parts.size() >= 3) {
        return QColor(parts.at(0).trimmed().toInt(), parts.at(1).trimmed().toInt(), parts.at(2).trimmed().toInt());
    }
    return fallback;
}

QColor mix(const QColor &a, const QColor &b, qreal t)
{
    return QColor::fromRgbF(a.redF() + (b.redF() - a.redF()) * t, a.greenF() + (b.greenF() - a.greenF()) * t, a.blueF() + (b.blueF() - a.blueF()) * t);
}

bool applyScheme(const QString &path)
{
    if (!QFileInfo::exists(path)) {
        return false;
    }
    QSettings s(path, QSettings::IniFormat);
    if (!s.childGroups().contains(QStringLiteral("Colors:Window"))) {
        return false;
    }
    QPalette pal = QApplication::palette();
    const QColor window = schemeColor(s, QStringLiteral("Colors:Window"), QStringLiteral("BackgroundNormal"), pal.color(QPalette::Window));
    const QColor windowText = schemeColor(s, QStringLiteral("Colors:Window"), QStringLiteral("ForegroundNormal"), pal.color(QPalette::WindowText));
    const QColor base = schemeColor(s, QStringLiteral("Colors:View"), QStringLiteral("BackgroundNormal"), pal.color(QPalette::Base));
    const QColor alt = schemeColor(s, QStringLiteral("Colors:View"), QStringLiteral("BackgroundAlternate"), pal.color(QPalette::AlternateBase));
    const QColor text = schemeColor(s, QStringLiteral("Colors:View"), QStringLiteral("ForegroundNormal"), pal.color(QPalette::Text));
    const QColor inactive = schemeColor(s, QStringLiteral("Colors:View"), QStringLiteral("ForegroundInactive"), mix(text, base, 0.5));
    const QColor link = schemeColor(s, QStringLiteral("Colors:View"), QStringLiteral("ForegroundLink"), pal.color(QPalette::Link));
    const QColor button = schemeColor(s, QStringLiteral("Colors:Button"), QStringLiteral("BackgroundNormal"), pal.color(QPalette::Button));
    const QColor buttonText = schemeColor(s, QStringLiteral("Colors:Button"), QStringLiteral("ForegroundNormal"), pal.color(QPalette::ButtonText));
    QColor highlight = schemeColor(s, QStringLiteral("Colors:Selection"), QStringLiteral("BackgroundNormal"), pal.color(QPalette::Highlight));
    const QColor highlightText = schemeColor(s, QStringLiteral("Colors:Selection"), QStringLiteral("ForegroundNormal"), pal.color(QPalette::HighlightedText));
    const QColor tipBase = schemeColor(s, QStringLiteral("Colors:Tooltip"), QStringLiteral("BackgroundNormal"), base);
    const QColor tipText = schemeColor(s, QStringLiteral("Colors:Tooltip"), QStringLiteral("ForegroundNormal"), text);
    s.beginGroup(QStringLiteral("General"));
    const QStringList accent = s.value(QStringLiteral("AccentColor")).toStringList();
    const QString font = s.value(QStringLiteral("font")).toString();
    s.endGroup();
    if (accent.size() >= 3) {
        highlight = QColor(accent.at(0).toInt(), accent.at(1).toInt(), accent.at(2).toInt());
    }
    for (QPalette::ColorGroup g : {QPalette::Active, QPalette::Inactive, QPalette::Disabled}) {
        const bool dis = g == QPalette::Disabled;
        pal.setColor(g, QPalette::Window, window);
        pal.setColor(g, QPalette::WindowText, dis ? mix(windowText, window, 0.55) : windowText);
        pal.setColor(g, QPalette::Base, base);
        pal.setColor(g, QPalette::AlternateBase, alt);
        pal.setColor(g, QPalette::Text, dis ? mix(text, base, 0.55) : text);
        pal.setColor(g, QPalette::PlaceholderText, inactive);
        pal.setColor(g, QPalette::Button, button);
        pal.setColor(g, QPalette::ButtonText, dis ? mix(buttonText, button, 0.55) : buttonText);
        pal.setColor(g, QPalette::Highlight, dis ? mix(highlight, window, 0.5) : highlight);
        pal.setColor(g, QPalette::HighlightedText, highlightText);
        pal.setColor(g, QPalette::ToolTipBase, tipBase);
        pal.setColor(g, QPalette::ToolTipText, tipText);
        pal.setColor(g, QPalette::Link, link);
        pal.setColor(g, QPalette::BrightText, Qt::white);
        pal.setColor(g, QPalette::Light, button.lighter(130));
        pal.setColor(g, QPalette::Midlight, button.lighter(110));
        pal.setColor(g, QPalette::Mid, mix(button, windowText, 0.25));
        pal.setColor(g, QPalette::Dark, mix(button, windowText, 0.45));
        pal.setColor(g, QPalette::Shadow, QColor(0, 0, 0));
        pal.setColor(g, QPalette::Accent, highlight);
    }
    QApplication::setPalette(pal);
    if (!font.isEmpty()) {
        QFont f;
        if (f.fromString(font)) {
            QApplication::setFont(f);
        }
    }
    return true;
}

bool kdePlatformTheme()
{
    const QByteArray theme = qgetenv("QT_QPA_PLATFORMTHEME").toLower();
    if (!theme.isEmpty()) {
        return theme.contains("kde");
    }
    return qgetenv("XDG_CURRENT_DESKTOP").toUpper().contains("KDE") || qEnvironmentVariableIsSet("KDE_FULL_SESSION");
}

}

int main(int argc, char **argv)
{
    QApplication::setAttribute(Qt::AA_CompressTabletEvents, false);
    QApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("kwick-photo"));
    app.setApplicationDisplayName(QStringLiteral("KwickPhoto"));
    app.setApplicationVersion(QStringLiteral("1.0"));
    app.setOrganizationName(QStringLiteral("kwickos"));
    app.setOrganizationDomain(QStringLiteral("kwickos.org"));
    app.setDesktopFileName(QStringLiteral("kwick-photo"));
    app.setWindowIcon(QIcon::fromTheme(QStringLiteral("kwick-photo")));

    QCommandLineParser parser;
    parser.setApplicationDescription(QStringLiteral("KwickPhoto image editor"));
    parser.addHelpOption();
    parser.addVersionOption();
    QCommandLineOption newOpt(QStringLiteral("new"), QStringLiteral("Start with the New Image dialog"));
    QCommandLineOption snapOpt(QStringLiteral("snapshot"), QStringLiteral("Save a screenshot of the window to FILE and quit"), QStringLiteral("file"));
    QCommandLineOption toolOpt(QStringLiteral("tool"), QStringLiteral("Select the tool with this id"), QStringLiteral("id"));
    QCommandLineOption pageOpt(QStringLiteral("page"), QStringLiteral("Show this sidebar page (0 color, 1 adjust, 2 navigator, 3 layers, 4 history)"), QStringLiteral("n"));
    QCommandLineOption sizeOpt(QStringLiteral("window-size"), QStringLiteral("Window size WxH"), QStringLiteral("size"));
    QCommandLineOption rulersOpt(QStringLiteral("rulers"), QStringLiteral("Show rulers"));
    QCommandLineOption actionOpt(QStringLiteral("action"), QStringLiteral("Trigger the menu action with this id after loading"), QStringLiteral("id"));
    QCommandLineOption noRecoverOpt(QStringLiteral("no-recovery"), QStringLiteral("Don't offer to recover unsaved images"));
    parser.addOptions({newOpt, snapOpt, toolOpt, pageOpt, sizeOpt, rulersOpt, actionOpt, noRecoverOpt});
    parser.addPositionalArgument(QStringLiteral("files"), QStringLiteral("Images to open"), QStringLiteral("[files…]"));
    parser.process(app);

    const QString scheme = qEnvironmentVariable("KWICK_PHOTO_SCHEME");
    if (!scheme.isEmpty()) {
        applyScheme(scheme);
    } else if (!kdePlatformTheme()) {
        applyScheme(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kdeglobals"));
    }
    kp::Theme::instance();

    kp::MainWindow window;
    if (parser.isSet(sizeOpt)) {
        const QStringList wh = parser.value(sizeOpt).split(QLatin1Char('x'));
        if (wh.size() == 2) {
            window.resize(wh.at(0).toInt(), wh.at(1).toInt());
        }
    }
    window.show();
    QStringList files;
    for (const QString &f : parser.positionalArguments()) {
        if (f.startsWith(QLatin1String("file://"))) {
            files.append(QUrl(f).toLocalFile());
        } else {
            files.append(f);
        }
    }
    if (parser.isSet(rulersOpt)) {
        window.setRulers(true);
    }
    if (!files.isEmpty()) {
        window.openFiles(files);
    }
    if (parser.isSet(pageOpt)) {
        window.selectSidebarPage(parser.value(pageOpt).toInt());
    }
    if (parser.isSet(snapOpt)) {
        const QString out = parser.value(snapOpt);
        const QString tool = parser.value(toolOpt);
        const QString act = parser.value(actionOpt);
        QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_PHOTO_SNAPSHOT_DELAY") > 0 ? qEnvironmentVariableIntValue("KWICK_PHOTO_SNAPSHOT_DELAY") : 2500, &window, [&window, out, tool, act] {
            if (!tool.isEmpty() && kp::Editor::instance()) {
                kp::Editor::instance()->setTool(tool);
            }
            QTimer::singleShot(act.isEmpty() ? 400 : 1600, &window, [&window, out] {
                window.snapshot(out);
                std::fflush(nullptr);
                std::_Exit(0);
            });
            if (!act.isEmpty()) {
                QTimer::singleShot(200, &window, [&window, act] { window.triggerAction(act); });
            }
        });
    } else {
        if (!parser.isSet(noRecoverOpt)) {
            QTimer::singleShot(300, &window, [&window] { window.checkRecovery(); });
        }
        if (parser.isSet(newOpt)) {
            QTimer::singleShot(0, &window, [&window] { window.newImageDialog(); });
        }
    }
    return app.exec();
}
