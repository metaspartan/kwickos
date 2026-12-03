#pragma once

#include <QImage>
#include <QObject>
#include <QRect>
#include <QVariantMap>

#include <functional>

struct Shot {
    QImage image;
    QRect geometry;
};

struct Failure {
    QString message;
    QString package;
    bool cancelled = false;
};

struct Source {
    QString app;
    QString title;
};

class WindowProbe : public QObject
{
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface", "org.kwickos.CaptureWindowInfo")

public:
    using Done = std::function<void(const Source &)>;
    explicit WindowProbe(QObject *parent = nullptr);
    void ask(Done done);

public Q_SLOTS:
    void report(const QString &resourceClass, const QString &caption, const QString &desktopFile);

private:
    void finish(const Source &source);
    QList<Done> m_waiting;
    bool m_registered = false;
    QString m_script;
};

class Grabber : public QObject
{
    Q_OBJECT

public:
    using Ok = std::function<void(const Shot &)>;
    using Fail = std::function<void(const Failure &)>;

    Grabber(const QString &desktop, QObject *parent = nullptr);

    void desktop(bool pointer, Ok ok, Fail fail);
    void window(bool pointer, Ok ok, Fail fail);
    void activeWindow(std::function<void(const Source &)> done);
    bool ownWindowPicker() const;
    QVariantList windows(const QRect &virtualGeometry) const;

    static QRect virtualGeometry();
    static bool hasTool(const QString &name);
    static QString appName(const QString &resourceClass, const QString &desktopFile);

private:
    WindowProbe *m_probe = nullptr;
    void kwin(const QString &method, const QVariantList &leading, const QVariantMap &options, Ok ok, Fail fail, std::function<void()> fallback);
    void spectacle(const QStringList &arguments, Ok ok, Fail fail);
    void portal(bool interactive, Ok ok, Fail fail);
    void grim(bool pointer, Ok ok, Fail fail);
    void loadFile(const QString &path, bool remove, Ok ok, Fail fail);

    QString m_desktop;
};
