#include "quicklook.h"
#include "previews.h"

#include <KApplicationTrader>
#include <KConfigGroup>
#include <KFormat>
#include <KIO/OpenFileManagerWindowJob>
#include <KIO/OpenUrlJob>
#include <KSharedConfig>

#include <archive.h>
#include <archive_entry.h>

#include <QClipboard>
#include <QCollator>
#include <QCryptographicHash>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDateTime>
#include <QDir>
#include <QDirIterator>
#include <QFile>
#include <QFileSystemWatcher>
#include <QGuiApplication>
#include <QIcon>
#include <QImageReader>
#include <QLocale>
#include <QMimeData>
#include <QProcess>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickView>
#include <QScreen>
#include <QStandardPaths>
#include <QTextBlock>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextList>
#include <QTextTable>
#include <QTimer>

#include <QRegularExpression>
#include <QSet>
#include <QXmlStreamReader>

#include <cctype>

#include <poppler-qt6.h>

#include <exiv2/exiv2.hpp>

#include "mesh.h"

#include <algorithm>

namespace
{
bool isComic(const QMimeType &type, const QString &suffix)
{
    return type.inherits(QStringLiteral("application/vnd.comicbook+zip")) || type.inherits(QStringLiteral("application/vnd.comicbook-rar"))
        || type.inherits(QStringLiteral("application/x-cb7")) || type.inherits(QStringLiteral("application/x-cbt")) || suffix == QLatin1String("cbz")
        || suffix == QLatin1String("cbr") || suffix == QLatin1String("cb7") || suffix == QLatin1String("cbt");
}

bool isRaw(const QMimeType &type, const QString &suffix)
{
    static const QStringList raws = {QStringLiteral("cr2"), QStringLiteral("cr3"), QStringLiteral("crw"), QStringLiteral("nef"), QStringLiteral("nrw"),
                                     QStringLiteral("arw"), QStringLiteral("srf"), QStringLiteral("sr2"), QStringLiteral("dng"), QStringLiteral("raf"),
                                     QStringLiteral("orf"), QStringLiteral("rw2"), QStringLiteral("pef"), QStringLiteral("srw"), QStringLiteral("x3f"),
                                     QStringLiteral("3fr"), QStringLiteral("iiq"), QStringLiteral("erf"), QStringLiteral("mrw"), QStringLiteral("kdc")};
    return type.inherits(QStringLiteral("image/x-dcraw")) || raws.contains(suffix);
}

QString escaped(const QString &s)
{
    return s.toHtmlEscaped();
}

QString docHtml(const QStringList &blocks, const QString &title)
{
    QString html = QStringLiteral("<html><body>");
    if (!title.isEmpty()) {
        html += QStringLiteral("<h1>") + escaped(title) + QStringLiteral("</h1>");
    }
    html += blocks.join(QString());
    html += QStringLiteral("</body></html>");
    return html;
}

QStringList xmlParagraphs(const QByteArray &xml, const QString &paragraph, const QString &text, const QString &heading, int limit)
{
    QStringList blocks;
    QXmlStreamReader r(xml);
    QString current;
    bool inPara = false;
    bool isHeading = false;
    bool inText = false;
    int depth = 0;
    int chars = 0;
    while (!r.atEnd() && blocks.size() < limit && chars < 400000) {
        const auto token = r.readNext();
        if (token == QXmlStreamReader::StartElement) {
            const QString q = r.qualifiedName().toString();
            if (!text.isEmpty() && q == text) {
                inText = true;
            }
            if (q == paragraph || (!heading.isEmpty() && q == heading)) {
                if (!inPara) {
                    inPara = true;
                    isHeading = q == heading;
                    current.clear();
                    depth = 0;
                }
                ++depth;
            } else if (inPara && (q == QLatin1String("text:s"))) {
                current += QLatin1Char(' ');
            } else if (inPara && (q == QLatin1String("text:tab") || q == QLatin1String("w:tab"))) {
                current += QLatin1Char('\t');
            } else if (inPara && (q == QLatin1String("text:line-break") || q == QLatin1String("w:br") || q == QLatin1String("a:br"))) {
                current += QLatin1Char('\n');
            } else if (inPara && q == QLatin1String("w:pStyle")) {
                const QString style = r.attributes().value(QLatin1String("w:val")).toString();
                isHeading = style.startsWith(QLatin1String("Heading")) || style == QLatin1String("Title");
            }
        } else if (token == QXmlStreamReader::Characters && inPara) {
            if (text.isEmpty() || inText) {
                current += r.text().toString();
            }
        } else if (token == QXmlStreamReader::EndElement) {
            const QString q = r.qualifiedName().toString();
            if (q == text) {
                inText = false;
            }
            if (inPara && (q == paragraph || (!heading.isEmpty() && q == heading))) {
                if (--depth == 0) {
                    inPara = false;
                    const QString t = current.trimmed();
                    if (!t.isEmpty()) {
                        chars += t.size();
                        QString body = escaped(t);
                        body.replace(QLatin1Char('\n'), QStringLiteral("<br>"));
                        blocks.append(isHeading ? QStringLiteral("<h2>") + body + QStringLiteral("</h2>") : QStringLiteral("<p>") + body + QStringLiteral("</p>"));
                    }
                }
            }
        }
    }
    return blocks;
}

QString exifValue(const Exiv2::ExifData &exif, const char *key)
{
    try {
        const auto it = exif.findKey(Exiv2::ExifKey(key));
        if (it == exif.end()) {
            return {};
        }
        return QString::fromStdString(it->print(&exif)).trimmed();
    } catch (...) {
        return {};
    }
}
QString kwickFile(const QString &name)
{
    return QStandardPaths::writableLocation(QStandardPaths::GenericConfigLocation) + QStringLiteral("/kwick/") + name;
}

QString readKwick(const QString &name)
{
    QFile file(kwickFile(name));
    return file.open(QIODevice::ReadOnly) ? QString::fromUtf8(file.readAll()).trimmed() : QString();
}

QString keyValue(const QString &text, const QString &key)
{
    const QString prefix = key + QLatin1Char('=');
    for (const QString &line : text.split(QLatin1Char('\n'))) {
        const QString trimmed = line.trimmed();
        if (trimmed.startsWith(prefix)) {
            return trimmed.mid(prefix.size()).trimmed();
        }
    }
    return {};
}

QString iconThemeFor(const QString &layout)
{
    if (layout == QLatin1String("windows")) {
        return QStringLiteral("KwickOS-Fluent");
    }
    if (layout == QLatin1String("linux")) {
        return QStringLiteral("KwickOS-Linux");
    }
    return QStringLiteral("KwickOS");
}

bool isOffice(const QString &mime)
{
    return mime.startsWith(QLatin1String("application/vnd.oasis.opendocument")) || mime.startsWith(QLatin1String("application/vnd.openxmlformats"))
        || mime == QLatin1String("application/msword") || mime == QLatin1String("application/vnd.ms-excel")
        || mime == QLatin1String("application/vnd.ms-powerpoint") || mime == QLatin1String("application/rtf") || mime == QLatin1String("text/rtf");
}

bool isArchive(const QMimeType &type)
{
    static const QStringList kinds = {
        QStringLiteral("application/zip"), QStringLiteral("application/x-tar"), QStringLiteral("application/x-compressed-tar"),
        QStringLiteral("application/x-bzip-compressed-tar"), QStringLiteral("application/x-xz-compressed-tar"), QStringLiteral("application/x-zstd-compressed-tar"),
        QStringLiteral("application/x-7z-compressed"), QStringLiteral("application/vnd.rar"), QStringLiteral("application/x-rar"),
        QStringLiteral("application/vnd.debian.binary-package"), QStringLiteral("application/x-iso9660-image"), QStringLiteral("application/java-archive"),
        QStringLiteral("application/x-cpio"), QStringLiteral("application/x-lzma-compressed-tar"), QStringLiteral("application/x-archive"),
        QStringLiteral("application/vnd.android.package-archive"), QStringLiteral("application/x-rpm"),
    };
    for (const QString &k : kinds) {
        if (type.inherits(k)) {
            return true;
        }
    }
    return false;
}

bool isText(const QMimeType &type)
{
    if (type.inherits(QStringLiteral("text/plain"))) {
        return true;
    }
    static const QStringList kinds = {
        QStringLiteral("application/json"), QStringLiteral("application/xml"), QStringLiteral("application/x-shellscript"),
        QStringLiteral("application/javascript"), QStringLiteral("application/toml"), QStringLiteral("application/x-yaml"),
        QStringLiteral("application/sql"), QStringLiteral("application/x-desktop"), QStringLiteral("application/x-perl"),
        QStringLiteral("application/x-php"), QStringLiteral("application/x-ruby"), QStringLiteral("application/x-wine-extension-ini"),
    };
    for (const QString &k : kinds) {
        if (type.inherits(k)) {
            return true;
        }
    }
    return false;
}

QString when(const QDateTime &time)
{
    const QDate today = QDate::currentDate();
    const QString clock = QLocale().toString(time.time(), QLocale::ShortFormat);
    if (time.date() == today) {
        return QStringLiteral("Today at ") + clock;
    }
    if (time.date() == today.addDays(-1)) {
        return QStringLiteral("Yesterday at ") + clock;
    }
    return QLocale().toString(time.date(), QStringLiteral("MMM d, yyyy")) + QStringLiteral(" at ") + clock;
}

QString markdownHtml(const QString &markdown, bool dark, const QColor &accent)
{
    QTextDocument doc;
    doc.setMarkdown(markdown);
    const QColor sub = dark ? QColor(255, 255, 255, 140) : QColor(0, 0, 0, 128);
    const QColor codeBg = dark ? QColor(255, 255, 255, 22) : QColor(0, 0, 0, 14);
    const QColor rule = dark ? QColor(255, 255, 255, 40) : QColor(0, 0, 0, 36);
    QTextCursor cursor(&doc);
    for (QTextBlock block = doc.begin(); block.isValid(); block = block.next()) {
        QTextBlockFormat fmt = block.blockFormat();
        const int level = fmt.headingLevel();
        const bool quote = fmt.property(QTextFormat::BlockQuoteLevel).toInt() > 0;
        const bool code = fmt.property(QTextFormat::BlockCodeFence).isValid() || fmt.nonBreakableLines();
        if (level > 0) {
            fmt.setTopMargin(level <= 2 ? 22 : 16);
            fmt.setBottomMargin(8);
        } else if (block.textList()) {
            fmt.setTopMargin(2);
            fmt.setBottomMargin(2);
        } else {
            fmt.setTopMargin(0);
            fmt.setBottomMargin(12);
        }
        if (quote) {
            fmt.setLeftMargin(18);
        }
        if (code) {
            fmt.setBackground(codeBg);
            fmt.setLeftMargin(12);
            fmt.setBottomMargin(0);
        }
        fmt.setLineHeight(135, QTextBlockFormat::ProportionalHeight);
        cursor.setPosition(block.position());
        cursor.setBlockFormat(fmt);
        for (QTextBlock::iterator it = block.begin(); !it.atEnd(); ++it) {
            const QTextFragment frag = it.fragment();
            if (!frag.isValid()) {
                continue;
            }
            QTextCharFormat cf = frag.charFormat();
            bool touched = false;
            if (cf.fontFixedPitch() || code) {
                cf.setBackground(codeBg);
                cf.setFontFamilies({QStringLiteral("JetBrains Mono")});
                cf.setFontPointSize(cf.fontPointSize() > 0 ? cf.fontPointSize() * 0.92 : 10.5);
                touched = true;
            }
            if (cf.isAnchor()) {
                cf.setForeground(accent);
                cf.setFontUnderline(false);
                touched = true;
            }
            if (quote) {
                cf.setForeground(sub);
                touched = true;
            }
            if (touched) {
                QTextCursor c(&doc);
                c.setPosition(frag.position());
                c.setPosition(frag.position() + frag.length(), QTextCursor::KeepAnchor);
                c.setCharFormat(cf);
            }
        }
    }
    for (QTextFrame::iterator it = doc.rootFrame()->begin(); !it.atEnd(); ++it) {
        if (auto *table = qobject_cast<QTextTable *>(it.currentFrame())) {
            QTextTableFormat tf = table->format();
            tf.setCellPadding(7);
            tf.setCellSpacing(0);
            tf.setBorder(1);
            tf.setBorderBrush(rule);
            tf.setBorderStyle(QTextFrameFormat::BorderStyle_Solid);
            tf.setBorderCollapse(true);
            tf.setBottomMargin(14);
            table->setFormat(tf);
        }
    }
    return doc.toHtml();
}

QString cacheDir()
{
    const QString dir = QStandardPaths::writableLocation(QStandardPaths::GenericCacheLocation) + QStringLiteral("/kwick/quicklook");
    QDir().mkpath(dir);
    return dir;
}
}

