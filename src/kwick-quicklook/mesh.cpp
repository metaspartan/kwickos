#include "mesh.h"

#include <archive.h>
#include <archive_entry.h>

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMatrix4x4>
#include <QQuaternion>
#include <QUrl>
#include <QXmlStreamReader>

#include <algorithm>
#include <charconv>
#include <cmath>
#include <cstring>
#include <functional>
#include <limits>
#include <map>
#include <unordered_map>

namespace KwickMesh
{
namespace
{
constexpr float kMaxFloat = std::numeric_limits<float>::max();

inline void skipSpace(const char *&p, const char *end)
{
    while (p < end && (*p == ' ' || *p == '\t' || *p == '\r')) {
        ++p;
    }
}

inline void nextLine(const char *&p, const char *end)
{
    while (p < end && *p != '\n') {
        ++p;
    }
    if (p < end) {
        ++p;
    }
}

template<typename T>
inline bool readNumber(const char *&p, const char *end, T &value)
{
    skipSpace(p, end);
    if (p < end && *p == '+') {
        ++p;
    }
    const auto result = std::from_chars(p, end, value);
    if (result.ec != std::errc()) {
        return false;
    }
    p = result.ptr;
    return true;
}

inline bool startsWith(const char *p, const char *end, const char *word)
{
    const size_t n = std::strlen(word);
    return size_t(end - p) >= n && std::memcmp(p, word, n) == 0 && (size_t(end - p) == n || p[n] == ' ' || p[n] == '\t' || p[n] == '\r' || p[n] == '\n');
}

QString restOfLine(const char *p, const char *end)
{
    skipSpace(p, end);
    const char *s = p;
    while (p < end && *p != '\n' && *p != '\r') {
        ++p;
    }
    return QString::fromUtf8(s, p - s).trimmed();
}

QImage loadTexture(const QString &file)
{
    QImage image(file);
    if (image.isNull()) {
        return {};
    }
    if (image.width() > 2048 || image.height() > 2048) {
        image = image.scaled(2048, 2048, Qt::KeepAspectRatio, Qt::SmoothTransformation);
    }
    return image.convertToFormat(QImage::Format_RGBA8888);
}

struct PosKey {
    uint32_t x, y, z;
    bool operator==(const PosKey &o) const { return x == o.x && y == o.y && z == o.z; }
};

struct PosHash {
    size_t operator()(const PosKey &k) const
    {
        uint64_t h = uint64_t(k.x) * 0x9E3779B97F4A7C15ull;
        h ^= uint64_t(k.y) * 0xC2B2AE3D27D4EB4Full + (h >> 29);
        h ^= uint64_t(k.z) * 0x165667B19E3779F9ull + (h >> 31);
        return size_t(h ^ (h >> 32));
    }
};

void weld(Part &part)
{
    const size_t count = part.positions.size() / 3;
    part.indices.resize(count);
    if (!part.uvs.empty() || !part.colors.empty()) {
        for (size_t i = 0; i < count; ++i) {
            part.indices[i] = uint32_t(i);
        }
        return;
    }
    size_t cap = 16;
    while (cap < count * 2) {
        cap <<= 1;
    }
    std::vector<uint32_t> table(cap, 0);
    std::vector<float> out;
    out.reserve(count + count / 2);
    const float *p = part.positions.data();
    const PosHash hash;
    for (size_t i = 0; i < count; ++i) {
        PosKey k;
        std::memcpy(&k, p + i * 3, 12);
        size_t slot = hash(k) & (cap - 1);
        while (true) {
            const uint32_t at = table[slot];
            if (at == 0) {
                const uint32_t index = uint32_t(out.size() / 3);
                out.insert(out.end(), p + i * 3, p + i * 3 + 3);
                table[slot] = index + 1;
                part.indices[i] = index;
                break;
            }
            if (std::memcmp(out.data() + size_t(at - 1) * 3, &k, 12) == 0) {
                part.indices[i] = at - 1;
                break;
            }
            slot = (slot + 1) & (cap - 1);
        }
    }
    part.positions = std::move(out);
}

void creaseNormals(Part &part, float creaseCos)
{
    const size_t count = part.positions.size() / 3;
    const size_t tris = part.indices.size() / 3;
    const float *p = part.positions.data();
    std::vector<float> fn(tris * 3);
    std::vector<float> unit(tris * 3);
    for (size_t t = 0; t < tris; ++t) {
        const float *a = p + size_t(part.indices[t * 3]) * 3, *b = p + size_t(part.indices[t * 3 + 1]) * 3, *c = p + size_t(part.indices[t * 3 + 2]) * 3;
        const float ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2];
        const float vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
        const float nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
        const float len = std::sqrt(nx * nx + ny * ny + nz * nz);
        fn[t * 3] = nx;
        fn[t * 3 + 1] = ny;
        fn[t * 3 + 2] = nz;
        if (len > 0.0f) {
            unit[t * 3] = nx / len;
            unit[t * 3 + 1] = ny / len;
            unit[t * 3 + 2] = nz / len;
        }
    }
    std::vector<uint32_t> start(count + 1, 0);
    for (uint32_t v : part.indices) {
        ++start[size_t(v) + 1];
    }
    for (size_t i = 0; i < count; ++i) {
        start[i + 1] += start[i];
    }
    std::vector<uint32_t> faces(part.indices.size());
    std::vector<uint32_t> fill(start.begin(), start.end() - 1);
    for (size_t c = 0; c < part.indices.size(); ++c) {
        faces[fill[part.indices[c]]++] = uint32_t(c / 3);
    }
    struct Key {
        uint32_t v;
        int16_t x, y, z;
        bool operator==(const Key &o) const { return v == o.v && x == o.x && y == o.y && z == o.z; }
    };
    struct KeyHash {
        size_t operator()(const Key &k) const
        {
            uint64_t h = uint64_t(k.v) * 0x9E3779B97F4A7C15ull;
            h ^= (uint64_t(uint16_t(k.x)) | uint64_t(uint16_t(k.y)) << 16 | uint64_t(uint16_t(k.z)) << 32) * 0xC2B2AE3D27D4EB4Full;
            return size_t(h ^ (h >> 31));
        }
    };
    std::unordered_map<Key, uint32_t, KeyHash> map;
    map.reserve(count + count / 4);
    std::vector<float> pos, nor, uv, col;
    pos.reserve(count * 3);
    nor.reserve(count * 3);
    const bool hasUv = !part.uvs.empty();
    const bool hasColor = !part.colors.empty();
    std::vector<uint32_t> indices(part.indices.size());
    const float halfCos = std::cos(std::acos(std::clamp(creaseCos, -1.0f, 1.0f)) * 0.5f);
    std::vector<int32_t> smooth(count, -1);
    std::vector<uint8_t> state(count, 0);
    for (size_t c = 0; c < part.indices.size(); ++c) {
        const uint32_t v = part.indices[c];
        if (state[v] == 0) {
            float sx = 0, sy = 0, sz = 0;
            for (uint32_t k = start[v]; k < start[size_t(v) + 1]; ++k) {
                sx += fn[faces[k] * 3];
                sy += fn[faces[k] * 3 + 1];
                sz += fn[faces[k] * 3 + 2];
            }
            const float len = std::sqrt(sx * sx + sy * sy + sz * sz);
            bool ok = len > 0.0f;
            if (ok) {
                sx /= len;
                sy /= len;
                sz /= len;
                for (uint32_t k = start[v]; k < start[size_t(v) + 1] && ok; ++k) {
                    const uint32_t f = faces[k];
                    ok = unit[f * 3] * sx + unit[f * 3 + 1] * sy + unit[f * 3 + 2] * sz >= halfCos;
                }
            }
            state[v] = ok ? 1 : 2;
            if (ok) {
                smooth[v] = int32_t(pos.size() / 3);
                pos.insert(pos.end(), p + size_t(v) * 3, p + size_t(v) * 3 + 3);
                nor.insert(nor.end(), {sx, sy, sz});
                if (hasUv) {
                    uv.insert(uv.end(), part.uvs.begin() + size_t(v) * 2, part.uvs.begin() + size_t(v) * 2 + 2);
                }
                if (hasColor) {
                    col.insert(col.end(), part.colors.begin() + size_t(v) * 4, part.colors.begin() + size_t(v) * 4 + 4);
                }
            }
        }
        if (state[v] == 1) {
            indices[c] = uint32_t(smooth[v]);
            continue;
        }
        const size_t t = c / 3;
        float nx = 0, ny = 0, nz = 0;
        for (uint32_t k = start[v]; k < start[size_t(v) + 1]; ++k) {
            const uint32_t f = faces[k];
            if (unit[f * 3] * unit[t * 3] + unit[f * 3 + 1] * unit[t * 3 + 1] + unit[f * 3 + 2] * unit[t * 3 + 2] >= creaseCos) {
                nx += fn[f * 3];
                ny += fn[f * 3 + 1];
                nz += fn[f * 3 + 2];
            }
        }
        float len = std::sqrt(nx * nx + ny * ny + nz * nz);
        if (len <= 0.0f) {
            nx = unit[t * 3];
            ny = unit[t * 3 + 1];
            nz = unit[t * 3 + 2];
            len = std::sqrt(nx * nx + ny * ny + nz * nz);
            if (len <= 0.0f) {
                nx = 0;
                ny = 1;
                nz = 0;
                len = 1;
            }
        }
        nx /= len;
        ny /= len;
        nz /= len;
        const Key key{v, int16_t(std::lround(nx * 4000)), int16_t(std::lround(ny * 4000)), int16_t(std::lround(nz * 4000))};
        const auto [it, fresh] = map.try_emplace(key, uint32_t(pos.size() / 3));
        if (fresh) {
            pos.insert(pos.end(), p + size_t(v) * 3, p + size_t(v) * 3 + 3);
            nor.insert(nor.end(), {nx, ny, nz});
            if (hasUv) {
                uv.insert(uv.end(), part.uvs.begin() + size_t(v) * 2, part.uvs.begin() + size_t(v) * 2 + 2);
            }
            if (hasColor) {
                col.insert(col.end(), part.colors.begin() + size_t(v) * 4, part.colors.begin() + size_t(v) * 4 + 4);
            }
        }
        indices[c] = it->second;
    }
    part.positions = std::move(pos);
    part.normals = std::move(nor);
    part.uvs = std::move(uv);
    part.colors = std::move(col);
    part.indices = std::move(indices);
}

void orient(Part &part)
{
    const float *p = part.positions.data();
    const float *n = part.normals.data();
    const size_t tris = part.indices.size() / 3;
    for (size_t t = 0; t < tris; ++t) {
        uint32_t *i = part.indices.data() + t * 3;
        const float *a = p + size_t(i[0]) * 3, *b = p + size_t(i[1]) * 3, *c = p + size_t(i[2]) * 3;
        const float ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2];
        const float vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
        const float fx = uy * vz - uz * vy, fy = uz * vx - ux * vz, fz = ux * vy - uy * vx;
        float sx = 0, sy = 0, sz = 0;
        for (int k = 0; k < 3; ++k) {
            sx += n[size_t(i[k]) * 3];
            sy += n[size_t(i[k]) * 3 + 1];
            sz += n[size_t(i[k]) * 3 + 2];
        }
        if (fx * sx + fy * sy + fz * sz < 0.0f) {
            std::swap(i[1], i[2]);
        }
    }
}

