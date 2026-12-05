#include "highlighter.h"

#include <QColor>
#include <QFont>
#include <QTextDocument>

namespace
{
bool isIdentStart(QChar c)
{
    return c.isLetter() || c == QLatin1Char('_');
}

bool isIdentChar(QChar c)
{
    return c.isLetterOrNumber() || c == QLatin1Char('_');
}

bool isHexDigit(QChar c)
{
    return c.isDigit()
        || (c >= QLatin1Char('a') && c <= QLatin1Char('f'))
        || (c >= QLatin1Char('A') && c <= QLatin1Char('F'));
}

int scanNumber(const QString &text, int start)
{
    const int n = text.size();
    int i = start;
    if (i + 1 < n && text.at(i) == QLatin1Char('0')) {
        const QChar next = text.at(i + 1).toLower();
        if (next == QLatin1Char('x')) {
            i += 2;
            while (i < n && (isHexDigit(text.at(i)) || text.at(i) == QLatin1Char('_'))) {
                ++i;
            }
            while (i < n && text.at(i).isLetterOrNumber()) {
                ++i;
            }
            return i;
        }
        if (next == QLatin1Char('b') || next == QLatin1Char('o')) {
            i += 2;
            while (i < n && (text.at(i).isDigit() || text.at(i) == QLatin1Char('_'))) {
                ++i;
            }
            while (i < n && text.at(i).isLetterOrNumber()) {
                ++i;
            }
            return i;
        }
    }
    while (i < n && (text.at(i).isDigit() || text.at(i) == QLatin1Char('_'))) {
        ++i;
    }
    if (i + 1 < n && text.at(i) == QLatin1Char('.') && text.at(i + 1).isDigit()) {
        ++i;
        while (i < n && (text.at(i).isDigit() || text.at(i) == QLatin1Char('_'))) {
            ++i;
        }
    }
    if (i < n && (text.at(i) == QLatin1Char('e') || text.at(i) == QLatin1Char('E'))) {
        int j = i + 1;
        if (j < n && (text.at(j) == QLatin1Char('+') || text.at(j) == QLatin1Char('-'))) {
            ++j;
        }
        if (j < n && text.at(j).isDigit()) {
            i = j;
            while (i < n && (text.at(i).isDigit() || text.at(i) == QLatin1Char('_'))) {
                ++i;
            }
        }
    }
    while (i < n && (text.at(i).isLetterOrNumber() || text.at(i) == QLatin1Char('_'))) {
        ++i;
    }
    return i;
}

int scanQuoted(const QString &text, int start, QChar quote)
{
    const int n = text.size();
    int i = start + 1;
    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('\\') && i + 1 < n) {
            i += 2;
            continue;
        }
        if (c == quote) {
            return i + 1;
        }
        ++i;
    }
    return n;
}

bool isAllCaps(const QString &word)
{
    if (word.size() < 2) {
        return false;
    }
    bool hasUpper = false;
    for (const QChar c : word) {
        if (c.isLower()) {
            return false;
        }
        if (c.isUpper()) {
            hasUpper = true;
        }
    }
    return hasUpper;
}

QSet<QString> wordSet(std::initializer_list<const char *> words)
{
    QSet<QString> s;
    for (const char *w : words) {
        s.insert(QString::fromLatin1(w));
    }
    return s;
}
}

CodeHighlighter::CodeHighlighter(QTextDocument *parent)
    : QSyntaxHighlighter(parent)
{
    rebuildPalette();
}

QString CodeHighlighter::normalizeLanguage(const QString &language)
{
    const QString l = language.trimmed().toLower();
    if (l == QLatin1String("c") || l == QLatin1String("cpp") || l == QLatin1String("c++")
        || l == QLatin1String("cc") || l == QLatin1String("cxx") || l == QLatin1String("h") || l == QLatin1String("hpp")) {
        return QStringLiteral("cpp");
    }
    if (l == QLatin1String("rs") || l == QLatin1String("rust")) {
        return QStringLiteral("rust");
    }
    if (l == QLatin1String("py") || l == QLatin1String("python") || l == QLatin1String("python3")) {
        return QStringLiteral("python");
    }
    if (l == QLatin1String("js") || l == QLatin1String("javascript") || l == QLatin1String("jsx") || l == QLatin1String("mjs")) {
        return QStringLiteral("js");
    }
    if (l == QLatin1String("ts") || l == QLatin1String("typescript") || l == QLatin1String("tsx")) {
        return QStringLiteral("ts");
    }
    if (l == QLatin1String("json") || l == QLatin1String("jsonc")) {
        return QStringLiteral("json");
    }
    if (l == QLatin1String("html") || l == QLatin1String("htm") || l == QLatin1String("xml") || l == QLatin1String("svg")) {
        return QStringLiteral("html");
    }
    if (l == QLatin1String("css") || l == QLatin1String("scss") || l == QLatin1String("less")) {
        return QStringLiteral("css");
    }
    if (l == QLatin1String("sh") || l == QLatin1String("bash") || l == QLatin1String("zsh") || l == QLatin1String("shell")) {
        return QStringLiteral("shell");
    }
    if (l == QLatin1String("md") || l == QLatin1String("markdown")) {
        return QStringLiteral("markdown");
    }
    if (l == QLatin1String("qml")) {
        return QStringLiteral("qml");
    }
    if (l == QLatin1String("yaml") || l == QLatin1String("yml")) {
        return QStringLiteral("yaml");
    }
    if (l == QLatin1String("toml") || l == QLatin1String("ini") || l == QLatin1String("conf") || l == QLatin1String("desktop")) {
        return QStringLiteral("toml");
    }
    if (l == QLatin1String("sql")) {
        return QStringLiteral("sql");
    }
    if (l == QLatin1String("go") || l == QLatin1String("golang")) {
        return QStringLiteral("go");
    }
    if (l == QLatin1String("diff") || l == QLatin1String("patch")) {
        return QStringLiteral("diff");
    }
    return QStringLiteral("plain");
}

