#include "appindex.h"

#include <KApplicationTrader>
#include <KConfigGroup>
#include <KDesktopFile>

#include <QCollator>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileInfo>
#include <QSet>
#include <QStandardPaths>

#include <algorithm>

namespace
{
const QString Desktop = QStringLiteral(".desktop");

bool hasAny(const QStringList &categories, std::initializer_list<const char *> names)
{
    for (const char *name : names) {
        if (categories.contains(QLatin1String(name), Qt::CaseInsensitive)) {
            return true;
        }
    }
    return false;
}

QStringList words(const QString &folded)
{
    QStringList out;
    QString cur;
    for (const QChar c : folded) {
        if (c.isLetterOrNumber()) {
            cur += c;
        } else if (!cur.isEmpty()) {
            out << cur;
            cur.clear();
        }
    }
    if (!cur.isEmpty()) {
        out << cur;
    }
    return out;
}

bool wordStarts(const QString &folded, const QString &q)
{
    const QStringList list = words(folded);
    for (const QString &w : list) {
        if (w.startsWith(q)) {
            return true;
        }
    }
    int pos = folded.indexOf(q);
    while (pos > 0) {
        if (!folded.at(pos - 1).isLetterOrNumber()) {
            return true;
        }
        pos = folded.indexOf(q, pos + 1);
    }
    return false;
}

int subsequence(const QString &text, const QString &q)
{
    if (q.size() < 2 || text.isEmpty()) {
        return 0;
    }
    int at = 0;
    int gaps = 0;
    int first = -1;
    for (const QChar c : q) {
        if (c.isSpace()) {
            continue;
        }
        const int found = text.indexOf(c, at);
        if (found < 0) {
            return 0;
        }
        if (first < 0) {
            first = found;
        } else {
            gaps += found - at;
        }
        at = found + 1;
    }
    int score = 100 + std::max(0, 60 - gaps * 6);
    if (first == 0 || (first > 0 && !text.at(first - 1).isLetterOrNumber())) {
        score += 20;
    }
    return std::min(score, 199);
}

int scoreWord(const AppEntry &e, const QString &q)
{
    if (q.isEmpty()) {
        return 1;
    }
    if (e.foldedName == q) {
        return 1000;
    }
    if (e.foldedName.startsWith(q)) {
        return 950 - std::min(50, int(e.foldedName.size() - q.size()));
    }
    if (wordStarts(e.foldedName, q)) {
        return 850;
    }
    if (e.foldedName.contains(q)) {
        return 750;
    }
    if (e.foldedGeneric.startsWith(q) || wordStarts(e.foldedGeneric, q)) {
        return 650;
    }
    for (const QString &k : e.foldedKeywords) {
        if (k.startsWith(q)) {
            return k == q ? 600 : 560;
        }
    }
    if (e.foldedGeneric.contains(q)) {
        return 500;
    }
    if (q.size() >= 2 && wordStarts(e.foldedId, q)) {
        return 460;
    }
    for (const QString &k : e.foldedKeywords) {
        if (q.size() >= 3 && k.contains(q)) {
            return 420;
        }
    }
    for (const QString &c : e.foldedCategories) {
        if (q.size() >= 3 && c.startsWith(q)) {
            return 300;
        }
    }
    if (q.size() >= 3 && wordStarts(e.foldedComment, q)) {
        return 250;
    }
    return subsequence(e.foldedName, q);
}

QString resolvePath(const QString &entryPath)
{
    if (entryPath.isEmpty() || QDir::isAbsolutePath(entryPath)) {
        return entryPath;
    }
    const QString found = QStandardPaths::locate(QStandardPaths::GenericDataLocation, QStringLiteral("applications/") + entryPath);
    return found.isEmpty() ? entryPath : found;
}

QString canonical(const QString &dir)
{
    const QString c = QFileInfo(dir).canonicalFilePath();
    return c.isEmpty() ? QDir::cleanPath(dir) : c;
}

QString desktopId(const QDir &base, const QString &file)
{
    const QString rel = base.relativeFilePath(file);
    return rel.left(rel.size() - Desktop.size()).replace(QLatin1Char('/'), QLatin1Char('-'));
}

bool hasDesktopEntry(const QString &file)
{
    KDesktopFile df(file);
    return df.hasGroup(QStringLiteral("Desktop Entry"));
}

bool isVisibleDesktop(const KDesktopFile &df, const KService::Ptr &s)
{
    if (df.desktopGroup().readEntry("Hidden", false) || df.noDisplay()) {
        return false;
    }
    return s->isValid() && s->isApplication() && !s->noDisplay() && !s->terminal() && s->showInCurrentDesktop() && s->showOnCurrentPlatform() && !s->name().trimmed().isEmpty();
}

bool isTabletOnly(const KDesktopFile &df)
{
    return df.desktopGroup().readEntry("X-Kwick-TabletOnly", false);
}

bool isTabletOnlyFile(const QString &path)
{
    if (path.isEmpty() || !QFileInfo::exists(path)) {
        return false;
    }
    KDesktopFile df(path);
    return df.hasGroup(QStringLiteral("Desktop Entry")) && isTabletOnly(df);
}

QString highestPriorityFile(const QString &path, const QString &storageId, const QStringList &stdDirs)
{
    QString rel;
    const QString canonPath = canonical(path);
    for (const QString &dir : stdDirs) {
        const QString canonDir = canonical(dir);
        if (!canonDir.isEmpty() && canonPath.startsWith(canonDir + QLatin1Char('/'))) {
            rel = QDir(canonDir).relativeFilePath(canonPath);
            break;
        }
    }
    if (!rel.isEmpty()) {
        const QString located = QStandardPaths::locate(QStandardPaths::ApplicationsLocation, rel);
        if (!located.isEmpty()) {
            return located;
        }
    }
    if (!storageId.isEmpty() && storageId != rel) {
        return QStandardPaths::locate(QStandardPaths::ApplicationsLocation, storageId);
    }
    return QString();
}
}