QuickLook::QuickLook(QObject *parent)
    : QObject(parent)
{
    refreshTheme();
    QDir().mkpath(kwickFile(QString()));
    m_watcher = new QFileSystemWatcher(this);
    m_watcher->addPath(kwickFile(QString()));
    for (const QString &f : {QStringLiteral("appearance"), QStringLiteral("layout"), QStringLiteral("radius"), QStringLiteral("performance"), QStringLiteral("touch")}) {
        if (QFile::exists(kwickFile(f))) {
            m_watcher->addPath(kwickFile(f));
        }
    }
    connect(m_watcher, &QFileSystemWatcher::directoryChanged, this, &QuickLook::refreshTheme);
    connect(m_watcher, &QFileSystemWatcher::fileChanged, this, &QuickLook::refreshTheme);
}

QuickLook::~QuickLook()
{
    delete m_view;
}

void QuickLook::refreshTheme()
{
    if (m_watcher) {
        for (const QString &f : {QStringLiteral("appearance"), QStringLiteral("layout"), QStringLiteral("radius"), QStringLiteral("performance"), QStringLiteral("touch")}) {
            const QString p = kwickFile(f);
            if (QFile::exists(p) && !m_watcher->files().contains(p)) {
                m_watcher->addPath(p);
            }
        }
    }
    const bool dark = readKwick(QStringLiteral("appearance")) != QLatin1String("light");
    QString layout = readKwick(QStringLiteral("layout"));
    if (layout.isEmpty()) {
        layout = QStringLiteral("macos");
    }
    bool numeric = false;
    int radius = readKwick(QStringLiteral("radius")).toInt(&numeric);
    if (!numeric) {
        radius = 10;
    }
    const bool efficient = keyValue(readKwick(QStringLiteral("performance")), QStringLiteral("efficient")) == QLatin1String("true");
    const QString touchText = readKwick(QStringLiteral("touch"));
    const QString targets = keyValue(touchText, QStringLiteral("targets"));
    const bool touchMode = targets == QLatin1String("on") || ((targets.isEmpty() || targets == QLatin1String("auto")) && keyValue(touchText, QStringLiteral("tabletnow")) == QLatin1String("yes"));
    KSharedConfig::Ptr globals = KSharedConfig::openConfig(QStringLiteral("kdeglobals"));
    globals->reparseConfiguration();
    const QString raw = KConfigGroup(globals, QStringLiteral("General")).readEntry("AccentColor", QString()).trimmed();
    const QStringList channels = raw.split(QLatin1Char(','));
    QColor accent;
    if (channels.size() >= 3) {
        accent = QColor(channels.at(0).trimmed().toInt(), channels.at(1).trimmed().toInt(), channels.at(2).trimmed().toInt());
    } else if (QColor::isValidColorName(raw)) {
        accent = QColor::fromString(raw);
    }
    if (!accent.isValid()) {
        accent = dark ? QColor(QStringLiteral("#ff9f0a")) : QColor(QStringLiteral("#ff9500"));
    }
    if (!qEnvironmentVariable("XDG_CURRENT_DESKTOP").contains(QLatin1String("KDE"), Qt::CaseInsensitive) && layout != m_layout) {
        QIcon::setThemeName(iconThemeFor(layout));
    }
    if (dark != m_dark || layout != m_layout || radius != m_radius || accent != m_accent || efficient != m_efficient || touchMode != m_touchMode) {
        m_dark = dark;
        m_layout = layout;
        m_radius = radius;
        m_accent = accent;
        m_efficient = efficient;
        m_touchMode = touchMode;
        Q_EMIT themeChanged();
    }
}

