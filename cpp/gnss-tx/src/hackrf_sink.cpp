#include "hackrf_sink.hpp"

#include "hackrf_convert.hpp"
#include "iq_file.hpp"
#include "options.hpp"

#include <algorithm>
#include <stdexcept>

#include <hackrf.h>

namespace gnss_tx {

namespace {
constexpr std::size_t kChunkSamples = 262144;
}

HackrfSink::HackrfSink(const Options& opts) : opts_(opts) {}

HackrfSink::~HackrfSink() {
    if (device_ != nullptr) {
        hackrf_close(device_);
        device_ = nullptr;
    }
}

SdrDriverCapabilities HackrfSink::capabilities() const {
    SdrDriverCapabilities cap;
    cap.name = "Great Scott Gadgets HackRF One";
    cap.implemented = true;
    cap.min_freq_hz = 1'000'000.0;
    cap.max_freq_hz = 6'000'000'000.0;
    cap.min_rate_sps = 2'000'000.0;
    cap.max_rate_sps = 20'000'000.0;
    cap.min_bandwidth_hz = 1'750'000.0;
    cap.max_bandwidth_hz = 20'000'000.0;
    cap.min_gain_db = 0.0;
    cap.max_gain_db = 47.0;
    cap.tx_channels = 1;
    cap.shared_tx_lo = false;
    cap.supports_timed_tx = false;
    return cap;
}

void HackrfSink::configure() {
    if (opts_.channel != 0) {
        throw std::runtime_error("HackRF has one TX channel; use --channel 0");
    }
    if (opts_.freq < capabilities().min_freq_hz || opts_.freq > capabilities().max_freq_hz) {
        throw std::runtime_error("HackRF frequency out of range (1 MHz .. 6 GHz)");
    }
    if (opts_.rate < capabilities().min_rate_sps || opts_.rate > capabilities().max_rate_sps) {
        throw std::runtime_error("HackRF sample rate out of range (2 .. 20 Msps)");
    }
    if (opts_.gain < 0.0 || opts_.gain > capabilities().max_gain_db) {
        throw std::runtime_error("HackRF TX VGA gain out of range (0 .. 47 dB)");
    }

    if (hackrf_init() != HACKRF_SUCCESS) {
        throw std::runtime_error("hackrf_init failed");
    }
    if (hackrf_open(&device_) != HACKRF_SUCCESS || device_ == nullptr) {
        throw std::runtime_error("hackrf_open failed (device busy or missing)");
    }
    if (hackrf_set_sample_rate(device_, opts_.rate) != HACKRF_SUCCESS) {
        throw std::runtime_error("hackrf_set_sample_rate failed");
    }
    const double bw = std::min(capabilities().max_bandwidth_hz,
                               std::max(capabilities().min_bandwidth_hz, opts_.bandwidth));
    if (hackrf_set_baseband_filter_bandwidth(device_, static_cast<std::uint32_t>(bw)) !=
        HACKRF_SUCCESS) {
        throw std::runtime_error("hackrf_set_baseband_filter_bandwidth failed");
    }
    if (hackrf_set_freq(device_, static_cast<std::uint64_t>(opts_.freq)) != HACKRF_SUCCESS) {
        throw std::runtime_error("hackrf_set_freq failed");
    }
    if (hackrf_set_amp_enable(device_, 0) != HACKRF_SUCCESS) {
        throw std::runtime_error("hackrf_set_amp_enable failed");
    }
    if (hackrf_set_tx_vga_gain(device_, static_cast<std::uint32_t>(opts_.gain)) !=
        HACKRF_SUCCESS) {
        throw std::runtime_error("hackrf_set_tx_vga_gain failed");
    }
    buffer_.assign(kChunkSamples * 2, 0);
}

TxStats HackrfSink::run(SampleSource& src, std::uint64_t target_samples,
                        const std::atomic<bool>& stop) {
    TxStats stats;
    if (device_ == nullptr) {
        throw std::runtime_error("HackrfSink::run called before configure()");
    }
    std::vector<std::complex<std::int16_t>> iq(kChunkSamples);
    std::uint64_t remaining = target_samples;
    while (remaining > 0 && !stop.load()) {
        const std::size_t want =
            static_cast<std::size_t>(std::min<std::uint64_t>(remaining, iq.size()));
        const std::size_t got = src.read(iq.data(), want);
        if (got == 0) {
            break;
        }
        convert_sc16_to_sc8(iq.data(), buffer_.data(), got);
        if (hackrf_transfer(device_, reinterpret_cast<std::uint8_t*>(buffer_.data()),
                            static_cast<int>(got * 2)) != HACKRF_SUCCESS) {
            ++stats.async_errors;
            break;
        }
        stats.samples_sent += got;
        remaining -= got;
    }
    stats.interrupted = stop.load();
    stats.completed = remaining == 0;
    return stats;
}

}  // namespace gnss_tx