void finalize(Mesh &mesh)
{
    std::vector<Part> kept;
    for (Part &part : mesh.parts) {
        if (part.positions.size() < 9) {
            continue;
        }
        const size_t count = part.positions.size() / 3;
        if (!part.indices.empty()) {
            part.indices.erase(std::remove_if(part.indices.begin(), part.indices.end(), [count](uint32_t i) { return i >= count; }), part.indices.end());
            part.indices.resize(part.indices.size() / 3 * 3);
            if (part.indices.empty()) {
                continue;
            }
        } else {
            part.positions.resize(count / 3 * 9);
        }
        const size_t kept3 = part.positions.size() / 3;
        if (!part.uvs.empty() && part.uvs.size() != kept3 * 2) {
            part.uvs.resize(kept3 * 2, 0.0f);
        }
        if (!part.colors.empty() && part.colors.size() != kept3 * 4) {
            part.colors.resize(kept3 * 4, 1.0f);
        }
        const bool given = part.normals.size() == part.positions.size();
        if (part.indices.empty()) {
            if (given) {
                part.indices.resize(kept3);
                for (size_t i = 0; i < kept3; ++i) {
                    part.indices[i] = uint32_t(i);
                }
            } else {
                weld(part);
            }
        }
        if (given) {
            orient(part);
        } else {
            creaseNormals(part, 0.8f);
        }
        kept.push_back(std::move(part));
    }
    mesh.parts = std::move(kept);
    QVector3D lo(kMaxFloat, kMaxFloat, kMaxFloat);
    QVector3D hi(-kMaxFloat, -kMaxFloat, -kMaxFloat);
    mesh.triangles = 0;
    mesh.vertices = 0;
    for (Part &part : mesh.parts) {
        float *p = part.positions.data();
        float *n = part.normals.data();
        const size_t count = part.positions.size() / 3;
        for (size_t i = 0; i < count; ++i) {
            float *v = p + i * 3;
            if (mesh.zUp) {
                const float y = v[1];
                v[1] = v[2];
                v[2] = -y;
                float *m = n + i * 3;
                const float ny = m[1];
                m[1] = m[2];
                m[2] = -ny;
            }
            if (!std::isfinite(v[0]) || !std::isfinite(v[1]) || !std::isfinite(v[2])) {
                v[0] = v[1] = v[2] = 0.0f;
            }
            lo.setX(std::min(lo.x(), v[0]));
            lo.setY(std::min(lo.y(), v[1]));
            lo.setZ(std::min(lo.z(), v[2]));
            hi.setX(std::max(hi.x(), v[0]));
            hi.setY(std::max(hi.y(), v[1]));
            hi.setZ(std::max(hi.z(), v[2]));
        }
        part.vertexCount = qint64(count);
        mesh.vertices += qint64(count);
        mesh.triangles += part.triangleCount();
    }
    if (mesh.parts.empty()) {
        if (mesh.error.isEmpty()) {
            mesh.error = QStringLiteral("The file contains no triangles");
        }
        return;
    }
    mesh.min = lo;
    mesh.max = hi;
}

bool loadStl(const QByteArray &data, Mesh &mesh)
{
    const qint64 size = data.size();
    const char *bytes = data.constData();
    mesh.format = QStringLiteral("STL");
    mesh.zUp = true;
    bool binary = false;
    uint32_t n = 0;
    if (size >= 84) {
        std::memcpy(&n, bytes + 80, 4);
        const qint64 expected = 84 + qint64(n) * 50;
        const bool ascii = size >= 5 && std::memcmp(bytes, "solid", 5) == 0;
        binary = expected == size || (!ascii && expected <= size && n > 0);
        if (ascii && expected != size) {
            binary = false;
        }
    }
    Part part;
    if (binary) {
        mesh.format = QStringLiteral("STL (binary)");
        part.positions.resize(size_t(n) * 9);
        const char *p = bytes + 84;
        float *out = part.positions.data();
        for (uint32_t i = 0; i < n; ++i) {
            std::memcpy(out + size_t(i) * 9, p + 12, 36);
            p += 50;
        }
        mesh.parts.push_back(std::move(part));
        return true;
    }
    mesh.format = QStringLiteral("STL (ASCII)");
    const char *p = bytes;
    const char *end = bytes + size;
    part.positions.reserve(size_t(size / 40));
    while (p < end) {
        skipSpace(p, end);
        if (startsWith(p, end, "vertex")) {
            p += 6;
            float x = 0, y = 0, z = 0;
            if (readNumber(p, end, x) && readNumber(p, end, y) && readNumber(p, end, z)) {
                part.positions.insert(part.positions.end(), {x, y, z});
            }
        }
        nextLine(p, end);
    }
    mesh.parts.push_back(std::move(part));
    return true;
}

struct Material {
    QColor color = QColor(206, 208, 214);
    float opacity = 1.0f;
    float roughness = 0.55f;
    float metalness = 0.0f;
    QString texture;
};

QHash<QString, Material> loadMtl(const QString &file)
{
    QHash<QString, Material> out;
    QFile f(file);
    if (!f.open(QIODevice::ReadOnly)) {
        return out;
    }
    const QByteArray data = f.readAll();
    const char *p = data.constData();
    const char *end = p + data.size();
    const QDir dir = QFileInfo(file).dir();
    QString current;
    while (p < end) {
        skipSpace(p, end);
        if (startsWith(p, end, "newmtl")) {
            current = restOfLine(p + 6, end);
            out.insert(current, Material());
        } else if (!current.isEmpty()) {
            Material &m = out[current];
            if (startsWith(p, end, "Kd")) {
                const char *q = p + 2;
                float r = 0.8f, g = 0.8f, b = 0.8f;
                if (readNumber(q, end, r) && readNumber(q, end, g) && readNumber(q, end, b)) {
                    m.color = QColor::fromRgbF(std::clamp(r, 0.0f, 1.0f), std::clamp(g, 0.0f, 1.0f), std::clamp(b, 0.0f, 1.0f));
                }
            } else if (startsWith(p, end, "d")) {
                const char *q = p + 1;
                float d = 1.0f;
                if (readNumber(q, end, d)) {
                    m.opacity = std::clamp(d, 0.0f, 1.0f);
                }
            } else if (startsWith(p, end, "Tr")) {
                const char *q = p + 2;
                float t = 0.0f;
                if (readNumber(q, end, t)) {
                    m.opacity = std::clamp(1.0f - t, 0.0f, 1.0f);
                }
            } else if (startsWith(p, end, "Ns")) {
                const char *q = p + 2;
                float ns = 0.0f;
                if (readNumber(q, end, ns)) {
                    m.roughness = std::clamp(1.0f - std::sqrt(std::clamp(ns, 0.0f, 1000.0f) / 1000.0f), 0.08f, 1.0f);
                }
            } else if (startsWith(p, end, "Pr")) {
                const char *q = p + 2;
                float v = 0.0f;
                if (readNumber(q, end, v)) {
                    m.roughness = std::clamp(v, 0.0f, 1.0f);
                }
            } else if (startsWith(p, end, "Pm")) {
                const char *q = p + 2;
                float v = 0.0f;
                if (readNumber(q, end, v)) {
                    m.metalness = std::clamp(v, 0.0f, 1.0f);
                }
            } else if (startsWith(p, end, "map_Kd")) {
                const QStringList words = restOfLine(p + 6, end).split(QLatin1Char(' '), Qt::SkipEmptyParts);
                if (!words.isEmpty()) {
                    QString name = words.last();
                    name.replace(QLatin1Char('\\'), QLatin1Char('/'));
                    m.texture = dir.absoluteFilePath(name);
                }
            }
        }
        nextLine(p, end);
    }
    return out;
}

struct CornerKey {
    int32_t v, t, n;
    bool operator==(const CornerKey &o) const { return v == o.v && t == o.t && n == o.n; }
};

struct CornerHash {
    size_t operator()(const CornerKey &k) const
    {
        uint64_t h = uint64_t(uint32_t(k.v)) * 0x9E3779B97F4A7C15ull;
        h ^= uint64_t(uint32_t(k.t)) * 0xC2B2AE3D27D4EB4Full + (h << 6) + (h >> 2);
        h ^= uint64_t(uint32_t(k.n)) * 0x165667B19E3779F9ull + (h << 6) + (h >> 2);
        return size_t(h);
    }
};

struct ObjGroup {
    Part part;
    std::unordered_map<CornerKey, uint32_t, CornerHash> map;
    std::vector<int32_t> direct;
    bool allNormals = true;
};