QString QuickLook::path() const
{
    return m_files.value(m_index);
}

QString QuickLook::url() const
{
    return m_index >= 0 ? QUrl::fromLocalFile(path()).toString() : QString();
}

QString QuickLook::name() const
{
    return QFileInfo(path()).fileName();
}

QQuickView *QuickLook::view() const
{
    return m_view.data();
}

bool QuickLook::shown() const
{
    return m_view && m_view->isVisible();
}

void QuickLook::createView()
{
    if (m_view) {
        return;
    }
    m_view = new QQuickView();
    m_view->setTitle(QStringLiteral("Glance"));
    m_view->setResizeMode(QQuickView::SizeRootObjectToView);
    m_view->setColor(m_dark ? QColor(30, 30, 30) : QColor(245, 245, 245));
    m_view->setMinimumSize(QSize(320, 240));
    connect(this, &QuickLook::themeChanged, m_view, [this]() {
        m_view->setColor(m_dark ? QColor(30, 30, 30) : QColor(245, 245, 245));
    });
    QQmlEngine *engine = m_view->engine();
    engine->addImportPath(QCoreApplication::applicationDirPath() + QStringLiteral("/qml"));
    engine->addImportPath(QStringLiteral(KWICK_QL_QMLDIR));
    engine->addImageProvider(QStringLiteral("pdf"), new PdfProvider);
    engine->addImageProvider(QStringLiteral("raw"), new RawProvider);
    engine->addImageProvider(QStringLiteral("entry"), new EntryProvider);
    engine->addImageProvider(QStringLiteral("icon"), new IconProvider);
    engine->addImageProvider(QStringLiteral("glyph"), new GlyphProvider);
    m_view->rootContext()->setContextProperty(QStringLiteral("ql"), this);
    m_view->loadFromModule(QStringLiteral("KwickQuickLook"), QStringLiteral("Main"));
    connect(m_view, &QWindow::visibleChanged, this, [this](bool visible) {
        Q_EMIT shownChanged();
        Q_EMIT visibleChanged(visible);
        if (!visible) {
            m_expanded = false;
            resetContent();
            m_index = -1;
            m_files.clear();
            Q_EMIT currentChanged();
            Q_EMIT contentChanged();
        }
    });
}

void QuickLook::show(const QStringList &files, int index, const QString &host)
{
    QStringList clean;
    for (const QString &f : files) {
        const QUrl u = f.contains(QLatin1String("://")) ? QUrl(f) : QUrl::fromLocalFile(QFileInfo(f).absoluteFilePath());
        if (u.isLocalFile() && QFileInfo::exists(u.toLocalFile())) {
            clean.append(QFileInfo(u.toLocalFile()).absoluteFilePath());
        }
    }
    if (clean.isEmpty()) {
        return;
    }
    m_files = clean;
    m_host = host;
    m_index = std::clamp(index, 0, int(clean.size()) - 1);
    createView();
    load();
    if (!m_view->isVisible()) {
        m_view->show();
    }
    m_view->requestActivate();
    m_view->raise();
}

void QuickLook::showUri(const QString &uri, bool closeIfShown)
{
    const QUrl u(uri);
    if (closeIfShown && shown() && u.isLocalFile() && u.toLocalFile() == path()) {
        close();
        return;
    }
    show({uri}, 0, QStringLiteral("nautilus"));
}

void QuickLook::close()
{
    if (m_view) {
        if (m_view->visibility() == QWindow::FullScreen) {
            m_view->showNormal();
        }
        m_view->hide();
    }
}

void QuickLook::resetContent()
{
    ++m_serial;
    if (m_converter) {
        m_converter->kill();
    }
    m_text.clear();
    m_truncated = false;
    m_entries.clear();
    m_summary.clear();
    m_pdf.clear();
    m_pages = 0;
    m_pageSize = QSizeF();
    m_imageSize = QSize();
    m_busy = false;
    m_meta.clear();
    m_pageUrls.clear();
    m_imageSource.clear();
    m_frames = 0;
}

