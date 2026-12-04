// gnss-tx command line options, validation and small formatting helpers.
#pragma once

#include <cstdint>
#include <optional>
#include <stdexcept>
#include <string>
#include <vector>

namespace gnss_tx {

// Thrown for malformed command lines (exit code 2).
class UsageError : public std::runtime_error {
public:
    using std::runtime_error::runtime_error;
};

struct Options {
    std::string driver = "uhd";
    std::string args = "serial=2548123";
    std::string file;
    std::string follow_dir;
    /// Optional live-control file (M12-1): one `gain=<dB>` line, polled off the
    /// UHD send path and applied through SdrSink::set_tx_gain().
    std::string control_file;
    double rate = 5'000'000.0;
    double freq = 1'575'420'000.0;
    double gain = 0.0;
    double bandwidth = 5'000'000.0;
    double duration = 30.0;
    double start_delay = 3.0;
    double mcr = 0.0;  // 0 = leave the UHD default master clock rate
    std::size_t channel = 0;  // B210 TX channel (0 = TX/RX A, 1 = TX/RX B)
    // UHD USB3 framing.  send_frame_size is in BYTES (not samples): 8192 B
    // covers the B210 maximum of 2040 sc16 samples (2040*4 + 16 B CHDR = 8176).
    std::size_t send_frame_bytes = 8192;
    std::size_t num_send_frames = 512;
    bool tx = false;
    bool loop = false;
    /// Opt-in UHD real-time scheduling.  Off by default: SCHED_FIFO(99) on a
    /// small board can starve the USB/kernel threads that feed the TX stream.
    bool realtime_priority = false;
    bool dry_run = true;
    bool help = false;
};

Options parse_options(int argc, char** argv);

// Static checks that do not require a device. Throws UsageError.
void validate_options(const Options& opts);

// Non-fatal advice (e.g. gain above the local 10 dB guideline).
std::vector<std::string> option_warnings(const Options& opts);

// Parses "serial=2548123,type=b200" style UHD args.
bool args_has_serial(const std::string& args, std::string* serial);
bool serial_is_whitelisted(const std::string& serial);

std::string usage_text();

/// Parses one control-file line (`gain=65.5`, tolerant to spaces/case).
/// Returns std::nullopt for blank/comment/unknown lines.
std::optional<double> parse_gain_command(const std::string& line);

/// Clamps a requested TX gain into the B210-supported range [0.0, 89.75].
double clamp_tx_gain(double gain_db);

std::string format_count(std::uint64_t value);
std::string format_hz(double hz);
std::string format_sps(double sps);
std::string format_seconds(double seconds);

}  // namespace gnss_tx