bool loadObj(const QString &path, const QByteArray &data, Mesh &mesh)
{
    mesh.format = QStringLiteral("OBJ");
    std::vector<float> v, vt, vn, vc;
    const char *p = data.constData();
    const char *end = p + data.size();
    v.reserve(size_t(data.size() / 30));
    QHash<QString, Material> materials;
    std::vector<ObjGroup> groups;
    QHash<QString, int> groupIndex;
    int current = -1;
    auto use = [&](const QString &name) {
        auto it = groupIndex.find(name);
        if (it != groupIndex.end()) {
            current = it.value();
            return;
        }
        groups.emplace_back();
        ObjGroup &g = groups.back();
        g.part.name = name;
        const auto m = materials.constFind(name);
        if (m != materials.constEnd()) {
            g.part.color = m->color;
            g.part.opacity = m->opacity;
            g.part.roughness = m->roughness;
            g.part.metalness = m->metalness;
            if (!m->texture.isEmpty()) {
                g.part.texture = loadTexture(m->texture);
            }
        }
        current = int(groups.size()) - 1;
        groupIndex.insert(name, current);
    };
    std::vector<CornerKey> corners;
    std::vector<uint32_t> faceIndices;
    while (p < end) {
        skipSpace(p, end);
        if (p + 1 < end && p[0] == 'v' && (p[1] == ' ' || p[1] == '\t')) {
            const char *q = p + 1;
            float x = 0, y = 0, z = 0;
            readNumber(q, end, x);
            readNumber(q, end, y);
            readNumber(q, end, z);
            v.insert(v.end(), {x, y, z});
            float r, g, b;
            const char *save = q;
            skipSpace(q, end);
            if (q < end && *q != '\n' && *q != '\r' && readNumber(q, end, r) && readNumber(q, end, g) && readNumber(q, end, b)) {
                if (vc.size() < (v.size() / 3 - 1) * 3) {
                    vc.resize((v.size() / 3 - 1) * 3, 1.0f);
                }
                vc.insert(vc.end(), {r, g, b});
            } else {
                q = save;
                if (!vc.empty()) {
                    vc.insert(vc.end(), {1.0f, 1.0f, 1.0f});
                }
            }
        } else if (p + 2 < end && p[0] == 'v' && p[1] == 't' && (p[2] == ' ' || p[2] == '\t')) {
            const char *q = p + 2;
            float s = 0, t = 0;
            readNumber(q, end, s);
            readNumber(q, end, t);
            vt.insert(vt.end(), {s, t});
        } else if (p + 2 < end && p[0] == 'v' && p[1] == 'n' && (p[2] == ' ' || p[2] == '\t')) {
            const char *q = p + 2;
            float x = 0, y = 0, z = 0;
            readNumber(q, end, x);
            readNumber(q, end, y);
            readNumber(q, end, z);
            vn.insert(vn.end(), {x, y, z});
        } else if (p + 1 < end && p[0] == 'f' && (p[1] == ' ' || p[1] == '\t')) {
            if (current < 0) {
                use(QString());
            }
            const char *q = p + 1;
            corners.clear();
            const int vcount = int(v.size() / 3), tcount = int(vt.size() / 2), ncount = int(vn.size() / 3);
            while (true) {
                skipSpace(q, end);
                if (q >= end || *q == '\n' || *q == '#') {
                    break;
                }
                CornerKey k{-1, -1, -1};
                int32_t value = 0;
                if (!readNumber(q, end, value)) {
                    while (q < end && *q != ' ' && *q != '\n') {
                        ++q;
                    }
                    continue;
                }
                k.v = value < 0 ? vcount + value : value - 1;
                if (q < end && *q == '/') {
                    ++q;
                    if (q < end && *q != '/' && readNumber(q, end, value)) {
                        k.t = value < 0 ? tcount + value : value - 1;
                    }
                    if (q < end && *q == '/') {
                        ++q;
                        if (readNumber(q, end, value)) {
                            k.n = value < 0 ? ncount + value : value - 1;
                        }
                    }
                }
                if (k.v < 0 || k.v >= vcount) {
                    continue;
                }
                if (k.t >= tcount) {
                    k.t = -1;
                }
                if (k.n >= ncount) {
                    k.n = -1;
                }
                corners.push_back(k);
            }
            if (corners.size() < 3) {
                nextLine(p, end);
                continue;
            }
            ObjGroup &g = groups[size_t(current)];
            Part &part = g.part;
            faceIndices.clear();
            for (const CornerKey &k : corners) {
                uint32_t index;
                if (k.t < 0 && k.n < 0) {
                    if (g.direct.size() < size_t(vcount)) {
                        g.direct.resize(size_t(vcount), -1);
                    }
                    int32_t &slot = g.direct[size_t(k.v)];
                    if (slot >= 0) {
                        faceIndices.push_back(uint32_t(slot));
                        continue;
                    }
                    index = uint32_t(part.positions.size() / 3);
                    slot = int32_t(index);
                } else {
                    auto it = g.map.find(k);
                    if (it != g.map.end()) {
                        faceIndices.push_back(it->second);
                        continue;
                    }
                    index = uint32_t(part.positions.size() / 3);
                    g.map.emplace(k, index);
                }
                part.positions.insert(part.positions.end(), v.begin() + k.v * 3, v.begin() + k.v * 3 + 3);
                if (k.n >= 0) {
                    part.normals.insert(part.normals.end(), vn.begin() + k.n * 3, vn.begin() + k.n * 3 + 3);
                } else {
                    g.allNormals = false;
                    part.normals.insert(part.normals.end(), {0.0f, 0.0f, 0.0f});
                }
                if (!vt.empty()) {
                    if (k.t >= 0) {
                        part.uvs.insert(part.uvs.end(), vt.begin() + k.t * 2, vt.begin() + k.t * 2 + 2);
                    } else {
                        part.uvs.insert(part.uvs.end(), {0.0f, 0.0f});
                    }
                }
                if (!vc.empty()) {
                    const size_t c = size_t(k.v) * 3;
                    if (c + 2 < vc.size()) {
                        part.colors.insert(part.colors.end(), {vc[c], vc[c + 1], vc[c + 2], 1.0f});
                    } else {
                        part.colors.insert(part.colors.end(), {1.0f, 1.0f, 1.0f, 1.0f});
                    }
                }
                faceIndices.push_back(index);
            }
            for (size_t i = 1; i + 1 < faceIndices.size(); ++i) {
                part.indices.insert(part.indices.end(), {faceIndices[0], faceIndices[i], faceIndices[i + 1]});
            }
        } else if (startsWith(p, end, "usemtl")) {
            use(restOfLine(p + 6, end));
        } else if (startsWith(p, end, "mtllib")) {
            QString name = restOfLine(p + 6, end);
            name.replace(QLatin1Char('\\'), QLatin1Char('/'));
            const QHash<QString, Material> more = loadMtl(QFileInfo(path).dir().absoluteFilePath(name));
            for (auto it = more.begin(); it != more.end(); ++it) {
                materials.insert(it.key(), it.value());
            }
        }
        nextLine(p, end);
    }
    for (ObjGroup &g : groups) {
        if (!g.allNormals) {
            g.part.normals.clear();
        }
        if (g.part.texture.isNull()) {
            g.part.uvs.clear();
        }
        g.map.clear();
        g.direct.clear();
        mesh.parts.push_back(std::move(g.part));
    }
    return true;
}

enum class PlyType { Int8, UInt8, Int16, UInt16, Int32, UInt32, Float32, Float64, Invalid };

PlyType plyType(const QByteArray &name)
{
    if (name == "char" || name == "int8") {
        return PlyType::Int8;
    }
    if (name == "uchar" || name == "uint8") {
        return PlyType::UInt8;
    }
    if (name == "short" || name == "int16") {
        return PlyType::Int16;
    }
    if (name == "ushort" || name == "uint16") {
        return PlyType::UInt16;
    }
    if (name == "int" || name == "int32") {
        return PlyType::Int32;
    }
    if (name == "uint" || name == "uint32") {
        return PlyType::UInt32;
    }
    if (name == "float" || name == "float32") {
        return PlyType::Float32;
    }
    if (name == "double" || name == "float64") {
        return PlyType::Float64;
    }
    return PlyType::Invalid;
}

int plySize(PlyType t)
{
    switch (t) {
    case PlyType::Int8:
    case PlyType::UInt8:
        return 1;
    case PlyType::Int16:
    case PlyType::UInt16:
        return 2;
    case PlyType::Int32:
    case PlyType::UInt32:
    case PlyType::Float32:
        return 4;
    case PlyType::Float64:
        return 8;
    default:
        return 0;
    }
}

struct PlyProperty {
    QByteArray name;
    PlyType type = PlyType::Invalid;
    bool list = false;
    PlyType countType = PlyType::Invalid;
};

struct PlyElement {
    QByteArray name;
    qint64 count = 0;
    std::vector<PlyProperty> props;
};

class PlyReader
{
public:
    PlyReader(const char *p, const char *end, int mode)
        : m_p(p)
        , m_end(end)
        , m_mode(mode)
    {
    }

    bool ok() const { return m_ok; }

    double read(PlyType t)
    {
        if (m_mode == 0) {
            double v = 0;
            while (m_p < m_end && (*m_p == ' ' || *m_p == '\t' || *m_p == '\r' || *m_p == '\n')) {
                ++m_p;
            }
            if (!readNumber(m_p, m_end, v)) {
                m_ok = false;
            }
            return v;
        }
        const int n = plySize(t);
        if (m_end - m_p < n) {
            m_ok = false;
            return 0;
        }
        unsigned char b[8];
        std::memcpy(b, m_p, size_t(n));
        m_p += n;
        if (m_mode == 2) {
            std::reverse(b, b + n);
        }
        switch (t) {
        case PlyType::Int8:
            return double(int8_t(b[0]));
        case PlyType::UInt8:
            return double(b[0]);
        case PlyType::Int16: {
            int16_t v;
            std::memcpy(&v, b, 2);
            return v;
        }
        case PlyType::UInt16: {
            uint16_t v;
            std::memcpy(&v, b, 2);
            return v;
        }
        case PlyType::Int32: {
            int32_t v;
            std::memcpy(&v, b, 4);
            return v;
        }
        case PlyType::UInt32: {
            uint32_t v;
            std::memcpy(&v, b, 4);
            return v;
        }
        case PlyType::Float32: {
            float v;
            std::memcpy(&v, b, 4);
            return v;
        }
        case PlyType::Float64: {
            double v;
            std::memcpy(&v, b, 8);
            return v;
        }
        default:
            m_ok = false;
            return 0;
        }
    }

private:
    const char *m_p;
    const char *m_end;
    int m_mode;
    bool m_ok = true;
};

