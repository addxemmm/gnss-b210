#include "iq_file.hpp"

#include <chrono>
#include <cstdio>
#include <filesystem>
#include <stdexcept>
#include <thread>

#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#error "IQ16 input is little-endian; big-endian hosts are not supported"
#endif

namespace gnss_tx {
namespace {

static_assert(sizeof(std::complex<std::int16_t>) == 4,
              "IQ16 expects a 4-byte interleaved I/Q sample");

constexpr std::uint64_t kComplexSampleBytes =
    static_cast<std::uint64_t>(sizeof(std::complex<std::int16_t>));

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

FollowDir::FollowDir(std::string dir, const std::atomic<bool>& stop)
    : dir_(std::move(dir)), stop_(stop) {
    std::error_code ec;
    if (!std::filesystem::is_directory(dir_, ec) || ec) {
        throw std::runtime_error("follow directory does not exist: " + quote_path(dir_));
    }
}

FollowDir::~FollowDir() {
    if (next_in_.is_open()) {
        next_in_.close();
        next_in_.clear();
    }
    if (in_.is_open()) {
        in_.close();
        in_.clear();
    }
    if (!current_.empty()) {
        std::error_code ec;
        std::filesystem::remove(current_, ec);
        current_.clear();
    }
    join_unlink_threads();
}

void FollowDir::join_unlink_threads() noexcept {
    for (std::thread& thread : unlink_threads_) {
        if (thread.joinable()) {
            try {
                thread.join();
            } catch (...) {
            }
        }
    }
    unlink_threads_.clear();
}

std::size_t FollowDir::read(std::complex<std::int16_t>* dst, std::size_t max_samples) {
    if (max_samples == 0) {
        return 0;
    }

    const std::size_t bytes = max_samples * sizeof(std::complex<std::int16_t>);
    while (!stop_.load()) {
        if (!in_.is_open()) {
            const std::filesystem::path path =
                std::filesystem::path(dir_) / chunk_name(next_seq_);
            std::error_code ec;
            if (!std::filesystem::exists(path, ec) || ec) {
                std::this_thread::sleep_for(std::chrono::milliseconds(20));
                continue;
            }
            in_.open(path, std::ios::binary);
            if (!in_) {
                std::this_thread::sleep_for(std::chrono::milliseconds(20));
                continue;
            }
            current_ = path.string();
        }

        // Warm the next chunk handle while this one is still draining, so the
        // chunk boundary is a stream swap instead of an open() stall.
        if (!next_in_.is_open()) {
            const std::filesystem::path next_path =
                std::filesystem::path(dir_) / chunk_name(next_seq_ + 1);
            std::error_code next_ec;
            if (std::filesystem::exists(next_path, next_ec) && !next_ec) {
                next_in_.open(next_path, std::ios::binary);
                if (next_in_) {
                    next_path_ = next_path.string();
                }
            }
        }

        in_.read(reinterpret_cast<char*>(dst), static_cast<std::streamsize>(bytes));
        const std::streamsize got = in_.gcount();
        if (got > 0) {
            const std::size_t whole =
                static_cast<std::size_t>(got) / sizeof(std::complex<std::int16_t>);
            const std::size_t leftover =
                static_cast<std::size_t>(got) % sizeof(std::complex<std::int16_t>);
            if (leftover != 0) {
                // A chunk was being appended; leave the partial sample for the
                // next read so I/Q alignment is never lost.
                in_.clear();
                in_.seekg(-static_cast<std::streamoff>(leftover), std::ios::cur);
            }
            if (whole > 0) {
                return whole;
            }
            std::this_thread::sleep_for(std::chrono::milliseconds(5));
            continue;
        }

        // End of the current chunk: retire it and wait for the next one.
        in_.close();
        in_.clear();
        if (!current_.empty()) {
            // Unlinking a multi-GB tmpfs file can block for milliseconds and
            // starve the USRP.  Offload removal to a tracked background thread
            // while we open the next chunk immediately, reaping older threads
            // periodically so long sessions stay bounded.
            const std::string retired = current_;
            current_.clear();
            if (unlink_threads_.size() >= 8) {
                join_unlink_threads();
            }
            unlink_threads_.emplace_back([retired]() {
                std::error_code ec;
                std::filesystem::remove(retired, ec);
            });
        }
        ++next_seq_;
        if (next_in_.is_open()) {
            in_ = std::move(next_in_);
            next_in_.clear();
            current_ = next_path_;
            next_path_.clear();
            continue;
        }
    }
    return 0;
}

}  // namespace gnss_tx
