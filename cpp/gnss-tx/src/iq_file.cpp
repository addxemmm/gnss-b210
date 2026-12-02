#include "iq_file.hpp"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <deque>
#include <filesystem>
#include <stdexcept>
#include <system_error>

#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#error "IQ16 input is little-endian; big-endian hosts are not supported"
#endif

namespace gnss_tx {
namespace {

static_assert(sizeof(std::complex<std::int16_t>) == 4,
              "IQ16 expects a 4-byte interleaved I/Q sample");

constexpr std::uint64_t kComplexSampleBytes =
    static_cast<std::uint64_t>(sizeof(std::complex<std::int16_t>));

// Producer-side read block. 256 KiB keeps syscalls bounded while the ring
// buffer supplies the real jitter absorption.
constexpr std::size_t kReadBlockSamples = 64u * 1024u;

// How long the producer waits for the next chunk file before polling again.
constexpr std::chrono::milliseconds kChunkPollInterval{10};

std::string quote_path(const std::string& path) {
    return "'" + path + "'";
}

std::string chunk_name(std::uint64_t seq) {
    char buffer[32];
    std::snprintf(buffer, sizeof(buffer), "chunk_%06llu.iq",
                  static_cast<unsigned long long>(seq));
    return std::string(buffer);
}

}  // namespace

IqFile::IqFile(const std::string& path, bool loop) : loop_(loop) {
    std::error_code ec;
    if (!std::filesystem::exists(path, ec) || ec) {
        throw std::runtime_error("input file does not exist: " + quote_path(path));
    }
    if (!std::filesystem::is_regular_file(path, ec) || ec) {
        throw std::runtime_error("input path is not a regular file: " + quote_path(path));
    }

    const std::uintmax_t raw_size = std::filesystem::file_size(path, ec);
    if (ec) {
        throw std::runtime_error("cannot read size of input file " + quote_path(path) + ": " +
                                 ec.message());
    }
    if (raw_size == 0) {
        throw std::runtime_error("input file is empty: " + quote_path(path));
    }
    if (raw_size % 2 != 0) {
        throw std::runtime_error("input file has an odd number of int16 values: " +
                                 quote_path(path));
    }
    if (raw_size % kComplexSampleBytes != 0) {
        throw std::runtime_error("input file does not contain whole I/Q pairs (expected a "
                                 "multiple of 4 bytes): " + quote_path(path));
    }

    info_.path = path;
    info_.bytes = static_cast<std::uint64_t>(raw_size);
    info_.int16_values = info_.bytes / 2;
    info_.samples = info_.bytes / kComplexSampleBytes;

    in_.open(path, std::ios::binary);
    if (!in_) {
        throw std::runtime_error("cannot open input file: " + quote_path(path));
    }

    // Header sanity read: the first I/Q pair.
    std::int16_t header[2] = {0, 0};
    in_.read(reinterpret_cast<char*>(header), sizeof(header));
    if (in_.gcount() != static_cast<std::streamsize>(sizeof(header))) {
        throw std::runtime_error("cannot read the I/Q header from: " + quote_path(path));
    }
    info_.first_sample =
        std::complex<std::int16_t>(header[0], header[1]);

    rewind();
    if (!in_) {
        throw std::runtime_error("cannot rewind input file: " + quote_path(path));
    }
}

void IqFile::rewind() {
    in_.clear();
    in_.seekg(0, std::ios::beg);
}

std::size_t IqFile::read(std::complex<std::int16_t>* dst, std::size_t max_samples) {
    if (max_samples == 0) {
        return 0;
    }

    const std::size_t bytes = max_samples * sizeof(std::complex<std::int16_t>);
    in_.read(reinterpret_cast<char*>(dst), static_cast<std::streamsize>(bytes));
    std::streamsize got = in_.gcount();

    if (got <= 0 && loop_) {
        rewind();
        in_.read(reinterpret_cast<char*>(dst), static_cast<std::streamsize>(bytes));
        got = in_.gcount();
    }

    if (got <= 0) {
        in_.clear();
        return 0;
    }
    return static_cast<std::size_t>(got) / sizeof(std::complex<std::int16_t>);
}

std::size_t follow_dir_ring_bytes(double rate) {
    constexpr std::size_t kMinRingBytes = 16u * 1024u * 1024u;
    // 3 s of headroom absorbs the multi-hundred-millisecond stalls seen while
    // the generator writes a 2.4 GB chunk into /dev/shm (tmpfs page allocation
    // + reclaim).  0.75 s was not enough: live 20.46 Msps still underflowed
    // even though a pre-written chunk played with uf=0.
    constexpr std::size_t kMaxRingBytes = 512u * 1024u * 1024u;
    const double bytes_per_second = rate * static_cast<double>(kComplexSampleBytes);
    const double target = bytes_per_second * 3.0;
    if (!(target > 0.0)) {
        return FollowDir::kDefaultRingBytes;
    }
    const std::size_t wanted = static_cast<std::size_t>(target);
    return std::clamp<std::size_t>(wanted, kMinRingBytes, kMaxRingBytes);
}

FollowDir::FollowDir(std::string dir, const std::atomic<bool>& stop, std::size_t ring_bytes)
    : dir_(std::move(dir)), stop_(stop) {
    std::error_code ec;
    if (!std::filesystem::is_directory(dir_, ec) || ec) {
        throw std::runtime_error("follow directory does not exist: " + quote_path(dir_));
    }
    if (ring_bytes < 4u * 1024u * 1024u) {
        ring_bytes = 4u * 1024u * 1024u;
    }
    ring_.assign(ring_bytes / sizeof(std::complex<std::int16_t>),
                 std::complex<std::int16_t>(0, 0));
    reaper_ = std::thread([this]() { reaper_loop(); });
    producer_ = std::thread([this]() { producer_loop(); });
}

FollowDir::~FollowDir() {
    {
        std::lock_guard<std::mutex> lock(mutex_);
        stopping_ = true;
    }
    data_cv_.notify_all();
    space_cv_.notify_all();
    if (producer_.joinable()) {
        producer_.join();
    }
    {
        std::lock_guard<std::mutex> lock(reaper_mutex_);
        reaper_stopping_ = true;
    }
    reaper_cv_.notify_all();
    if (reaper_.joinable()) {
        reaper_.join();
    }
}

void FollowDir::enqueue_retire(const std::string& path) {
    {
        std::lock_guard<std::mutex> lock(reaper_mutex_);
        retire_queue_.push_back(path);
    }
    reaper_cv_.notify_one();
}

void FollowDir::reaper_loop() {
    // Removing a multi-GB tmpfs chunk takes hundreds of milliseconds.  Doing it
    // here (never on the prefetch thread) keeps chunk transitions seamless.
    for (;;) {
        std::string path;
        {
            std::unique_lock<std::mutex> lock(reaper_mutex_);
            reaper_cv_.wait(lock, [&]() {
                return reaper_stopping_ || !retire_queue_.empty();
            });
            if (retire_queue_.empty()) {
                if (reaper_stopping_) {
                    break;
                }
                continue;
            }
            path = std::move(retire_queue_.front());
            retire_queue_.pop_front();
        }
        std::error_code ec;
        // Recycle the consumed chunk instead of unlinking it: the backend's
        // live generator rewrites these files in place, so tmpfs keeps their
        // pages allocated (a fresh multi-GB allocation during TX underflows).
        const std::filesystem::path source{path};
        const std::filesystem::path pool =
            std::filesystem::path(dir_) / "free";
        std::filesystem::create_directories(pool, ec);
        if (!ec) {
            std::filesystem::rename(source, pool / source.filename(), ec);
        }
        if (ec) {
            std::error_code remove_ec;
            std::filesystem::remove(source, remove_ec);
        }
    }
}

void FollowDir::push_samples(const std::complex<std::int16_t>* src, std::size_t count) {
    std::unique_lock<std::mutex> lock(mutex_);
    std::size_t remaining = count;
    while (remaining > 0) {
        space_cv_.wait(lock, [&]() {
            return stopping_ || stop_.load() || fill_ < ring_.size();
        });
        if (stopping_ || stop_.load()) {
            return;
        }
        const std::size_t free = ring_.size() - fill_;
        const std::size_t batch = std::min(remaining, free);
        const std::size_t first = std::min(batch, ring_.size() - head_);
        std::memcpy(ring_.data() + head_, src, first * sizeof(ring_[0]));
        if (batch > first) {
            std::memcpy(ring_.data(), src + first, (batch - first) * sizeof(ring_[0]));
        }
        head_ = (head_ + batch) % ring_.size();
        fill_ += batch;
        src += batch;
        remaining -= batch;
        lock.unlock();
        data_cv_.notify_one();
        lock.lock();
    }
}

void FollowDir::producer_loop() {
    std::uint64_t seq = 1;  // next chunk number to open
    std::vector<std::complex<std::int16_t>> block(kReadBlockSamples);
    std::ifstream in;
    std::string current_path;
    std::ifstream next_in;
    std::string next_path;

    auto stopping = [&]() {
        if (stop_.load()) {
            return true;
        }
        std::lock_guard<std::mutex> lock(mutex_);
        return stopping_;
    };

    while (!stopping()) {
        if (!in.is_open()) {
            const std::filesystem::path path =
                std::filesystem::path(dir_) / chunk_name(seq);
            std::error_code ec;
            if (!std::filesystem::exists(path, ec) || ec) {
                std::this_thread::sleep_for(kChunkPollInterval);
                continue;
            }
            in.open(path, std::ios::binary);
            if (!in) {
                std::this_thread::sleep_for(kChunkPollInterval);
                continue;
            }
            current_path = path.string();
            ++seq;
        }

        // Pre-open the next chunk while the current one is still draining so a
        // chunk boundary is a stream swap rather than an open() stall.
        if (!next_in.is_open()) {
            const std::filesystem::path candidate =
                std::filesystem::path(dir_) / chunk_name(seq);
            std::error_code next_ec;
            if (std::filesystem::exists(candidate, next_ec) && !next_ec) {
                next_in.open(candidate, std::ios::binary);
                if (next_in) {
                    next_path = candidate.string();
                }
            }
        }

        in.read(reinterpret_cast<char*>(block.data()),
                static_cast<std::streamsize>(block.size() * sizeof(block[0])));
        const std::streamsize got = in.gcount();
        if (got > 0) {
            const std::size_t whole =
                static_cast<std::size_t>(got) / sizeof(block[0]);
            const std::size_t leftover =
                static_cast<std::size_t>(got) % sizeof(block[0]);
            if (leftover != 0) {
                // Keep the byte offset so the next read re-aligns on an I/Q pair.
                in.clear();
                in.seekg(-static_cast<std::streamoff>(leftover), std::ios::cur);
            }
            if (whole > 0) {
                push_samples(block.data(), whole);
            }
            if (leftover != 0 && whole == 0) {
                // Only an incomplete I/Q pair is left at the end of the chunk.
                in.clear();
            } else {
                continue;
            }
        }

        // End of the current chunk: hand the file to the reaper thread and move
        // straight to the next chunk (pre-opened when available).
        in.clear();
        if (in.is_open()) {
            in.close();
        }
        if (!current_path.empty()) {
            enqueue_retire(current_path);
            chunks_consumed_.fetch_add(1);
            current_path.clear();
        }
        if (next_in.is_open()) {
            in = std::move(next_in);
            next_in = std::ifstream();
            current_path = next_path;
            next_path.clear();
            ++seq;
        }
    }

    if (in.is_open()) {
        in.close();
    }
    if (next_in.is_open()) {
        next_in.close();
    }
    if (!current_path.empty()) {
        enqueue_retire(current_path);
    }
    if (!next_path.empty()) {
        enqueue_retire(next_path);
    }

    {
        std::lock_guard<std::mutex> lock(mutex_);
        producer_done_ = true;
    }
    data_cv_.notify_all();
}

std::size_t FollowDir::read(std::complex<std::int16_t>* dst, std::size_t max_samples) {
    if (max_samples == 0) {
        return 0;
    }

    std::unique_lock<std::mutex> lock(mutex_);
    data_cv_.wait(lock, [&]() {
        return fill_ > 0 || producer_done_ || stopping_ || stop_.load();
    });
    if (fill_ == 0 || stop_.load()) {
        return 0;
    }

    const std::size_t count = std::min(max_samples, fill_);
    const std::size_t first = std::min(count, ring_.size() - tail_);
    std::memcpy(dst, ring_.data() + tail_, first * sizeof(ring_[0]));
    if (count > first) {
        std::memcpy(dst + first, ring_.data(), (count - first) * sizeof(ring_[0]));
    }
    tail_ = (tail_ + count) % ring_.size();
    fill_ -= count;
    lock.unlock();
    space_cv_.notify_one();
    return count;
}

}  // namespace gnss_tx
