#include "naming.h"

#include <QFileInfo>
#include <QRandomGenerator>
#include <QRegularExpression>

namespace Naming
{
QString imagePattern()
{
    return QStringLiteral("Screenshot {date} at {time}");
}

QString videoPattern()
{
    return QStringLiteral("Screen Recording {date} at {time}");
}

QStringList tokens()
{
    return {QStringLiteral("{date}"), QStringLiteral("{time}"), QStringLiteral("{app}"), QStringLiteral("{title}"), QStringLiteral("{counter}"), QStringLiteral("{type}"),
            QStringLiteral("{year}"), QStringLiteral("{month}"), QStringLiteral("{day}"), QStringLiteral("{hour}"), QStringLiteral("{minute}"), QStringLiteral("{second}"),
            QStringLiteral("{width}"), QStringLiteral("{height}"), QStringLiteral("{random}"), QStringLiteral("{unix}")};
}

QString segment(const QString &text)
{
    QString out;
    out.reserve(text.size());
    for (const QChar c : text) {
        if (c == QLatin1Char('/') || c == QLatin1Char('\\') || c.unicode() < 0x20 || c.unicode() == 0x7f) {
            out.append(QLatin1Char(' '));
        } else if (c == QLatin1Char(':') || c == QLatin1Char('*') || c == QLatin1Char('?') || c == QLatin1Char('"') || c == QLatin1Char('<') || c == QLatin1Char('>') || c == QLatin1Char('|')) {
            out.append(QLatin1Char(' '));
        } else {
            out.append(c);
        }
    }
    static const QRegularExpression spaces(QStringLiteral("\\s+"));
    out.replace(spaces, QStringLiteral(" "));
    static const QRegularExpression dangling(QStringLiteral("^[\\s\\-_.]+|[\\s\\-_]+$"));
    out.replace(dangling, QString());
    static const QRegularExpression joints(QStringLiteral("\\s*([\\-_])(\\s*[\\-_])+\\s*"));
    out.replace(joints, QStringLiteral(" \\1 "));
    out = out.trimmed();
    while (out.endsWith(QLatin1Char('.'))) {
        out.chop(1);
    }
    if (out.size() > 180) {
        out = out.left(180).trimmed();
    }
    return out;
}

QString expand(const QString &pattern, const NameContext &context)
{
    const QDateTime time = context.time.isValid() ? context.time : QDateTime::currentDateTime();
    static const QRegularExpression token(QStringLiteral("\\{([a-z]+)(?::(\\d{1,2}))?\\}"));
    QString random = context.random;
    if (random.isEmpty()) {
        random = QString::number(QRandomGenerator::global()->generate() & 0xffffff, 16).rightJustified(6, QLatin1Char('0'));
    }
    QStringList parts;
    const QStringList pieces = QString(pattern).replace(QLatin1Char('\\'), QLatin1Char('/')).split(QLatin1Char('/'));
    for (const QString &piece : pieces) {
        QString result;
        int last = 0;
        for (auto it = token.globalMatch(piece); it.hasNext();) {
            const QRegularExpressionMatch match = it.next();
            result += piece.mid(last, match.capturedStart() - last);
            last = match.capturedEnd();
            const QString name = match.captured(1);
            const int width = match.captured(2).toInt();
            QString value;
            if (name == QLatin1String("date")) {
                value = time.toString(QStringLiteral("yyyy-MM-dd"));
            } else if (name == QLatin1String("time")) {
                value = time.toString(QStringLiteral("HH.mm.ss"));
            } else if (name == QLatin1String("year")) {
                value = time.toString(QStringLiteral("yyyy"));
            } else if (name == QLatin1String("month")) {
                value = time.toString(QStringLiteral("MM"));
            } else if (name == QLatin1String("day")) {
                value = time.toString(QStringLiteral("dd"));
            } else if (name == QLatin1String("hour")) {
                value = time.toString(QStringLiteral("HH"));
            } else if (name == QLatin1String("minute")) {
                value = time.toString(QStringLiteral("mm"));
            } else if (name == QLatin1String("second")) {
                value = time.toString(QStringLiteral("ss"));
            } else if (name == QLatin1String("unix")) {
                value = QString::number(time.toSecsSinceEpoch());
            } else if (name == QLatin1String("app")) {
                value = context.app;
            } else if (name == QLatin1String("title")) {
                value = context.title.left(80);
            } else if (name == QLatin1String("type")) {
                value = context.kind;
            } else if (name == QLatin1String("counter")) {
                value = QString::number(context.counter).rightJustified(width, QLatin1Char('0'));
            } else if (name == QLatin1String("width")) {
                value = context.size.isValid() ? QString::number(context.size.width()) : QString();
            } else if (name == QLatin1String("height")) {
                value = context.size.isValid() ? QString::number(context.size.height()) : QString();
            } else if (name == QLatin1String("random")) {
                value = random;
            } else {
                value = match.captured(0);
            }
            result += value;
        }
        result += piece.mid(last);
        const QString clean = segment(result);
        if (!clean.isEmpty() && clean != QLatin1String("..") && clean != QLatin1String(".")) {
            parts.append(clean);
        }
    }
    if (parts.isEmpty()) {
        parts.append(segment(context.kind.isEmpty() ? QStringLiteral("Capture") : context.kind) + QLatin1Char(' ') + time.toString(QStringLiteral("yyyy-MM-dd HH.mm.ss")));
    }
    return parts.join(QLatin1Char('/'));
}

QString unique(const QString &directory, const QString &stem, const QString &extension)
{
    QString path = QStringLiteral("%1/%2.%3").arg(directory, stem, extension);
    for (int i = 2; QFileInfo::exists(path); ++i) {
        path = QStringLiteral("%1/%2 (%3).%4").arg(directory, stem).arg(i).arg(extension);
    }
    return path;
}
}