bool loadPly(const QString &path, const QByteArray &data, Mesh &mesh)
{
    mesh.format = QStringLiteral("PLY");
    const int headerEnd = data.indexOf("end_header");
    if (!data.startsWith("ply") || headerEnd < 0) {
        mesh.error = QStringLiteral("Not a PLY file");
        return false;
    }
    const QList<QByteArray> lines = data.left(headerEnd).split('\n');
    int mode = 0;
    std::vector<PlyElement> elements;
    QString textureFile;
    for (const QByteArray &raw : lines) {
        const QList<QByteArray> w = raw.simplified().split(' ');
        if (w.isEmpty()) {
            continue;
        }
        if (w[0] == "format" && w.size() > 1) {
            mode = w[1] == "ascii" ? 0 : w[1] == "binary_big_endian" ? 2 : 1;
        } else if (w[0] == "element" && w.size() > 2) {
            elements.push_back({w[1], w[2].toLongLong(), {}});
        } else if (w[0] == "property" && !elements.empty() && w.size() > 2) {
            PlyProperty prop;
            if (w[1] == "list" && w.size() > 4) {
                prop.list = true;
                prop.countType = plyType(w[2]);
                prop.type = plyType(w[3]);
                prop.name = w[4];
            } else {
                prop.type = plyType(w[1]);
                prop.name = w[2];
            }
            elements.back().props.push_back(prop);
        } else if (w[0] == "comment" && w.size() > 2 && (w[1] == "TextureFile" || w[1] == "texturefile")) {
            textureFile = QString::fromUtf8(raw.simplified().mid(raw.simplified().indexOf(w[1]) + w[1].size() + 1));
        }
    }
    mesh.format = mode == 0 ? QStringLiteral("PLY (ASCII)") : QStringLiteral("PLY (binary)");
    int body = headerEnd + 10;
    while (body < data.size() && data[body] != '\n') {
        ++body;
    }
    ++body;
    PlyReader reader(data.constData() + body, data.constData() + data.size(), mode);
    Part part;
    bool hasNormals = false, hasColor = false, hasUv = false;
    for (const PlyElement &e : elements) {
        if (e.name == "vertex") {
            std::vector<int> role(e.props.size(), -1);
            for (size_t i = 0; i < e.props.size(); ++i) {
                const QByteArray &n = e.props[i].name;
                if (n == "x") {
                    role[i] = 0;
                } else if (n == "y") {
                    role[i] = 1;
                } else if (n == "z") {
                    role[i] = 2;
                } else if (n == "nx") {
                    role[i] = 3;
                } else if (n == "ny") {
                    role[i] = 4;
                } else if (n == "nz") {
                    role[i] = 5;
                } else if (n == "red" || n == "r" || n == "diffuse_red") {
                    role[i] = 6;
                } else if (n == "green" || n == "g" || n == "diffuse_green") {
                    role[i] = 7;
                } else if (n == "blue" || n == "b" || n == "diffuse_blue") {
                    role[i] = 8;
                } else if (n == "alpha" || n == "a") {
                    role[i] = 9;
                } else if (n == "u" || n == "s" || n == "texture_u" || n == "texture_s") {
                    role[i] = 10;
                } else if (n == "v" || n == "t" || n == "texture_v" || n == "texture_t") {
                    role[i] = 11;
                }
                hasNormals = hasNormals || (role[i] >= 3 && role[i] <= 5);
                hasColor = hasColor || (role[i] >= 6 && role[i] <= 9);
                hasUv = hasUv || role[i] >= 10;
            }
            part.positions.reserve(size_t(e.count) * 3);
            if (hasNormals) {
                part.normals.reserve(size_t(e.count) * 3);
            }
            for (qint64 r = 0; r < e.count && reader.ok(); ++r) {
                float values[12] = {0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0};
                for (size_t i = 0; i < e.props.size(); ++i) {
                    const PlyProperty &prop = e.props[i];
                    if (prop.list) {
                        const int n = int(reader.read(prop.countType));
                        for (int k = 0; k < n; ++k) {
                            reader.read(prop.type);
                        }
                        continue;
                    }
                    double value = reader.read(prop.type);
                    if (role[i] >= 6 && role[i] <= 9 && prop.type != PlyType::Float32 && prop.type != PlyType::Float64) {
                        value /= prop.type == PlyType::UInt16 ? 65535.0 : 255.0;
                    }
                    if (role[i] >= 0) {
                        values[role[i]] = float(value);
                    }
                }
                part.positions.insert(part.positions.end(), values, values + 3);
                if (hasNormals) {
                    part.normals.insert(part.normals.end(), values + 3, values + 6);
                }
                if (hasColor) {
                    part.colors.insert(part.colors.end(), values + 6, values + 10);
                }
                if (hasUv) {
                    part.uvs.insert(part.uvs.end(), {values[10], values[11]});
                }
            }
        } else if (e.name == "face") {
            std::vector<uint32_t> face;
            part.indices.reserve(size_t(e.count) * 3);
            for (qint64 r = 0; r < e.count && reader.ok(); ++r) {
                for (const PlyProperty &prop : e.props) {
                    if (prop.list) {
                        const int n = int(reader.read(prop.countType));
                        const bool want = prop.name == "vertex_indices" || prop.name == "vertex_index";
                        face.clear();
                        for (int k = 0; k < n; ++k) {
                            const double idx = reader.read(prop.type);
                            if (want) {
                                face.push_back(uint32_t(idx));
                            }
                        }
                        for (size_t k = 1; k + 1 < face.size(); ++k) {
                            part.indices.insert(part.indices.end(), {face[0], face[k], face[k + 1]});
                        }
                    } else {
                        reader.read(prop.type);
                    }
                }
            }
        } else {
            for (qint64 r = 0; r < e.count && reader.ok(); ++r) {
                for (const PlyProperty &prop : e.props) {
                    if (prop.list) {
                        const int n = int(reader.read(prop.countType));
                        for (int k = 0; k < n; ++k) {
                            reader.read(prop.type);
                        }
                    } else {
                        reader.read(prop.type);
                    }
                }
            }
        }
    }
    if (!textureFile.isEmpty() && hasUv) {
        part.texture = loadTexture(QFileInfo(path).dir().absoluteFilePath(textureFile));
        if (part.texture.isNull()) {
            part.uvs.clear();
        }
    } else {
        part.uvs.clear();
    }
    if (hasColor) {
        part.color = QColor(255, 255, 255);
    }
    if (part.indices.empty() && part.positions.size() >= 9) {
        mesh.error = QStringLiteral("This PLY file is a point cloud without faces");
        return false;
    }
    mesh.parts.push_back(std::move(part));
    return true;
}

float toSrgb(float linear)
{
    linear = std::clamp(linear, 0.0f, 1.0f);
    return linear <= 0.0031308f ? linear * 12.92f : 1.055f * std::pow(linear, 1.0f / 2.4f) - 0.055f;
}

class Gltf
{
public:
    Gltf(const QString &path, Mesh &mesh)
        : m_dir(QFileInfo(path).dir())
        , m_mesh(mesh)
    {
    }

    bool load(const QByteArray &file)
    {
        QByteArray json;
        if (file.startsWith("glTF")) {
            m_mesh.format = QStringLiteral("glTF (binary)");
            qint64 at = 12;
            while (at + 8 <= file.size()) {
                uint32_t length = 0, type = 0;
                std::memcpy(&length, file.constData() + at, 4);
                std::memcpy(&type, file.constData() + at + 4, 4);
                const QByteArray chunk = file.mid(at + 8, length);
                if (type == 0x4E4F534A) {
                    json = chunk;
                } else if (type == 0x004E4942) {
                    m_bin = chunk;
                }
                at += 8 + ((qint64(length) + 3) & ~qint64(3));
            }
        } else {
            m_mesh.format = QStringLiteral("glTF");
            json = file;
        }
        QJsonParseError err;
        const QJsonDocument doc = QJsonDocument::fromJson(json, &err);
        if (!doc.isObject()) {
            m_mesh.error = QStringLiteral("The glTF data could not be read");
            return false;
        }
        m_root = doc.object();
        const QJsonArray buffers = m_root.value(QStringLiteral("buffers")).toArray();
        for (const QJsonValue &b : buffers) {
            const QString uri = b.toObject().value(QStringLiteral("uri")).toString();
            if (uri.isEmpty()) {
                m_buffers.push_back(m_bin);
            } else if (uri.startsWith(QLatin1String("data:"))) {
                m_buffers.push_back(QByteArray::fromBase64(uri.mid(uri.indexOf(QLatin1Char(',')) + 1).toLatin1()));
            } else {
                QFile f(m_dir.absoluteFilePath(QUrl::fromPercentEncoding(uri.toUtf8())));
                m_buffers.push_back(f.open(QIODevice::ReadOnly) ? f.readAll() : QByteArray());
            }
        }
        const QJsonArray scenes = m_root.value(QStringLiteral("scenes")).toArray();
        const QJsonArray nodes = m_root.value(QStringLiteral("nodes")).toArray();
        if (!scenes.isEmpty()) {
            const int scene = std::clamp(m_root.value(QStringLiteral("scene")).toInt(0), 0, int(scenes.size()) - 1);
            for (const QJsonValue &n : scenes.at(scene).toObject().value(QStringLiteral("nodes")).toArray()) {
                visit(n.toInt(), QMatrix4x4(), 0);
            }
        } else {
            const QJsonArray meshes = m_root.value(QStringLiteral("meshes")).toArray();
            for (int i = 0; i < meshes.size(); ++i) {
                addMesh(i, QMatrix4x4());
            }
        }
        for (auto &entry : m_parts) {
            m_mesh.parts.push_back(std::move(entry.second));
        }
        return m_mesh.error.isEmpty();
    }

private:
    void visit(int index, const QMatrix4x4 &parent, int depth)
    {
        const QJsonArray nodes = m_root.value(QStringLiteral("nodes")).toArray();
        if (index < 0 || index >= nodes.size() || depth > 64) {
            return;
        }
        const QJsonObject node = nodes.at(index).toObject();
        QMatrix4x4 local;
        const QJsonArray matrix = node.value(QStringLiteral("matrix")).toArray();
        if (matrix.size() == 16) {
            float m[16];
            for (int i = 0; i < 16; ++i) {
                m[i] = float(matrix.at(i).toDouble());
            }
            local = QMatrix4x4(m).transposed();
        } else {
            const QJsonArray t = node.value(QStringLiteral("translation")).toArray();
            const QJsonArray r = node.value(QStringLiteral("rotation")).toArray();
            const QJsonArray s = node.value(QStringLiteral("scale")).toArray();
            if (t.size() == 3) {
                local.translate(float(t[0].toDouble()), float(t[1].toDouble()), float(t[2].toDouble()));
            }
            if (r.size() == 4) {
                local.rotate(QQuaternion(float(r[3].toDouble()), float(r[0].toDouble()), float(r[1].toDouble()), float(r[2].toDouble())));
            }
            if (s.size() == 3) {
                local.scale(float(s[0].toDouble()), float(s[1].toDouble()), float(s[2].toDouble()));
            }
        }
        const QMatrix4x4 world = parent * local;
        if (node.contains(QStringLiteral("mesh"))) {
            addMesh(node.value(QStringLiteral("mesh")).toInt(), world);
        }
        for (const QJsonValue &c : node.value(QStringLiteral("children")).toArray()) {
            visit(c.toInt(), world, depth + 1);
        }
    }

    static int components(const QString &type)
    {
        if (type == QLatin1String("SCALAR")) {
            return 1;
        }
        if (type == QLatin1String("VEC2")) {
            return 2;
        }
        if (type == QLatin1String("VEC3")) {
            return 3;
        }
        if (type == QLatin1String("VEC4")) {
            return 4;
        }
        if (type == QLatin1String("MAT4")) {
            return 16;
        }
        return 0;
    }