QList<AppGroup> AppIndex::groups()
{
    return {
        {QStringLiteral("all"), QStringLiteral("All")},
        {QStringLiteral("creativity"), QStringLiteral("Creativity")},
        {QStringLiteral("productivity"), QStringLiteral("Productivity")},
        {QStringLiteral("utilities"), QStringLiteral("Utilities")},
        {QStringLiteral("games"), QStringLiteral("Games")},
        {QStringLiteral("development"), QStringLiteral("Development")},
        {QStringLiteral("internet"), QStringLiteral("Internet")},
        {QStringLiteral("education"), QStringLiteral("Education")},
        {QStringLiteral("system"), QStringLiteral("System")},
        {QStringLiteral("other"), QStringLiteral("Other")},
    };
}

QString AppIndex::groupFor(const QStringList &c)
{
    if (hasAny(c, {"Game"})) {
        return QStringLiteral("games");
    }
    if (hasAny(c, {"Development", "IDE", "Debugger", "RevisionControl", "GUIDesigner"})) {
        return QStringLiteral("development");
    }
    if (hasAny(c, {"Graphics", "AudioVideo", "Audio", "Video", "Photography", "2DGraphics", "3DGraphics", "RasterGraphics", "VectorGraphics", "Music", "Recorder", "Player"})) {
        return QStringLiteral("creativity");
    }
    if (hasAny(c, {"Office", "WordProcessor", "Spreadsheet", "Presentation", "Calendar", "ContactManagement", "Finance", "ProjectManagement", "Publishing", "Database"})) {
        return QStringLiteral("productivity");
    }
    if (hasAny(c, {"Network", "WebBrowser", "Email", "Chat", "InstantMessaging", "IRCClient", "Feed", "FileTransfer", "P2P", "News", "VideoConference", "Telephony"})) {
        return QStringLiteral("internet");
    }
    if (hasAny(c, {"Education", "Science", "Math", "Astronomy", "Languages", "Geography"})) {
        return QStringLiteral("education");
    }
    if (hasAny(c, {"Settings", "PackageManager", "HardwareSettings", "DesktopSettings", "Security"})) {
        return QStringLiteral("system");
    }
    if (hasAny(c, {"Utility", "Accessories", "TerminalEmulator", "TextEditor", "Archiving", "Compression", "Calculator", "Monitor", "FileManager", "FileTools", "Filesystem", "System", "Viewer", "Accessibility"})) {
        return QStringLiteral("utilities");
    }
    return QStringLiteral("other");
}