void CodeHighlighter::configure(const QString &language, bool dark)
{
    const QString norm = normalizeLanguage(language);
    if (m_configured && m_lang == norm && m_dark == dark) {
        return;
    }
    m_lang = norm;
    m_dark = dark;
    m_configured = true;
    rebuildPalette();
    rebuildKeywords();
    rehighlight();
}

QString CodeHighlighter::language() const
{
    return m_lang;
}

bool CodeHighlighter::isDark() const
{
    return m_dark;
}

void CodeHighlighter::rebuildPalette()
{
    m_keywordFmt = QTextCharFormat();
    m_keywordFmt.setForeground(m_dark ? QColor(0xc6, 0x78, 0xdd) : QColor(0x88, 0x39, 0xef));
    m_keywordFmt.setFontWeight(QFont::DemiBold);

    m_typeFmt = QTextCharFormat();
    m_typeFmt.setForeground(m_dark ? QColor(0x56, 0xb6, 0xc2) : QColor(0x04, 0x78, 0x57));

    m_functionFmt = QTextCharFormat();
    m_functionFmt.setForeground(m_dark ? QColor(0x61, 0xaf, 0xef) : QColor(0x1d, 0x4e, 0xd8));

    m_stringFmt = QTextCharFormat();
    m_stringFmt.setForeground(m_dark ? QColor(0x98, 0xc3, 0x79) : QColor(0x15, 0x80, 0x3d));

    m_numberFmt = QTextCharFormat();
    m_numberFmt.setForeground(m_dark ? QColor(0xd1, 0x9a, 0x66) : QColor(0xb4, 0x53, 0x09));

    m_commentFmt = QTextCharFormat();
    m_commentFmt.setForeground(m_dark ? QColor(0x7f, 0x84, 0x8e) : QColor(0x6b, 0x72, 0x80));
    m_commentFmt.setFontItalic(true);

    m_preprocFmt = QTextCharFormat();
    m_preprocFmt.setForeground(m_dark ? QColor(0xe0, 0x6c, 0x75) : QColor(0xbe, 0x12, 0x3c));
    m_preprocFmt.setFontWeight(QFont::Medium);

    m_propertyFmt = QTextCharFormat();
    m_propertyFmt.setForeground(m_dark ? QColor(0xe5, 0xc0, 0x7b) : QColor(0x9a, 0x34, 0x12));

    m_tagFmt = QTextCharFormat();
    m_tagFmt.setForeground(m_dark ? QColor(0xe0, 0x6c, 0x75) : QColor(0xb9, 0x1c, 0x1c));
    m_tagFmt.setFontWeight(QFont::DemiBold);

    m_constantFmt = QTextCharFormat();
    m_constantFmt.setForeground(m_dark ? QColor(0xd1, 0x9a, 0x66) : QColor(0xb4, 0x53, 0x09));
    m_constantFmt.setFontWeight(QFont::Medium);

    m_diffAddFmt = QTextCharFormat();
    m_diffAddFmt.setForeground(m_dark ? QColor(0x3f, 0xb9, 0x50) : QColor(0x15, 0x80, 0x3d));
    m_diffAddFmt.setBackground(m_dark ? QColor(63, 185, 80, 34) : QColor(21, 128, 61, 24));

    m_diffDelFmt = QTextCharFormat();
    m_diffDelFmt.setForeground(m_dark ? QColor(0xf8, 0x51, 0x49) : QColor(0xb9, 0x1c, 0x1c));
    m_diffDelFmt.setBackground(m_dark ? QColor(248, 81, 73, 34) : QColor(185, 28, 28, 24));

    m_diffHunkFmt = QTextCharFormat();
    m_diffHunkFmt.setForeground(m_dark ? QColor(0x58, 0xa6, 0xff) : QColor(0x1d, 0x4e, 0xd8));
    m_diffHunkFmt.setBackground(m_dark ? QColor(88, 166, 255, 28) : QColor(29, 78, 216, 20));
    m_diffHunkFmt.setFontWeight(QFont::Bold);

    m_mdHeadingFmt = QTextCharFormat();
    m_mdHeadingFmt.setForeground(m_dark ? QColor(0x61, 0xaf, 0xef) : QColor(0x1d, 0x4e, 0xd8));
    m_mdHeadingFmt.setFontWeight(QFont::Bold);

    m_mdCodeFmt = QTextCharFormat();
    m_mdCodeFmt.setForeground(m_dark ? QColor(0x98, 0xc3, 0x79) : QColor(0x0f, 0x76, 0x6e));
    m_mdCodeFmt.setBackground(m_dark ? QColor(255, 255, 255, 18) : QColor(0, 0, 0, 14));

    m_mdBoldFmt = QTextCharFormat();
    m_mdBoldFmt.setFontWeight(QFont::Bold);

    m_mdItalicFmt = QTextCharFormat();
    m_mdItalicFmt.setFontItalic(true);
}

