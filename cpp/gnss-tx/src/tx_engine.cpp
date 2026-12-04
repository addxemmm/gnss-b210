#include "tx_engine.hpp"

#include "iq_file.hpp"
#include "options.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <fstream>
#include <iomanip>
#include <iostream>
#include <limits>
#include <memory>
#include <stdexcept>
#include <string>
#include <thread>

#include <uhd/types/time_spec.hpp>
#include <uhd/types/tune_request.hpp>
#include <uhd/utils/thread.hpp>

namespace gnss_tx {
namespace {

constexpr double kSendTimeout = 0.5;          // seconds per send() call
constexpr double kProgressInterval = 1.0;     // seconds between progress lines
constexpr std::size_t kMinChunkSamples = 4096;
constexpr std::size_t kMaxChunkSamples = 16384;
constexpr std::size_t kMaxConsecutiveSendTimeouts = 10;
constexpr auto kPostEobAsyncDrainWindow = std::chrono::milliseconds(50);

/// Watches a one-line `gain=<dB>` control file on its own thread.  The UHD send
/// loop only reads an atomic generation counter and applies the new gain
/// between send() calls: no stat()/open() ever runs on the real-time path.
class GainControl {
public:
    GainControl(std::string path, const std::atomic<bool>& stop)
        : path_(std::move(path)), stop_(stop), thread_([this]() { loop(); }) {}

    ~GainControl() {
        done_.store(true);
        if (thread_.joinable()) {
            thread_.join();
        }
    }

    GainControl(const GainControl&) = delete;
    GainControl& operator=(const GainControl&) = delete;

    /// Returns true once per newly published target (non-blocking).
    bool poll(double* gain_db) {
        const std::uint64_t generation =
            generation_.load(std::memory_order_acquire);
        if (generation == applied_.load(std::memory_order_relaxed)) {
            return false;
        }
        *gain_db = target_.load(std::memory_order_relaxed);
        applied_.store(generation, std::memory_order_relaxed);
        return true;
    }

private:
    void loop() {
        constexpr auto kPollInterval = std::chrono::milliseconds(100);
        double last_published = std::numeric_limits<double>::quiet_NaN();
        while (!done_.load() && !stop_.load()) {
            std::this_thread::sleep_for(kPollInterval);
            std::ifstream in(path_);
            if (!in) {
                continue;
            }
            std::string line;
            double value = 0.0;
            bool have = false;
            while (std::getline(in, line)) {
                if (const auto parsed = parse_gain_command(line)) {
                    value = *parsed;
                    have = true;
                }
            }
            if (!have || value == last_published) {
                continue;
            }
            last_published = value;
            target_.store(value, std::memory_order_relaxed);
            generation_.fetch_add(1, std::memory_order_release);
        }
    }

