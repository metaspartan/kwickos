#pragma once

#include <QColor>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

class QTextDocument;

class TextTools : public QObject
{
    Q_OBJECT

public:
    using QObject::QObject;

    Q_INVOKABLE QVariantMap state(QObject *document, int position, int anchor) const;
    Q_INVOKABLE void setStyle(QObject *document, int start, int end, const QString &style, int base);
    Q_INVOKABLE void toggle(QObject *document, int start, int end, const QString &format);
    Q_INVOKABLE void apply(QObject *document, int start, int end, const QVariantMap &formats);
    Q_INVOKABLE bool toggleCheck(QObject *document, int position);
    Q_INVOKABLE QVariantList checks(QObject *document) const;
    Q_INVOKABLE QVariantList codeBlocks(QObject *document) const;
    Q_INVOKABLE void indent(QObject *document, int start, int end, int delta);
    Q_INVOKABLE int newParagraph(QObject *document, int position, int anchor);
    Q_INVOKABLE int autoFormat(QObject *document, int position, int base);
    Q_INVOKABLE int insertLink(QObject *document, int start, int end, const QString &url, const QString &text);
    Q_INVOKABLE QVariantMap linkRange(QObject *document, int position) const;
    Q_INVOKABLE int insertImage(QObject *document, int position, const QString &base, const QString &name, int maxWidth);
    Q_INVOKABLE int insertTable(QObject *document, int position, int rows, int columns);
    Q_INVOKABLE int insertText(QObject *document, int start, int end, const QString &text);
    Q_INVOKABLE int paste(QObject *document, int start, int end);
    Q_INVOKABLE void decorate(QObject *document, const QVariantMap &look, const QString &base, int maxWidth);
    Q_INVOKABLE QString plainText(QObject *document) const;
    Q_INVOKABLE bool exportPdf(QObject *document, const QString &path, const QString &title, const QString &base, const QVariantMap &look) const;
    Q_INVOKABLE bool clipboardHasImage() const;
    Q_INVOKABLE QStringList clipboardFiles() const;
    Q_INVOKABLE QString saveClipboardImage(const QString &directory) const;
    Q_INVOKABLE void copyText(const QString &text) const;

    Q_INVOKABLE void attachHighlighter(QObject *document, const QString &language, bool dark);
    Q_INVOKABLE QString detectLanguage(const QString &pathOrName, const QString &firstLine) const;
    Q_INVOKABLE QVariantList languages() const;
    Q_INVOKABLE QVariantMap readTextFile(const QString &path) const;
    Q_INVOKABLE QVariantMap writeTextFile(const QString &path, const QString &text) const;
    Q_INVOKABLE QString openFileDialog(const QString &startDir) const;
    Q_INVOKABLE QString saveFileDialog(const QString &startDir, const QString &suggestedName) const;
    Q_INVOKABLE QVariantMap cursorLineCol(QObject *document, int position) const;
    Q_INVOKABLE QVariantMap findNext(QObject *document, const QString &query, int fromPos, bool caseSensitive, bool backwards) const;
    Q_INVOKABLE int replaceAll(QObject *document, const QString &query, const QString &replacement, bool caseSensitive);
    Q_INVOKABLE QVariantMap indentSelection(QObject *document, int start, int end, bool outdent, int spaces);
    Q_INVOKABLE int autoIndentNewline(QObject *document, int position, int spaces = 4);
    Q_INVOKABLE QVariantList visibleLines(QObject *document, qreal contentY, qreal viewportHeight, qreal fallbackLineHeight) const;
    Q_INVOKABLE QVariantMap blockGeometry(QObject *document, int position, qreal fallbackLineHeight) const;
    Q_INVOKABLE void clearUndo(QObject *document);

private:
    QString m_mono;
    QColor m_code;
    QColor m_inline;
    QColor m_link;
    QColor m_line;
};