    static int componentSize(int type)
    {
        switch (type) {
        case 5120:
        case 5121:
            return 1;
        case 5122:
        case 5123:
            return 2;
        case 5125:
        case 5126:
            return 4;
        default:
            return 0;
        }
    }

    static double component(const char *p, int type, bool normalized)
    {
        switch (type) {
        case 5120: {
            const int8_t v = int8_t(*p);
            return normalized ? std::max(v / 127.0, -1.0) : v;
        }
        case 5121: {
            const uint8_t v = uint8_t(*p);
            return normalized ? v / 255.0 : v;
        }
        case 5122: {
            int16_t v;
            std::memcpy(&v, p, 2);
            return normalized ? std::max(v / 32767.0, -1.0) : v;
        }
        case 5123: {
            uint16_t v;
            std::memcpy(&v, p, 2);
            return normalized ? v / 65535.0 : v;
        }
        case 5125: {
            uint32_t v;
            std::memcpy(&v, p, 4);
            return v;
        }
        case 5126: {
            float v;
            std::memcpy(&v, p, 4);
            return v;
        }
        default:
            return 0;
        }
    }

    bool accessor(int index, int want, std::vector<double> &out, qint64 *countOut = nullptr)
    {
        const QJsonArray accessors = m_root.value(QStringLiteral("accessors")).toArray();
        if (index < 0 || index >= accessors.size()) {
            return false;
        }
        const QJsonObject a = accessors.at(index).toObject();
        const qint64 count = a.value(QStringLiteral("count")).toInteger();
        const int comps = components(a.value(QStringLiteral("type")).toString());
        const int ctype = a.value(QStringLiteral("componentType")).toInt();
        const bool normalized = a.value(QStringLiteral("normalized")).toBool();
        const int csize = componentSize(ctype);
        if (comps == 0 || csize == 0 || count < 0) {
            return false;
        }
        const int keep = want > 0 ? want : comps;
        out.assign(size_t(count) * size_t(keep), 0.0);
        if (countOut) {
            *countOut = count;
        }
        if (!a.contains(QStringLiteral("bufferView"))) {
            return true;
        }
        const QJsonObject view = m_root.value(QStringLiteral("bufferViews")).toArray().at(a.value(QStringLiteral("bufferView")).toInt()).toObject();
        const int buffer = view.value(QStringLiteral("buffer")).toInt();
        if (buffer < 0 || buffer >= int(m_buffers.size())) {
            return false;
        }
        const QByteArray &data = m_buffers[size_t(buffer)];
        const qint64 base = view.value(QStringLiteral("byteOffset")).toInteger() + a.value(QStringLiteral("byteOffset")).toInteger();
        const qint64 elem = qint64(comps) * csize;
        const qint64 stride = view.value(QStringLiteral("byteStride")).toInteger() > 0 ? view.value(QStringLiteral("byteStride")).toInteger() : elem;
        if (count > 0 && base + stride * (count - 1) + elem > data.size()) {
            m_mesh.error = QStringLiteral("The glTF buffers are incomplete");
            return false;
        }
        const char *src = data.constData() + base;
        const int n = std::min(comps, keep);
        for (qint64 i = 0; i < count; ++i) {
            const char *e = src + i * stride;
            for (int c = 0; c < n; ++c) {
                out[size_t(i) * size_t(keep) + size_t(c)] = component(e + c * csize, ctype, normalized);
            }
            if (keep == 4 && comps == 3) {
                out[size_t(i) * 4 + 3] = 1.0;
            }
        }
        return true;
    }

    QImage image(int textureIndex)
    {
        const QJsonArray textures = m_root.value(QStringLiteral("textures")).toArray();
        if (textureIndex < 0 || textureIndex >= textures.size()) {
            return {};
        }
        const int source = textures.at(textureIndex).toObject().value(QStringLiteral("source")).toInt(-1);
        const auto cached = m_images.constFind(source);
        if (cached != m_images.constEnd()) {
            return cached.value();
        }
        const QJsonObject img = m_root.value(QStringLiteral("images")).toArray().at(source).toObject();
        QImage out;
        const QString uri = img.value(QStringLiteral("uri")).toString();
        if (uri.startsWith(QLatin1String("data:"))) {
            out = QImage::fromData(QByteArray::fromBase64(uri.mid(uri.indexOf(QLatin1Char(',')) + 1).toLatin1()));
        } else if (!uri.isEmpty()) {
            out = QImage(m_dir.absoluteFilePath(QUrl::fromPercentEncoding(uri.toUtf8())));
        } else if (img.contains(QStringLiteral("bufferView"))) {
            const QJsonObject view = m_root.value(QStringLiteral("bufferViews")).toArray().at(img.value(QStringLiteral("bufferView")).toInt()).toObject();
            const int buffer = view.value(QStringLiteral("buffer")).toInt();
            if (buffer >= 0 && buffer < int(m_buffers.size())) {
                out = QImage::fromData(m_buffers[size_t(buffer)].mid(view.value(QStringLiteral("byteOffset")).toInteger(), view.value(QStringLiteral("byteLength")).toInteger()));
            }
        }
        if (!out.isNull()) {
            if (out.width() > 2048 || out.height() > 2048) {
                out = out.scaled(2048, 2048, Qt::KeepAspectRatio, Qt::SmoothTransformation);
            }
            out = out.convertToFormat(QImage::Format_RGBA8888);
        }
        m_images.insert(source, out);
        return out;
    }

    Part &partFor(int material)
    {
        auto it = m_parts.find(material);
        if (it != m_parts.end()) {
            return it->second;
        }
        Part &part = m_parts[material];
        const QJsonObject mat = m_root.value(QStringLiteral("materials")).toArray().at(material).toObject();
        if (material >= 0 && !mat.isEmpty()) {
            part.name = mat.value(QStringLiteral("name")).toString();
            const QJsonObject pbr = mat.value(QStringLiteral("pbrMetallicRoughness")).toObject();
            const QJsonArray f = pbr.value(QStringLiteral("baseColorFactor")).toArray();
            if (f.size() == 4) {
                part.color = QColor::fromRgbF(toSrgb(float(f[0].toDouble())), toSrgb(float(f[1].toDouble())), toSrgb(float(f[2].toDouble())));
                part.opacity = std::clamp(float(f[3].toDouble()), 0.0f, 1.0f);
            } else {
                part.color = QColor(255, 255, 255);
            }
            part.metalness = float(pbr.value(QStringLiteral("metallicFactor")).toDouble(1.0));
            part.roughness = float(pbr.value(QStringLiteral("roughnessFactor")).toDouble(1.0));
            if (mat.value(QStringLiteral("alphaMode")).toString() != QLatin1String("BLEND")) {
                part.opacity = 1.0f;
            }
            if (pbr.contains(QStringLiteral("baseColorTexture"))) {
                part.texture = image(pbr.value(QStringLiteral("baseColorTexture")).toObject().value(QStringLiteral("index")).toInt(-1));
            }
        }
        return part;
    }

    void addMesh(int index, const QMatrix4x4 &world)
    {
        const QJsonArray meshes = m_root.value(QStringLiteral("meshes")).toArray();
        if (index < 0 || index >= meshes.size()) {
            return;
        }
        const QMatrix3x3 normalMatrix = world.normalMatrix();
        for (const QJsonValue &pv : meshes.at(index).toObject().value(QStringLiteral("primitives")).toArray()) {
            const QJsonObject prim = pv.toObject();
            const int mode = prim.value(QStringLiteral("mode")).toInt(4);
            if (mode < 4) {
                continue;
            }
            const QJsonObject attrs = prim.value(QStringLiteral("attributes")).toObject();
            if (prim.value(QStringLiteral("extensions")).toObject().contains(QStringLiteral("KHR_draco_mesh_compression"))) {
                const QJsonObject pos = m_root.value(QStringLiteral("accessors")).toArray().at(attrs.value(QStringLiteral("POSITION")).toInt()).toObject();
                if (!pos.contains(QStringLiteral("bufferView"))) {
                    m_mesh.error = QStringLiteral("Draco-compressed glTF meshes are not supported");
                    return;
                }
            }
            std::vector<double> pos, nor, uv, col;
            qint64 count = 0;
            if (!accessor(attrs.value(QStringLiteral("POSITION")).toInt(-1), 3, pos, &count)) {
                continue;
            }
            const bool hasNormals = attrs.contains(QStringLiteral("NORMAL")) && accessor(attrs.value(QStringLiteral("NORMAL")).toInt(), 3, nor);
            Part &part = partFor(prim.value(QStringLiteral("material")).toInt(-1));
            const bool hasUv = !part.texture.isNull() && attrs.contains(QStringLiteral("TEXCOORD_0")) && accessor(attrs.value(QStringLiteral("TEXCOORD_0")).toInt(), 2, uv);
            const bool hasColor = attrs.contains(QStringLiteral("COLOR_0")) && accessor(attrs.value(QStringLiteral("COLOR_0")).toInt(), 4, col);
            std::vector<double> idx;
            std::vector<uint32_t> local;
            if (prim.contains(QStringLiteral("indices"))) {
                if (!accessor(prim.value(QStringLiteral("indices")).toInt(), 1, idx)) {
                    continue;
                }
                local.reserve(idx.size());
                for (double d : idx) {
                    local.push_back(uint32_t(d));
                }
            } else {
                local.resize(size_t(count));
                for (qint64 i = 0; i < count; ++i) {
                    local[size_t(i)] = uint32_t(i);
                }
            }
            std::vector<uint32_t> tris;
            if (mode == 4) {
                tris = std::move(local);
                tris.resize(tris.size() / 3 * 3);
            } else if (mode == 5) {
                for (size_t i = 2; i < local.size(); ++i) {
                    if (i % 2) {
                        tris.insert(tris.end(), {local[i - 1], local[i - 2], local[i]});
                    } else {
                        tris.insert(tris.end(), {local[i - 2], local[i - 1], local[i]});
                    }
                }
            } else if (mode == 6) {
                for (size_t i = 2; i < local.size(); ++i) {
                    tris.insert(tris.end(), {local[0], local[i - 1], local[i]});
                }
            }
            const size_t before = part.positions.size() / 3;
            if (!hasNormals && !part.normals.empty()) {
                part.normals.resize(before * 3, 0.0f);
            }
            if (hasNormals && part.normals.size() < before * 3) {
                part.normals.resize(before * 3, 0.0f);
            }
            if (hasUv && part.uvs.size() < before * 2) {
                part.uvs.resize(before * 2, 0.0f);
            }
            if (hasColor && part.colors.size() < before * 4) {
                part.colors.resize(before * 4, 1.0f);
            }
            for (qint64 i = 0; i < count; ++i) {
                const QVector3D p = world.map(QVector3D(float(pos[size_t(i) * 3]), float(pos[size_t(i) * 3 + 1]), float(pos[size_t(i) * 3 + 2])));
                part.positions.insert(part.positions.end(), {p.x(), p.y(), p.z()});
                if (hasNormals) {
                    const float x = float(nor[size_t(i) * 3]), y = float(nor[size_t(i) * 3 + 1]), z = float(nor[size_t(i) * 3 + 2]);
                    QVector3D n(normalMatrix(0, 0) * x + normalMatrix(0, 1) * y + normalMatrix(0, 2) * z, normalMatrix(1, 0) * x + normalMatrix(1, 1) * y + normalMatrix(1, 2) * z,
                                normalMatrix(2, 0) * x + normalMatrix(2, 1) * y + normalMatrix(2, 2) * z);
                    n.normalize();
                    part.normals.insert(part.normals.end(), {n.x(), n.y(), n.z()});
                }
                if (hasUv) {
                    part.uvs.insert(part.uvs.end(), {float(uv[size_t(i) * 2]), 1.0f - float(uv[size_t(i) * 2 + 1])});
                } else if (!part.uvs.empty()) {
                    part.uvs.insert(part.uvs.end(), {0.0f, 0.0f});
                }
                if (hasColor) {
                    part.colors.insert(part.colors.end(), {toSrgb(float(col[size_t(i) * 4])), toSrgb(float(col[size_t(i) * 4 + 1])), toSrgb(float(col[size_t(i) * 4 + 2])), float(col[size_t(i) * 4 + 3])});
                } else if (!part.colors.empty()) {
                    part.colors.insert(part.colors.end(), {1.0f, 1.0f, 1.0f, 1.0f});
                }
            }
            if (!hasNormals && !part.normals.empty()) {
                part.normals.resize(part.positions.size(), 0.0f);
                m_missingNormals = true;
            }
            for (uint32_t t : tris) {
                part.indices.push_back(uint32_t(before) + t);
            }
            if (!hasNormals && before == 0) {
                m_missingNormals = true;
            }
        }
        if (m_missingNormals) {
            for (auto &entry : m_parts) {
                bool zero = false;
                for (size_t i = 0; i + 2 < entry.second.normals.size(); i += 3) {
                    if (entry.second.normals[i] == 0.0f && entry.second.normals[i + 1] == 0.0f && entry.second.normals[i + 2] == 0.0f) {
                        zero = true;
                        break;
                    }
                }
                if (zero || entry.second.normals.size() != entry.second.positions.size()) {
                    entry.second.normals.clear();
                }
            }
        }
    }

