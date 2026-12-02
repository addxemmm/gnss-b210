// IQ16 sample sources: a regular file, or a directory that is filled while
// transmitting (live / continuous mode).
#pragma once

#include <atomic>
#include <complex>
#include <condition_variable>
#include <cstddef>
#include <cstdint>
#include <deque>
#include <fstream>
#include <mutex>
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
///
/// All filesystem work (stat/open/read/remove) happens on a dedicated prefetch
/// thread that feeds a fixed-size bounded ring buffer.  `read()` is called from
/// the UHD transmit thread and only copies from that buffer: no stat(), no
/// open(), no thread construction and no blocking filesystem call can ever run
/// on the real-time path.
class FollowDir : public SampleSource {
public:
    /// 24 MiB ring: ~0.29 s of headroom at 20.46 Msps (81.8 MB/s).
    static constexpr std::size_t kDefaultRingBytes = 24u * 1024u * 1024u;

    FollowDir(std::string dir, const std::atomic<bool>& stop,
              std::size_t ring_bytes = kDefaultRingBytes);    ~FollowDir() override;

    FollowDir(const FollowDir&) = delete;
    FollowDir& operator=(const FollowDir&) = delete;

    const std::string& dir() const { return dir_; }

    std::size_t read(std::complex<std::int16_t>* dst, std::size_t max_samples) override;

    /// Number of chunks fully consumed (diagnostics / tests).
    std::uint64_t chunks_consumed() const { return chunks_consumed_.load(); }

private:
    void producer_loop();
    void reaper_loop();
    void enqueue_retire(const std::string& path);
    void push_samples(const std::complex<std::int16_t>* src, std::size_t count);

    std::string dir_;
    const std::atomic<bool>& stop_;
    std::thread producer_;
    std::thread reaper_;
    std::mutex mutex_;
    std::condition_variable data_cv_;
    std::condition_variable space_cv_;
    std::mutex reaper_mutex_;
    std::condition_variable reaper_cv_;
    std::deque<std::string> retire_queue_;
    bool reaper_stopping_ = false;
    std::vector<std::complex<std::int16_t>> ring_;
    std::size_t head_ = 0;
    std::size_t tail_ = 0;
    std::size_t fill_ = 0;
    bool producer_done_ = false;
    bool stopping_ = false;
    std::atomic<std::uint64_t> chunks_consumed_{0};
};

/// Ring size that buffers at least ~3 s of samples at `rate`: 5 Msps needs
/// 60 MB, 20.46 Msps needs 245 MB.  Clamped to [16 MiB, 512 MiB] so a page
/// reclaim or tmpfs-allocation stall cannot drain the real-time path.
std::size_t follow_dir_ring_bytes(double rate);

}  // namespace gnss_tx
