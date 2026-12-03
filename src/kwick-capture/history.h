#pragma once

#include <QAbstractListModel>
#include <QDateTime>
#include <QImage>
#include <QJsonObject>
#include <QList>
#include <QSize>
#include <QThreadPool>

#include <functional>

struct UploadRecord {
    QString destination;
    QString name;
    QString url;
    QString deleteUrl;
    QDateTime time;
};

struct HistoryEntry {
    QString id;
    QString kind;
    QString path;
    QDateTime time;
    qint64 bytes = 0;
    QSize size;
    QString app;
    QString title;
    QString text;
    bool temporary = false;
    QList<UploadRecord> uploads;

    QJsonObject toJson() const;
    static HistoryEntry fromJson(const QJsonObject &object);
    QString name() const;
    QString lastUrl() const;
};

class History : public QAbstractListModel
{
    Q_OBJECT
    Q_PROPERTY(QString query READ query WRITE setQuery NOTIFY queryChanged)
    Q_PROPERTY(QString filter READ filter WRITE setFilter NOTIFY queryChanged)
    Q_PROPERTY(int count READ count NOTIFY countChanged)
    Q_PROPERTY(int total READ total NOTIFY countChanged)
    Q_PROPERTY(qint64 totalBytes READ totalBytes NOTIFY countChanged)

public:
    enum Role {
        IdRole = Qt::UserRole + 1,
        KindRole,
        PathRole,
        NameRole,
        ThumbRole,
        WidthRole,
        HeightRole,
        BytesRole,
        SizeTextRole,
        TimeRole,
        TimeTextRole,
        AppRole,
        TitleRole,
        TextRole,
        UrlRole,
        UploadsRole,
        TemporaryRole,
    };

    explicit History(const QString &root, QObject *parent = nullptr);
    ~History() override;

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role) const override;
    QHash<int, QByteArray> roleNames() const override;

    QString root() const;
    QString indexPath() const;
    QString thumbPath(const QString &id) const;
    QString filesDir() const;
    QString query() const;
    void setQuery(const QString &query);
    QString filter() const;
    void setFilter(const QString &filter);
    int count() const;
    int total() const;
    qint64 totalBytes() const;

    void load();
    bool save() const;
    QString add(HistoryEntry entry, const QImage &preview = QImage());
    bool contains(const QString &id) const;
    HistoryEntry entry(const QString &id) const;
    QList<HistoryEntry> entries() const;
    QList<HistoryEntry> recent(int count, const QString &kind = QString()) const;
    void update(const QString &id, const std::function<void(HistoryEntry &)> &change);
    void addUpload(const QString &id, const UploadRecord &upload);
    void relocate(const QString &id, const QString &path);
    int prune(int days, qint64 maxBytes, bool deleteFiles, const QDateTime &now = QDateTime::currentDateTime());
    void waitForThumbnails();
    void setVideoThumbnailer(const std::function<QImage(const QString &)> &thumbnailer);

    Q_INVOKABLE QVariantMap get(const QString &id) const;
    Q_INVOKABLE QVariantList recentList(int count, const QString &skip = QString()) const;
    Q_INVOKABLE bool remove(const QString &id, bool deleteFile);
    Q_INVOKABLE int indexOf(const QString &id) const;
    Q_INVOKABLE QString idAt(int row) const;
    Q_INVOKABLE void clear(bool deleteFiles);

Q_SIGNALS:
    void queryChanged();
    void countChanged();
    void changed();
    void thumbnailReady(const QString &id);

private:
    QVariantMap toMap(const HistoryEntry &entry) const;
    bool matches(const HistoryEntry &entry) const;
    void refilter();
    void makeThumbnail(const QString &id, const QString &path, const QString &kind, const QImage &preview);
    void removeFiles(const HistoryEntry &entry, bool deleteFile) const;
    int rowOf(const QString &id) const;

    QString m_root;
    QList<HistoryEntry> m_all;
    QList<int> m_rows;
    QString m_query;
    QString m_filter = QStringLiteral("all");
    QThreadPool m_pool;
    QHash<QString, int> m_thumbVersion;
    std::function<QImage(const QString &)> m_videoThumbnailer;
};