void QuickLook::load()
{
    resetContent();
    const QFileInfo info(path());
    const QMimeType type = m_db.mimeTypeForFile(info);
    m_mime = type.name();
    m_icon = QIcon::hasThemeIcon(type.iconName()) ? type.iconName() : type.genericIconName();
    m_appName.clear();
    m_appId.clear();
    const QString suffix = info.suffix().toLower();
    if (info.isDir()) {
        m_kind = QStringLiteral("folder");
        m_icon = QStringLiteral("folder");
        m_appName = QStringLiteral("Files");
        readFolder();
    } else if (KwickMesh::isModel(info.filePath(), type.name())) {
        m_kind = QStringLiteral("model");
        if (!QIcon::hasThemeIcon(m_icon)) {
            m_icon = QStringLiteral("model");
        }
    } else if (isComic(type, suffix)) {
        m_kind = QStringLiteral("comic");
        readComic();
    } else if (type.inherits(QStringLiteral("application/epub+zip")) || suffix == QLatin1String("epub")) {
        m_kind = QStringLiteral("book");
        readBook();
    } else if (isRaw(type, suffix)) {
        m_kind = QStringLiteral("raw");
        const RawInfo raw = rawInfo(info.filePath());
        m_imageSize = raw.size;
        m_meta = raw.meta;
        m_imageSource = QStringLiteral("image://raw/") + QString::fromLatin1(QUrl::toPercentEncoding(info.filePath()));
        if (!m_imageSize.isValid()) {
            m_kind = QStringLiteral("info");
        }
    } else if (type.inherits(QStringLiteral("image/svg+xml")) || type.inherits(QStringLiteral("image/svg+xml-compressed"))) {
        m_kind = QStringLiteral("svg");
        QImageReader reader(info.filePath());
        m_imageSize = reader.size();
        m_imageSource = url();
    } else if (type.name().startsWith(QLatin1String("image/"))) {
        QImageReader reader(info.filePath());
        reader.setAutoTransform(true);
        m_imageSize = reader.size();
        if (reader.transformation() & QImageIOHandler::TransformationRotate90) {
            m_imageSize.transpose();
        }
        m_frames = reader.supportsAnimation() ? reader.imageCount() : 1;
        m_kind = m_frames > 1 ? QStringLiteral("animation") : QStringLiteral("image");
        m_imageSource = url();
        if (m_frames > 1) {
            addMeta(QStringLiteral("Frames"), QString::number(m_frames));
        }
        readImageMeta(info.filePath());
    } else if (type.name().startsWith(QLatin1String("video/"))) {
        m_kind = QStringLiteral("video");
    } else if (type.name().startsWith(QLatin1String("audio/"))) {
        m_kind = QStringLiteral("audio");
    } else if (type.inherits(QStringLiteral("application/pdf"))) {
        m_kind = QStringLiteral("pdf");
        readPdf(info.filePath());
    } else if (type.name().startsWith(QLatin1String("font/")) || type.inherits(QStringLiteral("application/x-font-ttf")) || type.inherits(QStringLiteral("application/x-font-otf"))) {
        m_kind = QStringLiteral("font");
    } else if (type.inherits(QStringLiteral("text/markdown"))) {
        m_kind = QStringLiteral("markdown");
        readText(512 * 1024);
        m_text = markdownHtml(m_text, m_dark, m_accent);
    } else if (isOffice(type.name())) {
        if (!QStandardPaths::findExecutable(QStringLiteral("soffice")).isEmpty()) {
            m_kind = QStringLiteral("office");
            convertOffice();
        } else {
            m_kind = QStringLiteral("document");
            if (type.inherits(QStringLiteral("text/rtf")) || type.inherits(QStringLiteral("application/rtf"))) {
                readRtf();
            } else {
                readOfficeText();
            }
            if (m_text.isEmpty()) {
                m_kind = QStringLiteral("info");
            }
        }
    } else if (isArchive(type)) {
        m_kind = QStringLiteral("archive");
        readArchive();
    } else if (isText(type) || info.size() == 0) {
        m_kind = QStringLiteral("text");
        readText(1024 * 1024);
        if (!m_text.isEmpty()) {
            addMeta(QStringLiteral("Lines"), QLocale().toString(qlonglong(m_text.count(QLatin1Char('\n')) + (m_text.endsWith(QLatin1Char('\n')) ? 0 : 1))) + (m_truncated ? QStringLiteral("+") : QString()));
        }
    } else {
        m_kind = QStringLiteral("info");
        QFile probe(info.filePath());
        if (info.size() < 4 * 1024 * 1024 && probe.open(QIODevice::ReadOnly) && !probe.read(8192).contains('\0')) {
            m_kind = QStringLiteral("text");
            readText(1024 * 1024);
        }
    }
    if (m_appName.isEmpty()) {
        if (KService::Ptr app = KApplicationTrader::preferredService(m_mime)) {
            m_appName = app->name();
            m_appId = app->storageId();
        }
    }
    QStringList parts;
    parts << (info.isDir() ? QStringLiteral("Folder") : type.comment());
    if (!info.isDir()) {
        parts << KFormat().formatByteSize(info.size(), 1, KFormat::JEDECBinaryDialect);
    }
    if (m_imageSize.isValid()) {
        parts << QStringLiteral("%1 × %2").arg(m_imageSize.width()).arg(m_imageSize.height());
    }
    parts << QStringLiteral("Modified ") + when(info.lastModified());
    m_details = parts.join(QStringLiteral("  ·  "));
    QVariantList head;
    auto row = [&head](const QString &label, const QString &value) {
        head.append(QVariantMap{{QStringLiteral("label"), label}, {QStringLiteral("value"), value}});
    };
    row(QStringLiteral("Kind"), info.isDir() ? QStringLiteral("Folder") : type.comment());
    if (!info.isDir()) {
        row(QStringLiteral("Size"), KFormat().formatByteSize(info.size(), 1, KFormat::JEDECBinaryDialect) + QStringLiteral(" (") + QLocale().toString(info.size()) + QStringLiteral(" bytes)"));
    }
    if (m_imageSize.isValid()) {
        row(QStringLiteral("Dimensions"), QStringLiteral("%1 × %2").arg(m_imageSize.width()).arg(m_imageSize.height()));
    }
    const QDateTime born = info.birthTime();
    if (born.isValid()) {
        row(QStringLiteral("Created"), when(born));
    }
    row(QStringLiteral("Modified"), when(info.lastModified()));
    row(QStringLiteral("Where"), QDir::toNativeSeparators(info.absolutePath()).replace(QDir::homePath(), QStringLiteral("~")));
    m_meta = head + m_meta;
    if (m_view) {
        m_view->setTitle(info.fileName());
    }
    Q_EMIT currentChanged();
    Q_EMIT contentChanged();
}

void QuickLook::readText(qint64 limit)
{
    QFile file(path());
    if (!file.open(QIODevice::ReadOnly)) {
        return;
    }
    QByteArray data = file.read(limit + 1);
    m_truncated = data.size() > limit;
    if (m_truncated) {
        data.truncate(limit);
    }
    m_text = QString::fromUtf8(data);
}

void QuickLook::readArchive()
{
    struct archive *a = archive_read_new();
    archive_read_support_filter_all(a);
    archive_read_support_format_all(a);
    QVariantList entries;
    qint64 total = 0;
    int files = 0;
    int folders = 0;
    if (archive_read_open_filename(a, QFile::encodeName(path()).constData(), 65536) == ARCHIVE_OK) {
        struct archive_entry *entry;
        while (archive_read_next_header(a, &entry) == ARCHIVE_OK) {
            const QString name = QString::fromUtf8(archive_entry_pathname_utf8(entry) ? archive_entry_pathname_utf8(entry) : archive_entry_pathname(entry));
            const bool dir = archive_entry_filetype(entry) == AE_IFDIR;
            const qint64 size = archive_entry_size(entry);
            dir ? ++folders : ++files;
            total += std::max<qint64>(0, size);
            if (entries.size() < 5000) {
                const int depth = name.count(QLatin1Char('/')) - (name.endsWith(QLatin1Char('/')) ? 1 : 0);
                QString shown = name;
                if (shown.endsWith(QLatin1Char('/'))) {
                    shown.chop(1);
                }
                entries.append(QVariantMap{
                    {QStringLiteral("name"), shown.section(QLatin1Char('/'), -1)},
                    {QStringLiteral("depth"), depth},
                    {QStringLiteral("dir"), dir},
                    {QStringLiteral("size"), dir ? QString() : KFormat().formatByteSize(size, 1, KFormat::JEDECBinaryDialect)},
                    {QStringLiteral("icon"), dir ? QStringLiteral("folder") : m_db.mimeTypeForFile(name, QMimeDatabase::MatchExtension).iconName()},
                });
            }
            archive_read_data_skip(a);
        }
    }
    archive_read_free(a);
    m_entries = entries;
    m_summary = QStringLiteral("%1 %2, %3 %4  ·  %5 uncompressed")
                    .arg(files)
                    .arg(files == 1 ? QStringLiteral("file") : QStringLiteral("files"))
                    .arg(folders)
                    .arg(folders == 1 ? QStringLiteral("folder") : QStringLiteral("folders"))
                    .arg(KFormat().formatByteSize(total, 1, KFormat::JEDECBinaryDialect));
}

void QuickLook::readFolder()
{
    QDir dir(path());
    const QFileInfoList list = dir.entryInfoList(QDir::AllEntries | QDir::NoDotAndDotDot, QDir::DirsFirst | QDir::Name | QDir::IgnoreCase);
    QVariantList entries;
    qint64 total = 0;
    for (const QFileInfo &f : list) {
        if (!f.isDir()) {
            total += f.size();
        }
        if (entries.size() < 2000 && !f.isHidden()) {
            const QMimeType t = m_db.mimeTypeForFile(f, QMimeDatabase::MatchExtension);
            entries.append(QVariantMap{
                {QStringLiteral("name"), f.fileName()},
                {QStringLiteral("depth"), 0},
                {QStringLiteral("dir"), f.isDir()},
                {QStringLiteral("size"), f.isDir() ? QString() : KFormat().formatByteSize(f.size(), 1, KFormat::JEDECBinaryDialect)},
                {QStringLiteral("icon"), f.isDir() ? QStringLiteral("folder") : t.iconName()},
            });
        }
    }
    m_entries = entries;
    m_summary = QStringLiteral("%1 %2  ·  %3").arg(list.size()).arg(list.size() == 1 ? QStringLiteral("item") : QStringLiteral("items")).arg(KFormat().formatByteSize(total, 1, KFormat::JEDECBinaryDialect));
}

