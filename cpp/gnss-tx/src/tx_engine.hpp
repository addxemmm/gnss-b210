// UHD B210 TX device setup and streaming loop.
#pragma once

#include "sdr_sink.hpp"

#include <atomic>
#include <complex>
#include <cstddef>
#include <cstdint>
#include <vector>

#include <uhd/types/metadata.hpp>
#include <uhd/usrp/multi_usrp.hpp>

namespace gnss_tx {

class UhdB210Sink final : public SdrSink {
public:
    explicit UhdB210Sink(const Options& opts);

    const char* driver_name() const override { return "uhd"; }
    SdrDriverCapabilities capabilities() const override;

    // Opens the USRP, verifies hardware serial, applies the requested settings
    // and creates the TX stream.
    void configure() override;

    // Sends target_samples samples from src. Stops early when stop is set.
    TxStats run(SampleSource& src, std::uint64_t target_samples,
                const std::atomic<bool>& stop) override;

    // Live gain change (M12-1): clamps to [0, 89.75] and re-applies on the USRP.
    bool set_tx_gain(double gain_db) override;

private:
    const Options& opts_;
    uhd::usrp::multi_usrp::sptr usrp_;
    uhd::tx_streamer::sptr tx_stream_;
    std::size_t max_samps_ = 0;
    double current_gain_db_ = 0.0;
    std::vector<std::complex<std::int16_t>> buffer_;
    uhd::tx_metadata_t metadata_;
};

}  // namespace gnss_tx
