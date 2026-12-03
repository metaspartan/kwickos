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

private:
    QString m_mono;
    QColor m_code;
    QColor m_inline;
    QColor m_link;
    QColor m_line;
};