QString AppIndex::fold(const QString &text)
{
    const QString decomposed = text.normalized(QString::NormalizationForm_KD);
    QString out;
    out.reserve(decomposed.size());
    for (const QChar c : decomposed) {
        const QChar::Category cat = c.category();
        if (cat == QChar::Mark_NonSpacing || cat == QChar::Mark_SpacingCombining || cat == QChar::Mark_Enclosing) {
            continue;
        }
        out += c.toLower();
    }
    return out.simplified();
}

int AppIndex::score(const AppEntry &entry, const QString &q)
{
    if (q.isEmpty()) {
        return 1;
    }
    const int whole = scoreWord(entry, q);
    if (whole > 0 || !q.contains(QLatin1Char(' '))) {
        return whole;
    }
    int least = 0;
    const QStringList parts = q.split(QLatin1Char(' '), Qt::SkipEmptyParts);
    for (const QString &part : parts) {
        const int s = scoreWord(entry, part);
        if (s <= 0) {
            return 0;
        }
        least = least == 0 ? s : std::min(least, s);
    }
    return std::max(1, least - 1);
}

QList<int> AppIndex::filter(const QList<AppEntry> &entries, const QString &query, const QString &group)
{
    const QString q = fold(query);
    const bool everyGroup = group.isEmpty() || group == QLatin1String("all");
    const bool tablet = tabletModeEnabled();
    QList<QPair<int, int>> hits;
    for (int i = 0; i < entries.size(); ++i) {
        const AppEntry &e = entries.at(i);
        if (e.tabletOnly && !tablet) {
            continue;
        }
        if (!everyGroup && e.group != group) {
            continue;
        }
        const int s = score(e, q);
        if (s > 0) {
            hits.append({s, i});
        }
    }
    if (!q.isEmpty()) {
        std::stable_sort(hits.begin(), hits.end(), [](const QPair<int, int> &a, const QPair<int, int> &b) {
            return a.first > b.first;
        });
    }
    QList<int> out;
    out.reserve(hits.size());
    for (const auto &h : hits) {
        out << h.second;
    }
    return out;
}

QString AppIndex::touchConfigPath()
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick/touch");
}

bool AppIndex::tabletModeEnabled()
{
    QFile file(touchConfigPath());
    if (!file.open(QIODevice::ReadOnly)) {
        return false;
    }
    QString value;
    const QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'));
    for (const QString &line : lines) {
        if (line.startsWith(QLatin1String("tabletnow="))) {
            value = line.mid(10).trimmed();
        }
    }
    return value == QLatin1String("yes");
}

