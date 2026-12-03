#include "quicklook.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QQuickItem>
#include <QQuickView>
#include <QStandardPaths>
#include <QTextStream>
#include <QTimer>
#include <QUrl>

int main(int argc, char **argv)
{
    QElapsedTimer started;
    started.start();
    QStringList files;
    QString host;
    QString render;
    QSize renderSize;
    int renderWait = 1500;
    bool renderInfo = false;
    QStringList renderSet;
    bool toggle = false;
    bool service = false;
    for (int i = 1; i < argc; ++i) {
        const QString arg = QString::fromLocal8Bit(argv[i]);
        if (arg == QLatin1String("--help") || arg == QLatin1String("-h")) {
            QTextStream(stdout) << "Usage: kwick-quicklook [--toggle] FILE...\n"
                                   "       kwick-quicklook --render OUT.png [--size WxH] [--wait MS] [--info] FILE\n\n"
                                   "Preview files: Space or Esc closes, arrow keys move, Enter opens, I shows info.\n";
            return 0;
        } else if (arg == QLatin1String("--toggle")) {
            toggle = true;
        } else if (arg == QLatin1String("--service")) {
            service = true;
        } else if (arg == QLatin1String("--host") && i + 1 < argc) {
            host = QString::fromLocal8Bit(argv[++i]);
        } else if (arg == QLatin1String("--render") && i + 1 < argc) {
            render = QString::fromLocal8Bit(argv[++i]);
        } else if (arg == QLatin1String("--size") && i + 1 < argc) {
            const QStringList wh = QString::fromLocal8Bit(argv[++i]).split(QLatin1Char('x'));
            renderSize = QSize(wh.value(0).toInt(), wh.value(1).toInt());
        } else if (arg == QLatin1String("--wait") && i + 1 < argc) {
            renderWait = QString::fromLocal8Bit(argv[++i]).toInt();
        } else if (arg == QLatin1String("--info")) {
            renderInfo = true;
        } else if (arg == QLatin1String("--set") && i + 1 < argc) {
            renderSet.append(QString::fromLocal8Bit(argv[++i]));
        } else {
            const QUrl u = arg.contains(QLatin1String("://")) ? QUrl(arg) : QUrl::fromLocalFile(QFileInfo(arg).absoluteFilePath());
            files.append(u.isLocalFile() ? u.toLocalFile() : arg);
        }
    }

    if (!render.isEmpty()) {
        QGuiApplication app(argc, argv);
        app.setApplicationName(QStringLiteral("kwick-quicklook"));
        app.setApplicationDisplayName(QStringLiteral("Glance"));
        QuickLook ql;
        ql.show(files, 0, QString());
        QQuickView *view = ql.view();
        if (!view) {
            return 1;
        }
        if (renderSize.isValid()) {
            view->resize(renderSize);
        }
        if (renderInfo && view->rootObject()) {
            view->rootObject()->setProperty("infoOpen", true);
        }
        bool first = true;
        QObject::connect(view, &QQuickWindow::frameSwapped, &app, [&first, &started]() {
            if (first) {
                first = false;
                QTextStream(stderr) << "first frame " << started.elapsed() << " ms\n";
            }
        });
        QTimer::singleShot(renderWait / 2, &app, [view, renderSet]() {
            QObject *body = view->rootObject() ? view->rootObject()->findChild<QObject *>(QStringLiteral("body")) : nullptr;
            QObject *item = body ? body->property("item").value<QObject *>() : nullptr;
            for (const QString &pair : renderSet) {
                if (item) {
                    const QString value = pair.section(QLatin1Char('='), 1);
                    item->setProperty(pair.section(QLatin1Char('='), 0, 0).toUtf8().constData(),
                                      value == QLatin1String("true") ? QVariant(true) : value == QLatin1String("false") ? QVariant(false) : QVariant(value.toDouble()));
                }
            }
        });
        QTimer::singleShot(renderWait, &app, [view, render, renderSize]() {
            if (renderSize.isValid() && view->size() != renderSize) {
                view->resize(renderSize);
            }
            const QImage image = view->grabWindow();
            QCoreApplication::exit(!image.isNull() && image.save(render) ? 0 : 1);
        });
        return app.exec();
    }

    QDBusConnection bus = QDBusConnection::sessionBus();
    if (bus.isConnected() && bus.interface()->isServiceRegistered(QStringLiteral("org.kwickos.QuickLook"))) {
        if (!files.isEmpty()) {
            QDBusMessage msg = QDBusMessage::createMethodCall(QStringLiteral("org.kwickos.QuickLook"), QStringLiteral("/org/kwickos/QuickLook"), QStringLiteral("org.kwickos.QuickLook"), toggle ? QStringLiteral("Toggle") : QStringLiteral("Show"));
            msg.setArguments({files, 0, host});
            bus.call(msg, QDBus::Block, 3000);
        }
        return 0;
    }

    auto hasMenu = [](const QString &prefix) {
        return !QStandardPaths::locate(QStandardPaths::GenericConfigLocation, QStringLiteral("menus/") + prefix + QStringLiteral("applications.menu")).isEmpty();
    };
    if (!hasMenu(qEnvironmentVariable("XDG_MENU_PREFIX"))) {
        if (hasMenu(QStringLiteral("plasma-"))) {
            qputenv("XDG_MENU_PREFIX", "plasma-");
        } else if (hasMenu(QString())) {
            qunsetenv("XDG_MENU_PREFIX");
        }
    }
    QGuiApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("kwick-quicklook"));
    app.setApplicationDisplayName(QStringLiteral("Glance"));
    app.setOrganizationDomain(QStringLiteral("kwickos.org"));
    app.setDesktopFileName(QStringLiteral("kwick-quicklook"));
    app.setQuitOnLastWindowClosed(false);

    QuickLook ql;
    new QuickLookService(&ql);
    new NautilusPreviewer(&ql);
    bus.registerObject(QStringLiteral("/org/kwickos/QuickLook"), &ql, QDBusConnection::ExportAdaptors);
    bus.registerObject(QStringLiteral("/org/gnome/NautilusPreviewer"), &ql, QDBusConnection::ExportAdaptors);
    if (!bus.registerService(QStringLiteral("org.kwickos.QuickLook"))) {
        return 0;
    }
    bus.registerService(QStringLiteral("org.gnome.NautilusPreviewer"));

    QTimer idle;
    idle.setSingleShot(true);
    idle.setInterval(180000);
    QObject::connect(&idle, &QTimer::timeout, &app, [&ql]() {
        if (!ql.shown()) {
            QCoreApplication::quit();
        }
    });
    QObject::connect(&ql, &QuickLook::shownChanged, &app, [&ql, &idle]() {
        ql.shown() ? idle.stop() : idle.start();
    });
    idle.start();

    if (!files.isEmpty()) {
        ql.show(files, 0, host);
    } else if (!service) {
        idle.setInterval(1000);
        idle.start();
    }
    return app.exec();
}
