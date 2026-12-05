#include "texttools.h"
#include "highlighter.h"

#include <QApplication>
#include <QBrush>
#include <QClipboard>
#include <QColor>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QGuiApplication>
#include <QImage>
#include <QImageReader>
#include <QMarginsF>
#include <QMimeData>
#include <QPageLayout>
#include <QPageSize>
#include <QPdfWriter>
#include <QQuickTextDocument>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>
#include <QTextBlock>
#include <QTextCursor>
#include <QTextDocument>
#include <QTextDocumentFragment>
#include <QTextLayout>
#include <QTextList>
#include <QTextTable>
#include <QUrl>

#include <functional>
#include <memory>
#include <vector>

namespace
{
QTextDocument *docOf(QObject *object)
{
    auto *q = qobject_cast<QQuickTextDocument *>(object);
    return q ? q->textDocument() : nullptr;
}

bool isCode(const QTextBlockFormat &bf)
{
    return bf.hasProperty(QTextFormat::BlockCodeFence) || !bf.stringProperty(QTextFormat::BlockCodeLanguage).isEmpty();
}

QString styleOf(const QTextBlock &b)
{
    const QTextBlockFormat bf = b.blockFormat();
    if (isCode(bf)) {
        return QStringLiteral("mono");
    }
    if (QTextList *l = b.textList()) {
        if (bf.marker() != QTextBlockFormat::MarkerType::NoMarker) {
            return QStringLiteral("check");
        }
        const auto s = l->format().style();
        if (s == QTextListFormat::ListDecimal || s == QTextListFormat::ListLowerAlpha || s == QTextListFormat::ListUpperAlpha
            || s == QTextListFormat::ListLowerRoman || s == QTextListFormat::ListUpperRoman) {
            return QStringLiteral("number");
        }
        return QStringLiteral("bullet");
    }
    switch (bf.headingLevel()) {
    case 1:
        return QStringLiteral("title");
    case 2:
        return QStringLiteral("heading");
    case 0:
        return QStringLiteral("body");
    default:
        return QStringLiteral("subheading");
    }
}

int levelOf(const QString &style)
{
    if (style == QLatin1String("title")) {
        return 1;
    }
    if (style == QLatin1String("heading")) {
        return 2;
    }
    if (style == QLatin1String("subheading")) {
        return 3;
    }
    return 0;
}

bool isList(const QString &style)
{
    return style == QLatin1String("bullet") || style == QLatin1String("number") || style == QLatin1String("check");
}

int headingPixels(int level, int base)
{
    const qreal scale = level == 1 ? 1.85 : level == 2 ? 1.4 : 1.15;
    return qRound(base * scale);
}

int headingWeight(int level)
{
    return level == 3 ? QFont::DemiBold : QFont::Bold;
}

int basePixels(QTextDocument *d, int fallback)
{
    const int px = d->defaultFont().pixelSize();
    if (px > 0) {
        return px;
    }
    const qreal pt = d->defaultFont().pointSizeF();
    return pt > 0 ? qRound(pt * 4 / 3) : (fallback > 0 ? fallback : 15);
}

template<typename F>
void forBlocks(QTextDocument *d, int start, int end, F f)
{
    QTextBlock b = d->findBlock(qMin(start, end));
    const QTextBlock last = d->findBlock(qMax(start, end));
    while (b.isValid()) {
        f(b);
        if (b == last) {
            break;
        }
        b = b.next();
    }
}

struct Span {
    int start;
    int end;
    QTextCharFormat format;
};

std::vector<Span> spans(QTextDocument *d, int start, int end)
{
    std::vector<Span> out;
    if (start > end) {
        std::swap(start, end);
    }
    QTextBlock b = d->findBlock(start);
    while (b.isValid() && b.position() <= end) {
        for (auto it = b.begin(); !it.atEnd(); ++it) {
            const QTextFragment f = it.fragment();
            if (!f.isValid()) {
                continue;
            }
            const int s = qMax(start, f.position());
            const int e = qMin(end, f.position() + f.length());
            if (s < e) {
                out.push_back({s, e, f.charFormat()});
            }
        }
        b = b.next();
    }
    return out;
}

void editChars(QTextDocument *d, int start, int end, const std::function<void(QTextCharFormat &)> &change)
{
    const auto list = spans(d, start, end);
    QTextCursor c(d);
    for (const Span &s : list) {
        QTextCharFormat f = s.format;
        change(f);
        c.setPosition(s.start);
        c.setPosition(s.end, QTextCursor::KeepAnchor);
        c.setCharFormat(f);
    }
}

void blockChars(QTextDocument *d, const QTextBlock &b, const std::function<void(QTextCharFormat &)> &change)
{
    editChars(d, b.position(), b.position() + b.length() - 1, change);
    QTextCursor c(d);
    c.setPosition(b.position());
    QTextCharFormat bf = b.charFormat();
    change(bf);
    c.setBlockCharFormat(bf);
}

void clearSize(QTextCharFormat &f)
{
    f.clearProperty(QTextFormat::FontPixelSize);
    f.clearProperty(QTextFormat::FontPointSize);
    f.clearProperty(QTextFormat::FontSizeAdjustment);
}

void sizeBlock(QTextDocument *d, const QTextBlock &b, int level, int base)
{
    blockChars(d, b, [&](QTextCharFormat &f) {
        clearSize(f);
        if (level > 0) {
            f.setProperty(QTextFormat::FontPixelSize, headingPixels(level, base));
            f.setFontWeight(headingWeight(level));
        } else {
            f.clearProperty(QTextFormat::FontWeight);
        }
    });
}

void monoBlock(QTextDocument *d, const QTextBlock &b, bool on, const QString &family)
{
    blockChars(d, b, [&](QTextCharFormat &f) {
        if (on) {
            if (!f.isImageFormat()) {
                f.clearProperty(QTextFormat::FontWeight);
                f.clearProperty(QTextFormat::FontItalic);
                f.clearProperty(QTextFormat::FontUnderline);
                f.clearProperty(QTextFormat::TextUnderlineStyle);
                f.clearProperty(QTextFormat::FontStrikeOut);
                f.clearProperty(QTextFormat::IsAnchor);
                f.clearProperty(QTextFormat::AnchorHref);
                f.clearProperty(QTextFormat::ForegroundBrush);
            }
            f.setFontFixedPitch(true);
            if (!family.isEmpty()) {
                f.setFontFamilies(QStringList{family, QStringLiteral("monospace")});
            }
            f.clearProperty(QTextFormat::BackgroundBrush);
        } else {
            f.clearProperty(QTextFormat::FontFixedPitch);
            f.clearProperty(QTextFormat::FontFamilies);
        }
    });
}

void metrics(QTextBlockFormat &bf)
{
    if (isCode(bf)) {
        bf.setLineHeight(118, QTextBlockFormat::ProportionalHeight);
        return;
    }
    const int level = qMin(3, bf.headingLevel());
    bf.setLineHeight(level > 0 ? 110 : 128, QTextBlockFormat::ProportionalHeight);
    bf.setTopMargin(level == 1 ? 2 : level == 2 ? 14 : level == 3 ? 10 : 0);
    bf.setBottomMargin(level > 0 ? 4 : 0);
}

void fixBlocks(QTextDocument *d)
{
    for (QTextBlock b = d->begin(); b.isValid(); b = b.next()) {
        QTextBlockFormat bf = b.blockFormat();
        const QTextBlockFormat before = bf;
        metrics(bf);
        if (isCode(bf)) {
            const bool first = !b.previous().isValid() || !isCode(b.previous().blockFormat());
            const bool last = !b.next().isValid() || !isCode(b.next().blockFormat());
            bf.setTopMargin(first ? 12 : 0);
            bf.setBottomMargin(last ? 12 : 0);
            bf.setLeftMargin(4);
        } else {
            bf.setLeftMargin(0);
        }
        if (bf != before) {
            QTextCursor c(b);
            c.setBlockFormat(bf);
        }
    }
}

void dropList(QTextDocument *d, const QTextBlock &b)
{
    if (QTextList *l = b.textList()) {
        l->remove(b);
    }
    QTextCursor c(d);
    c.setPosition(b.position());
    QTextBlockFormat bf = c.blockFormat();
    bf.setIndent(0);
    bf.setMarker(QTextBlockFormat::MarkerType::NoMarker);
    bf.clearProperty(QTextFormat::ObjectIndex);
    c.setBlockFormat(bf);
}

QString resolve(const QString &base, const QString &name)
{
    const QUrl u(name);
    if (u.isLocalFile()) {
        return u.toLocalFile();
    }
    if (QDir::isAbsolutePath(name)) {
        return name;
    }
    return QDir(base).filePath(QUrl::fromPercentEncoding(name.toUtf8()));
}

QSize natural(const QString &base, const QString &name)
{
    QImageReader r(resolve(base, name));
    r.setAutoTransform(true);
    QSize s = r.size();
    if (s.isValid() && (r.transformation() & QImageIOHandler::TransformationRotate90)) {
        s.transpose();
    }
    return s;
}

void fitImage(QTextImageFormat &f, const QSize &s, int maxWidth)
{
    if (!s.isValid() || maxWidth <= 0) {
        return;
    }
    if (s.width() > maxWidth) {
        f.setWidth(maxWidth);
        f.setHeight(qRound(qreal(s.height()) * maxWidth / s.width()));
    } else {
        f.setWidth(s.width());
        f.setHeight(s.height());
    }
}

QColor colorOf(const QVariantMap &look, const char *key)
{
    const QVariant v = look.value(QLatin1String(key));
    if (v.canConvert<QColor>()) {
        const QColor c = v.value<QColor>();
        if (c.isValid()) {
            return c;
        }
    }
    return QColor(v.toString());
}
}

