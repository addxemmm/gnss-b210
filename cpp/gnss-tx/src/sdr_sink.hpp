// Abstract SDR transmit sink interface, driver capabilities, and factory.
#pragma once

#include <atomic>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace gnss_tx {

struct Options;
class SampleSource;

struct TxStats {
    std::uint64_t samples_sent = 0;
    std::uint64_t underflows = 0;
    std::uint64_t async_errors = 0;
    std::uint64_t send_timeouts = 0;
    // send() returning 0 while the timed burst is still waiting for its
    // `start_delay` to elapse.  Distinct from steady-state USB3 stalls.
    std::uint64_t startup_timeouts = 0;
    bool interrupted = false;
    bool completed = false;
};

// True while a timed burst has not started yet: with `start_delay_s > 0`, the
// first send()s block until hardware time reaches the burst start, so a 0-byte
// progress timeout before `start_delay_s + send_timeout_s` is expected.
bool is_startup_timeout_window(double elapsed_s, double start_delay_s,
                               double send_timeout_s);

// Attributes one send() timeout to startup_timeouts or send_timeouts.
void record_send_timeout(TxStats& stats, double elapsed_s, double start_delay_s,
                         double send_timeout_s);

struct SdrDriverCapabilities {
    std::string name;
    bool implemented = false;
    double min_freq_hz = 0.0;
    double max_freq_hz = 0.0;
    double min_rate_sps = 0.0;
    double max_rate_sps = 0.0;
    double min_bandwidth_hz = 0.0;
    double max_bandwidth_hz = 0.0;
    double min_gain_db = 0.0;
    double max_gain_db = 0.0;
    std::size_t tx_channels = 1;
    bool shared_tx_lo = true;
    bool supports_timed_tx = false;
};

class SdrSink {
public:
    virtual ~SdrSink() = default;

    virtual const char* driver_name() const = 0;
    virtual SdrDriverCapabilities capabilities() const = 0;

    // Opens the SDR device, verifies safety/hardware identity, applies RF
    // parameters, and prepares the TX stream.
    virtual void configure() = 0;

    // Streams up to target_samples samples from src. Stops early when stop is
    // asserted or when src returns 0 samples.
    virtual TxStats run(SampleSource& src, std::uint64_t target_samples,
                        const std::atomic<bool>& stop) = 0;

    // Live gain change while streaming (M12-1).  Drivers that cannot change
    // gain at runtime keep the default no-op and return false.
    virtual bool set_tx_gain(double gain_db) {
        (void)gain_db;
        return false;
    }
};

// Returns true if driver is implemented and active (currently "uhd").
bool is_active_driver(const std::string& driver);

// Returns true if driver is a known planned driver (e.g. "hackrf", "bladerf",
// "pluto", "limesdr", "uhd_x310").
bool is_planned_driver(const std::string& driver);

// Lists active and planned driver identifiers.
const std::vector<std::string>& active_driver_names();
const std::vector<std::string>& planned_driver_names();
std::string format_driver_list(const std::vector<std::string>& drivers);

// Constructs the requested SdrSink implementation. Throws std::runtime_error
// with active and planned driver details if opts.driver is unsupported.
std::unique_ptr<SdrSink> create_sdr_sink(const Options& opts);

}  // namespace gnss_tx
