#include "history.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QImageReader>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLocale>
#include <QPointer>
#include <QSaveFile>
#include <QUrl>
#include <QUuid>

#include <algorithm>

namespace
{
const QSize thumbBound(480, 320);

QImage scaledThumb(const QImage &image)
{
    if (image.isNull()) {
        return {};
    }
    QImage scaled = image.width() > thumbBound.width() || image.height() > thumbBound.height() ? image.scaled(thumbBound, Qt::KeepAspectRatio, Qt::SmoothTransformation) : image;
    if (scaled.hasAlphaChannel()) {
        QImage flat(scaled.size(), QImage::Format_RGB32);
        flat.fill(QColor(0x80, 0x80, 0x80));
        QImage checker = scaled.convertToFormat(QImage::Format_ARGB32_Premultiplied);
        for (int y = 0; y < flat.height(); ++y) {
            auto *out = reinterpret_cast<QRgb *>(flat.scanLine(y));
            const auto *in = reinterpret_cast<const QRgb *>(checker.constScanLine(y));
            for (int x = 0; x < flat.width(); ++x) {
                const int base = ((x / 8 + y / 8) % 2) ? 0xd8 : 0xf2;
                const int a = qAlpha(in[x]);
                out[x] = qRgb(qRed(in[x]) + base * (255 - a) / 255, qGreen(in[x]) + base * (255 - a) / 255, qBlue(in[x]) + base * (255 - a) / 255);
            }
        }
        return flat;
    }
    return scaled.convertToFormat(QImage::Format_RGB32);
}

QString timeText(const QDateTime &time)
{
    const QLocale locale;
    const QDate today = QDate::currentDate();
    const QString clock = locale.toString(time.time(), QLocale::ShortFormat);
    if (time.date() == today) {
        return QStringLiteral("Today at %1").arg(clock);
    }
    if (time.date() == today.addDays(-1)) {
        return QStringLiteral("Yesterday at %1").arg(clock);
    }
    if (time.date().daysTo(today) < 7) {
        return QStringLiteral("%1 at %2").arg(locale.dayName(time.date().dayOfWeek()), clock);
    }
    return locale.toString(time.date(), QLocale::ShortFormat) + QStringLiteral(" ") + clock;
}
}

QJsonObject HistoryEntry::toJson() const
{
    QJsonObject o{
        {QStringLiteral("id"), id},
        {QStringLiteral("kind"), kind},
        {QStringLiteral("time"), time.toUTC().toString(Qt::ISODateWithMs)},
        {QStringLiteral("bytes"), double(bytes)},
    };
    if (!path.isEmpty()) {
        o.insert(QStringLiteral("path"), path);
    }
    if (size.isValid()) {
        o.insert(QStringLiteral("width"), size.width());
        o.insert(QStringLiteral("height"), size.height());
    }
    if (!app.isEmpty()) {
        o.insert(QStringLiteral("app"), app);
    }
    if (!title.isEmpty()) {
        o.insert(QStringLiteral("title"), title);
    }
    if (!text.isEmpty()) {
        o.insert(QStringLiteral("text"), text);
    }
    if (temporary) {
        o.insert(QStringLiteral("temporary"), true);
    }
    QJsonArray list;
    for (const UploadRecord &upload : uploads) {
        QJsonObject u{
            {QStringLiteral("destination"), upload.destination},
            {QStringLiteral("name"), upload.name},
            {QStringLiteral("url"), upload.url},
            {QStringLiteral("time"), upload.time.toUTC().toString(Qt::ISODate)},
        };
        if (!upload.deleteUrl.isEmpty()) {
            u.insert(QStringLiteral("deleteUrl"), upload.deleteUrl);
        }
        list.append(u);
    }
    if (!list.isEmpty()) {
        o.insert(QStringLiteral("uploads"), list);
    }
    return o;
}