QVariantMap TextTools::state(QObject *document, int position, int anchor) const
{
    QVariantMap m;
    QTextDocument *d = docOf(document);
    if (!d) {
        return m;
    }
    QTextCursor c(d);
    c.setPosition(qBound(0, anchor, d->characterCount() - 1));
    c.setPosition(qBound(0, position, d->characterCount() - 1), QTextCursor::KeepAnchor);
    QTextCharFormat f;
    if (c.hasSelection()) {
        const auto list = spans(d, c.selectionStart(), c.selectionEnd());
        f = list.empty() ? c.charFormat() : list.front().format;
    } else {
        f = c.charFormat();
    }
    const QTextBlock b = c.block();
    const int level = b.blockFormat().headingLevel();
    m.insert(QStringLiteral("bold"), level == 0 && f.fontWeight() >= QFont::Bold);
    m.insert(QStringLiteral("italic"), f.fontItalic());
    m.insert(QStringLiteral("underline"), f.fontUnderline() && !f.isAnchor());
    m.insert(QStringLiteral("strike"), f.fontStrikeOut());
    m.insert(QStringLiteral("mono"), f.fontFixedPitch() && !isCode(b.blockFormat()));
    m.insert(QStringLiteral("link"), f.isAnchor() ? f.anchorHref() : QString());
    m.insert(QStringLiteral("style"), styleOf(b));
    m.insert(QStringLiteral("list"), b.textList() != nullptr);
    m.insert(QStringLiteral("table"), c.currentTable() != nullptr);
    m.insert(QStringLiteral("atStart"), !c.hasSelection() && c.atBlockStart());
    m.insert(QStringLiteral("empty"), b.text().isEmpty());
    return m;
}

void TextTools::setStyle(QObject *document, int start, int end, const QString &style, int base)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return;
    }
    base = basePixels(d, base);
    bool all = true;
    forBlocks(d, start, end, [&](const QTextBlock &b) {
        if (styleOf(b) != style) {
            all = false;
        }
    });
    const QString target = all && (isList(style) || style == QLatin1String("mono")) ? QStringLiteral("body") : style;
    const int level = levelOf(target);
    QTextCursor edit(d);
    edit.beginEditBlock();
    if (target == QLatin1String("mono")) {
        std::vector<int> joins;
        forBlocks(d, start, end, [&](const QTextBlock &b) {
            joins.push_back(b.position());
        });
        for (std::size_t i = joins.size(); i-- > 1;) {
            QTextCursor j(d);
            j.setPosition(joins[i]);
            j.deletePreviousChar();
            j.insertText(QString(QChar::LineSeparator));
        }
        start = end = joins.empty() ? start : joins.front();
    } else {
        std::vector<int> splits;
        forBlocks(d, start, end, [&](const QTextBlock &b) {
            if (isCode(b.blockFormat())) {
                const QString t = b.text();
                for (int i = 0; i < t.size(); ++i) {
                    if (t.at(i) == QChar::LineSeparator) {
                        splits.push_back(b.position() + i);
                    }
                }
            }
        });
        for (auto it = splits.rbegin(); it != splits.rend(); ++it) {
            QTextCursor j(d);
            j.setPosition(*it);
            j.deleteChar();
            j.insertBlock();
        }
        if (!splits.empty()) {
            end = qMax(qMax(start, end), splits.back() + 1);
            start = qMin(start, end);
        }
    }
    std::vector<QTextBlock> blocks;
    forBlocks(d, start, end, [&](const QTextBlock &b) {
        blocks.push_back(b);
    });
    for (const QTextBlock &b : blocks) {
        if (!isList(target) && b.textList()) {
            dropList(d, b);
        }
        QTextCursor c(d);
        c.setPosition(b.position());
        QTextBlockFormat bf = c.blockFormat();
        bf.setHeadingLevel(level);
        if (level == 0) {
            bf.clearProperty(QTextFormat::HeadingLevel);
        }
        if (target == QLatin1String("mono")) {
            bf.setProperty(QTextFormat::BlockCodeFence, QStringLiteral("`"));
            bf.setBackground(m_code);
        } else {
            bf.clearProperty(QTextFormat::BlockCodeFence);
            bf.clearProperty(QTextFormat::BlockCodeLanguage);
            bf.clearProperty(QTextFormat::BackgroundBrush);
            bf.setNonBreakableLines(false);
        }
        if (target == QLatin1String("check")) {
            if (bf.marker() == QTextBlockFormat::MarkerType::NoMarker) {
                bf.setMarker(QTextBlockFormat::MarkerType::Unchecked);
            }
        } else {
            bf.setMarker(QTextBlockFormat::MarkerType::NoMarker);
        }
        c.setBlockFormat(bf);
        sizeBlock(d, b, level, base);
        monoBlock(d, b, target == QLatin1String("mono"), m_mono);
    }
    fixBlocks(d);
    if (isList(target) && !blocks.empty()) {
        const auto wanted = target == QLatin1String("number") ? QTextListFormat::ListDecimal : QTextListFormat::ListDisc;
        QTextList *existing = blocks.front().textList();
        bool whole = existing != nullptr;
        if (existing) {
            for (int i = 0; i < existing->count(); ++i) {
                const QTextBlock item = existing->item(i);
                if (item.position() < blocks.front().position() || item.position() > blocks.back().position()) {
                    whole = false;
                    break;
                }
            }
            for (const QTextBlock &b : blocks) {
                if (b.textList() != existing) {
                    whole = false;
                }
            }
        }
        if (whole) {
            QTextListFormat lf = existing->format();
            lf.setStyle(wanted);
            existing->setFormat(lf);
        } else {
            QTextCursor c(d);
            c.setPosition(blocks.front().position());
            c.setPosition(blocks.back().position(), QTextCursor::KeepAnchor);
            QTextListFormat lf;
            lf.setStyle(wanted);
            lf.setIndent(existing ? existing->format().indent() : 1);
            c.createList(lf);
        }
    }
    edit.endEditBlock();
}

