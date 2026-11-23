// IQ16 file reader: interleaved int16 little-endian I/Q pairs.
#pragma once

#include <complex>
#include <cstddef>
#include <cstdint>
#include <fstream>
#include <string>

namespace gnss_tx {

struct IqFileInfo {
    std::string path;
    std::uint64_t bytes = 0;
    std::uint64_t int16_values = 0;
    std::uint64_t samples = 0;
    std::complex<std::int16_t> first_sample{0, 0};
};

class IqFile {
public:
    // Validates the file (exists, regular, non-empty, even int16 count,
    // whole I/Q pairs) and reads the first sample. Throws std::runtime_error.
    explicit IqFile(const std::string& path);

    const IqFileInfo& info() const { return info_; }

    // Reads up to max_samples complex samples. Returns 0 at end of file when
    // loop is false. When loop is true the file is rewound at end of file.
    std::size_t read(std::complex<std::int16_t>* dst, std::size_t max_samples, bool loop);

private:
    void rewind();

    std::ifstream in_;
    IqFileInfo info_;
};

}  // namespace gnss_tx
