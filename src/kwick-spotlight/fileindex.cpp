#include "fileindex.h"

#include <QByteArrayView>
#include <QDateTime>
#include <QFile>
#include <QMutexLocker>
#include <QStandardPaths>
#include <QThread>
#include <QThreadPool>

#include <algorithm>
#include <cstring>
#include <dirent.h>
#include <fcntl.h>
#include <string>
#include <sys/stat.h>
#include <utility>

namespace
{
constexpr std::size_t MaxEntries = 400000;
constexpr std::size_t EfficientMaxEntries = 100000;
constexpr int MaxDepth = 16;
constexpr int EfficientMaxDepth = 10;

bool efficientMode()
{
    static std::atomic<qint64> checkedAt{0};
    static std::atomic<bool> cached{false};
    const qint64 now = QDateTime::currentSecsSinceEpoch();
    const qint64 prev = checkedAt.load(std::memory_order_relaxed);
    if (prev != 0 && now - prev < 60) {
        return cached.load(std::memory_order_relaxed);
    }
    bool eff = false;
    QFile file(QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick/performance"));
    if (file.open(QIODevice::ReadOnly)) {
        const QByteArray raw = file.read(4096);
        for (const QByteArray &line : raw.split('\n')) {
            if (line.trimmed() == "efficient=true") {
                eff = true;
                break;
            }
        }
    }
    cached.store(eff, std::memory_order_relaxed);
    checkedAt.store(now, std::memory_order_relaxed);
    return eff;
}

bool skipped(const char *name)
{
    if (name[0] == '.') {
        return true;
    }
    static const char *const names[] = {"node_modules", "__pycache__", "lost+found", "CMakeFiles"};
    for (const char *n : names) {
        if (std::strcmp(name, n) == 0) {
            return true;
        }
    }
    return false;
}

bool separator(char c)
{
    return c == ' ' || c == '-' || c == '_' || c == '.' || c == '(' || c == '[';
}
}

FileIndex::FileIndex(const QString &root)
    : m_root(root)
    , m_state(std::make_shared<State>())
{
}

std::shared_ptr<const FileIndex::Data> FileIndex::data() const
{
    QMutexLocker locker(&m_state->lock);
    return m_state->data;
}

void FileIndex::refresh(int maxAgeSeconds)
{
    const auto current = data();
    const qint64 now = QDateTime::currentSecsSinceEpoch();
    const int effectiveAge = efficientMode() ? std::max(maxAgeSeconds, 300) : maxAgeSeconds;
    if (current && now - current->built < effectiveAge) {
        return;
    }
    if (m_state->scanning.exchange(true)) {
        return;
    }
    QThreadPool::globalInstance()->start([state = m_state, root = m_root]() {
        auto fresh = scan(root);
        {
            QMutexLocker locker(&state->lock);
            state->data = std::move(fresh);
        }
        state->scanning.store(false);
    });
}

void FileIndex::ensure()
{
    for (int i = 0; i < 100 && !data(); ++i) {
        if (!m_state->scanning.exchange(true)) {
            auto fresh = scan(m_root);
            QMutexLocker locker(&m_state->lock);
            m_state->data = std::move(fresh);
            m_state->scanning.store(false);
            return;
        }
        QThread::msleep(20);
    }
}

std::shared_ptr<const FileIndex::Data> FileIndex::scan(const QString &root)
{
    const bool efficient = efficientMode();
    const std::size_t maxEntries = efficient ? EfficientMaxEntries : MaxEntries;
    const int maxDepth = efficient ? EfficientMaxDepth : MaxDepth;
    auto d = std::make_shared<Data>();
    d->entries.reserve(efficient ? 8192 : 16384);
    d->names.reserve(efficient ? 131072 : 262144);
    d->lowers.reserve(efficient ? 131072 : 262144);
    struct Pending {
        quint32 index;
        std::string path;
        int depth;
    };
    std::vector<Pending> stack;
    stack.reserve(256);
    stack.push_back({UINT32_MAX, QFile::encodeName(root).toStdString(), 0});
    char asciiLower[512];
    while (!stack.empty() && d->entries.size() < maxEntries) {
        Pending dir = std::move(stack.back());
        stack.pop_back();
        DIR *handle = opendir(dir.path.c_str());
        if (!handle) {
            continue;
        }
        const int fd = dirfd(handle);
        while (dirent *e = readdir(handle)) {
            if (skipped(e->d_name)) {
                continue;
            }
            if (e->d_type != DT_UNKNOWN && e->d_type != DT_DIR && e->d_type != DT_REG) {
                continue;
            }
            struct stat st;
            if (fstatat(fd, e->d_name, &st, AT_SYMLINK_NOFOLLOW) != 0) {
                continue;
            }
            const bool isDir = S_ISDIR(st.st_mode);
            if (!isDir && !S_ISREG(st.st_mode)) {
                continue;
            }
            const std::size_t nameLen = std::strlen(e->d_name);
            if (nameLen == 0 || nameLen > 0xffff) {
                continue;
            }
            bool ascii = nameLen <= sizeof(asciiLower);
            if (ascii) {
                for (std::size_t k = 0; k < nameLen; ++k) {
                    const unsigned char ch = static_cast<unsigned char>(e->d_name[k]);
                    if (ch >= 0x80) {
                        ascii = false;
                        break;
                    }
                    asciiLower[k] = (ch >= 'A' && ch <= 'Z') ? static_cast<char>(ch + ('a' - 'A')) : static_cast<char>(ch);
                }
            }
            Entry entry;
            entry.parent = dir.index;
            entry.name = quint32(d->names.size());
            entry.nameLen = quint16(nameLen);
            entry.lower = quint32(d->lowers.size());
            entry.depth = quint16(dir.depth);
            entry.dir = isDir;
            entry.mtime = st.st_mtim.tv_sec;
            if (ascii) {
                entry.lowerLen = quint16(nameLen);
                d->names.append(e->d_name, qsizetype(nameLen));
                d->lowers.append(asciiLower, qsizetype(nameLen));
            } else {
                const QByteArray lower = QString::fromUtf8(e->d_name, qsizetype(nameLen)).toLower().toUtf8();
                if (lower.size() > 0xffff) {
                    continue;
                }
                entry.lowerLen = quint16(lower.size());
                d->names.append(e->d_name, qsizetype(nameLen));
                d->lowers.append(lower);
            }
            d->entries.push_back(entry);
            if (isDir && dir.depth + 1 < maxDepth) {
                stack.push_back({quint32(d->entries.size() - 1), dir.path + '/' + e->d_name, dir.depth + 1});
            }
            if (d->entries.size() >= maxEntries) {
                break;
            }
        }
        closedir(handle);
    }
    d->built = QDateTime::currentSecsSinceEpoch();
    d->entries.shrink_to_fit();
    d->names.squeeze();
    d->lowers.squeeze();
    return d;
}

QString FileIndex::pathOf(const Data &d, quint32 index) const
{
    QByteArray path;
    std::vector<quint32> chain;
    for (quint32 i = index; i != UINT32_MAX; i = d.entries[i].parent) {
        chain.push_back(i);
    }
    path = QFile::encodeName(m_root);
    for (auto it = chain.rbegin(); it != chain.rend(); ++it) {
        const Entry &e = d.entries[*it];
        path += '/';
        path += QByteArrayView(d.names.constData() + e.name, e.nameLen);
    }
    return QFile::decodeName(path);
}

FileIndex::Hit FileIndex::hitFor(const Data &d, quint32 index, double score) const
{
    const Entry &e = d.entries[index];
    Hit hit;
    hit.path = pathOf(d, index);
    hit.name = QString::fromUtf8(d.names.constData() + e.name, e.nameLen);
    hit.dir = e.dir;
    hit.mtime = e.mtime;
    hit.score = score;
    return hit;
}

std::vector<FileIndex::Hit> FileIndex::search(const QString &query, int limit, bool filesOnly) const
{
    std::vector<Hit> hits;
    if (limit <= 0) {
        return hits;
    }
    const auto d = data();
    if (!d) {
        return hits;
    }
    const QString lowered = query.trimmed().toLower();
    std::vector<QByteArray> words;
    for (const QString &w : lowered.split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
        words.push_back(w.toUtf8());
    }
    if (words.empty()) {
        return hits;
    }
    const QByteArray whole = lowered.toUtf8();
    const qint64 now = QDateTime::currentSecsSinceEpoch();
    const std::size_t cap = std::size_t(limit);
    std::vector<std::pair<double, quint32>> found;
    found.reserve(cap + 1);
    auto minComp = [](const std::pair<double, quint32> &a, const std::pair<double, quint32> &b) {
        return a.first > b.first;
    };
    const char *lowers = d->lowers.constData();
    for (quint32 i = 0; i < d->entries.size(); ++i) {
        const Entry &e = d->entries[i];
        if (filesOnly && e.dir) {
            continue;
        }
        const QByteArrayView name(lowers + e.lower, e.lowerLen);
        double score = 0.0;
        bool all = true;
        for (std::size_t w = 0; w < words.size(); ++w) {
            const qsizetype pos = name.indexOf(words[w]);
            if (pos < 0) {
                all = false;
                break;
            }
            if (w == 0) {
                if (pos == 0) {
                    score = 0.86;
                } else if (separator(name[pos - 1])) {
                    score = 0.76;
                } else {
                    score = 0.62;
                }
            }
        }
        if (!all) {
            continue;
        }
        if (name == whole) {
            score = 1.0;
        } else if (name.startsWith(whole)) {
            const qsizetype rest = name.size() - whole.size();
            if (name[whole.size()] == '.' && name.indexOf('.', whole.size() + 1) < 0) {
                score = 0.96;
            } else {
                score += 0.06 * std::max<double>(0.0, 1.0 - rest / 40.0);
            }
        }
        const qint64 age = now - e.mtime;
        if (age < 3 * 86400) {
            score += 0.05;
        } else if (age < 30 * 86400) {
            score += 0.025;
        }
        score -= std::min(0.06, e.depth * 0.008);
        if (found.size() < cap) {
            found.emplace_back(score, i);
            std::push_heap(found.begin(), found.end(), minComp);
        } else if (score > found.front().first) {
            std::pop_heap(found.begin(), found.end(), minComp);
            found.back() = {score, i};
            std::push_heap(found.begin(), found.end(), minComp);
        }
    }
    std::sort(found.begin(), found.end(), [](const auto &a, const auto &b) {
        return a.first > b.first;
    });
    hits.reserve(found.size());
    for (const auto &entry : found) {
        hits.push_back(hitFor(*d, entry.second, std::clamp(entry.first, 0.0, 1.0)));
    }
    return hits;
}

std::vector<FileIndex::Hit> FileIndex::recent(int limit) const
{
    std::vector<Hit> hits;
    if (limit <= 0) {
        return hits;
    }
    const auto d = data();
    if (!d) {
        return hits;
    }
    const std::size_t cap = std::size_t(limit);
    std::vector<std::pair<qint64, quint32>> files;
    files.reserve(cap + 1);
    auto minComp = [](const std::pair<qint64, quint32> &a, const std::pair<qint64, quint32> &b) {
        return a.first > b.first;
    };
    for (quint32 i = 0; i < d->entries.size(); ++i) {
        const Entry &e = d->entries[i];
        if (e.dir) {
            continue;
        }
        if (files.size() < cap) {
            files.emplace_back(e.mtime, i);
            std::push_heap(files.begin(), files.end(), minComp);
        } else if (e.mtime > files.front().first) {
            std::pop_heap(files.begin(), files.end(), minComp);
            files.back() = {e.mtime, i};
            std::push_heap(files.begin(), files.end(), minComp);
        }
    }
    std::sort(files.begin(), files.end(), [](const auto &a, const auto &b) {
        return a.first > b.first;
    });
    const std::size_t keep = files.size();
    hits.reserve(keep);
    for (std::size_t i = 0; i < keep; ++i) {
        hits.push_back(hitFor(*d, files[i].second, 1.0 - double(i) / double(keep + 1)));
    }
    return hits;
}
