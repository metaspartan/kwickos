#pragma once

#include <KService>

#include <QList>
#include <QString>
#include <QStringList>

struct AppEntry {
    QString id;
    QString storageId;
    QString name;
    QString genericName;
    QString comment;
    QString icon;
    QString path;
    QString group;
    QStringList keywords;
    QStringList categories;
    QString foldedName;
    QString foldedGeneric;
    QString foldedId;
    QString foldedComment;
    QStringList foldedKeywords;
    QStringList foldedCategories;
    bool tabletOnly = false;
    KService::Ptr service;
};

struct AppGroup {
    QString id;
    QString title;
};

namespace AppIndex
{
QList<AppGroup> groups();
QString groupFor(const QStringList &categories);
QString fold(const QString &text);
int score(const AppEntry &entry, const QString &foldedQuery);
QList<int> filter(const QList<AppEntry> &entries, const QString &query, const QString &group);
QString touchConfigPath();
bool tabletModeEnabled();
QStringList extraDirs();
QStringList sourceDirs(const QStringList &extra);
QString fingerprint(const QStringList &dirs);
AppEntry entryFor(const KService::Ptr &service, const QString &path);
QList<AppEntry> load(const QStringList &extra, const QStringList &skip);
}