void CodeHighlighter::rebuildKeywords()
{
    m_keywords.clear();
    m_types.clear();
    m_constants.clear();

    if (m_lang == QLatin1String("cpp")) {
        m_keywords = wordSet({
            "alignas", "alignof", "and", "asm", "auto", "break", "case", "catch", "class",
            "co_await", "co_return", "co_yield", "concept", "const", "consteval", "constexpr",
            "constinit", "continue", "decltype", "default", "delete", "do", "else", "enum",
            "explicit", "export", "extern", "final", "for", "friend", "goto", "if", "inline",
            "mutable", "namespace", "new", "noexcept", "not", "operator", "or", "override",
            "private", "protected", "public", "register", "requires", "return", "sizeof",
            "static", "static_assert", "static_cast", "dynamic_cast", "reinterpret_cast",
            "const_cast", "struct", "switch", "template", "this", "thread_local", "throw",
            "try", "typedef", "typeid", "typename", "union", "using", "virtual", "volatile",
            "while"
        });
        m_types = wordSet({
            "bool", "char", "char8_t", "char16_t", "char32_t", "double", "float", "int",
            "long", "short", "signed", "unsigned", "void", "wchar_t", "size_t", "ssize_t",
            "ptrdiff_t", "int8_t", "int16_t", "int32_t", "int64_t", "uint8_t", "uint16_t",
            "uint32_t", "uint64_t", "string", "vector", "map", "set", "unique_ptr",
            "shared_ptr", "optional", "variant", "span", "qreal", "qsizetype"
        });
        m_constants = wordSet({"true", "false", "nullptr", "NULL"});
    } else if (m_lang == QLatin1String("rust")) {
        m_keywords = wordSet({
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else",
            "enum", "extern", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "type", "unsafe", "use", "where", "while", "yield"
        });
        m_types = wordSet({
            "bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize",
            "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64",
            "String", "Vec", "Option", "Result", "Box", "Rc", "Arc", "HashMap", "HashSet", "Path", "PathBuf"
        });
        m_constants = wordSet({"true", "false", "Some", "None", "Ok", "Err"});
    } else if (m_lang == QLatin1String("python")) {
        m_keywords = wordSet({
            "and", "as", "assert", "async", "await", "break", "case", "class", "continue",
            "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
            "import", "in", "is", "lambda", "match", "nonlocal", "not", "or", "pass", "raise",
            "return", "try", "while", "with", "yield"
        });
        m_types = wordSet({
            "int", "float", "str", "bool", "bytes", "list", "dict", "set", "tuple", "frozenset",
            "object", "type", "range", "Exception", "ValueError", "TypeError", "KeyError", "self", "cls"
        });
        m_constants = wordSet({"True", "False", "None", "NotImplemented", "Ellipsis"});
    } else if (m_lang == QLatin1String("js") || m_lang == QLatin1String("ts")) {
        m_keywords = wordSet({
            "as", "async", "await", "break", "case", "catch", "class", "const", "continue",
            "debugger", "default", "delete", "do", "else", "enum", "export", "extends",
            "finally", "for", "from", "function", "get", "if", "implements", "import", "in",
            "instanceof", "interface", "let", "new", "of", "package", "private", "protected",
            "public", "readonly", "return", "set", "static", "super", "switch", "this",
            "throw", "try", "type", "typeof", "var", "void", "while", "with", "yield", "declare", "namespace", "keyof"
        });
        m_types = wordSet({
            "any", "boolean", "number", "string", "symbol", "bigint", "unknown", "never", "object",
            "Array", "Object", "Map", "Set", "Promise", "Date", "RegExp", "Error", "Record", "Partial"
        });
        m_constants = wordSet({"true", "false", "null", "undefined", "NaN", "Infinity"});
    } else if (m_lang == QLatin1String("qml")) {
        m_keywords = wordSet({
            "import", "pragma", "property", "readonly", "required", "default", "signal",
            "function", "component", "alias", "enum", "as", "on", "if", "else", "for",
            "while", "switch", "case", "break", "continue", "return", "var", "let", "const",
            "new", "this", "typeof", "try", "catch", "finally", "throw", "in", "of"
        });
        m_types = wordSet({
            "int", "real", "double", "bool", "string", "color", "url", "date", "point",
            "size", "rect", "font", "vector2d", "vector3d", "list", "variant",
            "Item", "Rectangle", "Text", "Image", "MouseArea", "Row", "Column", "RowLayout",
            "ColumnLayout", "GridLayout", "Flickable", "ListView", "Repeater", "Loader",
            "Timer", "Connections", "Component", "QtObject", "ApplicationWindow", "Window",
            "TextArea", "TextField", "Button", "Popup", "Dialog", "Shortcut", "Settings", "Behavior"
        });
        m_constants = wordSet({"true", "false", "null", "undefined", "parent", "anchors", "Qt"});
    } else if (m_lang == QLatin1String("go")) {
        m_keywords = wordSet({
            "break", "case", "chan", "const", "continue", "default", "defer", "else",
            "fallthrough", "for", "func", "go", "goto", "if", "import", "interface", "map",
            "package", "range", "return", "select", "struct", "switch", "type", "var"
        });
        m_types = wordSet({
            "any", "bool", "byte", "comparable", "complex64", "complex128", "error",
            "float32", "float64", "int", "int8", "int16", "int32", "int64", "rune",
            "string", "uint", "uint8", "uint16", "uint32", "uint64", "uintptr"
        });
        m_constants = wordSet({"true", "false", "nil", "iota"});
    } else if (m_lang == QLatin1String("shell")) {
        m_keywords = wordSet({
            "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done",
            "case", "esac", "in", "function", "select", "time", "local", "export", "readonly",
            "declare", "typeset", "unset", "shift", "return", "exit", "break", "continue",
            "exec", "eval", "source", "set", "trap", "alias"
        });
        m_types = wordSet({
            "echo", "printf", "read", "test", "cd", "pwd", "ls", "cp", "mv", "rm", "mkdir",
            "cat", "grep", "sed", "awk", "find", "xargs", "sort", "uniq", "head", "tail",
            "chmod", "chown", "ln", "tar", "curl", "wget", "command", "realpath", "dirname", "basename"
        });
        m_constants = wordSet({"true", "false"});
    } else if (m_lang == QLatin1String("sql")) {
        m_keywords = wordSet({
            "select", "from", "where", "insert", "into", "values", "update", "set", "delete",
            "create", "alter", "drop", "table", "index", "view", "trigger", "database", "schema",
            "join", "inner", "left", "right", "full", "outer", "cross", "on", "as", "distinct",
            "group", "by", "order", "asc", "desc", "having", "limit", "offset", "union", "all",
            "and", "or", "not", "in", "is", "like", "ilike", "between", "exists", "case", "when",
            "then", "else", "end", "primary", "key", "foreign", "references", "unique", "check",
            "default", "constraint", "begin", "commit", "rollback", "transaction", "with", "returning"
        });
        m_types = wordSet({
            "int", "integer", "bigint", "smallint", "serial", "bigserial", "numeric", "decimal",
            "real", "float", "double", "boolean", "bool", "char", "varchar", "text", "blob",
            "bytea", "date", "time", "timestamp", "timestamptz", "json", "jsonb", "uuid"
        });
        m_constants = wordSet({"true", "false", "null"});
    }
}