void QuickLook::readPdf(const QString &file)
{
    std::unique_ptr<Poppler::Document> doc = Poppler::Document::load(file);
    if (!doc || doc->isLocked()) {
        m_kind = QStringLiteral("info");
        return;
    }
    m_pages = doc->numPages();
    if (std::unique_ptr<Poppler::Page> first = doc->page(0)) {
        m_pageSize = first->pageSizeF();
    }
    m_pdf = file;
    if (m_kind == QLatin1String("pdf")) {
        addMeta(QStringLiteral("Pages"), QLocale().toString(m_pages));
        if (m_pageSize.isValid()) {
            addMeta(QStringLiteral("Page Size"), QStringLiteral("%1 × %2 mm").arg(qRound(m_pageSize.width() / 72.0 * 25.4)).arg(qRound(m_pageSize.height() / 72.0 * 25.4)));
        }
        addMeta(QStringLiteral("Title"), doc->info(QStringLiteral("Title")));
        addMeta(QStringLiteral("Author"), doc->info(QStringLiteral("Author")));
        addMeta(QStringLiteral("Created With"), doc->info(QStringLiteral("Creator")));
        addMeta(QStringLiteral("Producer"), doc->info(QStringLiteral("Producer")));
        const Poppler::Document::PdfVersion v = doc->getPdfVersion();
        addMeta(QStringLiteral("Version"), QStringLiteral("PDF %1.%2").arg(v.major).arg(v.minor));
    }
}

void QuickLook::convertOffice()
{
    const QString soffice = QStandardPaths::findExecutable(QStringLiteral("soffice"));
    if (soffice.isEmpty()) {
        m_kind = QStringLiteral("info");
        return;
    }
    const QFileInfo info(path());
    const QByteArray key = QCryptographicHash::hash((info.absoluteFilePath() + QString::number(info.lastModified().toMSecsSinceEpoch())).toUtf8(), QCryptographicHash::Sha1).toHex();
    const QString dir = cacheDir() + QLatin1Char('/') + QString::fromLatin1(key);
    const QString pdf = dir + QLatin1Char('/') + info.completeBaseName() + QStringLiteral(".pdf");
    if (QFile::exists(pdf)) {
        readPdf(pdf);
        return;
    }
    m_busy = true;
    QDir().mkpath(dir);
    auto *proc = new QProcess(this);
    m_converter = proc;
    const int serial = m_serial;
    connect(proc, &QProcess::finished, this, [this, proc, pdf, serial]() {
        proc->deleteLater();
        if (serial != m_serial) {
            return;
        }
        m_busy = false;
        if (QFile::exists(pdf)) {
            readPdf(pdf);
        } else {
            m_kind = QStringLiteral("info");
            Q_EMIT currentChanged();
        }
        Q_EMIT contentChanged();
    });
    proc->start(soffice, {QStringLiteral("--headless"), QStringLiteral("-env:UserInstallation=file://") + cacheDir() + QStringLiteral("/profile"), QStringLiteral("--convert-to"), QStringLiteral("pdf"), QStringLiteral("--outdir"), dir, info.absoluteFilePath()});
}

void QuickLook::addMeta(const QString &label, const QString &value)
{
    if (!value.trimmed().isEmpty()) {
        m_meta.append(QVariantMap{{QStringLiteral("label"), label}, {QStringLiteral("value"), value.trimmed()}});
    }
}

void QuickLook::readImageMeta(const QString &file)
{
    try {
        auto image = Exiv2::ImageFactory::open(QFile::encodeName(file).toStdString());
        if (!image) {
            return;
        }
        image->readMetadata();
        const Exiv2::ExifData &exif = image->exifData();
        if (exif.empty()) {
            if (image->iccProfileDefined()) {
                addMeta(QStringLiteral("Color Profile"), QStringLiteral("Embedded"));
            }
            return;
        }
        const QString make = exifValue(exif, "Exif.Image.Make");
        QString model = exifValue(exif, "Exif.Image.Model");
        if (!make.isEmpty() && !model.startsWith(make.section(QLatin1Char(' '), 0, 0), Qt::CaseInsensitive)) {
            model = make + QLatin1Char(' ') + model;
        }
        addMeta(QStringLiteral("Camera"), model);
        addMeta(QStringLiteral("Lens"), exifValue(exif, "Exif.Photo.LensModel"));
        addMeta(QStringLiteral("Aperture"), exifValue(exif, "Exif.Photo.FNumber"));
        addMeta(QStringLiteral("Exposure"), exifValue(exif, "Exif.Photo.ExposureTime"));
        addMeta(QStringLiteral("ISO"), exifValue(exif, "Exif.Photo.ISOSpeedRatings"));
        addMeta(QStringLiteral("Focal Length"), exifValue(exif, "Exif.Photo.FocalLength"));
        const QString taken = exifValue(exif, "Exif.Photo.DateTimeOriginal");
        const QDateTime t = QDateTime::fromString(taken, QStringLiteral("yyyy:MM:dd HH:mm:ss"));
        addMeta(QStringLiteral("Taken"), t.isValid() ? when(t) : taken);
        addMeta(QStringLiteral("Software"), exifValue(exif, "Exif.Image.Software"));
        const QString lat = exifValue(exif, "Exif.GPSInfo.GPSLatitude");
        const QString lon = exifValue(exif, "Exif.GPSInfo.GPSLongitude");
        if (!lat.isEmpty() && !lon.isEmpty()) {
            addMeta(QStringLiteral("Location"), lat + QLatin1Char(' ') + exifValue(exif, "Exif.GPSInfo.GPSLatitudeRef").left(1) + QStringLiteral(", ") + lon + QLatin1Char(' ')
                        + exifValue(exif, "Exif.GPSInfo.GPSLongitudeRef").left(1));
        }
        if (image->iccProfileDefined()) {
            addMeta(QStringLiteral("Color Profile"), QStringLiteral("Embedded"));
        }
    } catch (...) {
    }
}

void QuickLook::readComic()
{
    QSize first;
    const QStringList names = archiveImages(path(), &first);
    for (const QString &n : names) {
        m_pageUrls.append(entryUrl(path(), n));
    }
    m_pages = int(names.size());
    m_pageSize = first.isValid() ? QSizeF(first) : QSizeF(1000, 1500);
    if (m_pages == 0) {
        m_kind = QStringLiteral("info");
        return;
    }
    addMeta(QStringLiteral("Pages"), QLocale().toString(m_pages));
    if (first.isValid()) {
        addMeta(QStringLiteral("Page Size"), QStringLiteral("%1 × %2").arg(first.width()).arg(first.height()));
    }
}

