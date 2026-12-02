// gnss-tx: stream an IQ16 file to an SDR (active driver: UHD / USRP B210).
//
// Default is dry-run: the input and all parameters are validated, but the
// device is not opened and no RF is emitted. Actual transmission requires
// --tx, GNSS_ALLOW_TX=1 and a whitelisted serial (see docs/SAFETY.md).

#include "iq_file.hpp"
#include "options.hpp"
#include "sdr_sink.hpp"

#include <atomic>
#include <cmath>
#include <csignal>
#include <cstdint>
#include <cstdlib>
#include <iomanip>
#include <iostream>
#include <memory>
#include <string>
#include <utility>

namespace {

std::atomic<bool> g_stop{false};

void on_signal(int) {
    g_stop.store(true);
}

// Samples needed for a duration, clamped to a sane positive value.
std::uint64_t samples_for_duration(double seconds, double rate) {
    const double raw = seconds * rate;
    if (!(raw >= 1.0)) {
        return 1;
    }
    constexpr double kMaxSamples = 9.0e15;  // far below uint64/llround limits
    if (raw > kMaxSamples) {
        throw gnss_tx::UsageError("--duration * --rate is too large");
    }
    return static_cast<std::uint64_t>(std::llround(raw));
}

void print_common_plan(const gnss_tx::Options& opts, const gnss_tx::IqFileInfo& info,
                       std::uint64_t requested_samples, std::uint64_t target_samples) {
    const double file_seconds = static_cast<double>(info.samples) / opts.rate;
    const double requested_seconds = static_cast<double>(requested_samples) / opts.rate;
    const double tx_seconds = static_cast<double>(target_samples) / opts.rate;

    std::cout << "input:\n";
    std::cout << "  file:      " << info.path << "\n";
    std::cout << "  size:      " << gnss_tx::format_count(info.bytes) << " bytes, "
              << gnss_tx::format_count(info.samples) << " complex samples\n";
    std::cout << "  first IQ:  (" << static_cast<int>(info.first_sample.real()) << ", "
              << static_cast<int>(info.first_sample.imag()) << ")\n";
    std::cout << "  file span: " << gnss_tx::format_seconds(file_seconds) << " at "
              << gnss_tx::format_sps(opts.rate) << "\n";

    std::cout << "parameters:\n";
    std::cout << "  driver:    " << opts.driver << "\n";
    std::cout << "  args:      " << opts.args << "\n";
    std::cout << "  channel:   TX" << opts.channel << "\n";
    std::cout << "  rate:      " << gnss_tx::format_sps(opts.rate) << "\n";
    std::cout << "  freq:      " << gnss_tx::format_hz(opts.freq) << "\n";
    std::cout << "  gain:      " << std::fixed << std::setprecision(2) << opts.gain
              << " dB\n";
    std::cout << "  bandwidth: " << gnss_tx::format_hz(opts.bandwidth) << "\n";
    std::cout << "  mcr:       "
              << (opts.mcr > 0.0 ? gnss_tx::format_sps(opts.mcr) : std::string("auto (UHD default)"))
              << "\n";
    std::cout << "  start:     now + " << gnss_tx::format_seconds(opts.start_delay) << "\n";
    std::cout << "  loop:      " << (opts.loop ? "yes" : "no") << "\n";
    std::cout << "  duration:  " << gnss_tx::format_seconds(opts.duration) << " -> "
              << gnss_tx::format_count(requested_samples) << " samples ("
              << gnss_tx::format_seconds(requested_seconds) << ")\n";
    std::cout << "  send:      " << gnss_tx::format_count(target_samples) << " samples ("
              << gnss_tx::format_seconds(tx_seconds) << ")\n";

    if (!opts.loop && info.samples < requested_samples) {
        std::cout << "  note:      file is shorter than --duration; loop disabled, "
                     "sending one pass\n";
    } else if (!opts.loop && info.samples > requested_samples) {
        std::cout << "  note:      --duration is shorter than the file; sending only the "
                     "first pass\n";
    }
}

void print_follow_plan(const gnss_tx::Options& opts, std::uint64_t requested_samples) {
    std::cout << "input:\n";
    std::cout << "  dir:       " << opts.follow_dir << "\n";
    std::cout << "  chunks:    chunk_000001.iq, chunk_000002.iq, ... (deleted after playback)\n";

    std::cout << "parameters:\n";
    std::cout << "  driver:    " << opts.driver << "\n";
    std::cout << "  args:      " << opts.args << "\n";
    std::cout << "  channel:   TX" << opts.channel << "\n";
    std::cout << "  rate:      " << gnss_tx::format_sps(opts.rate) << "\n";
    std::cout << "  freq:      " << gnss_tx::format_hz(opts.freq) << "\n";
    std::cout << "  gain:      " << std::fixed << std::setprecision(2) << opts.gain
              << " dB\n";
    std::cout << "  bandwidth: " << gnss_tx::format_hz(opts.bandwidth) << "\n";
    std::cout << "  mcr:       "
              << (opts.mcr > 0.0 ? gnss_tx::format_sps(opts.mcr) : std::string("auto (UHD default)"))
              << "\n";
    std::cout << "  mode:      continuous follow (until stopped or duration cap)\n";
    std::cout << "  duration:  " << gnss_tx::format_seconds(opts.duration) << " cap -> "
              << gnss_tx::format_count(requested_samples) << " samples\n";
}

}  // namespace

