#pragma once

#include <QThread>
#include <QtConcurrent/QtConcurrentMap>
#include <algorithm>
#include <atomic>
#include <numeric>
#include <vector>

namespace kp {

template<typename F>
void parallelRange(int count, int grain, F &&fn, const std::atomic<bool> *cancel = nullptr)
{
    if (count <= 0) {
        return;
    }
    const int threads = std::max(1, QThread::idealThreadCount());
    int chunks = std::min(count, threads * 4);
    chunks = std::min(chunks, std::max(1, count / std::max(1, grain)));
    if (chunks <= 1) {
        if (!cancel || !cancel->load(std::memory_order_relaxed)) {
            fn(0, count);
        }
        return;
    }
    std::vector<int> idx(static_cast<size_t>(chunks));
    std::iota(idx.begin(), idx.end(), 0);
    QtConcurrent::blockingMap(idx, [&](int i) {
        if (cancel && cancel->load(std::memory_order_relaxed)) {
            return;
        }
        const int b = static_cast<int>(static_cast<qint64>(count) * i / chunks);
        const int e = static_cast<int>(static_cast<qint64>(count) * (i + 1) / chunks);
        if (e > b) {
            fn(b, e);
        }
    });
}

inline bool cancelled(const std::atomic<bool> *cancel)
{
    return cancel && cancel->load(std::memory_order_relaxed);
}

}