HistoryEntry HistoryEntry::fromJson(const QJsonObject &o)
{
    HistoryEntry entry;
    entry.id = o.value(QStringLiteral("id")).toString();
    entry.kind = o.value(QStringLiteral("kind")).toString(QStringLiteral("image"));
    entry.path = o.value(QStringLiteral("path")).toString();
    entry.time = QDateTime::fromString(o.value(QStringLiteral("time")).toString(), Qt::ISODateWithMs).toLocalTime();
    entry.bytes = qint64(o.value(QStringLiteral("bytes")).toDouble());
    if (o.contains(QStringLiteral("width"))) {
        entry.size = QSize(o.value(QStringLiteral("width")).toInt(), o.value(QStringLiteral("height")).toInt());
    }
    entry.app = o.value(QStringLiteral("app")).toString();
    entry.title = o.value(QStringLiteral("title")).toString();
    entry.text = o.value(QStringLiteral("text")).toString();
    entry.temporary = o.value(QStringLiteral("temporary")).toBool();
    for (const QJsonValue &value : o.value(QStringLiteral("uploads")).toArray()) {
        const QJsonObject u = value.toObject();
        entry.uploads.append({u.value(QStringLiteral("destination")).toString(), u.value(QStringLiteral("name")).toString(), u.value(QStringLiteral("url")).toString(),
                              u.value(QStringLiteral("deleteUrl")).toString(), QDateTime::fromString(u.value(QStringLiteral("time")).toString(), Qt::ISODate).toLocalTime()});
    }
    return entry;
}

QString HistoryEntry::name() const
{
    if (!path.isEmpty()) {
        return QFileInfo(path).fileName();
    }
    const QString line = text.section(QLatin1Char('\n'), 0, 0).trimmed();
    return line.isEmpty() ? QStringLiteral("Text") : line.left(80);
}

QString HistoryEntry::lastUrl() const
{
    return uploads.isEmpty() ? QString() : uploads.last().url;
}

History::History(const QString &root, QObject *parent)
    : QAbstractListModel(parent)
    , m_root(root)
{
    m_pool.setMaxThreadCount(2);
    QDir().mkpath(m_root + QStringLiteral("/thumbs"));
}

History::~History()
{
    m_pool.waitForDone();
}

QString History::root() const
{
    return m_root;
}

QString History::indexPath() const
{
    return m_root + QStringLiteral("/history.json");
}

QString History::thumbPath(const QString &id) const
{
    return m_root + QStringLiteral("/thumbs/") + id + QStringLiteral(".jpg");
}

QString History::filesDir() const
{
    const QString dir = m_root + QStringLiteral("/files");
    QDir().mkpath(dir);
    return dir;
}

int History::rowCount(const QModelIndex &parent) const
{
    return parent.isValid() ? 0 : int(m_rows.size());
}

QHash<int, QByteArray> History::roleNames() const
{
    return {
        {IdRole, "entryId"},
        {KindRole, "kind"},
        {PathRole, "path"},
        {NameRole, "name"},
        {ThumbRole, "thumb"},
        {WidthRole, "imageWidth"},
        {HeightRole, "imageHeight"},
        {BytesRole, "bytes"},
        {SizeTextRole, "sizeText"},
        {TimeRole, "time"},
        {TimeTextRole, "timeText"},
        {AppRole, "app"},
        {TitleRole, "windowTitle"},
        {TextRole, "text"},
        {UrlRole, "url"},
        {UploadsRole, "uploads"},
        {TemporaryRole, "temporary"},
    };
}

QVariant History::data(const QModelIndex &index, int role) const
{
    if (!index.isValid() || index.row() >= m_rows.size()) {
        return {};
    }
    const HistoryEntry &entry = m_all.at(m_rows.at(index.row()));
    switch (role) {
    case IdRole:
        return entry.id;
    case KindRole:
        return entry.kind;
    case PathRole:
        return entry.path;
    case NameRole:
        return entry.name();
    case ThumbRole: {
        const QString thumb = thumbPath(entry.id);
        return QFileInfo::exists(thumb) ? QUrl::fromLocalFile(thumb).toString() + QStringLiteral("?v=%1").arg(m_thumbVersion.value(entry.id)) : QString();
    }
    case WidthRole:
        return entry.size.width();
    case HeightRole:
        return entry.size.height();
    case BytesRole:
        return double(entry.bytes);
    case SizeTextRole:
        return entry.kind == QLatin1String("text") ? QStringLiteral("%1 characters").arg(entry.text.size()) : QLocale().formattedDataSize(entry.bytes, 1, QLocale::DataSizeTraditionalFormat);
    case TimeRole:
        return entry.time;
    case TimeTextRole:
        return timeText(entry.time);
    case AppRole:
        return entry.app;
    case TitleRole:
        return entry.title;
    case TextRole:
        return entry.text;
    case UrlRole:
        return entry.lastUrl();
    case UploadsRole:
        return toMap(entry).value(QStringLiteral("uploads"));
    case TemporaryRole:
        return entry.temporary;
    default:
        return {};
    }
}

QString History::query() const
{
    return m_query;
}

void History::setQuery(const QString &query)
{
    if (query == m_query) {
        return;
    }
    m_query = query;
    refilter();
    Q_EMIT queryChanged();
}

QString History::filter() const
{
    return m_filter;
}