void CodeHighlighter::highlightBlock(const QString &text)
{
    setCurrentBlockState(StateNormal);
    if (m_lang == QLatin1String("plain") || text.isEmpty()) {
        if (previousBlockState() == StateBlockComment || previousBlockState() == StateTripleDouble
            || previousBlockState() == StateTripleSingle || previousBlockState() == StateBacktick
            || previousBlockState() == StateFence) {
            setCurrentBlockState(previousBlockState());
        }
        return;
    }
    if (m_lang == QLatin1String("json")) {
        highlightJson(text);
    } else if (m_lang == QLatin1String("html")) {
        highlightHtml(text);
    } else if (m_lang == QLatin1String("css")) {
        highlightCss(text);
    } else if (m_lang == QLatin1String("markdown")) {
        highlightMarkdown(text);
    } else if (m_lang == QLatin1String("yaml")) {
        highlightYaml(text);
    } else if (m_lang == QLatin1String("toml")) {
        highlightToml(text);
    } else if (m_lang == QLatin1String("diff")) {
        highlightDiff(text);
    } else {
        highlightCode(text);
    }
}

void CodeHighlighter::highlightCode(const QString &text)
{
    const int n = text.size();
    const bool isCpp = m_lang == QLatin1String("cpp");
    const bool isRust = m_lang == QLatin1String("rust");
    const bool isPy = m_lang == QLatin1String("python");
    const bool isShell = m_lang == QLatin1String("shell");
    const bool isSql = m_lang == QLatin1String("sql");
    const bool isQml = m_lang == QLatin1String("qml");
    const bool hasSlashSlash = !isPy && !isShell && !isSql;
    const bool hasBlockComment = !isPy && !isShell;
    const bool hasHashComment = isPy || isShell;
    const bool hasBacktick = m_lang == QLatin1String("js") || m_lang == QLatin1String("ts")
        || isQml || m_lang == QLatin1String("go") || isShell;

    int i = 0;
    const int prev = previousBlockState();
    if (prev == StateBlockComment && hasBlockComment) {
        const int end = text.indexOf(QStringLiteral("*/"));
        if (end < 0) {
            setFormat(0, n, m_commentFmt);
            setCurrentBlockState(StateBlockComment);
            return;
        }
        setFormat(0, end + 2, m_commentFmt);
        i = end + 2;
    } else if ((prev == StateTripleDouble || prev == StateTripleSingle) && isPy) {
        const QString delim = prev == StateTripleDouble ? QStringLiteral("\"\"\"") : QStringLiteral("'''");
        const int end = text.indexOf(delim);
        if (end < 0) {
            setFormat(0, n, m_stringFmt);
            setCurrentBlockState(prev);
            return;
        }
        setFormat(0, end + 3, m_stringFmt);
        i = end + 3;
    } else if (prev == StateBacktick && hasBacktick) {
        int end = -1;
        for (int k = 0; k < n; ++k) {
            if (text.at(k) == QLatin1Char('\\') && k + 1 < n) {
                ++k;
                continue;
            }
            if (text.at(k) == QLatin1Char('`')) {
                end = k;
                break;
            }
        }
        if (end < 0) {
            setFormat(0, n, m_stringFmt);
            setCurrentBlockState(StateBacktick);
            return;
        }
        setFormat(0, end + 1, m_stringFmt);
        i = end + 1;
    }

    if (i == 0 && isCpp) {
        int lead = 0;
        while (lead < n && text.at(lead).isSpace()) {
            ++lead;
        }
        if (lead < n && text.at(lead) == QLatin1Char('#')) {
            int j = lead + 1;
            while (j < n && text.at(j).isSpace()) {
                ++j;
            }
            const int dirStart = j;
            while (j < n && isIdentChar(text.at(j))) {
                ++j;
            }
            setFormat(lead, j - lead, m_preprocFmt);
            const QString dir = text.mid(dirStart, j - dirStart);
            if (dir == QLatin1String("include")) {
                while (j < n && text.at(j).isSpace()) {
                    ++j;
                }
                if (j < n && text.at(j) == QLatin1Char('<')) {
                    const int close = text.indexOf(QLatin1Char('>'), j + 1);
                    if (close > j) {
                        setFormat(j, close - j + 1, m_stringFmt);
                        i = close + 1;
                    }
                }
            }
            if (i == 0) {
                i = j;
            }
        }
    }

    if (i == 0 && isShell && text.startsWith(QStringLiteral("#!"))) {
        setFormat(0, n, m_preprocFmt);
        return;
    }

    while (i < n) {
        const QChar c = text.at(i);

        if (hasSlashSlash && c == QLatin1Char('/') && i + 1 < n && text.at(i + 1) == QLatin1Char('/')) {
            setFormat(i, n - i, m_commentFmt);
            return;
        }
        if (isSql && c == QLatin1Char('-') && i + 1 < n && text.at(i + 1) == QLatin1Char('-')) {
            setFormat(i, n - i, m_commentFmt);
            return;
        }
        if (hasHashComment && c == QLatin1Char('#')) {
            setFormat(i, n - i, m_commentFmt);
            return;
        }
        if (hasBlockComment && c == QLatin1Char('/') && i + 1 < n && text.at(i + 1) == QLatin1Char('*')) {
            const int end = text.indexOf(QStringLiteral("*/"), i + 2);
            if (end < 0) {
                setFormat(i, n - i, m_commentFmt);
                setCurrentBlockState(StateBlockComment);
                return;
            }
            setFormat(i, end + 2 - i, m_commentFmt);
            i = end + 2;
            continue;
        }

        if (isPy && (c == QLatin1Char('"') || c == QLatin1Char('\''))
            && i + 2 < n && text.at(i + 1) == c && text.at(i + 2) == c) {
            const QString delim(3, c);
            const int end = text.indexOf(delim, i + 3);
            if (end < 0) {
                setFormat(i, n - i, m_stringFmt);
                setCurrentBlockState(c == QLatin1Char('"') ? StateTripleDouble : StateTripleSingle);
                return;
            }
            setFormat(i, end + 3 - i, m_stringFmt);
            i = end + 3;
            continue;
        }

        if (hasBacktick && c == QLatin1Char('`')) {
            int k = i + 1;
            int end = -1;
            while (k < n) {
                if (text.at(k) == QLatin1Char('\\') && k + 1 < n) {
                    k += 2;
                    continue;
                }
                if (text.at(k) == QLatin1Char('`')) {
                    end = k;
                    break;
                }
                ++k;
            }
            if (end < 0) {
                setFormat(i, n - i, m_stringFmt);
                setCurrentBlockState(StateBacktick);
                return;
            }
            setFormat(i, end + 1 - i, m_stringFmt);
            i = end + 1;
            continue;
        }

        if (c == QLatin1Char('"')) {
            const int end = scanQuoted(text, i, QLatin1Char('"'));
            setFormat(i, end - i, m_stringFmt);
            i = end;
            continue;
        }

        if (c == QLatin1Char('\'')) {
            if (isRust) {
                if (i + 2 < n && text.at(i + 1) == QLatin1Char('\\')) {
                    const int end = scanQuoted(text, i, QLatin1Char('\''));
                    setFormat(i, end - i, m_stringFmt);
                    i = end;
                    continue;
                }
                if (i + 2 < n && text.at(i + 2) == QLatin1Char('\'')) {
                    setFormat(i, 3, m_stringFmt);
                    i += 3;
                    continue;
                }
                if (i + 1 < n && isIdentStart(text.at(i + 1))) {
                    int j = i + 2;
                    while (j < n && isIdentChar(text.at(j))) {
                        ++j;
                    }
                    setFormat(i, j - i, m_typeFmt);
                    i = j;
                    continue;
                }
            }
            const int end = scanQuoted(text, i, QLatin1Char('\''));
            setFormat(i, end - i, m_stringFmt);
            i = end;
            continue;
        }

        if (isPy && c == QLatin1Char('@') && i + 1 < n && isIdentStart(text.at(i + 1))) {
            int j = i + 2;
            while (j < n && (isIdentChar(text.at(j)) || text.at(j) == QLatin1Char('.'))) {
                ++j;
            }
            setFormat(i, j - i, m_preprocFmt);
            i = j;
            continue;
        }

        if (isRust && c == QLatin1Char('#') && ((i + 1 < n && text.at(i + 1) == QLatin1Char('['))
            || (i + 2 < n && text.at(i + 1) == QLatin1Char('!') && text.at(i + 2) == QLatin1Char('[')))) {
            const int close = text.indexOf(QLatin1Char(']'), i + 1);
            const int end = close > i ? close + 1 : n;
            setFormat(i, end - i, m_preprocFmt);
            i = end;
            continue;
        }

        if (isShell && c == QLatin1Char('$')) {
            int j = i + 1;
            if (j < n && text.at(j) == QLatin1Char('{')) {
                const int close = text.indexOf(QLatin1Char('}'), j + 1);
                j = close > j ? close + 1 : n;
            } else if (j < n && (text.at(j) == QLatin1Char('?') || text.at(j) == QLatin1Char('#')
                                 || text.at(j) == QLatin1Char('@') || text.at(j) == QLatin1Char('*')
                                 || text.at(j).isDigit())) {
                ++j;
            } else {
                while (j < n && isIdentChar(text.at(j))) {
                    ++j;
                }
            }
            if (j > i + 1) {
                setFormat(i, j - i, m_propertyFmt);
                i = j;
                continue;
            }
        }

        if (c.isDigit() || (c == QLatin1Char('.') && i + 1 < n && text.at(i + 1).isDigit())) {
            const int end = scanNumber(text, i);
            setFormat(i, end - i, m_numberFmt);
            i = end;
            continue;
        }

        if (isIdentStart(c)) {
            int j = i + 1;
            while (j < n && isIdentChar(text.at(j))) {
                ++j;
            }
            const QString word = text.mid(i, j - i);
            const QString lookup = isSql ? word.toLower() : word;

            int after = j;
            while (after < n && text.at(after).isSpace()) {
                ++after;
            }

            if (isRust && j < n && text.at(j) == QLatin1Char('!')) {
                setFormat(i, j - i + 1, m_preprocFmt);
                i = j + 1;
                continue;
            }

            if (m_keywords.contains(lookup)) {
                setFormat(i, j - i, m_keywordFmt);
            } else if (m_constants.contains(lookup)) {
                setFormat(i, j - i, m_constantFmt);
            } else if (m_types.contains(lookup)) {
                setFormat(i, j - i, m_typeFmt);
            } else if (isQml && after < n && text.at(after) == QLatin1Char(':')
                       && (after + 1 >= n || text.at(after + 1) != QLatin1Char(':'))) {
                setFormat(i, j - i, m_propertyFmt);
            } else if (after < n && text.at(after) == QLatin1Char('(')) {
                setFormat(i, j - i, m_functionFmt);
            } else if (!isShell && !isSql && isAllCaps(word)) {
                setFormat(i, j - i, m_constantFmt);
            } else if (!isShell && !isSql && word.at(0).isUpper() && word.size() > 1) {
                setFormat(i, j - i, m_typeFmt);
            }
            i = j;
            continue;
        }

        ++i;
    }
}