    QDir m_dir;
    Mesh &m_mesh;
    QJsonObject m_root;
    QByteArray m_bin;
    std::vector<QByteArray> m_buffers;
    std::map<int, Part> m_parts;
    QHash<int, QImage> m_images;
    bool m_missingNormals = false;
};

QByteArray zipEntry(const QString &path, const std::function<bool(const QString &)> &match, QString *found = nullptr)
{
    QByteArray out;
    struct archive *a = archive_read_new();
    archive_read_support_format_zip(a);
    if (archive_read_open_filename(a, QFile::encodeName(path).constData(), 65536) == ARCHIVE_OK) {
        struct archive_entry *entry;
        while (archive_read_next_header(a, &entry) == ARCHIVE_OK) {
            const char *raw = archive_entry_pathname_utf8(entry) ? archive_entry_pathname_utf8(entry) : archive_entry_pathname(entry);
            const QString name = QString::fromUtf8(raw ? raw : "");
            if (match(name)) {
                const la_int64_t size = archive_entry_size(entry);
                if (size > 0) {
                    out.reserve(qsizetype(size));
                }
                char buf[65536];
                la_ssize_t n;
                while ((n = archive_read_data(a, buf, sizeof buf)) > 0) {
                    out.append(buf, qsizetype(n));
                }
                if (found) {
                    *found = name;
                }
                break;
            }
            archive_read_data_skip(a);
        }
    }
    archive_read_free(a);
    return out;
}

QColor hexColor(const QString &s)
{
    QString h = s.trimmed();
    if (h.startsWith(QLatin1Char('#'))) {
        h = h.mid(1);
    }
    bool ok = false;
    const uint v = h.toUInt(&ok, 16);
    if (!ok) {
        return QColor(206, 208, 214);
    }
    if (h.size() == 8) {
        return QColor((v >> 24) & 255, (v >> 16) & 255, (v >> 8) & 255, v & 255);
    }
    if (h.size() == 6) {
        return QColor((v >> 16) & 255, (v >> 8) & 255, v & 255);
    }
    return QColor(206, 208, 214);
}

QMatrix4x4 transform3mf(const QString &s)
{
    const QStringList v = s.simplified().split(QLatin1Char(' '));
    if (v.size() != 12) {
        return {};
    }
    float a[12];
    for (int i = 0; i < 12; ++i) {
        a[i] = v[i].toFloat();
    }
    return QMatrix4x4(a[0], a[3], a[6], a[9], a[1], a[4], a[7], a[10], a[2], a[5], a[8], a[11], 0, 0, 0, 1);
}

struct Object3mf {
    std::vector<float> vertices;
    std::vector<uint32_t> triangles;
    std::vector<QRgb> triangleColors;
    std::vector<std::pair<int, QMatrix4x4>> components;
    int pid = -1;
    int pindex = 0;
};

bool load3mf(const QString &path, Mesh &mesh)
{
    mesh.format = QStringLiteral("3MF");
    mesh.zUp = true;
    QString target;
    const QByteArray rels = zipEntry(path, [](const QString &n) { return n.compare(QLatin1String("_rels/.rels"), Qt::CaseInsensitive) == 0; });
    if (!rels.isEmpty()) {
        QXmlStreamReader xml(rels);
        while (!xml.atEnd()) {
            if (xml.readNext() == QXmlStreamReader::StartElement && xml.name() == QLatin1String("Relationship")
                && xml.attributes().value(QLatin1String("Type")).toString().endsWith(QLatin1String("/3dmodel"))) {
                target = xml.attributes().value(QLatin1String("Target")).toString();
                if (target.startsWith(QLatin1Char('/'))) {
                    target = target.mid(1);
                }
                break;
            }
        }
    }
    const QByteArray model = zipEntry(path, [&target](const QString &n) {
        return target.isEmpty() ? n.endsWith(QLatin1String(".model"), Qt::CaseInsensitive) : n.compare(target, Qt::CaseInsensitive) == 0;
    });
    if (model.isEmpty()) {
        mesh.error = QStringLiteral("No 3D model was found in this 3MF package");
        return false;
    }
    QHash<int, std::vector<QRgb>> groups;
    QHash<int, Object3mf> objects;
    std::vector<std::pair<int, QMatrix4x4>> build;
    QXmlStreamReader xml(model);
    Object3mf *obj = nullptr;
    int objId = -1;
    int groupId = -1;
    QString unit = QStringLiteral("millimeter");
    while (!xml.atEnd()) {
        const QXmlStreamReader::TokenType token = xml.readNext();
        if (token == QXmlStreamReader::StartElement) {
            const QStringView name = xml.name();
            const QXmlStreamAttributes at = xml.attributes();
            if (name == QLatin1String("model")) {
                if (at.hasAttribute(QLatin1String("unit"))) {
                    unit = at.value(QLatin1String("unit")).toString();
                }
            } else if (name == QLatin1String("basematerials") || name == QLatin1String("colorgroup")) {
                groupId = at.value(QLatin1String("id")).toInt();
                groups[groupId];
            } else if ((name == QLatin1String("base") || name == QLatin1String("color")) && groupId >= 0) {
                const QString c = at.value(name == QLatin1String("base") ? QLatin1String("displaycolor") : QLatin1String("color")).toString();
                groups[groupId].push_back(hexColor(c).rgba());
            } else if (name == QLatin1String("object")) {
                objId = at.value(QLatin1String("id")).toInt();
                obj = &objects[objId];
                obj->pid = at.hasAttribute(QLatin1String("pid")) ? at.value(QLatin1String("pid")).toInt() : -1;
                obj->pindex = at.value(QLatin1String("pindex")).toInt();
            } else if (name == QLatin1String("vertex") && obj) {
                obj->vertices.insert(obj->vertices.end(), {at.value(QLatin1String("x")).toFloat(), at.value(QLatin1String("y")).toFloat(), at.value(QLatin1String("z")).toFloat()});
            } else if (name == QLatin1String("triangle") && obj) {
                obj->triangles.insert(obj->triangles.end(), {at.value(QLatin1String("v1")).toUInt(), at.value(QLatin1String("v2")).toUInt(), at.value(QLatin1String("v3")).toUInt()});
                int pid = obj->pid;
                int pindex = obj->pindex;
                if (at.hasAttribute(QLatin1String("pid"))) {
                    pid = at.value(QLatin1String("pid")).toInt();
                }
                if (at.hasAttribute(QLatin1String("p1"))) {
                    pindex = at.value(QLatin1String("p1")).toInt();
                }
                QRgb color = qRgb(206, 208, 214);
                const auto g = groups.constFind(pid);
                if (g != groups.constEnd() && pindex >= 0 && size_t(pindex) < g->size()) {
                    color = (*g)[size_t(pindex)];
                }
                obj->triangleColors.push_back(color);
            } else if (name == QLatin1String("component") && obj) {
                obj->components.emplace_back(at.value(QLatin1String("objectid")).toInt(), transform3mf(at.value(QLatin1String("transform")).toString()));
            } else if (name == QLatin1String("item")) {
                build.emplace_back(at.value(QLatin1String("objectid")).toInt(), transform3mf(at.value(QLatin1String("transform")).toString()));
            }
        } else if (token == QXmlStreamReader::EndElement) {
            if (xml.name() == QLatin1String("object")) {
                obj = nullptr;
            } else if (xml.name() == QLatin1String("basematerials") || xml.name() == QLatin1String("colorgroup")) {
                groupId = -1;
            }
        }
    }
    if (xml.hasError() && objects.isEmpty()) {
        mesh.error = QStringLiteral("The 3MF model could not be read");
        return false;
    }
    if (build.empty()) {
        for (auto it = objects.cbegin(); it != objects.cend(); ++it) {
            build.emplace_back(it.key(), QMatrix4x4());
        }
    }
    const QHash<QString, QString> units = {
        {QStringLiteral("micron"), QStringLiteral("µm")}, {QStringLiteral("millimeter"), QStringLiteral("mm")}, {QStringLiteral("centimeter"), QStringLiteral("cm")},
        {QStringLiteral("inch"), QStringLiteral("in")},   {QStringLiteral("foot"), QStringLiteral("ft")},       {QStringLiteral("meter"), QStringLiteral("m")},
    };
    mesh.unit = units.value(unit, QStringLiteral("mm"));
    std::map<QRgb, Part> parts;
    std::function<void(int, const QMatrix4x4 &, int)> place = [&](int id, const QMatrix4x4 &m, int depth) {
        const auto it = objects.constFind(id);
        if (it == objects.constEnd() || depth > 32) {
            return;
        }
        const Object3mf &o = it.value();
        const size_t vcount = o.vertices.size() / 3;
        for (size_t t = 0; t + 2 < o.triangles.size(); t += 3) {
            const QRgb color = o.triangleColors.size() > t / 3 ? o.triangleColors[t / 3] : qRgb(206, 208, 214);
            Part &part = parts[color];
            for (int k = 0; k < 3; ++k) {
                const uint32_t vi = o.triangles[t + size_t(k)];
                if (vi >= vcount) {
                    part.positions.insert(part.positions.end(), {0.0f, 0.0f, 0.0f});
                    continue;
                }
                const QVector3D p = m.map(QVector3D(o.vertices[vi * 3], o.vertices[vi * 3 + 1], o.vertices[vi * 3 + 2]));
                part.positions.insert(part.positions.end(), {p.x(), p.y(), p.z()});
            }
        }
        for (const auto &c : o.components) {
            place(c.first, m * c.second, depth + 1);
        }
    };
    for (const auto &item : build) {
        place(item.first, item.second, 0);
    }
    for (auto &entry : parts) {
        const QColor c = QColor::fromRgba(entry.first);
        entry.second.color = QColor(c.red(), c.green(), c.blue());
        entry.second.opacity = float(c.alphaF());
        mesh.parts.push_back(std::move(entry.second));
    }
    return true;
}
}

