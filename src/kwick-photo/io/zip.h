#pragma once

#include <QByteArray>
#include <QHash>
#include <QIODevice>
#include <QList>
#include <QString>

namespace kp::io {

class ZipWriter {
public:
    explicit ZipWriter(QIODevice *device);
    bool add(const QString &name, const QByteArray &data, bool compress);
    bool finish();
    bool ok() const { return m_ok; }

private:
    struct Entry {
        QByteArray name;
        quint32 crc = 0;
        quint32 compressedSize = 0;
        quint32 size = 0;
        quint16 method = 0;
        quint32 offset = 0;
    };
    QIODevice *m_device;
    QList<Entry> m_entries;
    bool m_ok = true;
};

class ZipReader {
public:
    bool open(const QByteArray &archive);
    bool openFile(const QString &path);
    QStringList names() const;
    bool contains(const QString &name) const;
    QByteArray read(const QString &name, bool *ok = nullptr) const;
    QString error() const { return m_error; }

private:
    struct Entry {
        quint16 method = 0;
        quint32 compressedSize = 0;
        quint32 size = 0;
        quint32 crc = 0;
        quint32 localOffset = 0;
    };
    QByteArray m_data;
    QHash<QString, Entry> m_entries;
    QStringList m_order;
    QString m_error;
};

QByteArray deflateRaw(const QByteArray &data);
bool inflateRaw(const QByteArray &data, qint64 expected, QByteArray *out);
bool inflateZlib(const char *data, qint64 size, qint64 expected, QByteArray *out);
quint32 crc32Of(const QByteArray &data);

}