int main(int argc, char** argv) {
    using namespace gnss_tx;

    std::signal(SIGINT, on_signal);
#ifdef SIGTERM
    std::signal(SIGTERM, on_signal);
#endif
#ifdef SIGHUP
    std::signal(SIGHUP, on_signal);
#endif

    Options opts;
    try {
        opts = parse_options(argc, argv);
    } catch (const UsageError& error) {
        std::cerr << "error: " << error.what() << "\n\n" << usage_text();
        return 2;
    }

    if (opts.help) {
        std::cout << usage_text();
        return 0;
    }

    try {
        validate_options(opts);
    } catch (const UsageError& error) {
        std::cerr << "error: " << error.what() << "\n";
        return 2;
    }

    for (const std::string& warning : option_warnings(opts)) {
        std::cerr << "warning: " << warning << "\n";
    }

    const bool follow = !opts.follow_dir.empty();

    std::uint64_t requested_samples = 0;
    try {
        requested_samples = samples_for_duration(opts.duration, opts.rate);
    } catch (const UsageError& error) {
        std::cerr << "error: " << error.what() << "\n";
        return 2;
    }

    std::unique_ptr<SampleSource> source;
    IqFileInfo info;
    std::uint64_t target_samples = requested_samples;
    if (follow) {
        try {
            source = std::make_unique<FollowDir>(opts.follow_dir, g_stop,
                                                 follow_dir_ring_bytes(opts.rate));
        } catch (const std::exception& error) {
            std::cerr << "error: " << error.what() << "\n";
            return 2;
        }
    } else {
        std::unique_ptr<IqFile> file;
        try {
            file = std::make_unique<IqFile>(opts.file, opts.loop);
        } catch (const std::exception& error) {
            std::cerr << "error: " << error.what() << "\n";
            return 2;
        }
        info = file->info();
        if (!opts.loop && info.samples < requested_samples) {
            target_samples = info.samples;
        }
        source = std::move(file);
    }

    std::string serial;
    const bool has_serial = args_has_serial(opts.args, &serial);

    std::cout << "gnss-tx: "
              << (follow ? "live chunk directory" : "IQ16 file replay")
              << " -> " << (opts.driver == "uhd" ? "USRP B210 (uhd)" : opts.driver)
              << " [TX" << opts.channel << "]\n";
    std::cout << "mode: "
              << (opts.tx ? "tx requested (gated)" : "dry-run (device will NOT be opened)")
              << "\n";
    if (follow) {
        print_follow_plan(opts, requested_samples);
    } else {
        print_common_plan(opts, info, requested_samples, target_samples);
    }

    std::cout << "serial:    ";
    if (!has_serial) {
        std::cout << "not specified in --args (--tx requires serial=2548123)\n";
    } else if (serial_is_whitelisted(serial)) {
        std::cout << serial << " (whitelisted)\n";
    } else {
        std::cout << serial << " (NOT whitelisted; --tx will be refused)\n";
    }
    std::cout << "checks:    input, rate, freq, gain, bandwidth, duration: OK\n";

    if (opts.dry_run) {
        std::cout << "dry-run:   device NOT opened, no RF transmitted.\n";
        std::cout << "           re-run with --tx and GNSS_ALLOW_TX=1 to transmit.\n";
        return 0;
    }

    const char* allow = std::getenv("GNSS_ALLOW_TX");
    if (allow == nullptr || std::string(allow) != "1") {
        std::cerr << "refusing TX: GNSS_ALLOW_TX is not set to 1\n";
        return 3;
    }
    if (!has_serial) {
        std::cerr << "refusing TX: --args must contain serial=2548123\n";
        return 3;
    }
    if (!serial_is_whitelisted(serial)) {
        std::cerr << "refusing TX: serial " << serial << " is not whitelisted\n";
        return 3;
    }

    std::cout << "gate:      GNSS_ALLOW_TX=1 OK, serial " << serial << " OK\n";

    try {
        std::unique_ptr<SdrSink> sink = create_sdr_sink(opts);
        sink->configure();
        const TxStats stats = sink->run(*source, target_samples, g_stop);
        return stats.interrupted ? 130 : 0;
    } catch (const std::exception& error) {
        std::cerr << "TX failed: " << error.what() << "\n";
        return 4;
    }
}
