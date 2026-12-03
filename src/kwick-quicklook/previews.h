#pragma once

#include <QByteArray>
#include <QImage>
#include <QQuickAsyncImageProvider>
#include <QQuickImageProvider>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QVariantList>

class PdfProvider : public QQuickAsyncImageProvider
{
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;
};

class RawProvider : public QQuickAsyncImageProvider
{
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;
};

class EntryProvider : public QQuickAsyncImageProvider
{
public:
    QQuickImageResponse *requestImageResponse(const QString &id, const QSize &requestedSize) override;
};

class IconProvider : public QQuickImageProvider
{
public:
    IconProvider();
    QPixmap requestPixmap(const QString &id, QSize *size, const QSize &requestedSize) override;
};

class GlyphProvider : public QQuickImageProvider
{
public:
    GlyphProvider();
    QImage requestImage(const QString &id, QSize *size, const QSize &requestedSize) override;
};

struct RawInfo {
    QSize size;
    QVariantList meta;
};

RawInfo rawInfo(const QString &file);
QImage rawImage(const QString &file, int maxEdge);
QByteArray archiveEntry(const QString &archive, const QString &entry, qint64 limit = 256 * 1024 * 1024);
QStringList archiveImages(const QString &archive, QSize *firstSize);
QString entryUrl(const QString &archive, const QString &entry);