QStringList AppIndex::extraDirs()
{
    const QString home = QDir::homePath();
    QString state = qEnvironmentVariable("XDG_STATE_HOME");
    if (state.isEmpty()) {
        state = home + QStringLiteral("/.local/state");
    }
    QString data = qEnvironmentVariable("XDG_DATA_HOME");
    if (data.isEmpty()) {
        data = home + QStringLiteral("/.local/share");
    }
    const QStringList candidates = {
        home + QStringLiteral("/.nix-profile/share/applications"),
        state + QStringLiteral("/nix/profile/share/applications"),
        QStringLiteral("/nix/var/nix/profiles/default/share/applications"),
        QStringLiteral("/run/current-system/sw/share/applications"),
        data + QStringLiteral("/flatpak/exports/share/applications"),
        QStringLiteral("/var/lib/flatpak/exports/share/applications"),
    };
    QSet<QString> standard;
    const QStringList std = QStandardPaths::standardLocations(QStandardPaths::GenericDataLocation);
    for (const QString &d : std) {
        standard.insert(canonical(d + QStringLiteral("/applications")));
    }
    QStringList out;
    QSet<QString> seen;
    for (const QString &dir : candidates) {
        if (!QFileInfo(dir).isDir()) {
            continue;
        }
        const QString c = canonical(dir);
        if (standard.contains(c) || seen.contains(c)) {
            continue;
        }
        seen.insert(c);
        out << dir;
    }
    return out;
}

QStringList AppIndex::sourceDirs(const QStringList &extra)
{
    QStringList out;
    QSet<QString> seen;
    auto add = [&](const QStringList &list) {
        for (const QString &dir : list) {
            if (!QFileInfo(dir).isDir()) {
                continue;
            }
            const QString c = canonical(dir);
            if (seen.contains(c)) {
                continue;
            }
            seen.insert(c);
            out << dir;
        }
    };
    add(QStandardPaths::standardLocations(QStandardPaths::ApplicationsLocation));
    add(extra);
    return out;
}

QString AppIndex::fingerprint(const QStringList &dirs)
{
    QString out;
    for (const QString &dir : dirs) {
        const QFileInfo info(dir);
        out += canonical(dir) + QLatin1Char(':') + QString::number(info.lastModified().toMSecsSinceEpoch()) + QLatin1Char(';');
    }
    out += QStringLiteral("tablet:") + (tabletModeEnabled() ? QLatin1Char('1') : QLatin1Char('0')) + QLatin1Char(';');
    return out;
}

AppEntry AppIndex::entryFor(const KService::Ptr &s, const QString &path)
{
    AppEntry e;
    QString storage = s->menuId();
    if (storage.isEmpty()) {
        storage = QFileInfo(path).fileName();
    }
    e.storageId = storage;
    e.id = storage.endsWith(Desktop) ? storage.left(storage.size() - Desktop.size()) : storage;
    e.name = s->name().trimmed();
    e.genericName = s->genericName().trimmed();
    e.comment = s->comment().trimmed();
    e.icon = s->icon();
    e.path = path;
    e.keywords = s->keywords();
    e.categories = s->categories();
    e.group = groupFor(e.categories);
    e.foldedName = fold(e.name);
    e.foldedGeneric = fold(e.genericName);
    e.foldedComment = fold(e.comment);
    e.foldedId = fold(QString(e.id).replace(QLatin1Char('.'), QLatin1Char(' ')).replace(QLatin1Char('-'), QLatin1Char(' ')).replace(QLatin1Char('_'), QLatin1Char(' ')));
    for (const QString &k : std::as_const(e.keywords)) {
        const QString f = fold(k);
        if (!f.isEmpty()) {
            e.foldedKeywords << f;
        }
    }
    for (const QString &c : std::as_const(e.categories)) {
        e.foldedCategories << fold(c);
    }
    e.tabletOnly = isTabletOnlyFile(path);
    e.service = s;
    return e;
}