void QuickLook::readBook()
{
    QHash<QString, QByteArray> files;
    qint64 total = 0;
    struct archive *a = archive_read_new();
    archive_read_support_format_zip(a);
    if (archive_read_open_filename(a, QFile::encodeName(path()).constData(), 65536) == ARCHIVE_OK) {
        struct archive_entry *entry;
        static const QRegularExpression wanted(QStringLiteral("\\.(xml|opf|xhtml|html|htm)$"), QRegularExpression::CaseInsensitiveOption);
        while (archive_read_next_header(a, &entry) == ARCHIVE_OK) {
            const char *raw = archive_entry_pathname_utf8(entry) ? archive_entry_pathname_utf8(entry) : archive_entry_pathname(entry);
            const QString name = QString::fromUtf8(raw ? raw : "");
            if (wanted.match(name).hasMatch() && archive_entry_size(entry) < 8 * 1024 * 1024 && total < 32 * 1024 * 1024) {
                QByteArray data;
                char buf[65536];
                la_ssize_t n;
                while ((n = archive_read_data(a, buf, sizeof buf)) > 0) {
                    data.append(buf, qsizetype(n));
                }
                total += data.size();
                files.insert(name, data);
            } else {
                archive_read_data_skip(a);
            }
        }
    }
    archive_read_free(a);
    QString opfPath;
    QXmlStreamReader container(files.value(QStringLiteral("META-INF/container.xml")));
    while (!container.atEnd()) {
        if (container.readNext() == QXmlStreamReader::StartElement && container.name() == QLatin1String("rootfile")) {
            opfPath = container.attributes().value(QLatin1String("full-path")).toString();
            break;
        }
    }
    if (opfPath.isEmpty()) {
        for (auto it = files.cbegin(); it != files.cend(); ++it) {
            if (it.key().endsWith(QLatin1String(".opf"), Qt::CaseInsensitive)) {
                opfPath = it.key();
                break;
            }
        }
    }
    const QString base = opfPath.contains(QLatin1Char('/')) ? opfPath.section(QLatin1Char('/'), 0, -2) + QLatin1Char('/') : QString();
    auto resolve = [&base](const QString &href) {
        return QDir::cleanPath(base + QUrl::fromPercentEncoding(href.section(QLatin1Char('#'), 0, 0).toUtf8()));
    };
    QString title, author, publisher, language, coverId, coverHref;
    QHash<QString, QString> manifest;
    QHash<QString, QString> mediaTypes;
    QStringList spine;
    QXmlStreamReader opf(files.value(opfPath));
    QString element;
    while (!opf.atEnd()) {
        const auto token = opf.readNext();
        if (token == QXmlStreamReader::StartElement) {
            element = opf.name().toString();
            const QXmlStreamAttributes at = opf.attributes();
            if (element == QLatin1String("item")) {
                const QString id = at.value(QLatin1String("id")).toString();
                manifest.insert(id, at.value(QLatin1String("href")).toString());
                mediaTypes.insert(id, at.value(QLatin1String("media-type")).toString());
                if (at.value(QLatin1String("properties")).contains(QLatin1String("cover-image"))) {
                    coverHref = at.value(QLatin1String("href")).toString();
                }
            } else if (element == QLatin1String("itemref")) {
                spine.append(at.value(QLatin1String("idref")).toString());
            } else if (element == QLatin1String("meta") && at.value(QLatin1String("name")) == QLatin1String("cover")) {
                coverId = at.value(QLatin1String("content")).toString();
            }
        } else if (token == QXmlStreamReader::Characters && !opf.isWhitespace()) {
            const QString t = opf.text().toString().trimmed();
            if (element == QLatin1String("title") && title.isEmpty()) {
                title = t;
            } else if (element == QLatin1String("creator") && author.isEmpty()) {
                author = t;
            } else if (element == QLatin1String("publisher") && publisher.isEmpty()) {
                publisher = t;
            } else if (element == QLatin1String("language") && language.isEmpty()) {
                language = t;
            }
        } else if (token == QXmlStreamReader::EndElement) {
            element.clear();
        }
    }
    if (coverHref.isEmpty() && !coverId.isEmpty() && mediaTypes.value(coverId).startsWith(QLatin1String("image/"))) {
        coverHref = manifest.value(coverId);
    }
    static const QRegularExpression body(QStringLiteral("<body[^>]*>(.*)</body>"), QRegularExpression::CaseInsensitiveOption | QRegularExpression::DotMatchesEverythingOption);
    static const QRegularExpression drop(QStringLiteral("<(script|style|svg)[^>]*>.*?</\\1>|<img[^>]*>|<image[^>]*>"), QRegularExpression::CaseInsensitiveOption | QRegularExpression::DotMatchesEverythingOption);
    QString chapters;
    int count = 0;
    for (const QString &id : spine) {
        const QString file = resolve(manifest.value(id));
        const QString html = QString::fromUtf8(files.value(file));
        const QRegularExpressionMatch m = body.match(html);
        if (!m.hasMatch()) {
            continue;
        }
        QString part = m.captured(1);
        part.remove(drop);
        chapters += part;
        ++count;
        if (chapters.size() > 600000) {
            m_truncated = true;
            break;
        }
    }
    QString head;
    if (!coverHref.isEmpty()) {
        head += QStringLiteral("<table width=\"100%\"><tr><td align=\"center\"><img src=\"") + entryUrl(path(), resolve(coverHref)).toHtmlEscaped() + QStringLiteral("\" width=\"220\"></td></tr></table>");
    }
    if (!title.isEmpty()) {
        head += QStringLiteral("<h1 align=\"center\">") + escaped(title) + QStringLiteral("</h1>");
    }
    if (!author.isEmpty()) {
        head += QStringLiteral("<p align=\"center\">") + escaped(author) + QStringLiteral("</p><hr>");
    }
    m_text = QStringLiteral("<html><body>") + head + chapters + QStringLiteral("</body></html>");
    if (head.isEmpty() && chapters.trimmed().isEmpty()) {
        m_text.clear();
        m_kind = QStringLiteral("info");
    }
    addMeta(QStringLiteral("Title"), title);
    addMeta(QStringLiteral("Author"), author);
    addMeta(QStringLiteral("Publisher"), publisher);
    addMeta(QStringLiteral("Language"), language);
    if (count > 0) {
        addMeta(QStringLiteral("Sections"), QLocale().toString(count));
    }
}

