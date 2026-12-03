#pragma once

#include <QDateTime>
#include <QSize>
#include <QString>

struct NameContext {
    QDateTime time;
    QString kind;
    QString app;
    QString title;
    int counter = 0;
    QSize size;
    QString random;
};

namespace Naming
{
QString expand(const QString &pattern, const NameContext &context);
QString segment(const QString &text);
QString unique(const QString &directory, const QString &stem, const QString &extension);
QString imagePattern();
QString videoPattern();
QStringList tokens();
}
