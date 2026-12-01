// IQ16 sample sources: a regular file, or a directory that is filled while
// transmitting (live / continuous mode).
#pragma once

#include <atomic>
#include <complex>
#include <cstddef>
#include <cstdint>
#include <fstream>
#include <string>
#include <thread>
#include <vector>

namespace gnss_tx {

struct IqFileInfo {
    std::string path;
    std::uint64_t bytes = 0;
    std::uint64_t int16_values = 0;
    std::uint64_t samples = 0;
    std::complex<std::int16_t> first_sample{0, 0};
};

/// Anything that can hand out interleaved IQ16 samples.
class SampleSource {
public:
    virtual ~SampleSource() = default;
    virtual std::size_t read(std::complex<std::int16_t>* dst, std::size_t max_samples) = 0;
};

class IqFile : public SampleSource {
public:
    // Validates the file (exists, regular, non-empty, even int16 count,
    // whole I/Q pairs) and reads the first sample. Throws std::runtime_error.
    explicit IqFile(const std::string& path, bool loop = false);

    const IqFileInfo& info() const { return info_; }

    // Reads up to max_samples complex samples. Returns 0 at end of file when
    // loop is false. When loop is true the file is rewound at end of file.
    std::size_t read(std::complex<std::int16_t>* dst, std::size_t max_samples) override;

private:
    void rewind();

    std::ifstream in_;
    IqFileInfo info_;
    bool loop_ = false;
};

/// Reads `chunk_000001.iq`, `chunk_000002.iq`, ... from a directory, waiting
/// for the next chunk when the producer is behind, and deleting each chunk
/// once it has been fully consumed.  This keeps disk usage bounded and lets a
/// generator thread produce a time-continuous signal indefinitely.
class FollowDir : public SampleSource {
public:
    FollowDir(std::string dir, const std::atomic<bool>& stop);
    ~FollowDir() override;

    FollowDir(const FollowDir&) = delete;
    FollowDir& operator=(const FollowDir&) = delete;

    const std::string& dir() const { return dir_; }

    std::size_t read(std::complex<std::int16_t>* dst, std::size_t max_samples) override;

private:
    void join_unlink_threads() noexcept;

    std::string dir_;
    const std::atomic<bool>& stop_;
    std::ifstream in_;
    std::ifstream next_in_;
    std::string current_;
    std::string next_path_;
    std::uint64_t next_seq_ = 1;
    std::vector<std::thread> unlink_threads_;
};

}  // namespace gnss_tx