void CodeHighlighter::highlightJson(const QString &text)
{
    const int n = text.size();
    int i = 0;
    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('/') && i + 1 < n && text.at(i + 1) == QLatin1Char('/')) {
            setFormat(i, n - i, m_commentFmt);
            return;
        }
        if (c == QLatin1Char('"')) {
            const int end = scanQuoted(text, i, QLatin1Char('"'));
            int after = end;
            while (after < n && text.at(after).isSpace()) {
                ++after;
            }
            const bool isKey = after < n && text.at(after) == QLatin1Char(':');
            setFormat(i, end - i, isKey ? m_propertyFmt : m_stringFmt);
            i = end;
            continue;
        }
        if (c.isDigit() || (c == QLatin1Char('-') && i + 1 < n && text.at(i + 1).isDigit())) {
            const int end = scanNumber(text, c == QLatin1Char('-') ? i + 1 : i);
            setFormat(i, end - i, m_numberFmt);
            i = end;
            continue;
        }
        if (isIdentStart(c)) {
            int j = i + 1;
            while (j < n && isIdentChar(text.at(j))) {
                ++j;
            }
            const QString word = text.mid(i, j - i);
            if (word == QLatin1String("true") || word == QLatin1String("false") || word == QLatin1String("null")) {
                setFormat(i, j - i, m_constantFmt);
            }
            i = j;
            continue;
        }
        ++i;
    }
}