void TextTools::toggle(QObject *document, int start, int end, const QString &format)
{
    QTextDocument *d = docOf(document);
    if (!d || start == end) {
        return;
    }
    bool all = true;
    for (const Span &s : spans(d, start, end)) {
        const QTextCharFormat &f = s.format;
        bool has = false;
        if (format == QLatin1String("bold")) {
            has = f.fontWeight() >= QFont::Bold;
        } else if (format == QLatin1String("italic")) {
            has = f.fontItalic();
        } else if (format == QLatin1String("underline")) {
            has = f.fontUnderline() && !f.isAnchor();
        } else if (format == QLatin1String("strike")) {
            has = f.fontStrikeOut();
        } else if (format == QLatin1String("mono")) {
            has = f.fontFixedPitch();
        }
        if (!has) {
            all = false;
            break;
        }
    }
    apply(document, start, end, QVariantMap{{format, !all}});
}

void TextTools::apply(QObject *document, int start, int end, const QVariantMap &formats)
{
    QTextDocument *d = docOf(document);
    if (!d || start == end) {
        return;
    }
    QTextCursor edit(d);
    edit.beginEditBlock();
    editChars(d, start, end, [&](QTextCharFormat &f) {
        for (auto it = formats.constBegin(); it != formats.constEnd(); ++it) {
            const bool on = it.value().toBool();
            const QString &k = it.key();
            if (k == QLatin1String("bold")) {
                f.setFontWeight(on ? QFont::Bold : QFont::Normal);
            } else if (k == QLatin1String("italic")) {
                f.setFontItalic(on);
            } else if (k == QLatin1String("underline")) {
                f.setFontUnderline(on);
            } else if (k == QLatin1String("strike")) {
                f.setFontStrikeOut(on);
            } else if (k == QLatin1String("mono")) {
                if (on) {
                    f.setFontFixedPitch(true);
                    if (!m_mono.isEmpty()) {
                        f.setFontFamilies(QStringList{m_mono, QStringLiteral("monospace")});
                    }
                    f.setBackground(m_inline);
                } else {
                    f.clearProperty(QTextFormat::FontFixedPitch);
                    f.clearProperty(QTextFormat::FontFamilies);
                    f.clearProperty(QTextFormat::BackgroundBrush);
                }
            }
        }
    });
    edit.endEditBlock();
}

bool TextTools::toggleCheck(QObject *document, int position)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return false;
    }
    const QTextBlock b = d->findBlock(position);
    if (!b.isValid() || b.blockFormat().marker() == QTextBlockFormat::MarkerType::NoMarker) {
        return false;
    }
    QTextCursor c(b);
    QTextBlockFormat bf = c.blockFormat();
    bf.setMarker(bf.marker() == QTextBlockFormat::MarkerType::Checked ? QTextBlockFormat::MarkerType::Unchecked : QTextBlockFormat::MarkerType::Checked);
    c.setBlockFormat(bf);
    return true;
}

QVariantList TextTools::checks(QObject *document) const
{
    QVariantList out;
    QTextDocument *d = docOf(document);
    if (!d) {
        return out;
    }
    for (QTextBlock b = d->begin(); b.isValid(); b = b.next()) {
        const auto m = b.blockFormat().marker();
        if (m != QTextBlockFormat::MarkerType::NoMarker && b.textList()) {
            out.append(QVariantMap{{QStringLiteral("pos"), b.position()}, {QStringLiteral("checked"), m == QTextBlockFormat::MarkerType::Checked}});
        }
    }
    return out;
}

QVariantList TextTools::codeBlocks(QObject *document) const
{
    QVariantList out;
    QTextDocument *d = docOf(document);
    if (!d) {
        return out;
    }
    int start = -1;
    int end = -1;
    for (QTextBlock b = d->begin(); b.isValid(); b = b.next()) {
        if (isCode(b.blockFormat())) {
            if (start < 0) {
                start = b.position();
            }
            end = b.position() + b.length() - 1;
        } else if (start >= 0) {
            out.append(QVariantMap{{QStringLiteral("start"), start}, {QStringLiteral("end"), end}});
            start = -1;
        }
    }
    if (start >= 0) {
        out.append(QVariantMap{{QStringLiteral("start"), start}, {QStringLiteral("end"), end}});
    }
    return out;
}

void TextTools::indent(QObject *document, int start, int end, int delta)
{
    QTextDocument *d = docOf(document);
    if (!d || delta == 0) {
        return;
    }
    std::vector<QTextBlock> blocks;
    forBlocks(d, start, end, [&](const QTextBlock &b) {
        blocks.push_back(b);
    });
    QTextCursor edit(d);
    edit.beginEditBlock();
    for (const QTextBlock &b : blocks) {
        QTextList *l = b.textList();
        QTextCursor c(d);
        c.setPosition(b.position());
        if (!l) {
            QTextBlockFormat bf = c.blockFormat();
            bf.setIndent(qMax(0, bf.indent() + delta));
            c.setBlockFormat(bf);
            continue;
        }
        QTextListFormat lf = l->format();
        const int want = lf.indent() + delta;
        if (want < 1) {
            dropList(d, b);
            continue;
        }
        QTextList *target = nullptr;
        for (QTextBlock p = b.previous(); p.isValid(); p = p.previous()) {
            QTextList *pl = p.textList();
            if (!pl) {
                break;
            }
            if (pl->format().indent() == want) {
                target = pl;
                break;
            }
            if (pl->format().indent() < want) {
                break;
            }
        }
        if (target) {
            target->add(b);
        } else {
            lf.setIndent(want);
            if (delta > 0) {
                lf.setStyle(lf.style() == QTextListFormat::ListDecimal ? QTextListFormat::ListLowerAlpha : lf.style() == QTextListFormat::ListDisc ? QTextListFormat::ListCircle : lf.style());
            } else if (want == 1) {
                lf.setStyle(lf.style() == QTextListFormat::ListLowerAlpha ? QTextListFormat::ListDecimal : lf.style() == QTextListFormat::ListCircle ? QTextListFormat::ListDisc : lf.style());
            }
            c.createList(lf);
        }
    }
    edit.endEditBlock();
}