void History::setFilter(const QString &filter)
{
    if (filter == m_filter) {
        return;
    }
    m_filter = filter;
    refilter();
    Q_EMIT queryChanged();
}

int History::count() const
{
    return int(m_rows.size());
}

int History::total() const
{
    return int(m_all.size());
}

qint64 History::totalBytes() const
{
    qint64 sum = 0;
    for (const HistoryEntry &entry : m_all) {
        sum += entry.bytes;
    }
    return sum;
}

bool History::matches(const HistoryEntry &entry) const
{
    if (m_filter == QLatin1String("uploaded")) {
        if (entry.uploads.isEmpty()) {
            return false;
        }
    } else if (!m_filter.isEmpty() && m_filter != QLatin1String("all") && entry.kind != m_filter) {
        return false;
    }
    const QString needle = m_query.trimmed();
    if (needle.isEmpty()) {
        return true;
    }
    const QStringList words = needle.split(QLatin1Char(' '), Qt::SkipEmptyParts);
    QString hay = entry.name() + QLatin1Char('\n') + entry.app + QLatin1Char('\n') + entry.title + QLatin1Char('\n') + entry.text + QLatin1Char('\n') + entry.time.toString(QStringLiteral("yyyy-MM-dd"));
    for (const UploadRecord &upload : entry.uploads) {
        hay += QLatin1Char('\n') + upload.url + QLatin1Char('\n') + upload.name;
    }
    for (const QString &word : words) {
        if (!hay.contains(word, Qt::CaseInsensitive)) {
            return false;
        }
    }
    return true;
}

void History::refilter()
{
    beginResetModel();
    m_rows.clear();
    for (int i = 0; i < m_all.size(); ++i) {
        if (matches(m_all.at(i))) {
            m_rows.append(i);
        }
    }
    endResetModel();
    Q_EMIT countChanged();
}

void History::load()
{
    QFile file(indexPath());
    QList<HistoryEntry> loaded;
    bool dropped = false;
    if (file.open(QIODevice::ReadOnly)) {
        const QJsonArray list = QJsonDocument::fromJson(file.readAll()).object().value(QStringLiteral("entries")).toArray();
        for (const QJsonValue &value : list) {
            HistoryEntry entry = HistoryEntry::fromJson(value.toObject());
            if (entry.id.isEmpty()) {
                continue;
            }
            if (entry.kind != QLatin1String("text") && !entry.path.isEmpty() && !QFileInfo::exists(entry.path)) {
                QFile::remove(thumbPath(entry.id));
                dropped = true;
                continue;
            }
            loaded.append(entry);
        }
    }
    std::stable_sort(loaded.begin(), loaded.end(), [](const HistoryEntry &a, const HistoryEntry &b) {
        return a.time > b.time;
    });
    m_all = loaded;
    refilter();
    if (dropped) {
        save();
    }
    for (const HistoryEntry &entry : std::as_const(m_all)) {
        if (entry.kind != QLatin1String("text") && !QFileInfo::exists(thumbPath(entry.id))) {
            makeThumbnail(entry.id, entry.path, entry.kind, QImage());
        }
    }
    Q_EMIT changed();
}

bool History::save() const
{
    QJsonArray list;
    for (const HistoryEntry &entry : m_all) {
        list.append(entry.toJson());
    }
    QDir().mkpath(m_root);
    QSaveFile file(indexPath());
    if (!file.open(QIODevice::WriteOnly)) {
        return false;
    }
    file.write(QJsonDocument(QJsonObject{{QStringLiteral("version"), 1}, {QStringLiteral("entries"), list}}).toJson(QJsonDocument::Indented));
    return file.commit();
}

QString History::add(HistoryEntry entry, const QImage &preview)
{
    if (entry.id.isEmpty()) {
        entry.id = QUuid::createUuid().toString(QUuid::WithoutBraces).left(13).remove(QLatin1Char('-'));
    }
    if (!entry.time.isValid()) {
        entry.time = QDateTime::currentDateTime();
    }
    if (entry.bytes <= 0 && !entry.path.isEmpty()) {
        entry.bytes = QFileInfo(entry.path).size();
    }
    if (entry.kind == QLatin1String("text") && entry.bytes <= 0) {
        entry.bytes = entry.text.toUtf8().size();
    }
    m_all.prepend(entry);
    for (int &row : m_rows) {
        ++row;
    }
    if (matches(entry)) {
        beginInsertRows(QModelIndex(), 0, 0);
        m_rows.prepend(0);
        endInsertRows();
    }
    Q_EMIT countChanged();
    save();
    if (!preview.isNull() || entry.kind != QLatin1String("text")) {
        makeThumbnail(entry.id, entry.path, entry.kind, preview);
    }
    Q_EMIT changed();
    return entry.id;
}