qint64 Part::triangleCount() const
{
    if (!indices.empty()) {
        return qint64(indices.size() / 3);
    }
    if (!indexData.isEmpty()) {
        return indexData.size() / 12;
    }
    return vertexCount > 0 ? vertexCount / 3 : qint64(positions.size() / 9);
}

QStringList mimeTypes()
{
    return {QStringLiteral("model/stl"),       QStringLiteral("model/x.stl-ascii"), QStringLiteral("model/x.stl-binary"), QStringLiteral("model/obj"),
            QStringLiteral("model/gltf+json"), QStringLiteral("model/gltf-binary"), QStringLiteral("model/3mf"),          QStringLiteral("application/vnd.ms-3mfdocument"),
            QStringLiteral("model/x-ply"),     QStringLiteral("application/ply"),   QStringLiteral("text/x-ply")};
}

bool isModel(const QString &path, const QString &mime)
{
    if (mimeTypes().contains(mime)) {
        return true;
    }
    static const QStringList suffixes = {QStringLiteral("stl"), QStringLiteral("obj"), QStringLiteral("ply"), QStringLiteral("gltf"), QStringLiteral("glb"), QStringLiteral("3mf")};
    return suffixes.contains(QFileInfo(path).suffix().toLower());
}

Mesh load(const QString &path)
{
    Mesh mesh;
    const QString suffix = QFileInfo(path).suffix().toLower();
    if (suffix == QLatin1String("3mf")) {
        load3mf(path, mesh);
        finalize(mesh);
        return mesh;
    }
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        mesh.error = QStringLiteral("The file could not be opened");
        return mesh;
    }
    const qint64 size = file.size();
    uchar *mapped = size > 0 ? file.map(0, size) : nullptr;
    const QByteArray data = mapped ? QByteArray::fromRawData(reinterpret_cast<const char *>(mapped), qsizetype(size)) : file.readAll();
    if (suffix == QLatin1String("stl")) {
        loadStl(data, mesh);
    } else if (suffix == QLatin1String("obj")) {
        loadObj(path, data, mesh);
    } else if (suffix == QLatin1String("ply")) {
        loadPly(path, data, mesh);
    } else if (suffix == QLatin1String("gltf") || suffix == QLatin1String("glb") || data.startsWith("glTF")) {
        Gltf(path, mesh).load(QByteArray(data.constData(), data.size()));
    } else if (data.startsWith("ply")) {
        loadPly(path, data, mesh);
    } else if (data.startsWith("solid") || size >= 84) {
        loadStl(data, mesh);
    } else {
        mesh.error = QStringLiteral("Unsupported 3D format");
    }
    finalize(mesh);
    return mesh;
}

void interleave(Mesh &mesh)
{
    for (Part &part : mesh.parts) {
        const size_t count = part.positions.size() / 3;
        part.hasUv = !part.uvs.empty() && !part.texture.isNull();
        part.hasColor = !part.colors.empty();
        const int floats = 6 + (part.hasUv ? 2 : 0) + (part.hasColor ? 4 : 0);
        part.stride = floats * 4;
        part.vertexData.resize(qsizetype(count) * part.stride);
        float *out = reinterpret_cast<float *>(part.vertexData.data());
        for (size_t i = 0; i < count; ++i) {
            float *o = out + i * size_t(floats);
            std::memcpy(o, part.positions.data() + i * 3, 12);
            std::memcpy(o + 3, part.normals.data() + i * 3, 12);
            int at = 6;
            if (part.hasUv) {
                o[at++] = part.uvs[i * 2];
                o[at++] = part.uvs[i * 2 + 1];
            }
            if (part.hasColor) {
                std::memcpy(o + at, part.colors.data() + i * 4, 16);
            }
        }
        if (!part.indices.empty()) {
            part.indexData = QByteArray(reinterpret_cast<const char *>(part.indices.data()), qsizetype(part.indices.size() * 4));
        }
        part.vertexCount = qint64(count);
        std::vector<float>().swap(part.positions);
        std::vector<float>().swap(part.normals);
        std::vector<float>().swap(part.uvs);
        std::vector<float>().swap(part.colors);
        std::vector<uint32_t>().swap(part.indices);
    }
}

namespace
{
struct Raster {
    int w;
    int h;
    std::vector<float> depth;
    std::vector<uint32_t> color;
};

inline float edge(float ax, float ay, float bx, float by, float px, float py)
{
    return (bx - ax) * (py - ay) - (by - ay) * (px - ax);
}
}

QImage render(const Mesh &mesh, int width, int height, float yawDegrees, float pitchDegrees)
{
    if (!mesh.valid() || width <= 0 || height <= 0) {
        return {};
    }
    const int ss = std::max(width, height) <= 1024 ? 2 : 1;
    const int W = width * ss;
    const int H = height * ss;
    QMatrix4x4 rot;
    rot.rotate(pitchDegrees, 1, 0, 0);
    rot.rotate(-yawDegrees, 0, 1, 0);
    const QVector3D c = mesh.center();
    float minX = kMaxFloat, maxX = -kMaxFloat, minY = kMaxFloat, maxY = -kMaxFloat;
    for (int i = 0; i < 8; ++i) {
        const QVector3D corner((i & 1) ? mesh.max.x() : mesh.min.x(), (i & 2) ? mesh.max.y() : mesh.min.y(), (i & 4) ? mesh.max.z() : mesh.min.z());
        const QVector3D v = rot.map(corner - c);
        minX = std::min(minX, v.x());
        maxX = std::max(maxX, v.x());
        minY = std::min(minY, v.y());
        maxY = std::max(maxY, v.y());
    }
    const float spanX = std::max(maxX - minX, 1e-6f);
    const float spanY = std::max(maxY - minY, 1e-6f);
    const float scale = std::min(W * 0.88f / spanX, H * 0.88f / spanY);
    const float ox = W * 0.5f - (minX + maxX) * 0.5f * scale;
    const float oy = H * 0.5f + (minY + maxY) * 0.5f * scale;
    const float m[9] = {rot(0, 0), rot(0, 1), rot(0, 2), rot(1, 0), rot(1, 1), rot(1, 2), rot(2, 0), rot(2, 1), rot(2, 2)};
    Raster r{W, H, std::vector<float>(size_t(W) * size_t(H), -kMaxFloat), std::vector<uint32_t>(size_t(W) * size_t(H), 0)};
    const QVector3D key = QVector3D(-0.45f, 0.7f, 0.6f).normalized();
    const QVector3D fill = QVector3D(0.75f, 0.15f, 0.45f).normalized();
    const QVector3D top = QVector3D(0.0f, 1.0f, 0.15f).normalized();
    const QVector3D half = (key + QVector3D(0, 0, 1)).normalized();
    for (const Part &part : mesh.parts) {
        float base[3] = {float(part.color.redF()), float(part.color.greenF()), float(part.color.blueF())};
        if (!part.texture.isNull()) {
            const QColor avg = QColor::fromRgba(part.texture.scaled(1, 1, Qt::IgnoreAspectRatio, Qt::SmoothTransformation).pixel(0, 0));
            base[0] *= float(avg.redF());
            base[1] *= float(avg.greenF());
            base[2] *= float(avg.blueF());
        }
        const float specular = 0.35f * (1.0f - part.roughness) + 0.06f;
        const float *P = part.positions.data();
        const float *N = part.normals.data();
        const float *C = part.colors.empty() ? nullptr : part.colors.data();
        const size_t count = part.positions.size() / 3;
        const size_t tris = part.indices.empty() ? count / 3 : part.indices.size() / 3;
        for (size_t t = 0; t < tris; ++t) {
            uint32_t id[3];
            if (part.indices.empty()) {
                id[0] = uint32_t(t * 3);
                id[1] = uint32_t(t * 3 + 1);
                id[2] = uint32_t(t * 3 + 2);
            } else {
                id[0] = part.indices[t * 3];
                id[1] = part.indices[t * 3 + 1];
                id[2] = part.indices[t * 3 + 2];
            }
            float sx[3], sy[3], sz[3];
            for (int k = 0; k < 3; ++k) {
                const float *p = P + size_t(id[k]) * 3;
                const float x = p[0] - c.x(), y = p[1] - c.y(), z = p[2] - c.z();
                const float vx = m[0] * x + m[1] * y + m[2] * z;
                const float vy = m[3] * x + m[4] * y + m[5] * z;
                const float vz = m[6] * x + m[7] * y + m[8] * z;
                sx[k] = ox + vx * scale;
                sy[k] = oy - vy * scale;
                sz[k] = vz;
            }
            const float area = edge(sx[0], sy[0], sx[1], sy[1], sx[2], sy[2]);
            if (std::abs(area) < 1e-9f) {
                continue;
            }
            const int x0 = std::max(0, int(std::floor(std::min({sx[0], sx[1], sx[2]}))));
            const int x1 = std::min(W - 1, int(std::ceil(std::max({sx[0], sx[1], sx[2]}))));
            const int y0 = std::max(0, int(std::floor(std::min({sy[0], sy[1], sy[2]}))));
            const int y1 = std::min(H - 1, int(std::ceil(std::max({sy[0], sy[1], sy[2]}))));
            if (x0 > x1 || y0 > y1) {
                continue;
            }
            float vn[3][3];
            for (int k = 0; k < 3; ++k) {
                const float *n = N + size_t(id[k]) * 3;
                vn[k][0] = m[0] * n[0] + m[1] * n[1] + m[2] * n[2];
                vn[k][1] = m[3] * n[0] + m[4] * n[1] + m[5] * n[2];
                vn[k][2] = m[6] * n[0] + m[7] * n[1] + m[8] * n[2];
            }
            const float inv = 1.0f / area;
            for (int y = y0; y <= y1; ++y) {
                const float py = y + 0.5f;
                for (int x = x0; x <= x1; ++x) {
                    const float px = x + 0.5f;
                    float w0 = edge(sx[1], sy[1], sx[2], sy[2], px, py) * inv;
                    float w1 = edge(sx[2], sy[2], sx[0], sy[0], px, py) * inv;
                    float w2 = 1.0f - w0 - w1;
                    if (w0 < -1e-5f || w1 < -1e-5f || w2 < -1e-5f) {
                        continue;
                    }
                    const float z = w0 * sz[0] + w1 * sz[1] + w2 * sz[2];
                    const size_t at = size_t(y) * size_t(W) + size_t(x);
                    if (z <= r.depth[at]) {
                        continue;
                    }
                    r.depth[at] = z;
                    QVector3D n(w0 * vn[0][0] + w1 * vn[1][0] + w2 * vn[2][0], w0 * vn[0][1] + w1 * vn[1][1] + w2 * vn[2][1], w0 * vn[0][2] + w1 * vn[1][2] + w2 * vn[2][2]);
                    n.normalize();
                    if (n.z() < 0) {
                        n = -n;
                    }
                    const float diffuse = 0.34f + 0.62f * std::max(0.0f, QVector3D::dotProduct(n, key)) + 0.22f * std::max(0.0f, QVector3D::dotProduct(n, fill))
                        + 0.12f * std::max(0.0f, QVector3D::dotProduct(n, top));
                    const float spec = specular * std::pow(std::max(0.0f, QVector3D::dotProduct(n, half)), 36.0f);
                    float rgb[3] = {base[0], base[1], base[2]};
                    if (C) {
                        for (int k = 0; k < 3; ++k) {
                            rgb[k] *= w0 * C[size_t(id[0]) * 4 + size_t(k)] + w1 * C[size_t(id[1]) * 4 + size_t(k)] + w2 * C[size_t(id[2]) * 4 + size_t(k)];
                        }
                    }
                    const int R = std::clamp(int((rgb[0] * diffuse + spec) * 255.0f + 0.5f), 0, 255);
                    const int G = std::clamp(int((rgb[1] * diffuse + spec) * 255.0f + 0.5f), 0, 255);
                    const int B = std::clamp(int((rgb[2] * diffuse + spec) * 255.0f + 0.5f), 0, 255);
                    r.color[at] = 0xff000000u | uint32_t(R) << 16 | uint32_t(G) << 8 | uint32_t(B);
                }
            }
        }
    }
    QImage image(reinterpret_cast<const uchar *>(r.color.data()), W, H, W * 4, QImage::Format_ARGB32_Premultiplied);
    if (ss == 1) {
        return image.copy();
    }
    return image.scaled(width, height, Qt::IgnoreAspectRatio, Qt::SmoothTransformation);
}

