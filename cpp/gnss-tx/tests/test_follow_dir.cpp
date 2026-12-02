#include "iq_file.hpp"

#include <atomic>
#include <chrono>
#include <complex>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <thread>
#include <vector>

namespace {

std::filesystem::path make_temp_dir(const std::string& name) {
    const auto dir = std::filesystem::temp_directory_path() / name;
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::filesystem::create_directories(dir);
    return dir;
}

void write_chunk(const std::filesystem::path& path, std::uint64_t start, std::size_t count,
                 std::size_t trailing_garbage_bytes = 0) {
    std::ofstream out(path, std::ios::binary);
    std::vector<char> block(count * 4 + trailing_garbage_bytes, 0);
    for (std::size_t i = 0; i < count; ++i) {
        const std::uint64_t n = start + i;
        const std::int16_t iq[2] = {static_cast<std::int16_t>(n & 0x7fff),
                                    static_cast<std::int16_t>(-(n & 0x7fff))};
        std::memcpy(block.data() + i * 4, iq, 4);
    }
    out.write(block.data(), static_cast<std::streamsize>(block.size()));
}

std::string chunk_path_name(std::size_t zero_based_index) {
    char buffer[32];
    std::snprintf(buffer, sizeof(buffer), "chunk_%06zu.iq", zero_based_index + 1);
    return std::string(buffer);
}

bool wait_chunks(const gnss_tx::FollowDir& source, std::uint64_t expected,
                 std::chrono::milliseconds timeout = std::chrono::milliseconds(2000)) {
    const auto deadline = std::chrono::steady_clock::now() + timeout;
    while (source.chunks_consumed() < expected) {
        if (std::chrono::steady_clock::now() > deadline) {
            return false;
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    return true;
}

bool check_samples(const std::vector<std::complex<std::int16_t>>& buffer, std::size_t got,
                   std::uint64_t seen) {
    for (std::size_t i = 0; i < got; ++i) {
        const auto expected = static_cast<std::int16_t>((seen + i) & 0x7fff);
        if (buffer[i].real() != expected || buffer[i].imag() != -expected) {
            std::cerr << "sample mismatch at " << (seen + i) << "\n";
            return false;
        }
    }
    return true;
}

/// Two small chunks with a consumer buffer that straddles the chunk boundary
/// (partial-sample / partial-chunk reads).
int test_small_chunks_cross_boundary() {
    const auto dir = make_temp_dir("gnss_tx_follow_dir_small");
    constexpr std::size_t kChunk = 1000;
    write_chunk(dir / "chunk_000001.iq", 0, kChunk);
    write_chunk(dir / "chunk_000002.iq", kChunk, kChunk);

    std::atomic<bool> stop{false};
    gnss_tx::FollowDir source(dir.string(), stop);
    std::vector<std::complex<std::int16_t>> buffer(600);
    std::uint64_t seen = 0;
    while (seen < kChunk * 2) {
        const std::size_t got = source.read(buffer.data(), buffer.size());
        if (got == 0) {
            break;
        }
        if (!check_samples(buffer, got, seen)) {
            return 1;
        }
        seen += got;
    }
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    if (seen != kChunk * 2) {
        std::cerr << "small: expected " << kChunk * 2 << " samples, got " << seen << "\n";
        return 1;
    }
    if (!wait_chunks(source, 2) || source.chunks_consumed() != 2) {
        std::cerr << "small: expected 2 consumed chunks, got " << source.chunks_consumed()
                  << "\n";
        return 1;
    }
    std::cout << "follow_dir small: " << seen << " samples across chunks\n";
    return 0;
}

/// 4 x 6 MiB chunks consumed at full speed: exercises the 24 MiB ring under
/// sustained back-pressure (producer and consumer both run flat out).
int test_high_speed_multi_chunk() {
    const auto dir = make_temp_dir("gnss_tx_follow_dir_large");
    constexpr std::size_t kSamplesPerChunk = 1536u * 1024u;  // 6 MiB
    constexpr std::size_t kChunks = 4;
    for (std::size_t c = 0; c < kChunks; ++c) {
        write_chunk(dir / chunk_path_name(c), c * kSamplesPerChunk, kSamplesPerChunk);
    }

    std::atomic<bool> stop{false};
    gnss_tx::FollowDir source(dir.string(), stop);
    std::vector<std::complex<std::int16_t>> buffer(16384);
    std::uint64_t seen = 0;
    const std::uint64_t target = static_cast<std::uint64_t>(kChunks) * kSamplesPerChunk;
    const auto started = std::chrono::steady_clock::now();
    while (seen < target) {
        const std::size_t got = source.read(buffer.data(), buffer.size());
        if (got == 0) {
            break;
        }
        if (!check_samples(buffer, got, seen)) {
            return 1;
        }
        seen += got;
    }
    const double elapsed =
        std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    const double rate = elapsed > 0.0 ? static_cast<double>(seen) / elapsed / 1e6 : 0.0;

    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    if (seen != target) {
        std::cerr << "large: expected " << target << " samples, got " << seen << "\n";
        return 1;
    }
    if (!wait_chunks(source, kChunks) || source.chunks_consumed() != kChunks) {
        std::cerr << "large: expected " << kChunks << " consumed chunks, got "
                  << source.chunks_consumed() << "\n";
        return 1;
    }
    if (rate < 20.0) {
        std::cerr << "large: ring throughput too low (" << rate << " Msps)\n";
        return 1;
    }
    std::cout << "follow_dir large: " << seen << " samples, " << rate << " Msps, "
              << kChunks << " chunks\n";
    return 0;
}

/// A chunk truncated mid-sample (2 extra bytes) must not desynchronise the
/// following chunk nor stall the producer.
int test_half_sample_tail() {
    const auto dir = make_temp_dir("gnss_tx_follow_dir_partial");
    constexpr std::size_t kChunk = 500;
    write_chunk(dir / "chunk_000001.iq", 0, kChunk, 2);
    write_chunk(dir / "chunk_000002.iq", kChunk, kChunk);

    std::atomic<bool> stop{false};
    gnss_tx::FollowDir source(dir.string(), stop);
    std::vector<std::complex<std::int16_t>> buffer(128);
    std::uint64_t seen = 0;
    while (seen < kChunk * 2) {
        const std::size_t got = source.read(buffer.data(), buffer.size());
        if (got == 0) {
            break;
        }
        if (!check_samples(buffer, got, seen)) {
            return 1;
        }
        seen += got;
    }
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    if (seen != kChunk * 2) {
        std::cerr << "partial: expected " << kChunk * 2 << " samples, got " << seen << "\n";
        return 1;
    }
    std::cout << "follow_dir partial: " << seen << " samples, tail dropped\n";
    return 0;
}

/// Destroying the source while the producer is waiting for a missing chunk
/// must stop and join without deadlock; a blocked read() must return 0.
int test_stop_without_deadlock() {
    const auto dir = make_temp_dir("gnss_tx_follow_dir_stop");
    std::atomic<bool> stop{false};
    std::uint64_t got = 1;
    {
        gnss_tx::FollowDir source(dir.string(), stop);
        std::thread reader([&]() {
            std::vector<std::complex<std::int16_t>> buffer(64);
            got = source.read(buffer.data(), buffer.size());
        });
        std::this_thread::sleep_for(std::chrono::milliseconds(80));
        stop.store(true);
        reader.join();
        if (got != 0) {
            std::cerr << "stop: read returned " << got << " with no data\n";
            return 1;
        }
    }  // destructor must not hang
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::cout << "follow_dir stop: clean shutdown\n";
    return 0;
}

}  // namespace

int main() {
    if (test_small_chunks_cross_boundary() != 0) {
        return 1;
    }
    if (test_half_sample_tail() != 0) {
        return 1;
    }
    if (test_high_speed_multi_chunk() != 0) {
        return 1;
    }
    if (test_stop_without_deadlock() != 0) {
        return 1;
    }
    return 0;
}