int TextTools::newParagraph(QObject *document, int position, int anchor)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return position;
    }
    QTextCursor c(d);
    c.setPosition(anchor);
    c.setPosition(position, QTextCursor::KeepAnchor);
    c.beginEditBlock();
    if (c.hasSelection()) {
        c.removeSelectedText();
    }
    if (c.currentTable()) {
        c.insertBlock();
        c.endEditBlock();
        return c.position();
    }
    QTextBlock b = c.block();
    QTextBlockFormat bf = c.blockFormat();
    QTextCharFormat cf = c.charFormat();
    const bool empty = b.text().isEmpty();
    const bool code = isCode(bf);
    const int level = bf.headingLevel();
    if (code) {
        const QString t = b.text();
        const int at = c.position() - b.position();
        const bool atEnd = at == t.size();
        const bool blankLine = atEnd && (t.isEmpty() || t.endsWith(QChar::LineSeparator));
        if (blankLine && !t.isEmpty()) {
            c.deletePreviousChar();
            c.movePosition(QTextCursor::EndOfBlock);
            QTextBlockFormat clean;
            metrics(clean);
            c.insertBlock(clean, QTextCharFormat());
            monoBlock(d, c.block(), false, QString());
            fixBlocks(d);
            c.endEditBlock();
            return c.position();
        }
        if (!t.isEmpty() || !b.previous().isValid() || !isCode(b.previous().blockFormat())) {
            c.insertText(QString(QChar::LineSeparator));
            c.endEditBlock();
            return c.position();
        }
    }
    if (empty && (b.textList() || code)) {
        if (b.textList()) {
            const int ind = b.textList()->format().indent();
            if (ind > 1) {
                c.endEditBlock();
                indent(document, b.position(), b.position(), -1);
                return b.position();
            }
            dropList(d, b);
        } else {
            QTextBlockFormat clean;
            metrics(clean);
            c.setBlockFormat(clean);
            monoBlock(d, c.block(), false, QString());
            fixBlocks(d);
        }
        c.endEditBlock();
        return b.position();
    }
    bf.clearProperty(QTextFormat::BlockTrailingHorizontalRulerWidth);
    if (b.textList() && bf.marker() == QTextBlockFormat::MarkerType::Checked) {
        bf.setMarker(QTextBlockFormat::MarkerType::Unchecked);
    }
    const bool atStart = c.position() == b.position() && !empty;
    if (level > 0 && atStart) {
        c.insertBlock(bf, cf);
        const int pos = c.position();
        QTextCursor p(d);
        p.setPosition(b.position());
        QTextBlockFormat plain = p.blockFormat();
        plain.clearProperty(QTextFormat::HeadingLevel);
        metrics(plain);
        p.setBlockFormat(plain);
        sizeBlock(d, p.block(), 0, 0);
        c.endEditBlock();
        return pos;
    }
    if (level > 0) {
        bf.clearProperty(QTextFormat::HeadingLevel);
        clearSize(cf);
        cf.clearProperty(QTextFormat::FontWeight);
    }
    if (cf.isAnchor()) {
        cf.setAnchor(false);
        cf.clearProperty(QTextFormat::AnchorHref);
        cf.clearProperty(QTextFormat::ForegroundBrush);
        cf.setFontUnderline(false);
    }
    if (level > 0) {
        metrics(bf);
    }
    c.insertBlock(bf, cf);
    if (level > 0) {
        sizeBlock(d, c.block(), 0, 0);
    }
    if (code) {
        fixBlocks(d);
    }
    c.endEditBlock();
    return c.position();
}

int TextTools::autoFormat(QObject *document, int position, int base)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return -1;
    }
    const QTextBlock b = d->findBlock(position);
    if (!b.isValid() || isCode(b.blockFormat()) || b.blockFormat().headingLevel() > 0) {
        return -1;
    }
    const QString pre = b.text().left(position - b.position());
    QString style;
    if (b.textList()) {
        if (styleOf(b) == QLatin1String("bullet") && (pre == QLatin1String("[]") || pre == QLatin1String("[ ]"))) {
            style = QStringLiteral("check");
        }
    } else if (pre == QLatin1String("-") || pre == QLatin1String("*") || pre == QStringLiteral("•")) {
        style = QStringLiteral("bullet");
    } else if (QRegularExpression(QStringLiteral("^\\d{1,3}[.)]$")).match(pre).hasMatch()) {
        style = QStringLiteral("number");
    } else if (pre == QLatin1String("[]") || pre == QLatin1String("[ ]") || pre == QLatin1String("-[]") || pre == QLatin1String("- [ ]")) {
        style = QStringLiteral("check");
    } else if (pre == QLatin1String("#")) {
        style = QStringLiteral("title");
    } else if (pre == QLatin1String("##")) {
        style = QStringLiteral("heading");
    } else if (pre == QLatin1String("###")) {
        style = QStringLiteral("subheading");
    } else if (pre == QLatin1String("```")) {
        style = QStringLiteral("mono");
    }
    if (style.isEmpty()) {
        return -1;
    }
    QTextCursor c(d);
    c.beginEditBlock();
    c.setPosition(b.position());
    c.setPosition(position, QTextCursor::KeepAnchor);
    c.removeSelectedText();
    const QTextBlock nb = d->findBlock(c.position());
    if (style == QLatin1String("check") && nb.textList()) {
        QTextCursor m(nb);
        QTextBlockFormat bf = m.blockFormat();
        bf.setMarker(QTextBlockFormat::MarkerType::Unchecked);
        m.setBlockFormat(bf);
    } else {
        setStyle(document, nb.position(), nb.position(), style, base);
    }
    c.endEditBlock();
    return nb.position();
}

int TextTools::insertLink(QObject *document, int start, int end, const QString &url, const QString &text)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return start;
    }
    if (start > end) {
        std::swap(start, end);
    }
    QTextCursor c(d);
    c.beginEditBlock();
    auto linkFormat = [&](QTextCharFormat &f) {
        if (url.isEmpty()) {
            f.setAnchor(false);
            f.clearProperty(QTextFormat::AnchorHref);
            f.clearProperty(QTextFormat::ForegroundBrush);
            f.setFontUnderline(false);
        } else {
            f.setAnchor(true);
            f.setAnchorHref(url);
            f.setFontUnderline(true);
            if (m_link.isValid()) {
                f.setForeground(m_link);
            }
        }
    };
    if (start == end || (!text.isEmpty() && text != d->toPlainText().mid(start, end - start))) {
        c.setPosition(start);
        c.setPosition(end, QTextCursor::KeepAnchor);
        QTextCharFormat base = c.charFormat();
        base.setAnchor(false);
        base.clearProperty(QTextFormat::AnchorHref);
        base.clearProperty(QTextFormat::ForegroundBrush);
        base.setFontUnderline(false);
        if (c.hasSelection()) {
            c.removeSelectedText();
        }
        QTextCharFormat f = base;
        linkFormat(f);
        c.insertText(text.isEmpty() ? url : text, f);
        const int after = c.position();
        const QTextBlock b = c.block();
        if (after == b.position() + b.length() - 1) {
            c.insertText(QStringLiteral(" "), base);
        }
        c.endEditBlock();
        return after;
    }
    editChars(d, start, end, linkFormat);
    c.endEditBlock();
    return end;
}

QVariantMap TextTools::linkRange(QObject *document, int position) const
{
    QVariantMap m;
    QTextDocument *d = docOf(document);
    if (!d) {
        return m;
    }
    const QTextBlock b = d->findBlock(position);
    if (!b.isValid()) {
        return m;
    }
    std::vector<QTextFragment> frags;
    for (auto it = b.begin(); !it.atEnd(); ++it) {
        frags.push_back(it.fragment());
    }
    for (std::size_t i = 0; i < frags.size(); ++i) {
        const QTextFragment &f = frags[i];
        if (!f.charFormat().isAnchor() || position < f.position() || position > f.position() + f.length()) {
            continue;
        }
        const QString href = f.charFormat().anchorHref();
        std::size_t lo = i;
        std::size_t hi = i;
        while (lo > 0 && frags[lo - 1].charFormat().isAnchor() && frags[lo - 1].charFormat().anchorHref() == href) {
            --lo;
        }
        while (hi + 1 < frags.size() && frags[hi + 1].charFormat().isAnchor() && frags[hi + 1].charFormat().anchorHref() == href) {
            ++hi;
        }
        const int s = frags[lo].position();
        const int e = frags[hi].position() + frags[hi].length();
        m.insert(QStringLiteral("start"), s);
        m.insert(QStringLiteral("end"), e);
        m.insert(QStringLiteral("href"), href);
        m.insert(QStringLiteral("text"), d->toPlainText().mid(s, e - s));
        return m;
    }
    return m;
}