bool History::contains(const QString &id) const
{
    return std::any_of(m_all.begin(), m_all.end(), [&id](const HistoryEntry &entry) {
        return entry.id == id;
    });
}

HistoryEntry History::entry(const QString &id) const
{
    for (const HistoryEntry &entry : m_all) {
        if (entry.id == id) {
            return entry;
        }
    }
    return {};
}

QList<HistoryEntry> History::entries() const
{
    return m_all;
}

QList<HistoryEntry> History::recent(int count, const QString &kind) const
{
    QList<HistoryEntry> out;
    for (const HistoryEntry &entry : m_all) {
        if (out.size() >= count) {
            break;
        }
        if (kind.isEmpty() || entry.kind == kind) {
            out.append(entry);
        }
    }
    return out;
}

int History::rowOf(const QString &id) const
{
    for (int row = 0; row < m_rows.size(); ++row) {
        if (m_all.at(m_rows.at(row)).id == id) {
            return row;
        }
    }
    return -1;
}

void History::update(const QString &id, const std::function<void(HistoryEntry &)> &change)
{
    for (int i = 0; i < m_all.size(); ++i) {
        if (m_all[i].id == id) {
            change(m_all[i]);
            save();
            const int row = rowOf(id);
            if (row >= 0) {
                Q_EMIT dataChanged(index(row), index(row));
            }
            Q_EMIT changed();
            return;
        }
    }
}

void History::addUpload(const QString &id, const UploadRecord &upload)
{
    update(id, [&upload](HistoryEntry &entry) {
        entry.uploads.append(upload);
    });
}

void History::relocate(const QString &id, const QString &path)
{
    update(id, [&path](HistoryEntry &entry) {
        entry.path = path;
        entry.bytes = QFileInfo(path).size();
        entry.temporary = false;
    });
}

void History::removeFiles(const HistoryEntry &entry, bool deleteFile) const
{
    QFile::remove(thumbPath(entry.id));
    if (entry.path.isEmpty()) {
        return;
    }
    if (entry.temporary) {
        QFile::remove(entry.path);
    } else if (deleteFile) {
        QFile file(entry.path);
        if (!file.moveToTrash()) {
            file.remove();
        }
    }
}

bool History::remove(const QString &id, bool deleteFile)
{
    for (int i = 0; i < m_all.size(); ++i) {
        if (m_all.at(i).id != id) {
            continue;
        }
        const HistoryEntry entry = m_all.at(i);
        const int row = rowOf(id);
        if (row >= 0) {
            beginRemoveRows(QModelIndex(), row, row);
        }
        m_all.removeAt(i);
        m_rows.clear();
        for (int k = 0; k < m_all.size(); ++k) {
            if (matches(m_all.at(k))) {
                m_rows.append(k);
            }
        }
        if (row >= 0) {
            endRemoveRows();
        }
        removeFiles(entry, deleteFile);
        save();
        Q_EMIT countChanged();
        Q_EMIT changed();
        return true;
    }
    return false;
}

void History::clear(bool deleteFiles)
{
    beginResetModel();
    for (const HistoryEntry &entry : std::as_const(m_all)) {
        removeFiles(entry, deleteFiles);
    }
    m_all.clear();
    m_rows.clear();
    endResetModel();
    save();
    Q_EMIT countChanged();
    Q_EMIT changed();
}

int History::prune(int days, qint64 maxBytes, bool deleteFiles, const QDateTime &now)
{
    QList<HistoryEntry> kept;
    QList<HistoryEntry> gone;
    const QDateTime cutoff = days > 0 ? now.addDays(-days) : QDateTime();
    for (const HistoryEntry &entry : std::as_const(m_all)) {
        if (cutoff.isValid() && entry.time < cutoff) {
            gone.append(entry);
        } else {
            kept.append(entry);
        }
    }
    if (maxBytes > 0) {
        qint64 sum = 0;
        QList<HistoryEntry> within;
        for (const HistoryEntry &entry : std::as_const(kept)) {
            sum += entry.bytes;
            if (sum > maxBytes && !within.isEmpty()) {
                gone.append(entry);
            } else {
                within.append(entry);
            }
        }
        kept = within;
    }
    if (gone.isEmpty()) {
        return 0;
    }
    for (const HistoryEntry &entry : std::as_const(gone)) {
        removeFiles(entry, deleteFiles);
    }
    m_all = kept;
    refilter();
    save();
    Q_EMIT changed();
    return int(gone.size());
}