void CodeHighlighter::highlightHtml(const QString &text)
{
    const int n = text.size();
    int i = 0;
    if (previousBlockState() == StateBlockComment) {
        const int end = text.indexOf(QStringLiteral("-->"));
        if (end < 0) {
            setFormat(0, n, m_commentFmt);
            setCurrentBlockState(StateBlockComment);
            return;
        }
        setFormat(0, end + 3, m_commentFmt);
        i = end + 3;
    }

    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('<')) {
            if (text.mid(i, 4) == QLatin1String("<!--")) {
                const int end = text.indexOf(QStringLiteral("-->"), i + 4);
                if (end < 0) {
                    setFormat(i, n - i, m_commentFmt);
                    setCurrentBlockState(StateBlockComment);
                    return;
                }
                setFormat(i, end + 3 - i, m_commentFmt);
                i = end + 3;
                continue;
            }
            if (i + 1 < n && (text.at(i + 1) == QLatin1Char('!') || text.at(i + 1) == QLatin1Char('?'))) {
                const int close = text.indexOf(QLatin1Char('>'), i + 2);
                const int end = close > i ? close + 1 : n;
                setFormat(i, end - i, m_preprocFmt);
                i = end;
                continue;
            }
            int j = i + 1;
            if (j < n && text.at(j) == QLatin1Char('/')) {
                ++j;
            }
            const int nameStart = j;
            while (j < n && (isIdentChar(text.at(j)) || text.at(j) == QLatin1Char('-') || text.at(j) == QLatin1Char(':'))) {
                ++j;
            }
            if (j > nameStart) {
                setFormat(i, j - i, m_tagFmt);
            }
            while (j < n && text.at(j) != QLatin1Char('>')) {
                const QChar ac = text.at(j);
                if (ac == QLatin1Char('"') || ac == QLatin1Char('\'')) {
                    const int end = scanQuoted(text, j, ac);
                    setFormat(j, end - j, m_stringFmt);
                    j = end;
                    continue;
                }
                if (isIdentStart(ac)) {
                    int k = j + 1;
                    while (k < n && (isIdentChar(text.at(k)) || text.at(k) == QLatin1Char('-') || text.at(k) == QLatin1Char(':'))) {
                        ++k;
                    }
                    setFormat(j, k - j, m_propertyFmt);
                    j = k;
                    continue;
                }
                if (ac == QLatin1Char('/') && j + 1 < n && text.at(j + 1) == QLatin1Char('>')) {
                    setFormat(j, 2, m_tagFmt);
                    j += 2;
                    break;
                }
                ++j;
            }
            if (j < n && text.at(j) == QLatin1Char('>')) {
                setFormat(j, 1, m_tagFmt);
                ++j;
            }
            i = j;
            continue;
        }
        if (c == QLatin1Char('&')) {
            const int semi = text.indexOf(QLatin1Char(';'), i + 1);
            if (semi > i + 1 && semi - i <= 10) {
                setFormat(i, semi - i + 1, m_constantFmt);
                i = semi + 1;
                continue;
            }
        }
        ++i;
    }
}