int TextTools::insertImage(QObject *document, int position, const QString &base, const QString &name, int maxWidth)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return position;
    }
    QTextImageFormat f;
    f.setName(name);
    fitImage(f, natural(base, name), maxWidth);
    QTextCursor c(d);
    c.setPosition(position);
    c.beginEditBlock();
    if (c.position() != c.block().position()) {
        c.insertBlock();
    }
    c.insertImage(f);
    if (c.position() != c.block().position() + c.block().length() - 1) {
        c.insertBlock();
    }
    c.endEditBlock();
    return c.position();
}

int TextTools::insertTable(QObject *document, int position, int rows, int columns)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return position;
    }
    QTextCursor c(d);
    c.setPosition(position);
    c.beginEditBlock();
    if (c.position() != c.block().position() || !c.block().text().isEmpty()) {
        c.movePosition(QTextCursor::EndOfBlock);
        c.insertBlock();
    }
    QTextTableFormat tf;
    tf.setBorder(1);
    tf.setBorderStyle(QTextFrameFormat::BorderStyle_Solid);
    tf.setBorderBrush(m_line.isValid() ? m_line : QColor(128, 128, 128, 90));
    tf.setBorderCollapse(true);
    tf.setCellPadding(6);
    tf.setCellSpacing(0);
    tf.setWidth(QTextLength(QTextLength::PercentageLength, 100));
    QTextTable *t = c.insertTable(qMax(1, rows), qMax(1, columns), tf);
    const int pos = t->cellAt(0, 0).firstCursorPosition().position();
    c.endEditBlock();
    return pos;
}

int TextTools::insertText(QObject *document, int start, int end, const QString &text)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return start;
    }
    QTextCursor c(d);
    c.setPosition(start);
    c.setPosition(end, QTextCursor::KeepAnchor);
    c.insertText(text);
    return c.position();
}

int TextTools::paste(QObject *document, int start, int end)
{
    QTextDocument *d = docOf(document);
    const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
    if (!d || !mime) {
        return -1;
    }
    QTextCursor c(d);
    c.setPosition(start);
    c.setPosition(end, QTextCursor::KeepAnchor);
    const bool code = isCode(c.blockFormat());
    if (!code && mime->hasFormat(QStringLiteral("text/markdown"))) {
        c.insertFragment(QTextDocumentFragment::fromMarkdown(QString::fromUtf8(mime->data(QStringLiteral("text/markdown")))));
        return c.position();
    }
    if (!code && mime->hasHtml()) {
        QTextDocument tmp;
        tmp.setHtml(mime->html());
        QString md = tmp.toMarkdown(QTextDocument::MarkdownDialectGitHub);
        while (md.endsWith(QLatin1Char('\n'))) {
            md.chop(1);
        }
        if (!md.trimmed().isEmpty()) {
            c.beginEditBlock();
            c.insertFragment(QTextDocumentFragment::fromMarkdown(md));
            c.endEditBlock();
            return c.position();
        }
    }
    if (mime->hasText()) {
        c.insertText(mime->text());
        return c.position();
    }
    return -1;
}

void TextTools::decorate(QObject *document, const QVariantMap &look, const QString &base, int maxWidth)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return;
    }
    m_mono = look.value(QStringLiteral("mono")).toString();
    m_code = colorOf(look, "code");
    m_inline = colorOf(look, "inline");
    m_link = colorOf(look, "link");
    m_line = colorOf(look, "line");
    const int px = basePixels(d, look.value(QStringLiteral("size")).toInt());
    const bool undo = d->isUndoRedoEnabled();
    const bool modified = d->isModified();
    d->setUndoRedoEnabled(false);
    std::vector<QTextBlock> blocks;
    for (QTextBlock b = d->begin(); b.isValid(); b = b.next()) {
        blocks.push_back(b);
    }
    for (const QTextBlock &b : blocks) {
        const QTextBlockFormat bf = b.blockFormat();
        const int level = qMin(3, bf.headingLevel());
        if (isCode(bf)) {
            QTextCursor c(b);
            QTextBlockFormat nf = bf;
            nf.setBackground(m_code);
            nf.setNonBreakableLines(false);
            c.setBlockFormat(nf);
            monoBlock(d, b, true, m_mono);
            continue;
        }
        if (level > 0) {
            sizeBlock(d, b, level, px);
        }
        editChars(d, b.position(), b.position() + b.length() - 1, [&](QTextCharFormat &f) {
            if (f.isImageFormat()) {
                QTextImageFormat img = f.toImageFormat();
                fitImage(img, natural(base, img.name()), maxWidth);
                f = img;
                return;
            }
            if (f.fontFixedPitch() || f.hasProperty(QTextFormat::FontFamilies)) {
                if (f.fontFixedPitch()) {
                    if (!m_mono.isEmpty()) {
                        f.setFontFamilies(QStringList{m_mono, QStringLiteral("monospace")});
                    }
                    f.setBackground(m_inline);
                }
            }
            if (f.isAnchor() && m_link.isValid()) {
                f.setForeground(m_link);
                f.setFontUnderline(true);
            }
        });
    }
    fixBlocks(d);
    for (QTextFrame *frame : d->rootFrame()->childFrames()) {
        if (auto *t = qobject_cast<QTextTable *>(frame)) {
            QTextTableFormat tf = t->format();
            tf.setBorder(1);
            tf.setBorderStyle(QTextFrameFormat::BorderStyle_Solid);
            tf.setBorderBrush(m_line.isValid() ? m_line : QColor(128, 128, 128, 90));
            tf.setBorderCollapse(true);
            tf.setCellPadding(6);
            tf.setCellSpacing(0);
            tf.setWidth(QTextLength(QTextLength::PercentageLength, 100));
            t->setFormat(tf);
        }
    }
    d->setUndoRedoEnabled(undo);
    d->setModified(modified);
}

QString TextTools::plainText(QObject *document) const
{
    QTextDocument *d = docOf(document);
    return d ? d->toPlainText() : QString();
}

bool TextTools::exportPdf(QObject *document, const QString &path, const QString &title, const QString &base, const QVariantMap &look) const
{
    QTextDocument *d = docOf(document);
    if (!d || path.isEmpty()) {
        return false;
    }
    std::unique_ptr<QTextDocument> c(d->clone());
    QFont font = d->defaultFont();
    const int px = basePixels(d, 15);
    const QString family = look.value(QStringLiteral("font")).toString();
    if (!family.isEmpty()) {
        font.setFamilies(QStringList{family});
    }
    font.setPointSizeF(11);
    c->setDefaultFont(font);
    for (QTextBlock b = c->begin(); b.isValid(); b = b.next()) {
        if (isCode(b.blockFormat())) {
            QTextCursor bc(b);
            QTextBlockFormat bf = b.blockFormat();
            bf.setBackground(QColor(0, 0, 0, 14));
            bc.setBlockFormat(bf);
        }
        editChars(c.get(), b.position(), b.position() + b.length() - 1, [&](QTextCharFormat &f) {
            if (f.isImageFormat()) {
                QTextImageFormat img = f.toImageFormat();
                const QString file = resolve(base, img.name());
                QImageReader r(file);
                r.setAutoTransform(true);
                const QImage image = r.read();
                if (!image.isNull()) {
                    c->addResource(QTextDocument::ImageResource, QUrl(img.name()), image);
                }
                return;
            }
            if (f.hasProperty(QTextFormat::FontPixelSize)) {
                const int fpx = f.intProperty(QTextFormat::FontPixelSize);
                f.clearProperty(QTextFormat::FontPixelSize);
                f.setFontPointSize(11.0 * fpx / px);
            }
            if (f.isAnchor()) {
                f.setForeground(QColor(0x1a, 0x5f, 0xd0));
            } else if (f.hasProperty(QTextFormat::BackgroundBrush)) {
                f.setBackground(QColor(0, 0, 0, 14));
            }
            if (f.hasProperty(QTextFormat::ForegroundBrush) && !f.isAnchor()) {
                f.clearProperty(QTextFormat::ForegroundBrush);
            }
        });
    }
    QPdfWriter writer(path);
    writer.setTitle(title);
    writer.setCreator(QStringLiteral("KwickOS Notes"));
    writer.setResolution(300);
    writer.setPageSize(QPageSize(QPageSize::A4));
    writer.setPageMargins(QMarginsF(18, 18, 18, 18), QPageLayout::Millimeter);
    c->print(&writer);
    return QFileInfo(path).size() > 0;
}