void History::setVideoThumbnailer(const std::function<QImage(const QString &)> &thumbnailer)
{
    m_videoThumbnailer = thumbnailer;
}

void History::makeThumbnail(const QString &id, const QString &path, const QString &kind, const QImage &preview)
{
    const QString target = thumbPath(id);
    QPointer<History> self(this);
    const auto video = m_videoThumbnailer;
    m_pool.start([self, id, path, kind, preview, target, video]() {
        QImage image = preview;
        if (image.isNull() && kind == QLatin1String("image")) {
            QImageReader reader(path);
            reader.setAutoTransform(true);
            const QSize full = reader.size();
            if (full.isValid() && (full.width() > thumbBound.width() * 2 || full.height() > thumbBound.height() * 2)) {
                reader.setScaledSize(full.scaled(thumbBound * 2, Qt::KeepAspectRatio));
            }
            image = reader.read();
        } else if (image.isNull() && kind == QLatin1String("video") && video) {
            image = video(path);
        }
        const QImage thumb = scaledThumb(image);
        if (thumb.isNull()) {
            return;
        }
        QSaveFile file(target);
        if (!file.open(QIODevice::WriteOnly) || !thumb.save(&file, "JPG", 86) || !file.commit()) {
            return;
        }
        QMetaObject::invokeMethod(self.data(), [self, id]() {
            if (!self) {
                return;
            }
            self->m_thumbVersion[id] += 1;
            const int row = self->rowOf(id);
            if (row >= 0) {
                Q_EMIT self->dataChanged(self->index(row), self->index(row), {ThumbRole});
            }
            Q_EMIT self->thumbnailReady(id);
            Q_EMIT self->changed();
        }, Qt::QueuedConnection);
    });
}

void History::waitForThumbnails()
{
    m_pool.waitForDone();
}

QVariantMap History::toMap(const HistoryEntry &entry) const
{
    QVariantList uploads;
    for (const UploadRecord &upload : entry.uploads) {
        uploads.append(QVariantMap{
            {QStringLiteral("destination"), upload.destination},
            {QStringLiteral("name"), upload.name},
            {QStringLiteral("url"), upload.url},
            {QStringLiteral("deleteUrl"), upload.deleteUrl},
            {QStringLiteral("timeText"), timeText(upload.time)},
        });
    }
    const QString thumb = thumbPath(entry.id);
    return {
        {QStringLiteral("entryId"), entry.id},
        {QStringLiteral("kind"), entry.kind},
        {QStringLiteral("path"), entry.path},
        {QStringLiteral("name"), entry.name()},
        {QStringLiteral("thumb"), QFileInfo::exists(thumb) ? QUrl::fromLocalFile(thumb).toString() + QStringLiteral("?v=%1").arg(m_thumbVersion.value(entry.id)) : QString()},
        {QStringLiteral("imageWidth"), entry.size.width()},
        {QStringLiteral("imageHeight"), entry.size.height()},
        {QStringLiteral("bytes"), double(entry.bytes)},
        {QStringLiteral("sizeText"), entry.kind == QLatin1String("text") ? QStringLiteral("%1 characters").arg(entry.text.size()) : QLocale().formattedDataSize(entry.bytes, 1, QLocale::DataSizeTraditionalFormat)},
        {QStringLiteral("timeText"), timeText(entry.time)},
        {QStringLiteral("app"), entry.app},
        {QStringLiteral("windowTitle"), entry.title},
        {QStringLiteral("text"), entry.text},
        {QStringLiteral("url"), entry.lastUrl()},
        {QStringLiteral("uploads"), uploads},
        {QStringLiteral("temporary"), entry.temporary},
        {QStringLiteral("folder"), entry.path.isEmpty() ? QString() : QFileInfo(entry.path).absolutePath()},
    };
}

QVariantMap History::get(const QString &id) const
{
    for (const HistoryEntry &entry : m_all) {
        if (entry.id == id) {
            return toMap(entry);
        }
    }
    return {};
}

QVariantList History::recentList(int count, const QString &skip) const
{
    QVariantList out;
    for (const HistoryEntry &entry : m_all) {
        if (out.size() >= count) {
            break;
        }
        if (entry.id != skip) {
            out.append(toMap(entry));
        }
    }
    return out;
}

int History::indexOf(const QString &id) const
{
    return rowOf(id);
}

QString History::idAt(int row) const
{
    return row >= 0 && row < m_rows.size() ? m_all.at(m_rows.at(row)).id : QString();
}
