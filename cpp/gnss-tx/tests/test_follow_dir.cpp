#include "iq_file.hpp"

#include <atomic>
#include <complex>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace {

void write_chunk(const std::filesystem::path& path, std::uint64_t start, std::size_t count) {
    std::ofstream out(path, std::ios::binary);
    for (std::size_t i = 0; i < count; ++i) {
        const std::uint64_t n = start + i;
        const std::int16_t iq[2] = {static_cast<std::int16_t>(n & 0x7fff),
                                    static_cast<std::int16_t>(-(n & 0x7fff))};
        out.write(reinterpret_cast<const char*>(iq), sizeof(iq));
    }
}

}  // namespace

int main() {
    const auto dir = std::filesystem::temp_directory_path() / "gnss_tx_follow_dir_test";
    std::error_code ec;
    std::filesystem::remove_all(dir, ec);
    std::filesystem::create_directories(dir);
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
        for (std::size_t i = 0; i < got; ++i) {
            const auto expected = static_cast<std::int16_t>((seen + i) & 0x7fff);
            if (buffer[i].real() != expected || buffer[i].imag() != -expected) {
                std::cerr << "sample mismatch at " << (seen + i) << "\n";
                return 1;
            }
        }
        seen += got;
    }
    std::filesystem::remove_all(dir, ec);
    if (seen != kChunk * 2) {
        std::cerr << "expected " << kChunk * 2 << " samples, got " << seen << "\n";
        return 1;
    }
    std::cout << "follow_dir: " << seen << " samples across chunks\n";
    return 0;
}