void CodeHighlighter::highlightCss(const QString &text)
{
    const int n = text.size();
    int i = 0;
    if (previousBlockState() == StateBlockComment) {
        const int end = text.indexOf(QStringLiteral("*/"));
        if (end < 0) {
            setFormat(0, n, m_commentFmt);
            setCurrentBlockState(StateBlockComment);
            return;
        }
        setFormat(0, end + 2, m_commentFmt);
        i = end + 2;
    }
    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('/') && i + 1 < n && text.at(i + 1) == QLatin1Char('*')) {
            const int end = text.indexOf(QStringLiteral("*/"), i + 2);
            if (end < 0) {
                setFormat(i, n - i, m_commentFmt);
                setCurrentBlockState(StateBlockComment);
                return;
            }
            setFormat(i, end + 2 - i, m_commentFmt);
            i = end + 2;
            continue;
        }
        if (c == QLatin1Char('"') || c == QLatin1Char('\'')) {
            const int end = scanQuoted(text, i, c);
            setFormat(i, end - i, m_stringFmt);
            i = end;
            continue;
        }
        if (c == QLatin1Char('@')) {
            int j = i + 1;
            while (j < n && (isIdentChar(text.at(j)) || text.at(j) == QLatin1Char('-'))) {
                ++j;
            }
            setFormat(i, j - i, m_preprocFmt);
            i = j;
            continue;
        }
        if (c == QLatin1Char('#') && i + 1 < n && isHexDigit(text.at(i + 1))) {
            int j = i + 1;
            while (j < n && isHexDigit(text.at(j))) {
                ++j;
            }
            setFormat(i, j - i, m_constantFmt);
            i = j;
            continue;
        }
        if (c.isDigit()) {
            int end = scanNumber(text, i);
            if (end < n && text.at(end) == QLatin1Char('%')) {
                ++end;
            }
            setFormat(i, end - i, m_numberFmt);
            i = end;
            continue;
        }
        if (c == QLatin1Char('.') || c == QLatin1Char('#')) {
            int j = i + 1;
            while (j < n && (isIdentChar(text.at(j)) || text.at(j) == QLatin1Char('-'))) {
                ++j;
            }
            if (j > i + 1) {
                setFormat(i, j - i, m_functionFmt);
                i = j;
                continue;
            }
        }
        if (isIdentStart(c) || c == QLatin1Char('-')) {
            int j = i + 1;
            while (j < n && (isIdentChar(text.at(j)) || text.at(j) == QLatin1Char('-'))) {
                ++j;
            }
            int after = j;
            while (after < n && text.at(after).isSpace()) {
                ++after;
            }
            if (after < n && text.at(after) == QLatin1Char(':')) {
                setFormat(i, j - i, m_propertyFmt);
            } else if (after < n && text.at(after) == QLatin1Char('(')) {
                setFormat(i, j - i, m_functionFmt);
            }
            i = j;
            continue;
        }
        ++i;
    }
}

void CodeHighlighter::highlightMarkdown(const QString &text)
{
    const int n = text.size();
    const QString trimmed = text.trimmed();
    if (previousBlockState() == StateFence) {
        setFormat(0, n, m_mdCodeFmt);
        if (trimmed.startsWith(QStringLiteral("```")) || trimmed.startsWith(QStringLiteral("~~~"))) {
            setCurrentBlockState(StateNormal);
        } else {
            setCurrentBlockState(StateFence);
        }
        return;
    }
    if (trimmed.startsWith(QStringLiteral("```")) || trimmed.startsWith(QStringLiteral("~~~"))) {
        setFormat(0, n, m_mdCodeFmt);
        setCurrentBlockState(StateFence);
        return;
    }

    int lead = 0;
    while (lead < n && text.at(lead).isSpace()) {
        ++lead;
    }
    if (lead < n && text.at(lead) == QLatin1Char('#')) {
        int h = lead;
        while (h < n && text.at(h) == QLatin1Char('#')) {
            ++h;
        }
        if (h - lead <= 6 && (h == n || text.at(h).isSpace())) {
            setFormat(0, n, m_mdHeadingFmt);
            return;
        }
    }
    if (lead < n && text.at(lead) == QLatin1Char('>')) {
        setFormat(0, n, m_commentFmt);
        return;
    }
    if (lead + 1 < n && (text.at(lead) == QLatin1Char('-') || text.at(lead) == QLatin1Char('*') || text.at(lead) == QLatin1Char('+'))
        && text.at(lead + 1) == QLatin1Char(' ')) {
        setFormat(lead, 1, m_keywordFmt);
    }

    int i = 0;
    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('`')) {
            const int end = text.indexOf(QLatin1Char('`'), i + 1);
            if (end > i) {
                setFormat(i, end - i + 1, m_mdCodeFmt);
                i = end + 1;
                continue;
            }
        }
        if ((c == QLatin1Char('*') || c == QLatin1Char('_')) && i + 1 < n && text.at(i + 1) == c) {
            const QString mark(2, c);
            const int end = text.indexOf(mark, i + 2);
            if (end > i + 2) {
                setFormat(i, end - i + 2, m_mdBoldFmt);
                i = end + 2;
                continue;
            }
        }
        if (c == QLatin1Char('*') && i + 1 < n && !text.at(i + 1).isSpace()) {
            const int end = text.indexOf(QLatin1Char('*'), i + 1);
            if (end > i + 1) {
                setFormat(i, end - i + 1, m_mdItalicFmt);
                i = end + 1;
                continue;
            }
        }
        if (c == QLatin1Char('[')) {
            const int closeBracket = text.indexOf(QLatin1Char(']'), i + 1);
            if (closeBracket > i && closeBracket + 1 < n && text.at(closeBracket + 1) == QLatin1Char('(')) {
                const int closeParen = text.indexOf(QLatin1Char(')'), closeBracket + 2);
                if (closeParen > closeBracket) {
                    setFormat(i, closeBracket - i + 1, m_functionFmt);
                    setFormat(closeBracket + 1, closeParen - closeBracket, m_stringFmt);
                    i = closeParen + 1;
                    continue;
                }
            }
        }
        ++i;
    }
}