bool TextTools::clipboardHasImage() const
{
    const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
    return mime && mime->hasImage() && !mime->hasUrls();
}

QStringList TextTools::clipboardFiles() const
{
    QStringList out;
    const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
    if (!mime || !mime->hasUrls()) {
        return out;
    }
    for (const QUrl &u : mime->urls()) {
        if (u.isLocalFile() && QFileInfo(u.toLocalFile()).isFile()) {
            out.append(u.toLocalFile());
        }
    }
    return out;
}

QString TextTools::saveClipboardImage(const QString &directory) const
{
    const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
    if (!mime || !mime->hasImage()) {
        return QString();
    }
    const QImage image = qvariant_cast<QImage>(mime->imageData());
    if (image.isNull() || !QDir().mkpath(directory)) {
        return QString();
    }
    const QString name = QStringLiteral("pasted-%1.png").arg(QDateTime::currentDateTime().toString(QStringLiteral("yyyyMMdd-HHmmss-zzz")));
    return image.save(QDir(directory).filePath(name), "PNG") ? name : QString();
}

void TextTools::copyText(const QString &text) const
{
    QGuiApplication::clipboard()->setText(text);
}

void TextTools::attachHighlighter(QObject *document, const QString &language, bool dark)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return;
    }
    auto *hl = d->findChild<CodeHighlighter *>(QString(), Qt::FindDirectChildrenOnly);
    if (!hl) {
        hl = new CodeHighlighter(d);
    }
    hl->configure(language, dark);
}

QString TextTools::detectLanguage(const QString &pathOrName, const QString &firstLine) const
{
    const QFileInfo fi(pathOrName);
    const QString name = fi.fileName().toLower();
    const QString ext = fi.suffix().toLower();

    if (ext == QLatin1String("c") || ext == QLatin1String("h") || ext == QLatin1String("cpp")
        || ext == QLatin1String("cc") || ext == QLatin1String("cxx") || ext == QLatin1String("hpp")
        || ext == QLatin1String("hh") || ext == QLatin1String("hxx") || ext == QLatin1String("ino")) {
        return QStringLiteral("cpp");
    }
    if (ext == QLatin1String("rs")) {
        return QStringLiteral("rust");
    }
    if (ext == QLatin1String("py") || ext == QLatin1String("pyw") || ext == QLatin1String("pyi")) {
        return QStringLiteral("python");
    }
    if (ext == QLatin1String("js") || ext == QLatin1String("mjs") || ext == QLatin1String("cjs")
        || ext == QLatin1String("jsx")) {
        return QStringLiteral("js");
    }
    if (ext == QLatin1String("ts") || ext == QLatin1String("tsx") || ext == QLatin1String("mts")
        || ext == QLatin1String("cts")) {
        return QStringLiteral("ts");
    }
    if (ext == QLatin1String("json") || ext == QLatin1String("jsonc") || ext == QLatin1String("jsonl")) {
        return QStringLiteral("json");
    }
    if (ext == QLatin1String("html") || ext == QLatin1String("htm") || ext == QLatin1String("xhtml")
        || ext == QLatin1String("xml") || ext == QLatin1String("svg") || ext == QLatin1String("ui")
        || ext == QLatin1String("qrc")) {
        return QStringLiteral("html");
    }
    if (ext == QLatin1String("css") || ext == QLatin1String("scss") || ext == QLatin1String("less")
        || ext == QLatin1String("qss")) {
        return QStringLiteral("css");
    }
    if (ext == QLatin1String("sh") || ext == QLatin1String("bash") || ext == QLatin1String("zsh")
        || ext == QLatin1String("ksh") || ext == QLatin1String("fish")) {
        return QStringLiteral("shell");
    }
    if (ext == QLatin1String("md") || ext == QLatin1String("markdown") || ext == QLatin1String("mdown")) {
        return QStringLiteral("markdown");
    }
    if (ext == QLatin1String("qml") || ext == QLatin1String("qbs")) {
        return QStringLiteral("qml");
    }
    if (ext == QLatin1String("yaml") || ext == QLatin1String("yml")) {
        return QStringLiteral("yaml");
    }
    if (ext == QLatin1String("toml") || ext == QLatin1String("ini") || ext == QLatin1String("cfg")
        || ext == QLatin1String("conf") || ext == QLatin1String("desktop") || ext == QLatin1String("service")
        || ext == QLatin1String("timer") || ext == QLatin1String("socket") || ext == QLatin1String("unit")) {
        return QStringLiteral("toml");
    }
    if (ext == QLatin1String("sql")) {
        return QStringLiteral("sql");
    }
    if (ext == QLatin1String("go")) {
        return QStringLiteral("go");
    }
    if (ext == QLatin1String("diff") || ext == QLatin1String("patch")) {
        return QStringLiteral("diff");
    }

    if (name == QLatin1String(".bashrc") || name == QLatin1String(".zshrc") || name == QLatin1String(".profile")
        || name == QLatin1String("bashrc") || name == QLatin1String("zshrc") || name == QLatin1String("makefile")
        || name == QLatin1String("pkgbuild")) {
        return QStringLiteral("shell");
    }
    if (name == QLatin1String("qmldir") || name == QLatin1String("cargo.lock")) {
        return QStringLiteral("toml");
    }

    const QString line = firstLine.trimmed();
    if (line.startsWith(QStringLiteral("#!"))) {
        if (line.contains(QStringLiteral("python"))) {
            return QStringLiteral("python");
        }
        if (line.contains(QStringLiteral("node")) || line.contains(QStringLiteral("deno")) || line.contains(QStringLiteral("bun"))) {
            return QStringLiteral("js");
        }
        if (line.contains(QStringLiteral("sh")) || line.contains(QStringLiteral("bash")) || line.contains(QStringLiteral("zsh"))) {
            return QStringLiteral("shell");
        }
    }
    if (line.startsWith(QStringLiteral("<?xml")) || line.startsWith(QStringLiteral("<!DOCTYPE html"), Qt::CaseInsensitive)
        || line.startsWith(QStringLiteral("<html"), Qt::CaseInsensitive) || line.startsWith(QStringLiteral("<svg"), Qt::CaseInsensitive)) {
        return QStringLiteral("html");
    }
    if (line.startsWith(QStringLiteral("diff --git ")) || line.startsWith(QStringLiteral("--- a/"))) {
        return QStringLiteral("diff");
    }
    return QStringLiteral("plain");
}

QVariantList TextTools::languages() const
{
    static const std::pair<const char *, const char *> list[] = {
        {"plain", "Plain Text"},
        {"cpp", "C / C++"},
        {"rust", "Rust"},
        {"python", "Python"},
        {"js", "JavaScript"},
        {"ts", "TypeScript"},
        {"qml", "QML"},
        {"go", "Go"},
        {"shell", "Shell"},
        {"json", "JSON"},
        {"html", "HTML / XML"},
        {"css", "CSS"},
        {"markdown", "Markdown"},
        {"yaml", "YAML"},
        {"toml", "TOML / INI"},
        {"sql", "SQL"},
        {"diff", "Diff / Patch"},
    };
    QVariantList out;
    for (const auto &entry : list) {
        out.append(QVariantMap{
            {QStringLiteral("id"), QString::fromLatin1(entry.first)},
            {QStringLiteral("label"), QString::fromLatin1(entry.second)},
        });
    }
    return out;
}