QList<AppEntry> AppIndex::load(const QStringList &extra, const QStringList &skip)
{
    QList<AppEntry> out;
    QSet<QString> seen;
    const bool tablet = tabletModeEnabled();
    for (const QString &id : skip) {
        seen.insert(id);
    }
    const QStringList stdDirs = QStandardPaths::standardLocations(QStandardPaths::ApplicationsLocation);
    const KService::List services = KApplicationTrader::query([](const KService::Ptr &s) {
        return s->isApplication() && !s->noDisplay() && !s->terminal() && s->showInCurrentDesktop() && s->showOnCurrentPlatform() && !s->name().trimmed().isEmpty();
    });
    for (const KService::Ptr &s : services) {
        const QString path = resolvePath(s->entryPath());
        AppEntry e = entryFor(s, path);
        if (seen.contains(e.id)) {
            continue;
        }
        const QString top = highestPriorityFile(path, e.storageId, stdDirs);
        if (!top.isEmpty() && canonical(top) != canonical(path)) {
            KDesktopFile df(top);
            if (df.hasGroup(QStringLiteral("Desktop Entry"))) {
                seen.insert(e.id);
                if (df.desktopGroup().readEntry("Hidden", false) || df.noDisplay()) {
                    continue;
                }
                const bool tabletOnly = isTabletOnly(df);
                if (tabletOnly && !tablet) {
                    continue;
                }
                KService::Ptr overrideService(new KService(&df, top));
                if (!isVisibleDesktop(df, overrideService)) {
                    continue;
                }
                const QString id = e.id;
                e = entryFor(overrideService, top);
                e.id = id;
                e.storageId = id + Desktop;
                e.tabletOnly = tabletOnly;
                out << e;
                continue;
            }
        }
        seen.insert(e.id);
        if (e.tabletOnly && !tablet) {
            continue;
        }
        out << e;
    }
    QStringList dirs;
    const bool fallback = services.isEmpty();
    if (fallback) {
        dirs = sourceDirs(extra);
    } else {
        if (!extra.isEmpty()) {
            for (const QString &dir : stdDirs) {
                if (!QFileInfo(dir).isDir()) {
                    continue;
                }
                const QDir base(dir);
                QDirIterator it(dir, {QStringLiteral("*.desktop")}, QDir::Files | QDir::Readable, QDirIterator::Subdirectories | QDirIterator::FollowSymlinks);
                while (it.hasNext()) {
                    const QString file = it.next();
                    const QString id = desktopId(base, file);
                    if (seen.contains(id)) {
                        continue;
                    }
                    if (hasDesktopEntry(file)) {
                        seen.insert(id);
                    }
                }
            }
        }
        dirs = extra;
    }
    for (const QString &dir : std::as_const(dirs)) {
        if (!QFileInfo(dir).isDir()) {
            continue;
        }
        const QDir base(dir);
        QDirIterator it(dir, {QStringLiteral("*.desktop")}, QDir::Files | QDir::Readable, QDirIterator::Subdirectories | QDirIterator::FollowSymlinks);
        QStringList files;
        while (it.hasNext()) {
            files << it.next();
        }
        std::sort(files.begin(), files.end());
        for (const QString &file : std::as_const(files)) {
            const QString id = desktopId(base, file);
            if (seen.contains(id)) {
                continue;
            }
            KDesktopFile df(file);
            if (!df.hasGroup(QStringLiteral("Desktop Entry"))) {
                continue;
            }
            seen.insert(id);
            if (df.desktopGroup().readEntry("Hidden", false) || df.noDisplay()) {
                continue;
            }
            const bool tabletOnly = isTabletOnly(df);
            if (tabletOnly && !tablet) {
                continue;
            }
            KService::Ptr s(new KService(&df, file));
            if (!isVisibleDesktop(df, s)) {
                continue;
            }
            AppEntry e = entryFor(s, file);
            e.id = id;
            e.storageId = id + Desktop;
            e.tabletOnly = tabletOnly;
            out << e;
        }
    }
    QCollator collator;
    collator.setCaseSensitivity(Qt::CaseInsensitive);
    collator.setNumericMode(true);
    std::stable_sort(out.begin(), out.end(), [&collator](const AppEntry &a, const AppEntry &b) {
        const int c = collator.compare(a.name, b.name);
        return c != 0 ? c < 0 : a.id < b.id;
    });
    return out;
}