void CodeHighlighter::highlightYaml(const QString &text)
{
    const int n = text.size();
    const QString trimmed = text.trimmed();
    if (trimmed == QLatin1String("---") || trimmed == QLatin1String("...")) {
        setFormat(0, n, m_preprocFmt);
        return;
    }
    int i = 0;
    while (i < n && text.at(i).isSpace()) {
        ++i;
    }
    if (i < n && text.at(i) == QLatin1Char('#')) {
        setFormat(i, n - i, m_commentFmt);
        return;
    }
    if (i + 1 < n && text.at(i) == QLatin1Char('-') && text.at(i + 1).isSpace()) {
        setFormat(i, 1, m_keywordFmt);
        i += 2;
        while (i < n && text.at(i).isSpace()) {
            ++i;
        }
    }
    const int colon = text.indexOf(QLatin1Char(':'), i);
    if (colon > i && (colon + 1 == n || text.at(colon + 1).isSpace())) {
        const QString key = text.mid(i, colon - i);
        if (!key.contains(QLatin1Char('#'))) {
            setFormat(i, colon - i, m_propertyFmt);
            i = colon + 1;
        }
    }
    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('#') && (i == 0 || text.at(i - 1).isSpace())) {
            setFormat(i, n - i, m_commentFmt);
            return;
        }
        if (c == QLatin1Char('"') || c == QLatin1Char('\'')) {
            const int end = scanQuoted(text, i, c);
            setFormat(i, end - i, m_stringFmt);
            i = end;
            continue;
        }
        if (c.isDigit() || (c == QLatin1Char('-') && i + 1 < n && text.at(i + 1).isDigit())) {
            const int end = scanNumber(text, c == QLatin1Char('-') ? i + 1 : i);
            setFormat(i, end - i, m_numberFmt);
            i = end;
            continue;
        }
        if (isIdentStart(c)) {
            int j = i + 1;
            while (j < n && isIdentChar(text.at(j))) {
                ++j;
            }
            const QString w = text.mid(i, j - i).toLower();
            if (w == QLatin1String("true") || w == QLatin1String("false") || w == QLatin1String("yes")
                || w == QLatin1String("no") || w == QLatin1String("null")) {
                setFormat(i, j - i, m_constantFmt);
            }
            i = j;
            continue;
        }
        ++i;
    }
}

void CodeHighlighter::highlightToml(const QString &text)
{
    const int n = text.size();
    int i = 0;
    while (i < n && text.at(i).isSpace()) {
        ++i;
    }
    if (i >= n) {
        return;
    }
    if (text.at(i) == QLatin1Char('#') || text.at(i) == QLatin1Char(';')) {
        setFormat(i, n - i, m_commentFmt);
        return;
    }
    if (text.at(i) == QLatin1Char('[')) {
        const int close = text.lastIndexOf(QLatin1Char(']'));
        if (close > i) {
            setFormat(i, close - i + 1, m_mdHeadingFmt);
            i = close + 1;
        }
    } else {
        const int eq = text.indexOf(QLatin1Char('='), i);
        if (eq > i) {
            setFormat(i, eq - i, m_propertyFmt);
            i = eq + 1;
        }
    }
    while (i < n) {
        const QChar c = text.at(i);
        if (c == QLatin1Char('#')) {
            setFormat(i, n - i, m_commentFmt);
            return;
        }
        if (c == QLatin1Char('"') || c == QLatin1Char('\'')) {
            const int end = scanQuoted(text, i, c);
            setFormat(i, end - i, m_stringFmt);
            i = end;
            continue;
        }
        if (c.isDigit() || (c == QLatin1Char('-') && i + 1 < n && text.at(i + 1).isDigit())) {
            const int end = scanNumber(text, c == QLatin1Char('-') ? i + 1 : i);
            setFormat(i, end - i, m_numberFmt);
            i = end;
            continue;
        }
        if (isIdentStart(c)) {
            int j = i + 1;
            while (j < n && isIdentChar(text.at(j))) {
                ++j;
            }
            const QString w = text.mid(i, j - i).toLower();
            if (w == QLatin1String("true") || w == QLatin1String("false")) {
                setFormat(i, j - i, m_constantFmt);
            }
            i = j;
            continue;
        }
        ++i;
    }
}

void CodeHighlighter::highlightDiff(const QString &text)
{
    const int n = text.size();
    if (text.startsWith(QStringLiteral("@@"))) {
        setFormat(0, n, m_diffHunkFmt);
    } else if (text.startsWith(QStringLiteral("+++")) || text.startsWith(QStringLiteral("---"))
               || text.startsWith(QStringLiteral("diff ")) || text.startsWith(QStringLiteral("index "))) {
        setFormat(0, n, m_preprocFmt);
    } else if (text.startsWith(QLatin1Char('+'))) {
        setFormat(0, n, m_diffAddFmt);
    } else if (text.startsWith(QLatin1Char('-'))) {
        setFormat(0, n, m_diffDelFmt);
    }
}