QVariantMap TextTools::readTextFile(const QString &path) const
{
    QVariantMap out;
    QString clean = path;
    const QUrl u(path);
    if (u.isLocalFile()) {
        clean = u.toLocalFile();
    }
    const QFileInfo fi(clean);
    out.insert(QStringLiteral("name"), fi.fileName());
    out.insert(QStringLiteral("path"), fi.absoluteFilePath());
    out.insert(QStringLiteral("size"), fi.exists() ? fi.size() : 0);
    out.insert(QStringLiteral("readonly"), fi.exists() ? !fi.isWritable() : false);
    out.insert(QStringLiteral("missing"), !fi.exists());

    if (!fi.exists()) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("text"), QString());
        out.insert(QStringLiteral("error"), QStringLiteral("File does not exist."));
        return out;
    }
    if (fi.isDir()) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("text"), QString());
        out.insert(QStringLiteral("error"), QStringLiteral("Cannot open a directory as a text file."));
        return out;
    }
    constexpr qint64 maxBytes = 10 * 1024 * 1024;
    if (fi.size() > maxBytes) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("text"), QString());
        out.insert(QStringLiteral("error"), QStringLiteral("File is larger than 10 MB."));
        return out;
    }
    QFile file(fi.absoluteFilePath());
    if (!file.open(QIODevice::ReadOnly)) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("text"), QString());
        out.insert(QStringLiteral("error"), file.errorString());
        return out;
    }
    const QByteArray raw = file.readAll();
    QString text = QString::fromUtf8(raw);
    text.replace(QStringLiteral("\r\n"), QStringLiteral("\n"));
    out.insert(QStringLiteral("ok"), true);
    out.insert(QStringLiteral("text"), text);
    out.insert(QStringLiteral("error"), QString());
    return out;
}

QVariantMap TextTools::writeTextFile(const QString &path, const QString &text) const
{
    QVariantMap out;
    QString clean = path;
    const QUrl u(path);
    if (u.isLocalFile()) {
        clean = u.toLocalFile();
    }
    if (clean.isEmpty()) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), QStringLiteral("No file path specified."));
        return out;
    }
    const QFileInfo fi(clean);
    if (!fi.absolutePath().isEmpty()) {
        QDir().mkpath(fi.absolutePath());
    }
    QSaveFile file(fi.absoluteFilePath());
    if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), file.errorString());
        return out;
    }
    const QByteArray bytes = text.toUtf8();
    if (file.write(bytes) != bytes.size()) {
        file.cancelWriting();
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), file.errorString());
        return out;
    }
    if (!file.commit()) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), file.errorString());
        return out;
    }
    out.insert(QStringLiteral("ok"), true);
    out.insert(QStringLiteral("error"), QString());
    return out;
}

QString TextTools::openFileDialog(const QString &startDir) const
{
    QString dir = startDir;
    if (dir.isEmpty() || !QDir(dir).exists()) {
        dir = QStandardPaths::writableLocation(QStandardPaths::HomeLocation);
    }
    const QString filter = QStringLiteral(
        "All Files (*);;"
        "Text & Code (*.txt *.md *.rs *.py *.c *.cpp *.h *.hpp *.js *.ts *.qml *.go *.sh *.json *.yaml *.yml *.toml *.ini *.html *.css *.sql *.diff)");
    return QFileDialog::getOpenFileName(QApplication::activeWindow(), QStringLiteral("Open File"), dir, filter);
}

QString TextTools::saveFileDialog(const QString &startDir, const QString &suggestedName) const
{
    QString dir = startDir;
    if (dir.isEmpty() || !QDir(dir).exists()) {
        dir = QStandardPaths::writableLocation(QStandardPaths::DocumentsLocation);
        if (dir.isEmpty() || !QDir(dir).exists()) {
            dir = QStandardPaths::writableLocation(QStandardPaths::HomeLocation);
        }
    }
    const QString initial = suggestedName.isEmpty() ? dir : QDir(dir).filePath(suggestedName);
    return QFileDialog::getSaveFileName(QApplication::activeWindow(), QStringLiteral("Save File"), initial, QStringLiteral("All Files (*)"));
}

QVariantMap TextTools::cursorLineCol(QObject *document, int position) const
{
    QVariantMap out;
    QTextDocument *d = docOf(document);
    if (!d) {
        out.insert(QStringLiteral("line"), 1);
        out.insert(QStringLiteral("column"), 1);
        out.insert(QStringLiteral("lines"), 1);
        out.insert(QStringLiteral("words"), 0);
        out.insert(QStringLiteral("chars"), 0);
        return out;
    }
    const int maxPos = qMax(0, d->characterCount() - 1);
    const int pos = qBound(0, position, maxPos);
    const QTextBlock cur = d->findBlock(pos);
    const int line = cur.isValid() ? cur.blockNumber() + 1 : 1;
    const int column = cur.isValid() ? (pos - cur.position() + 1) : 1;
    int words = 0;
    for (QTextBlock b = d->begin(); b.isValid(); b = b.next()) {
        const QString t = b.text();
        bool inWord = false;
        for (const QChar c : t) {
            const bool space = c.isSpace();
            if (!space && !inWord) {
                ++words;
                inWord = true;
            } else if (space) {
                inWord = false;
            }
        }
    }
    out.insert(QStringLiteral("line"), line);
    out.insert(QStringLiteral("column"), column);
    out.insert(QStringLiteral("lines"), qMax(1, d->blockCount()));
    out.insert(QStringLiteral("words"), words);
    out.insert(QStringLiteral("chars"), maxPos);
    return out;
}

QVariantMap TextTools::findNext(QObject *document, const QString &query, int fromPos, bool caseSensitive, bool backwards) const
{
    QVariantMap out{
        {QStringLiteral("found"), false},
        {QStringLiteral("start"), -1},
        {QStringLiteral("end"), -1},
        {QStringLiteral("total"), 0},
        {QStringLiteral("index"), 0},
    };
    QTextDocument *d = docOf(document);
    if (!d || query.isEmpty()) {
        return out;
    }
    QTextDocument::FindFlags baseFlags;
    if (caseSensitive) {
        baseFlags |= QTextDocument::FindCaseSensitively;
    }
    QTextDocument::FindFlags searchFlags = baseFlags;
    if (backwards) {
        searchFlags |= QTextDocument::FindBackward;
    }
    const int maxPos = qMax(0, d->characterCount() - 1);
    const int pos = qBound(0, fromPos, maxPos);

    QTextCursor match = d->find(query, pos, searchFlags);
    if (match.isNull()) {
        match = d->find(query, backwards ? maxPos : 0, searchFlags);
    }
    if (match.isNull()) {
        return out;
    }

    const int foundStart = match.selectionStart();
    const int foundEnd = match.selectionEnd();
    int total = 0;
    int index = 0;
    int scanPos = 0;
    while (total < 50000) {
        QTextCursor m = d->find(query, scanPos, baseFlags);
        if (m.isNull()) {
            break;
        }
        ++total;
        if (m.selectionStart() == foundStart) {
            index = total;
        }
        scanPos = qMax(m.selectionEnd(), m.selectionStart() + 1);
        if (scanPos > maxPos) {
            break;
        }
    }

    out.insert(QStringLiteral("found"), true);
    out.insert(QStringLiteral("start"), foundStart);
    out.insert(QStringLiteral("end"), foundEnd);
    out.insert(QStringLiteral("total"), total);
    out.insert(QStringLiteral("index"), index);
    return out;
}

