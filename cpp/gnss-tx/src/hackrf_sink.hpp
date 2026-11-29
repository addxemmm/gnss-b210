// HackRF One transmit sink (optional, requires libhackrf at build time).
#pragma once

#include "sdr_sink.hpp"

#include <cstddef>
#include <cstdint>
#include <vector>

struct hackrf_device;

namespace gnss_tx {

class HackrfSink final : public SdrSink {
public:
    explicit HackrfSink(const Options& opts);
    ~HackrfSink() override;

    const char* driver_name() const override { return "hackrf"; }
    SdrDriverCapabilities capabilities() const override;

    void configure() override;
    TxStats run(SampleSource& src, std::uint64_t target_samples,
                const std::atomic<bool>& stop) override;

private:
    const Options& opts_;
    hackrf_device* device_ = nullptr;
    std::vector<std::int8_t> buffer_;
};

}  // namespace gnss_tx