void QuickLook::readOfficeText()
{
    const QString file = path();
    QStringList names;
    struct archive *a = archive_read_new();
    archive_read_support_format_zip(a);
    if (archive_read_open_filename(a, QFile::encodeName(file).constData(), 65536) == ARCHIVE_OK) {
        struct archive_entry *entry;
        while (archive_read_next_header(a, &entry) == ARCHIVE_OK) {
            const char *raw = archive_entry_pathname_utf8(entry) ? archive_entry_pathname_utf8(entry) : archive_entry_pathname(entry);
            names.append(QString::fromUtf8(raw ? raw : ""));
            archive_read_data_skip(a);
        }
    }
    archive_read_free(a);
    if (names.isEmpty()) {
        return;
    }
    QStringList blocks;
    QString thumb;
    auto table = [](const std::vector<QStringList> &rows) {
        int cols = 0;
        for (const QStringList &r : rows) {
            for (int i = int(r.size()) - 1; i >= 0; --i) {
                if (!r[i].isEmpty()) {
                    cols = std::max(cols, i + 1);
                    break;
                }
            }
        }
        int last = int(rows.size());
        while (last > 0 && std::all_of(rows[size_t(last - 1)].begin(), rows[size_t(last - 1)].end(), [](const QString &s) { return s.isEmpty(); })) {
            --last;
        }
        if (cols == 0 || last == 0) {
            return QString();
        }
        QString html = QStringLiteral("<table border=\"1\" cellspacing=\"0\" cellpadding=\"5\">");
        for (int r = 0; r < last; ++r) {
            html += QStringLiteral("<tr>");
            for (int c = 0; c < cols; ++c) {
                html += QStringLiteral("<td>") + escaped(rows[size_t(r)].value(c)) + QStringLiteral("</td>");
            }
            html += QStringLiteral("</tr>");
        }
        return html + QStringLiteral("</table>");
    };
    if (m_mime.startsWith(QLatin1String("application/vnd.oasis.opendocument"))) {
        const QByteArray content = archiveEntry(file, QStringLiteral("content.xml"), 64 * 1024 * 1024);
        if (names.contains(QStringLiteral("Thumbnails/thumbnail.png"))) {
            thumb = entryUrl(file, QStringLiteral("Thumbnails/thumbnail.png"));
        }
        if (m_mime.contains(QLatin1String("spreadsheet"))) {
            std::vector<QStringList> rows;
            QXmlStreamReader r(content);
            QString cell;
            int repeat = 1;
            bool inCell = false;
            int tables = 0;
            while (!r.atEnd() && rows.size() < 300) {
                const auto token = r.readNext();
                const QString q = r.qualifiedName().toString();
                if (token == QXmlStreamReader::StartElement) {
                    if (q == QLatin1String("table:table") && ++tables > 1) {
                        break;
                    }
                    if (q == QLatin1String("table:table-row")) {
                        rows.emplace_back();
                    } else if (q == QLatin1String("table:table-cell") || q == QLatin1String("table:covered-table-cell")) {
                        inCell = true;
                        cell.clear();
                        repeat = std::clamp(r.attributes().value(QLatin1String("table:number-columns-repeated")).toInt(), 1, 40);
                    } else if (q == QLatin1String("text:p") && inCell && !cell.isEmpty()) {
                        cell += QLatin1Char(' ');
                    }
                } else if (token == QXmlStreamReader::Characters && inCell) {
                    cell += r.text().toString();
                } else if (token == QXmlStreamReader::EndElement && (q == QLatin1String("table:table-cell") || q == QLatin1String("table:covered-table-cell")) && !rows.empty()) {
                    inCell = false;
                    for (int i = 0; i < repeat && rows.back().size() < 40; ++i) {
                        rows.back().append(cell.trimmed());
                    }
                }
            }
            blocks.append(table(rows));
        } else {
            blocks = xmlParagraphs(content, QStringLiteral("text:p"), QString(), QStringLiteral("text:h"), 4000);
        }
    } else if (names.contains(QStringLiteral("word/document.xml"))) {
        blocks = xmlParagraphs(archiveEntry(file, QStringLiteral("word/document.xml"), 64 * 1024 * 1024), QStringLiteral("w:p"), QStringLiteral("w:t"), QString(), 4000);
    } else if (names.contains(QStringLiteral("xl/workbook.xml"))) {
        QStringList shared;
        {
            QXmlStreamReader r(archiveEntry(file, QStringLiteral("xl/sharedStrings.xml"), 64 * 1024 * 1024));
            QString current;
            bool inT = false;
            while (!r.atEnd()) {
                const auto token = r.readNext();
                if (token == QXmlStreamReader::StartElement) {
                    if (r.name() == QLatin1String("si")) {
                        current.clear();
                    } else if (r.name() == QLatin1String("t")) {
                        inT = true;
                    }
                } else if (token == QXmlStreamReader::Characters && inT) {
                    current += r.text().toString();
                } else if (token == QXmlStreamReader::EndElement) {
                    if (r.name() == QLatin1String("t")) {
                        inT = false;
                    } else if (r.name() == QLatin1String("si")) {
                        shared.append(current);
                    }
                }
            }
        }
        std::vector<QStringList> rows;
        QXmlStreamReader r(archiveEntry(file, QStringLiteral("xl/worksheets/sheet1.xml"), 64 * 1024 * 1024));
        QString type, value;
        int col = 0;
        bool inValue = false;
        while (!r.atEnd() && rows.size() < 300) {
            const auto token = r.readNext();
            if (token == QXmlStreamReader::StartElement) {
                if (r.name() == QLatin1String("row")) {
                    rows.emplace_back();
                } else if (r.name() == QLatin1String("c")) {
                    type = r.attributes().value(QLatin1String("t")).toString();
                    const QString ref = r.attributes().value(QLatin1String("r")).toString();
                    col = 0;
                    for (const QChar ch : ref) {
                        if (!ch.isLetter()) {
                            break;
                        }
                        col = col * 26 + (ch.toUpper().unicode() - 'A' + 1);
                    }
                    col = std::max(0, col - 1);
                    value.clear();
                } else if (r.name() == QLatin1String("v") || r.name() == QLatin1String("t")) {
                    inValue = true;
                }
            } else if (token == QXmlStreamReader::Characters && inValue) {
                value += r.text().toString();
            } else if (token == QXmlStreamReader::EndElement) {
                if (r.name() == QLatin1String("v") || r.name() == QLatin1String("t")) {
                    inValue = false;
                } else if (r.name() == QLatin1String("c") && !rows.empty() && col < 40) {
                    QStringList &row = rows.back();
                    while (row.size() <= col) {
                        row.append(QString());
                    }
                    row[col] = type == QLatin1String("s") ? shared.value(value.toInt()) : value;
                }
            }
        }
        blocks.append(table(rows));
    } else {
        static const QRegularExpression slideName(QStringLiteral("^ppt/slides/slide(\\d+)\\.xml$"));
        std::vector<std::pair<int, QString>> slides;
        for (const QString &n : names) {
            const QRegularExpressionMatch m = slideName.match(n);
            if (m.hasMatch()) {
                slides.emplace_back(m.captured(1).toInt(), n);
            }
        }
        std::sort(slides.begin(), slides.end());
        for (const auto &s : slides) {
            const QStringList text = xmlParagraphs(archiveEntry(file, s.second, 16 * 1024 * 1024), QStringLiteral("a:p"), QStringLiteral("a:t"), QString(), 200);
            blocks.append(QStringLiteral("<h2>Slide ") + QString::number(s.first) + QStringLiteral("</h2>"));
            blocks.append(text);
        }
        if (!slides.empty()) {
            addMeta(QStringLiteral("Slides"), QLocale().toString(qlonglong(slides.size())));
        }
    }
    if (thumb.isEmpty() && names.contains(QStringLiteral("docProps/thumbnail.jpeg"))) {
        thumb = entryUrl(file, QStringLiteral("docProps/thumbnail.jpeg"));
    }
    blocks.removeAll(QString());
    const bool visual = m_mime.contains(QLatin1String("presentation")) || m_mime.contains(QLatin1String("graphics"));
    if (!thumb.isEmpty() && (visual || blocks.isEmpty())) {
        blocks.prepend(QStringLiteral("<table width=\"100%\"><tr><td align=\"center\"><img src=\"") + thumb.toHtmlEscaped() + QStringLiteral("\" width=\"360\"></td></tr></table>"));
    }
    if (!blocks.isEmpty()) {
        m_text = docHtml(blocks, QString());
    }
}

void QuickLook::readRtf()
{
    QFile f(path());
    if (!f.open(QIODevice::ReadOnly)) {
        return;
    }
    const QByteArray data = f.read(4 * 1024 * 1024);
    static const QSet<QByteArray> skipped = {"fonttbl", "colortbl", "stylesheet", "info", "pict", "header", "footer", "headerl", "headerr", "footerl", "footerr",
                                              "object", "themedata", "datastore", "latentstyles", "listtable", "listoverridetable", "rsidtbl", "generator",
                                              "xmlnstbl", "mmathPr", "filetbl", "revtbl", "colorschememapping", "fldinst"};
    QString out;
    std::vector<bool> stack{false};
    int ucSkip = 0;
    for (qsizetype i = 0; i < data.size(); ++i) {
        const char c = data[i];
        if (c == '{') {
            stack.push_back(stack.back());
            if (i + 2 < data.size() && data[i + 1] == '\\' && data[i + 2] == '*') {
                stack.back() = true;
            }
        } else if (c == '}') {
            if (stack.size() > 1) {
                stack.pop_back();
            }
        } else if (c == '\\' && i + 1 < data.size()) {
            const char n = data[i + 1];
            if (n == '\\' || n == '{' || n == '}') {
                if (!stack.back()) {
                    out += QLatin1Char(n);
                }
                ++i;
            } else if (n == '\'' && i + 3 < data.size()) {
                if (!stack.back() && ucSkip == 0) {
                    const QByteArray hex = QByteArray::fromHex(data.mid(i + 2, 2));
                    out += QChar(uchar(hex.isEmpty() ? '?' : hex.at(0)));
                }
                ucSkip = std::max(0, ucSkip - 1);
                i += 3;
            } else if (std::isalpha(uchar(n))) {
                qsizetype j = i + 1;
                while (j < data.size() && std::isalpha(uchar(data[j]))) {
                    ++j;
                }
                const QByteArray word = data.mid(i + 1, j - i - 1);
                qsizetype k = j;
                if (k < data.size() && (data[k] == '-' || std::isdigit(uchar(data[k])))) {
                    ++k;
                    while (k < data.size() && std::isdigit(uchar(data[k]))) {
                        ++k;
                    }
                }
                const int param = data.mid(j, k - j).toInt();
                if (k < data.size() && data[k] == ' ') {
                    ++k;
                }
                i = k - 1;
                if (skipped.contains(word)) {
                    stack.back() = true;
                } else if (!stack.back()) {
                    if (word == "par" || word == "line" || word == "sect" || word == "page") {
                        out += QLatin1Char('\n');
                    } else if (word == "tab" || word == "cell") {
                        out += QLatin1Char('\t');
                    } else if (word == "row") {
                        out += QLatin1Char('\n');
                    } else if (word == "u") {
                        out += QChar(char16_t(param < 0 ? param + 65536 : param));
                        ucSkip = 1;
                    }
                }
            } else {
                ++i;
            }
        } else if (c != '\r' && c != '\n' && !stack.back()) {
            if (ucSkip > 0) {
                --ucSkip;
            } else {
                out += QLatin1Char(c);
            }
        }
    }
    QStringList blocks;
    for (const QString &line : out.split(QLatin1Char('\n'))) {
        const QString t = line.trimmed();
        if (!t.isEmpty()) {
            blocks.append(QStringLiteral("<p>") + escaped(t) + QStringLiteral("</p>"));
        }
    }
    if (!blocks.isEmpty()) {
        m_text = docHtml(blocks, QString());
    }
}

