#include "appsview.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QGuiApplication>
#include <QStandardPaths>
#include <QTextStream>

namespace
{
const QString Service = QStringLiteral("org.kwickos.Apps");
const QString Path = QStringLiteral("/Apps");

bool hasMenu(const QString &prefix)
{
    return !QStandardPaths::locate(QStandardPaths::GenericConfigLocation, QStringLiteral("menus/") + prefix + QStringLiteral("applications.menu")).isEmpty();
}

QString methodFor(const QStringList &args)
{
    if (args.contains(QStringLiteral("--show"))) {
        return QStringLiteral("Show");
    }
    if (args.contains(QStringLiteral("--hide"))) {
        return QStringLiteral("Hide");
    }
    return QStringLiteral("Toggle");
}
}

int main(int argc, char **argv)
{
    if (!hasMenu(qEnvironmentVariable("XDG_MENU_PREFIX"))) {
        if (hasMenu(QStringLiteral("plasma-"))) {
            qputenv("XDG_MENU_PREFIX", "plasma-");
        } else if (hasMenu(QString())) {
            qunsetenv("XDG_MENU_PREFIX");
        }
    }
    QGuiApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("kwick-apps"));
    app.setApplicationDisplayName(QStringLiteral("Apps"));
    app.setOrganizationDomain(QStringLiteral("kwickos.org"));
    app.setDesktopFileName(QStringLiteral("kwick-apps"));
    app.setQuitOnLastWindowClosed(false);
    app.setQuitLockEnabled(false);

    const QStringList args = app.arguments().mid(1);
    if (args.contains(QStringLiteral("--help")) || args.contains(QStringLiteral("-h"))) {
        QTextStream(stdout) << "usage: kwick-apps-view [--daemon | --show | --hide | --toggle]\n";
        return 0;
    }
    const bool daemon = args.contains(QStringLiteral("--daemon"));
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (bus.isConnected() && !bus.registerService(Service)) {
        if (!daemon) {
            bus.call(QDBusMessage::createMethodCall(Service, Path, Service, methodFor(args)), QDBus::Block, 3000);
        }
        return 0;
    }

    AppsView view(daemon);
    if (bus.isConnected()) {
        bus.registerObject(Path, &view, QDBusConnection::ExportScriptableSlots);
    }
    if (!daemon) {
        const QString method = methodFor(args);
        if (method != QLatin1String("Hide")) {
            view.show();
        }
    }
    return app.exec();
}