QImage footprint(const Mesh &mesh, int edge, QRectF *area)
{
    if (!mesh.valid()) {
        return {};
    }
    const QVector3D s = mesh.size();
    const float side = std::max({s.x(), s.z(), s.y() * 0.25f, 1e-6f}) * 1.5f;
    const float cx = (mesh.min.x() + mesh.max.x()) * 0.5f;
    const float cz = (mesh.min.z() + mesh.max.z()) * 0.5f;
    const QRectF rect(cx - side / 2, cz - side / 2, side, side);
    if (area) {
        *area = rect;
    }
    std::vector<float> mask(size_t(edge) * size_t(edge), 0.0f);
    const float scale = edge / side;
    const float height = std::max(s.y(), 1e-6f);
    for (const Part &part : mesh.parts) {
        const float *P = part.positions.data();
        const size_t count = part.positions.size() / 3;
        const size_t tris = part.indices.empty() ? count / 3 : part.indices.size() / 3;
        for (size_t t = 0; t < tris; ++t) {
            float x[3], y[3], lift = kMaxFloat;
            for (int k = 0; k < 3; ++k) {
                const size_t id = part.indices.empty() ? t * 3 + size_t(k) : part.indices[t * 3 + size_t(k)];
                const float *p = P + id * 3;
                x[k] = (p[0] - float(rect.x())) * scale;
                y[k] = (p[2] - float(rect.y())) * scale;
                lift = std::min(lift, p[1] - mesh.min.y());
            }
            const float weight = std::clamp(1.0f - lift / height * 0.8f, 0.25f, 1.0f);
            float a = KwickMesh::edge(x[0], y[0], x[1], y[1], x[2], y[2]);
            if (std::abs(a) < 1e-9f) {
                continue;
            }
            const int x0 = std::max(0, int(std::min({x[0], x[1], x[2]})));
            const int x1 = std::min(edge - 1, int(std::max({x[0], x[1], x[2]})) + 1);
            const int y0 = std::max(0, int(std::min({y[0], y[1], y[2]})));
            const int y1 = std::min(edge - 1, int(std::max({y[0], y[1], y[2]})) + 1);
            const float inv = 1.0f / a;
            for (int py = y0; py <= y1; ++py) {
                for (int px = x0; px <= x1; ++px) {
                    const float fx = px + 0.5f, fy = py + 0.5f;
                    const float w0 = KwickMesh::edge(x[1], y[1], x[2], y[2], fx, fy) * inv;
                    const float w1 = KwickMesh::edge(x[2], y[2], x[0], y[0], fx, fy) * inv;
                    if (w0 < -0.02f || w1 < -0.02f || w0 + w1 > 1.02f) {
                        continue;
                    }
                    float &v = mask[size_t(py) * size_t(edge) + size_t(px)];
                    v = std::max(v, weight);
                }
            }
        }
    }
    const int radius = std::max(2, edge / 36);
    std::vector<float> tmp(mask.size());
    for (int pass = 0; pass < 3; ++pass) {
        for (int y = 0; y < edge; ++y) {
            float sum = 0;
            for (int x = -radius; x <= radius; ++x) {
                sum += mask[size_t(y) * size_t(edge) + size_t(std::clamp(x, 0, edge - 1))];
            }
            for (int x = 0; x < edge; ++x) {
                tmp[size_t(y) * size_t(edge) + size_t(x)] = sum / (2 * radius + 1);
                sum += mask[size_t(y) * size_t(edge) + size_t(std::clamp(x + radius + 1, 0, edge - 1))] - mask[size_t(y) * size_t(edge) + size_t(std::clamp(x - radius, 0, edge - 1))];
            }
        }
        for (int x = 0; x < edge; ++x) {
            float sum = 0;
            for (int y = -radius; y <= radius; ++y) {
                sum += tmp[size_t(std::clamp(y, 0, edge - 1)) * size_t(edge) + size_t(x)];
            }
            for (int y = 0; y < edge; ++y) {
                mask[size_t(y) * size_t(edge) + size_t(x)] = sum / (2 * radius + 1);
                sum += tmp[size_t(std::clamp(y + radius + 1, 0, edge - 1)) * size_t(edge) + size_t(x)] - tmp[size_t(std::clamp(y - radius, 0, edge - 1)) * size_t(edge) + size_t(x)];
            }
        }
    }
    QImage out(edge, edge, QImage::Format_RGBA8888);
    for (int y = 0; y < edge; ++y) {
        uchar *line = out.scanLine(y);
        for (int x = 0; x < edge; ++x) {
            const float fx = (x + 0.5f) / edge - 0.5f, fy = (y + 0.5f) / edge - 0.5f;
            const float vignette = std::clamp(1.0f - (std::sqrt(fx * fx + fy * fy) - 0.36f) / 0.14f, 0.0f, 1.0f);
            const int a = std::clamp(int(mask[size_t(y) * size_t(edge) + size_t(x)] * 0.55f * vignette * 255.0f + 0.5f), 0, 255);
            line[x * 4] = 0;
            line[x * 4 + 1] = 0;
            line[x * 4 + 2] = 0;
            line[x * 4 + 3] = uchar(a);
        }
    }
    return out;
}

QImage studioProbe(int width, int height)
{
    QImage out(width, height, QImage::Format_RGBA32FPx4);
    struct Box {
        float azimuth, elevation, size, power;
    };
    const Box boxes[] = {{-0.75f, 0.55f, 0.42f, 9.0f}, {2.2f, 0.35f, 0.5f, 3.5f}, {0.9f, 1.35f, 0.5f, 5.0f}, {3.3f, 0.15f, 0.35f, 2.0f}};
    for (int y = 0; y < height; ++y) {
        float *line = reinterpret_cast<float *>(out.scanLine(y));
        const float theta = (y + 0.5f) / height * float(M_PI);
        const float elevation = float(M_PI) / 2 - theta;
        for (int x = 0; x < width; ++x) {
            const float azimuth = (x + 0.5f) / width * 2.0f * float(M_PI) - float(M_PI);
            float v;
            if (elevation > 0) {
                v = 0.55f + 0.45f * std::sin(elevation);
            } else {
                v = 0.32f + 0.18f * std::exp(elevation * 6.0f);
            }
            const QVector3D d(std::cos(elevation) * std::sin(azimuth), std::sin(elevation), std::cos(elevation) * std::cos(azimuth));
            for (const Box &b : boxes) {
                const QVector3D c(std::cos(b.elevation) * std::sin(b.azimuth), std::sin(b.elevation), std::cos(b.elevation) * std::cos(b.azimuth));
                const float angle = std::acos(std::clamp(QVector3D::dotProduct(d, c), -1.0f, 1.0f));
                const float t = std::clamp((b.size - angle) / (b.size * 0.45f), 0.0f, 1.0f);
                v += b.power * t * t * (3 - 2 * t);
            }
            line[x * 4] = v;
            line[x * 4 + 1] = v * 0.99f;
            line[x * 4 + 2] = v * 0.97f;
            line[x * 4 + 3] = 1.0f;
        }
    }
    return out;
}
}
