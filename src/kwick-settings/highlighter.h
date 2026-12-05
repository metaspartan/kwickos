#pragma once

#include <QSet>
#include <QString>
#include <QSyntaxHighlighter>
#include <QTextCharFormat>

class QTextDocument;

class CodeHighlighter : public QSyntaxHighlighter
{
    Q_OBJECT

public:
    explicit CodeHighlighter(QTextDocument *parent = nullptr);

    void configure(const QString &language, bool dark);
    QString language() const;
    bool isDark() const;

    static QString normalizeLanguage(const QString &language);

protected:
    void highlightBlock(const QString &text) override;

private:
    enum BlockState {
        StateNormal = 0,
        StateBlockComment = 1,
        StateTripleDouble = 2,
        StateTripleSingle = 3,
        StateBacktick = 4,
        StateFence = 5
    };

    void rebuildPalette();
    void rebuildKeywords();

    void highlightCode(const QString &text);
    void highlightJson(const QString &text);
    void highlightHtml(const QString &text);
    void highlightCss(const QString &text);
    void highlightMarkdown(const QString &text);
    void highlightYaml(const QString &text);
    void highlightToml(const QString &text);
    void highlightDiff(const QString &text);

    QString m_lang = QStringLiteral("plain");
    bool m_dark = true;
    bool m_configured = false;

    QSet<QString> m_keywords;
    QSet<QString> m_types;
    QSet<QString> m_constants;

    QTextCharFormat m_keywordFmt;
    QTextCharFormat m_typeFmt;
    QTextCharFormat m_functionFmt;
    QTextCharFormat m_stringFmt;
    QTextCharFormat m_numberFmt;
    QTextCharFormat m_commentFmt;
    QTextCharFormat m_preprocFmt;
    QTextCharFormat m_propertyFmt;
    QTextCharFormat m_tagFmt;
    QTextCharFormat m_constantFmt;
    QTextCharFormat m_diffAddFmt;
    QTextCharFormat m_diffDelFmt;
    QTextCharFormat m_diffHunkFmt;
    QTextCharFormat m_mdHeadingFmt;
    QTextCharFormat m_mdCodeFmt;
    QTextCharFormat m_mdBoldFmt;
    QTextCharFormat m_mdItalicFmt;
};
