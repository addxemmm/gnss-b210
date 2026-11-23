#include "iq_file.hpp"

#include <filesystem>
#include <stdexcept>

#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ == __ORDER_BIG_ENDIAN__
#error "IQ16 input is little-endian; big-endian hosts are not supported"
#endif

namespace gnss_tx {
namespace {

static_assert(sizeof(std::complex<std::int16_t>) == 4,
              "IQ16 expects a 4-byte interleaved I/Q sample");

constexpr std::uint64_t kComplexSampleBytes =
    static_cast<std::uint64_t>(sizeof(std::complex<std::int16_t>));

std::string quoted(const std::string& path) {
    return "'" + path + "'";
}

}  // namespace

IqFile::IqFile(const std::string& path) {
    std::error_code ec;
    if (!std::filesystem::exists(path, ec) || ec) {
        throw std::runtime_error("input file does not exist: " + quoted(path));
    }
    if (!std::filesystem::is_regular_file(path, ec) || ec) {
        throw std::runtime_error("input path is not a regular file: " + quoted(path));
    }

    const std::uintmax_t raw_size = std::filesystem::file_size(path, ec);
    if (ec) {
        throw std::runtime_error("cannot read size of input file " + quoted(path) + ": " +
                                 ec.message());
    }
    if (raw_size == 0) {
        throw std::runtime_error("input file is empty: " + quoted(path));
    }
    if (raw_size % 2 != 0) {
        throw std::runtime_error("input file has an odd number of int16 values: " +
                                 quoted(path));
    }
    if (raw_size % kComplexSampleBytes != 0) {
        throw std::runtime_error("input file does not contain whole I/Q pairs (expected a "
                                 "multiple of 4 bytes): " + quoted(path));
    }

    info_.path = path;
    info_.bytes = static_cast<std::uint64_t>(raw_size);
    info_.int16_values = info_.bytes / 2;
    info_.samples = info_.bytes / kComplexSampleBytes;

    in_.open(path, std::ios::binary);
    if (!in_) {
        throw std::runtime_error("cannot open input file: " + quoted(path));
    }

    // Header sanity read: the first I/Q pair.
    std::int16_t header[2] = {0, 0};
    in_.read(reinterpret_cast<char*>(header), sizeof(header));
    if (in_.gcount() != static_cast<std::streamsize>(sizeof(header))) {
        throw std::runtime_error("cannot read the I/Q header from: " + quoted(path));
    }
    info_.first_sample =
        std::complex<std::int16_t>(header[0], header[1]);

    rewind();
    if (!in_) {
        throw std::runtime_error("cannot rewind input file: " + quoted(path));
    }
}

void IqFile::rewind() {
    in_.clear();
    in_.seekg(0, std::ios::beg);
}

std::size_t IqFile::read(std::complex<std::int16_t>* dst, std::size_t max_samples, bool loop) {
    if (max_samples == 0) {
        return 0;
    }

    const std::size_t bytes = max_samples * sizeof(std::complex<std::int16_t>);
    in_.read(reinterpret_cast<char*>(dst), static_cast<std::streamsize>(bytes));
    std::streamsize got = in_.gcount();

    if (got <= 0 && loop) {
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

}  // namespace gnss_tx