    std::string path_;
    const std::atomic<bool>& stop_;
    std::atomic<bool> done_{false};
    std::atomic<double> target_{0.0};
    std::atomic<std::uint64_t> generation_{0};
    std::atomic<std::uint64_t> applied_{0};
    std::thread thread_;
};

std::string serial_from_info(const uhd::dict<std::string, std::string>& info) {
    if (info.has_key("mboard_serial")) {
        return info["mboard_serial"];
    }
    return "<unknown>";
}

void report_async_error(const uhd::async_metadata_t& async) {
    std::cerr << "warning: TX async event code=0x" << std::hex << async.event_code
              << std::dec << " channel=" << async.channel << "\n";
}

void process_async_event(const uhd::async_metadata_t& async, TxStats& stats) {
    switch (async.event_code) {
        case uhd::async_metadata_t::EVENT_CODE_UNDERFLOW:
        case uhd::async_metadata_t::EVENT_CODE_UNDERFLOW_IN_PACKET:
            ++stats.underflows;
            break;
        case uhd::async_metadata_t::EVENT_CODE_SEQ_ERROR:
        case uhd::async_metadata_t::EVENT_CODE_SEQ_ERROR_IN_BURST:
        case uhd::async_metadata_t::EVENT_CODE_TIME_ERROR:
            ++stats.async_errors;
            report_async_error(async);
            break;
        default:
            break;
    }
}

void drain_async_events(uhd::tx_streamer& stream, TxStats& stats,
                        std::chrono::milliseconds max_wait) {
    uhd::async_metadata_t async;
    if (max_wait.count() <= 0) {
        while (stream.recv_async_msg(async, 0.0)) {
            process_async_event(async, stats);
        }
        return;
    }

    const auto deadline = std::chrono::steady_clock::now() + max_wait;
    for (;;) {
        const auto now = std::chrono::steady_clock::now();
        if (now >= deadline) {
            break;
        }
        const double remaining_s =
            std::chrono::duration<double>(deadline - now).count();
        if (!stream.recv_async_msg(async, remaining_s)) {
            break;
        }
        process_async_event(async, stats);
        if (async.event_code == uhd::async_metadata_t::EVENT_CODE_BURST_ACK) {
            // Drain any already-queued trailing events without waiting further.
            while (stream.recv_async_msg(async, 0.0)) {
                process_async_event(async, stats);
            }
            break;
        }
    }
}

}  // namespace

UhdB210Sink::UhdB210Sink(const Options& opts) : opts_(opts) {}

SdrDriverCapabilities UhdB210Sink::capabilities() const {
    SdrDriverCapabilities caps;
    caps.name = "uhd";
    caps.implemented = true;
    caps.min_freq_hz = 50e6;
    caps.max_freq_hz = 6e9;
    caps.min_rate_sps = 200e3;
    caps.max_rate_sps = 61.44e6;
    caps.min_bandwidth_hz = 200e3;
    caps.max_bandwidth_hz = 56e6;
    caps.min_gain_db = 0.0;
    caps.max_gain_db = 89.75;
    caps.tx_channels = 2;
    caps.shared_tx_lo = true;
    caps.supports_timed_tx = true;
    return caps;
}

void UhdB210Sink::configure() {
    usrp_ = uhd::usrp::multi_usrp::make(opts_.args);

    const auto tx_info = usrp_->get_usrp_tx_info(opts_.channel);
    const std::string hw_serial = serial_from_info(tx_info);
    std::cout << "device: " << usrp_->get_mboard_name(0)
              << " serial=" << hw_serial << "\n";
    if (!tx_info.has_key("mboard_serial") || !serial_is_whitelisted(hw_serial)) {
        throw std::runtime_error(
            "refusing TX: opened hardware mboard_serial '" + hw_serial +
            "' is not whitelisted");
    }

    if (opts_.mcr > 0.0) {
        usrp_->set_master_clock_rate(opts_.mcr);
    }
    usrp_->set_tx_rate(opts_.rate, opts_.channel);
    usrp_->set_tx_freq(uhd::tune_request_t(opts_.freq), opts_.channel);
    usrp_->set_tx_gain(opts_.gain, opts_.channel);
    usrp_->set_tx_bandwidth(opts_.bandwidth, opts_.channel);
    usrp_->set_tx_antenna("TX/RX", opts_.channel);

    const double actual_mcr = usrp_->get_master_clock_rate();
    const double actual_rate = usrp_->get_tx_rate(opts_.channel);
    const double actual_freq = usrp_->get_tx_freq(opts_.channel);
    const double actual_gain = usrp_->get_tx_gain(opts_.channel);
    current_gain_db_ = actual_gain;
    const double actual_bw = usrp_->get_tx_bandwidth(opts_.channel);
    const std::string actual_antenna = usrp_->get_tx_antenna(opts_.channel);

    std::cout << "tx" << opts_.channel << ": mcr=" << format_sps(actual_mcr)
              << " (requested " << (opts_.mcr > 0.0 ? format_sps(opts_.mcr) : "auto") << ")\n";
    std::cout << "tx" << opts_.channel << ": rate=" << format_sps(actual_rate)
              << " freq=" << format_hz(actual_freq)
              << " gain=" << std::fixed << std::setprecision(2) << actual_gain << " dB"
              << " bw=" << format_hz(actual_bw)
              << " antenna=" << actual_antenna << "\n";

    if (std::abs(actual_rate - opts_.rate) / opts_.rate > 1e-3) {
        std::cerr << "warning: actual TX rate differs from requested rate; "
                     "signal timing will be scaled (try --mcr 40000000)\n";
    }
    if (std::abs(actual_rate - opts_.rate) / opts_.rate > 0.01) {
        throw std::runtime_error("device TX rate is too far from --rate");
    }

    uhd::stream_args_t stream_args("sc16", "sc16");
    stream_args.channels = std::vector<std::size_t>{opts_.channel};
    // UHD send_frame_size is expressed in BYTES, not samples.  B210 caps a
    // burst at 2040 sc16 samples (= 8160 B payload + 16 B CHDR = 8176 B), so
    // 8192 B yields one maximum-size frame per packet.  Setting this to a small
    // sample count (the old "2040") made UHD emit ~506-sample frames, which
    // quadrupled packet rate and shrank kernel buffering at 20.46 Msps.
    stream_args.args["send_frame_size"] = std::to_string(opts_.send_frame_bytes);
    stream_args.args["num_send_frames"] = std::to_string(opts_.num_send_frames);
    tx_stream_ = usrp_->get_tx_stream(stream_args);
    max_samps_ = tx_stream_->get_max_num_samps();

    std::size_t chunk =
        static_cast<std::size_t>(std::llround(opts_.rate * 0.004));  // ~4 ms
    chunk = std::clamp(chunk, kMinChunkSamples, kMaxChunkSamples);
    buffer_.assign(chunk, std::complex<std::int16_t>(0, 0));

    std::cout << "stream: sc16, chunk=" << format_count(buffer_.size())
              << " samples, max_num_samps=" << format_count(max_samps_)
              << ", send_frame_size=" << format_count(opts_.send_frame_bytes)
              << " B, num_send_frames=" << format_count(opts_.num_send_frames) << "\n";

    metadata_ = uhd::tx_metadata_t();
    metadata_.start_of_burst = true;
    metadata_.has_time_spec = true;
    metadata_.end_of_burst = false;
    metadata_.time_spec =
        usrp_->get_time_now() + uhd::time_spec_t(opts_.start_delay);
    std::cout << "burst: timed start at now + "
              << format_seconds(opts_.start_delay) << "\n";
}

TxStats UhdB210Sink::run(SampleSource& src, std::uint64_t target_samples,
                         const std::atomic<bool>& stop) {
    if (!tx_stream_) {
        throw std::runtime_error("TX stream is not configured");
    }
    if (target_samples == 0) {
        throw std::runtime_error("nothing to transmit");
    }

    std::unique_ptr<GainControl> gain_control;
    if (!opts_.control_file.empty()) {
        gain_control = std::make_unique<GainControl>(opts_.control_file, stop);
        std::cout << "[control] watching " << opts_.control_file << " (gain=<dB>)\n";
    }

    // Real-time scheduling is opt-in.  SCHED_FIFO with a high priority on a
    // shared board starves the USB/kernel threads that feed the TX stream, so
    // the default is normal priority.  When requested, 0.5F asks UHD for a
    // moderate RT priority instead of pinning the thread at 99.
    if (opts_.realtime_priority) {
        const bool rt_ok = uhd::set_thread_priority_safe(0.5F, true);
        std::cout << "thread:   realtime priority "
                  << (rt_ok ? "enabled" : "unavailable (normal priority)") << "\n";
    } else {
        std::cout << "thread:   normal priority (pass --realtime to request UHD RT)\n";
    }

    TxStats stats;
    std::uint64_t sent_total = 0;
    std::uint64_t last_reported = 0;
    std::size_t consecutive_timeouts = 0;
    bool first_send = true;
    bool eob_sent = false;
    // Diagnostics: how often did the sample source make us wait?  A non-zero
    // stall count with underflows means the ring ran dry; zero stalls with
    // underflows points at the USB/scheduler side instead.
    std::uint64_t source_stalls = 0;
    double max_source_stall_s = 0.0;

    const auto started = std::chrono::steady_clock::now();
    auto last_report = started;

    auto send_eob = [&](bool swallow_errors) {
        if (eob_sent) {
            return;
        }
        eob_sent = true;
        // Flush the burst. A zero-length send with end_of_burst is the UHD idiom
        // for a clean stop; it is also used for SIGINT and exception unwind paths.
        metadata_.start_of_burst = false;
        metadata_.has_time_spec = false;
        metadata_.end_of_burst = true;
        if (swallow_errors) {
            try {
                tx_stream_->send(buffer_.data(), 0, metadata_, kSendTimeout);
            } catch (const std::exception& err) {
                std::cerr << "warning: failed to send end_of_burst during cleanup: "
                          << err.what() << "\n";
            } catch (...) {
                std::cerr << "warning: failed to send end_of_burst during cleanup\n";
            }
        } else {
            tx_stream_->send(buffer_.data(), 0, metadata_, kSendTimeout);
        }
    };

    try {
        while (sent_total < target_samples && !stop.load()) {
            const std::uint64_t remaining = target_samples - sent_total;
            const std::size_t want = static_cast<std::size_t>(
                std::min<std::uint64_t>(buffer_.size(), remaining));

            const auto read_started = std::chrono::steady_clock::now();
            const std::size_t got = src.read(buffer_.data(), want);
            const double read_s = std::chrono::duration<double>(
                std::chrono::steady_clock::now() - read_started).count();
            if (read_s > 0.010) {
                ++source_stalls;
                if (read_s > max_source_stall_s) {
                    max_source_stall_s = read_s;
                }
            }
            if (got == 0) {
                break;  // end of file without --loop
            }

            std::size_t offset = 0;
            while (offset < got && !stop.load()) {
                const std::size_t sent =
                    tx_stream_->send(buffer_.data() + offset, got - offset, metadata_, kSendTimeout);

                if (sent == 0) {
                    // A timed burst (--start-delay > 0) keeps send() blocked
                    // until hardware time reaches the burst start; those 0.5 s
                    // returns are expected and must not trip the stall guard.
                    const double elapsed_s = std::chrono::duration<double>(
                        std::chrono::steady_clock::now() - started).count();
                    const bool startup_window = is_startup_timeout_window(
                        elapsed_s, opts_.start_delay, kSendTimeout);
                    record_send_timeout(stats, elapsed_s, opts_.start_delay,
                                        kSendTimeout);
                    if (!startup_window) {
                        ++consecutive_timeouts;
                        if (consecutive_timeouts >= kMaxConsecutiveSendTimeouts) {
                            throw std::runtime_error(
                                "TX stream stalled: repeated send() timeouts");
                        }
                    }
                    continue;
                }

                consecutive_timeouts = 0;
                offset += sent;
                sent_total += sent;

                if (first_send) {
                    first_send = false;
                    metadata_.start_of_burst = false;
                    metadata_.has_time_spec = false;
                }
            }

            // Poll TX async events: underflow / sequence / time errors.
            drain_async_events(*tx_stream_, stats, std::chrono::milliseconds(0));

            // Apply a pending live gain change between send() batches.
            double pending_gain = 0.0;
            if (gain_control && gain_control->poll(&pending_gain)) {
                set_tx_gain(pending_gain);
            }

            const auto now = std::chrono::steady_clock::now();
            const double since_report =
                std::chrono::duration<double>(now - last_report).count();
            if (since_report >= kProgressInterval) {
                const double elapsed =
                    std::chrono::duration<double>(now - started).count();
                const double interval_rate =
                    static_cast<double>(sent_total - last_reported) / since_report;
                const double percent =
                    100.0 * static_cast<double>(sent_total) /
                    static_cast<double>(target_samples);
                std::cout << "progress: " << format_seconds(elapsed) << " / "
                          << format_seconds(static_cast<double>(target_samples) / opts_.rate)
                          << " | " << format_count(sent_total) << " / "
                          << format_count(target_samples) << " samples ("
                          << std::fixed << std::setprecision(1) << percent << "%) | "
                          << format_sps(interval_rate) << " | underflows="
                          << stats.underflows << " | stalls=" << source_stalls
                          << " | gain=" << std::fixed << std::setprecision(2)
                          << current_gain_db_ << " dB\n";
                last_report = now;
                last_reported = sent_total;
            }
        }

        stats.samples_sent = sent_total;
        stats.interrupted = stop.load();
        stats.completed = !stats.interrupted && sent_total >= target_samples;

        if (sent_total < target_samples && !stats.interrupted) {
            std::cout << "note: input exhausted after " << format_count(sent_total)
                      << " samples (loop disabled)\n";
        }

        send_eob(false);
        drain_async_events(*tx_stream_, stats, kPostEobAsyncDrainWindow);
    } catch (...) {
        send_eob(true);
        try {
            drain_async_events(*tx_stream_, stats, kPostEobAsyncDrainWindow);
        } catch (...) {
        }
        throw;
    }

    const double elapsed =
        std::chrono::duration<double>(std::chrono::steady_clock::now() - started).count();
    const double average_rate =
        elapsed > 0.0 ? static_cast<double>(sent_total) / elapsed : 0.0;

    std::cout << (stats.interrupted ? "stopped: signal received" : "done")
              << " | samples=" << format_count(sent_total)
              << " (" << format_seconds(static_cast<double>(sent_total) / opts_.rate)
              << ") | wall=" << format_seconds(elapsed)
              << " | avg=" << format_sps(average_rate)
              << " | underflows=" << stats.underflows
              << " | async_errors=" << stats.async_errors
              << " | send_timeouts=" << stats.send_timeouts
              << " | startup_timeouts=" << stats.startup_timeouts
              << " | source_stalls=" << source_stalls
              << " (max " << format_seconds(max_source_stall_s) << ")\n";
    if (stats.underflows > 0) {
        std::cerr << "warning: " << stats.underflows
                  << " TX underflow(s); use USB3 direct, lower --rate, or a supported --mcr\n";
    }

    return stats;
}

bool UhdB210Sink::set_tx_gain(double gain_db) {
    if (!usrp_) {
        return false;
    }
    const double clamped = clamp_tx_gain(gain_db);
    try {
        usrp_->set_tx_gain(clamped, opts_.channel);
    } catch (const std::exception& err) {
        std::cerr << "warning: set_tx_gain(" << clamped << ") failed: " << err.what()
                  << "\n";
        return false;
    }
    current_gain_db_ = clamped;
    std::cout << "[control] set_tx_gain=" << std::fixed << std::setprecision(2)
              << clamped << " dB\n";
    return true;
}

}  // namespace gnss_tx
