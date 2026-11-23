// UHD B210 TX device setup and streaming loop.
#pragma once

#include <atomic>
#include <complex>
#include <cstddef>
#include <cstdint>
#include <vector>

#include <uhd/types/metadata.hpp>
#include <uhd/usrp/multi_usrp.hpp>

namespace gnss_tx {

struct Options;
class SampleSource;

struct TxStats {
    std::uint64_t samples_sent = 0;
    std::uint64_t underflows = 0;
    std::uint64_t async_errors = 0;
    std::uint64_t send_timeouts = 0;
    bool interrupted = false;
    bool completed = false;
};

class TxEngine {
public:
    explicit TxEngine(const Options& opts);

    // Opens the USRP, applies the requested settings and creates the TX stream.
    void configure();

    // Sends target_samples samples from src. Stops early when stop is set.
    TxStats run(SampleSource& src, std::uint64_t target_samples,
                const std::atomic<bool>& stop);

private:
    const Options& opts_;
    uhd::usrp::multi_usrp::sptr usrp_;
    uhd::tx_streamer::sptr tx_stream_;
    std::size_t max_samps_ = 0;
    std::vector<std::complex<std::int16_t>> buffer_;
    uhd::tx_metadata_t metadata_;
};

}  // namespace gnss_tx