void QuickLook::siblings()
{
    const QFileInfo info(path());
    QDir dir = info.dir();
    QFileInfoList list = dir.entryInfoList(QDir::AllEntries | QDir::NoDotAndDotDot);
    QCollator collator;
    collator.setNumericMode(true);
    collator.setCaseSensitivity(Qt::CaseInsensitive);
    std::sort(list.begin(), list.end(), [&collator](const QFileInfo &a, const QFileInfo &b) {
        if (a.isDir() != b.isDir()) {
            return a.isDir();
        }
        return collator.compare(a.fileName(), b.fileName()) < 0;
    });
    QStringList files;
    for (const QFileInfo &f : list) {
        if (!f.isHidden() || f.absoluteFilePath() == info.absoluteFilePath()) {
            files.append(f.absoluteFilePath());
        }
    }
    const int at = files.indexOf(info.absoluteFilePath());
    if (at >= 0) {
        m_files = files;
        m_index = at;
    }
}

void QuickLook::step(int delta, int direction)
{
    if (m_host == QLatin1String("nautilus")) {
        Q_EMIT selectionEvent(uint(direction));
        return;
    }
    if (m_host.startsWith(QLatin1String("dolphin:"))) {
        QDBusMessage msg = QDBusMessage::createMethodCall(m_host.mid(8), QStringLiteral("/org/kwickos/QuickLookHost"), QStringLiteral("org.kwickos.QuickLookHost"), QStringLiteral("Step"));
        msg.setArguments({direction});
        const QDBusMessage reply = QDBusConnection::sessionBus().call(msg, QDBus::Block, 500);
        if (reply.type() == QDBusMessage::ReplyMessage && reply.arguments().value(0).toBool()) {
            return;
        }
    }
    if (m_files.size() == 1) {
        siblings();
    }
    const int next = m_index + delta;
    if (next < 0 || next >= m_files.size()) {
        return;
    }
    m_index = next;
    load();
}

void QuickLook::open()
{
    if (m_index < 0) {
        return;
    }
    auto *job = new KIO::OpenUrlJob(QUrl::fromLocalFile(path()));
    job->setRunExecutables(false);
    job->start();
    close();
}

void QuickLook::reveal()
{
    if (m_index >= 0) {
        KIO::highlightInFileManager({QUrl::fromLocalFile(path())});
        close();
    }
}

void QuickLook::share()
{
    if (m_index < 0) {
        return;
    }
    QProcess::startDetached(QStringLiteral("kwick-nearby"), {QStringLiteral("--share"), path()});
}

void QuickLook::copyPath()
{
    if (m_index < 0) {
        return;
    }
    auto *data = new QMimeData;
    data->setUrls({QUrl::fromLocalFile(path())});
    data->setText(path());
    QGuiApplication::clipboard()->setMimeData(data);
}

void QuickLook::toggleFullScreen()
{
    if (!m_view) {
        return;
    }
    if (m_view->visibility() == QWindow::FullScreen) {
        m_view->showNormal();
    } else {
        m_view->showFullScreen();
    }
}

void QuickLook::fit(qreal width, qreal height, bool keepAspect)
{
    if (!m_view || m_view->visibility() == QWindow::FullScreen || m_expanded) {
        return;
    }
    QScreen *screen = m_view->screen() ? m_view->screen() : QGuiApplication::primaryScreen();
    const QSize avail = screen ? screen->availableSize() : QSize(1280, 800);
    const bool smallScreen = avail.width() < 720 || avail.height() < 600;
    const int maxW = smallScreen ? std::max(320, avail.width() - 16) : int(avail.width() * 0.72);
    const int maxH = smallScreen ? std::max(280, avail.height() - 24) : int(avail.height() * 0.8);
    QSizeF s(width, height);
    if (keepAspect && (s.width() > maxW || s.height() > maxH)) {
        s.scale(maxW, maxH, Qt::KeepAspectRatio);
    }
    s = QSizeF(std::min<qreal>(s.width(), maxW), std::min<qreal>(s.height(), maxH));
    const int minW = std::min(maxW, smallScreen ? 320 : 560);
    const int minH = std::min(maxH, smallScreen ? 260 : 300);
    const QSize target(std::max(minW, int(s.width())), std::max(minH, int(s.height())));
    if (target != m_view->size()) {
        m_view->resize(target);
    }
}

NautilusPreviewer::NautilusPreviewer(QuickLook *parent)
    : QDBusAbstractAdaptor(parent)
    , m_ql(parent)
{
    connect(parent, &QuickLook::selectionEvent, this, &NautilusPreviewer::SelectionEvent);
    connect(parent, &QuickLook::visibleChanged, this, [](bool visible) {
        QDBusMessage msg = QDBusMessage::createSignal(QStringLiteral("/org/gnome/NautilusPreviewer"), QStringLiteral("org.freedesktop.DBus.Properties"), QStringLiteral("PropertiesChanged"));
        msg.setArguments({QStringLiteral("org.gnome.NautilusPreviewer2"), QVariantMap{{QStringLiteral("Visible"), visible}}, QStringList()});
        QDBusConnection::sessionBus().send(msg);
    });
}

bool NautilusPreviewer::visible() const
{
    return m_ql->shown();
}

void NautilusPreviewer::ShowFile(const QString &uri, const QString &windowHandle, bool closeIfShown)
{
    Q_UNUSED(windowHandle)
    m_ql->showUri(uri, closeIfShown);
}

void NautilusPreviewer::Close()
{
    m_ql->close();
}

QuickLookService::QuickLookService(QuickLook *parent)
    : QDBusAbstractAdaptor(parent)
    , m_ql(parent)
{
}

void QuickLookService::Show(const QStringList &files, int index, const QString &host)
{
    m_ql->show(files, index, host);
}

void QuickLookService::Toggle(const QStringList &files, int index, const QString &host)
{
    if (m_ql->shown() && !files.isEmpty() && QFileInfo(QUrl::fromUserInput(files.value(index)).toLocalFile()).absoluteFilePath() == m_ql->path()) {
        m_ql->close();
        return;
    }
    m_ql->show(files, index, host);
}

void QuickLookService::Close()
{
    m_ql->close();
}

bool QuickLookService::IsVisible()
{
    return m_ql->shown();
}
