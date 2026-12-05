#include "platform.h"
#include "texttools.h"
#include "worker.h"

#include <QApplication>
#include <QDateTime>
#include <QDir>
#include <QElapsedTimer>
#include <QIcon>
#include <QLocalServer>
#include <QLocalSocket>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QStandardPaths>
#include <QTimer>
#include <QUrl>

#include <cstdio>
#include <memory>
#include <unistd.h>

namespace
{
QString socketPath(const QString &id)
{
    QString dir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    if (dir.isEmpty()) {
        dir = QDir::tempPath();
    }
    return dir + QLatin1Char('/') + id + QLatin1Char('-') + QString::number(getuid()) + QStringLiteral(".socket");
}

QString pageArgument(const QStringList &args)
{
    const int i = args.indexOf(QStringLiteral("--page"));
    return i >= 0 && i + 1 < args.size() ? args.at(i + 1) : QString();
}

bool forward(const QString &path, const QString &page)
{
    QLocalSocket socket;
    socket.connectToServer(path);
    if (!socket.waitForConnected(500)) {
        return false;
    }
    const QByteArray message = page.toUtf8() + '\n' + qgetenv("XDG_ACTIVATION_TOKEN") + '\n';
    socket.write(message);
    socket.flush();
    socket.waitForBytesWritten(1000);
    socket.waitForReadyRead(1000);
    return true;
}
}

int main(int argc, char **argv)
{
    QElapsedTimer clock;
    clock.start();
    const QByteArray trace = qgetenv("KWICK_STARTUP_TRACE");
    auto mark = [&](const char *what) {
        if (!trace.isEmpty())
            std::fprintf(stderr, "kwick-startup %s %lld ms (epoch %lld)\n", what, static_cast<long long>(clock.elapsed()), static_cast<long long>(QDateTime::currentMSecsSinceEpoch()));
    };
    QApplication app(argc, argv);
    mark("app");
    const QString id = qEnvironmentVariable("KWICK_APP_ID", QStringLiteral("kwick-settings"));
    const bool single = qEnvironmentVariableIntValue("KWICK_APP_SINGLE") == 1;
    const QString path = single ? socketPath(id) : QString();
    if (single && forward(path, pageArgument(app.arguments()))) {
        return 0;
    }
    app.setApplicationName(id);
    app.setApplicationDisplayName(qEnvironmentVariable("KWICK_APP_NAME", QStringLiteral("Settings")));
    app.setOrganizationDomain(QStringLiteral("kwickos.org"));
    app.setDesktopFileName(id);
    app.setWindowIcon(QIcon::fromTheme(qEnvironmentVariable("KWICK_APP_ICON", id)));
    QQuickWindow::setDefaultAlphaBuffer(true);
    if (single && !qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE")) {
        QQuickStyle::setStyle(qEnvironmentVariable("QT_QUICK_CONTROLS_STYLE"));
    }
    mark("icon");

    const QString qml = qEnvironmentVariable("KWICK_APP_QML", QDir(qEnvironmentVariable("KWICK_SETTINGS_DIR", QStringLiteral("/usr/share/kwick/settings"))).absoluteFilePath(QStringLiteral("Main.qml")));
    auto engine = std::make_shared<QQmlApplicationEngine>();
    Platform platform(engine);
    QLocalServer server;
    if (single) {
        QLocalServer::removeServer(path);
        server.setSocketOptions(QLocalServer::UserAccessOption);
        server.listen(path);
        QObject::connect(&server, &QLocalServer::newConnection, &platform, [&]() {
            while (QLocalSocket *client = server.nextPendingConnection()) {
                QObject::connect(client, &QLocalSocket::disconnected, client, &QObject::deleteLater);
                QObject::connect(client, &QLocalSocket::readyRead, &platform, [client, &platform]() {
                    if (!client->canReadLine()) {
                        return;
                    }
                    const QString page = QString::fromUtf8(client->readLine()).trimmed();
                    const QString token = client->canReadLine() ? QString::fromUtf8(client->readLine()).trimmed() : QString();
                    client->write("ok\n");
                    client->flush();
                    client->disconnectFromServer();
                    platform.request(page, token);
                });
            }
        });
    }
    Workers workers;
    TextTools textTools;
    engine->rootContext()->setContextProperty(QStringLiteral("Platform"), &platform);
    engine->rootContext()->setContextProperty(QStringLiteral("KwickText"), &textTools);
    engine->rootContext()->setContextProperty(QStringLiteral("KwickWorkers"), &workers);
    QObject::connect(
        engine.get(),
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() {
            QCoreApplication::exit(1);
        },
        Qt::QueuedConnection);
    QObject::connect(engine.get(), &QQmlApplicationEngine::objectCreated, &app, [&](QObject *object) {
        mark("created");
        auto *window = qobject_cast<QQuickWindow *>(object);
        if (!window) {
            platform.markShown();
            return;
        }
        auto once = std::make_shared<QMetaObject::Connection>();
        *once = QObject::connect(
            window,
            &QQuickWindow::frameSwapped,
            &platform,
            [&, once]() {
                QObject::disconnect(*once);
                mark("frame");
                platform.markShown();
                if (trace == "exit")
                    QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_STARTUP_LINGER"), &app, [] { QCoreApplication::exit(0); });
            },
            Qt::QueuedConnection);
        const QString snapshot = qEnvironmentVariable("KWICK_SNAPSHOT");
        if (!snapshot.isEmpty()) {
            QTimer::singleShot(qEnvironmentVariableIntValue("KWICK_SNAPSHOT_DELAY") + 1, window, [window, snapshot]() {
                window->grabWindow().save(snapshot);
                QCoreApplication::exit(0);
            });
        }
    });
    engine->load(QUrl::fromLocalFile(qml));
    mark("loaded");
    const int code = app.exec();
    if (single) {
        server.close();
        QLocalServer::removeServer(path);
    }
    platform.releaseKcm();
    engine.reset();
    return code;
}