int TextTools::replaceAll(QObject *document, const QString &query, const QString &replacement, bool caseSensitive)
{
    QTextDocument *d = docOf(document);
    if (!d || query.isEmpty()) {
        return 0;
    }
    QTextDocument::FindFlags flags;
    if (caseSensitive) {
        flags |= QTextDocument::FindCaseSensitively;
    }
    QTextCursor edit(d);
    edit.beginEditBlock();
    int count = 0;
    int pos = 0;
    while (true) {
        QTextCursor match = d->find(query, pos, flags);
        if (match.isNull()) {
            break;
        }
        const int start = match.selectionStart();
        match.insertText(replacement);
        ++count;
        pos = start + replacement.size();
        if (pos > d->characterCount() - 1) {
            break;
        }
    }
    edit.endEditBlock();
    return count;
}

QVariantMap TextTools::indentSelection(QObject *document, int start, int end, bool outdent, int spaces)
{
    QVariantMap out{{QStringLiteral("start"), start}, {QStringLiteral("end"), end}};
    QTextDocument *d = docOf(document);
    if (!d) {
        return out;
    }
    const int tabWidth = qBound(1, spaces, 8);
    const QString pad(tabWidth, QLatin1Char(' '));
    const int maxPos = qMax(0, d->characterCount() - 1);
    int s = qBound(0, qMin(start, end), maxPos);
    int e = qBound(0, qMax(start, end), maxPos);

    if (!outdent && s == e) {
        QTextCursor c(d);
        c.beginEditBlock();
        c.setPosition(s);
        c.insertText(pad);
        c.endEditBlock();
        out.insert(QStringLiteral("start"), c.position());
        out.insert(QStringLiteral("end"), c.position());
        return out;
    }

    QTextBlock first = d->findBlock(s);
    QTextBlock last = d->findBlock(e);
    if (e > s && last.isValid() && e == last.position() && last.previous().isValid()) {
        last = last.previous();
    }
    std::vector<int> blockNums;
    for (QTextBlock b = first; b.isValid(); b = b.next()) {
        blockNums.push_back(b.blockNumber());
        if (b == last) {
            break;
        }
    }

    int firstDelta = 0;
    int totalDelta = 0;
    QTextCursor edit(d);
    edit.beginEditBlock();
    for (std::size_t idx = 0; idx < blockNums.size(); ++idx) {
        const QTextBlock b = d->findBlockByNumber(blockNums[idx]);
        if (!b.isValid()) {
            continue;
        }
        QTextCursor c(d);
        c.setPosition(b.position());
        if (!outdent) {
            c.insertText(pad);
            if (idx == 0) {
                firstDelta = pad.size();
            }
            totalDelta += pad.size();
        } else {
            const QString t = b.text();
            int remove = 0;
            if (!t.isEmpty() && t.at(0) == QLatin1Char('\t')) {
                remove = 1;
            } else {
                while (remove < tabWidth && remove < t.size() && t.at(remove) == QLatin1Char(' ')) {
                    ++remove;
                }
            }
            if (remove > 0) {
                c.setPosition(b.position() + remove, QTextCursor::KeepAnchor);
                c.removeSelectedText();
                if (idx == 0) {
                    firstDelta = -remove;
                }
                totalDelta -= remove;
            }
        }
    }
    edit.endEditBlock();

    const int newMax = qMax(0, d->characterCount() - 1);
    const int newStart = qBound(0, s == e ? s + firstDelta : qMax(first.position(), s + firstDelta), newMax);
    const int newEnd = qBound(newStart, e + totalDelta, newMax);
    out.insert(QStringLiteral("start"), newStart);
    out.insert(QStringLiteral("end"), newEnd);
    return out;
}

int TextTools::autoIndentNewline(QObject *document, int position, int spaces)
{
    QTextDocument *d = docOf(document);
    if (!d) {
        return position;
    }
    const int tabWidth = qBound(1, spaces, 8);
    const int maxPos = qMax(0, d->characterCount() - 1);
    const int pos = qBound(0, position, maxPos);
    const QTextBlock b = d->findBlock(pos);
    const QString text = b.text();
    const int col = qBound(0, pos - b.position(), text.size());

    int lead = 0;
    while (lead < col && (text.at(lead) == QLatin1Char(' ') || text.at(lead) == QLatin1Char('\t'))) {
        ++lead;
    }
    QString indent = text.left(lead);
    const QString before = text.left(col).trimmed();
    if (before.endsWith(QLatin1Char('{')) || before.endsWith(QLatin1Char(':'))
        || before.endsWith(QLatin1Char('(')) || before.endsWith(QLatin1Char('['))) {
        indent += indent.contains(QLatin1Char('\t')) ? QStringLiteral("\t") : QString(tabWidth, QLatin1Char(' '));
    }

    QTextCursor c(d);
    c.beginEditBlock();
    c.setPosition(pos);
    c.insertText(QLatin1Char('\n') + indent);
    c.endEditBlock();
    return c.position();
}

QVariantList TextTools::visibleLines(QObject *document, qreal contentY, qreal viewportHeight, qreal fallbackLineHeight) const
{
    QVariantList out;
    QTextDocument *d = docOf(document);
    if (!d) {
        return out;
    }
    const qreal lh = fallbackLineHeight > 0 ? fallbackLineHeight : 20.0;
    const qreal minY = contentY - 80.0;
    const qreal maxY = contentY + viewportHeight + 80.0;

    for (QTextBlock b = d->begin(); b.isValid(); b = b.next()) {
        qreal y = b.blockNumber() * lh;
        qreal h = lh;
        if (QTextLayout *tl = b.layout(); tl && tl->lineCount() > 0) {
            y = tl->position().y();
            const qreal bh = tl->boundingRect().height();
            if (bh > 0) {
                h = bh;
            }
        }
        if (y + h < minY) {
            continue;
        }
        if (y > maxY) {
            break;
        }
        out.append(QVariantMap{
            {QStringLiteral("line"), b.blockNumber() + 1},
            {QStringLiteral("y"), y},
            {QStringLiteral("h"), h},
        });
    }
    return out;
}

QVariantMap TextTools::blockGeometry(QObject *document, int position, qreal fallbackLineHeight) const
{
    QVariantMap out{{QStringLiteral("line"), 1}, {QStringLiteral("y"), 0.0}, {QStringLiteral("h"), fallbackLineHeight > 0 ? fallbackLineHeight : 20.0}};
    QTextDocument *d = docOf(document);
    if (!d) {
        return out;
    }
    const qreal lh = fallbackLineHeight > 0 ? fallbackLineHeight : 20.0;
    const int pos = qBound(0, position, qMax(0, d->characterCount() - 1));
    const QTextBlock b = d->findBlock(pos);
    if (!b.isValid()) {
        return out;
    }
    qreal y = b.blockNumber() * lh;
    qreal h = lh;
    if (QTextLayout *tl = b.layout(); tl && tl->lineCount() > 0) {
        y = tl->position().y();
        const qreal bh = tl->boundingRect().height();
        if (bh > 0) {
            h = bh;
        }
    }
    out.insert(QStringLiteral("line"), b.blockNumber() + 1);
    out.insert(QStringLiteral("y"), y);
    out.insert(QStringLiteral("h"), h);
    return out;
}

void TextTools::clearUndo(QObject *document)
{
    QTextDocument *d = docOf(document);
    if (d) {
        d->clearUndoRedoStacks();
        d->setModified(false);
    }
}
