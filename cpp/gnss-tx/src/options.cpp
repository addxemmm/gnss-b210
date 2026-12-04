#include "options.hpp"
#include "sdr_sink.hpp"

#include <algorithm>
#include <cmath>
#include <iomanip>
#include <sstream>

namespace gnss_tx {
namespace {

// Local device whitelist. Kept in sync with docs/SAFETY.md.
constexpr const char* kWhitelistedSerial = "2548123";

std::string trim_copy(const std::string& text) {
    const auto begin = text.find_first_not_of(" \t\r\n");
    if (begin == std::string::npos) {
        return std::string();
    }
    const auto end = text.find_last_not_of(" \t\r\n");
    return text.substr(begin, end - begin + 1);
}

double parse_number(const std::string& name, const std::string& text) {
    std::size_t used = 0;
    double value = 0.0;
    try {
        value = std::stod(text, &used);
    } catch (const std::exception&) {
        throw UsageError("invalid number for " + name + ": '" + text + "'");
    }
    if (used != text.size() || !std::isfinite(value)) {
        throw UsageError("invalid number for " + name + ": '" + text + "'");
    }
    return value;
}

}  // namespace

Options parse_options(int argc, char** argv) {
    Options opts;
    bool dry_run_seen = false;

    for (int i = 1; i < argc; ++i) {
        const std::string raw = argv[i];
        if (raw.empty()) {
            continue;
        }
        if (raw[0] != '-') {
            throw UsageError("unexpected positional argument: " + raw);
        }

        std::string name = raw;
        std::string inline_value;
        bool has_inline_value = false;
        const std::size_t eq = raw.find('=');
        if (eq != std::string::npos) {
            name = raw.substr(0, eq);
            inline_value = raw.substr(eq + 1);
            has_inline_value = true;
        }

        const auto take_value = [&](const char* option) -> std::string {
            if (has_inline_value) {
                return inline_value;
            }
            if (i + 1 >= argc) {
                throw UsageError(std::string("missing value for ") + option);
            }
            return argv[++i];
        };

        if (name == "--help" || name == "-h") {
            if (has_inline_value) {
                throw UsageError("--help takes no value");
            }
            opts.help = true;
        } else if (name == "--driver") {
            opts.driver = take_value("--driver");
            if (opts.driver.empty()) {
                throw UsageError("--driver must not be empty");
            }
        } else if (name == "--args") {
            opts.args = take_value("--args");
            if (opts.args.empty()) {
                throw UsageError("--args must not be empty");
            }
        } else if (name == "--file") {
            opts.file = take_value("--file");
            if (opts.file.empty()) {
                throw UsageError("--file must not be empty");
            }
        } else if (name == "--follow-dir") {
            opts.follow_dir = take_value("--follow-dir");
            if (opts.follow_dir.empty()) {
                throw UsageError("--follow-dir must not be empty");
            }
        } else if (name == "--control-file") {
            opts.control_file = take_value("--control-file");
            if (opts.control_file.empty()) {
                throw UsageError("--control-file must not be empty");
            }
        } else if (name == "--rate") {
            opts.rate = parse_number("--rate", take_value("--rate"));
        } else if (name == "--freq") {
            opts.freq = parse_number("--freq", take_value("--freq"));
        } else if (name == "--gain") {
            opts.gain = parse_number("--gain", take_value("--gain"));
        } else if (name == "--bandwidth") {
            opts.bandwidth = parse_number("--bandwidth", take_value("--bandwidth"));
        } else if (name == "--duration") {
            opts.duration = parse_number("--duration", take_value("--duration"));
        } else if (name == "--start-delay") {
            opts.start_delay = parse_number("--start-delay", take_value("--start-delay"));
        } else if (name == "--mcr") {
            opts.mcr = parse_number("--mcr", take_value("--mcr"));
        } else if (name == "--send-frame-size") {
            const double bytes = parse_number("--send-frame-size", take_value("--send-frame-size"));
            if (bytes != static_cast<double>(static_cast<std::size_t>(bytes))) {
                throw UsageError("--send-frame-size must be a whole number of bytes");
            }
            opts.send_frame_bytes = static_cast<std::size_t>(bytes);
        } else if (name == "--num-send-frames") {
            const double frames = parse_number("--num-send-frames", take_value("--num-send-frames"));
            if (frames != static_cast<double>(static_cast<std::size_t>(frames))) {
                throw UsageError("--num-send-frames must be a whole number");
            }
            opts.num_send_frames = static_cast<std::size_t>(frames);
        } else if (name == "--channel") {
            const double channel = parse_number("--channel", take_value("--channel"));
            if (channel != 0.0 && channel != 1.0) {
                throw UsageError("--channel must be 0 or 1");
            }
            opts.channel = static_cast<std::size_t>(channel);
        } else if (name == "--tx") {
            if (has_inline_value) {
                throw UsageError("--tx takes no value");
            }
            opts.tx = true;
        } else if (name == "--dry-run") {
            if (has_inline_value) {
                throw UsageError("--dry-run takes no value");
            }
            dry_run_seen = true;
        } else if (name == "--loop") {
            if (has_inline_value) {
                throw UsageError("--loop takes no value");
            }
            opts.loop = true;
        } else if (name == "--realtime") {
            if (has_inline_value) {
                throw UsageError("--realtime takes no value");
            }
            opts.realtime_priority = true;
        } else {
            throw UsageError("unknown option: " + name);
        }
    }

    if (opts.tx && dry_run_seen) {
        throw UsageError("--tx and --dry-run are mutually exclusive");
    }
    opts.dry_run = !opts.tx;
    return opts;
}

void validate_options(const Options& opts) {
    if (!is_active_driver(opts.driver)) {
        const std::string supported =
            "active: " + format_driver_list(active_driver_names()) +
            "; planned: " + format_driver_list(planned_driver_names());
        if (opts.driver == "hackrf") {
            throw UsageError(
                "HackRF driver is not compiled in; rebuild gnss-tx with "
                "-DGNSS_TX_ENABLE_HACKRF=ON and libhackrf installed");
        }
        if (is_planned_driver(opts.driver)) {
            throw UsageError("driver '" + opts.driver +
                             "' is planned but not yet implemented (" + supported + ")");
        }
        throw UsageError("unsupported --driver '" + opts.driver + "' (" + supported + ")");
    }
    if (opts.file.empty() == opts.follow_dir.empty()) {
        throw UsageError("give exactly one of --file or --follow-dir");
    }
    if (!opts.follow_dir.empty() && opts.loop) {
        throw UsageError("--loop is not valid with --follow-dir (the stream is continuous)");
    }
    if (!(opts.rate > 0.0)) {
        throw UsageError("--rate must be > 0");
    }
    if (!(opts.freq >= 50e6 && opts.freq <= 6e9)) {
        throw UsageError("--freq must be within 50 MHz .. 6 GHz");
    }
    if (!(opts.gain >= 0.0 && opts.gain <= 89.75)) {
        throw UsageError("--gain must be within 0 .. 89.75 dB");
    }
    if (!(opts.bandwidth >= 200e3 && opts.bandwidth <= 56e6)) {
        throw UsageError("--bandwidth must be within 200 kHz .. 56 MHz");
    }
    if (!(opts.duration > 0.0)) {
        throw UsageError("--duration must be > 0 seconds");
    }
    if (!(opts.start_delay >= 0.0)) {
        throw UsageError("--start-delay must be >= 0 seconds");
    }
    if (!(opts.mcr >= 0.0)) {
        throw UsageError("--mcr must be >= 0 (0 = UHD default)");
    }
    if (opts.send_frame_bytes < 512 || opts.send_frame_bytes > 65536) {
        throw UsageError("--send-frame-size (bytes) must be within 512 .. 65536");
    }
    if (opts.num_send_frames < 16 || opts.num_send_frames > 4096) {
        throw UsageError("--num-send-frames must be within 16 .. 4096");
    }
}

std::vector<std::string> option_warnings(const Options& opts) {
    std::vector<std::string> warnings;
    if (opts.rate > 61.44e6) {
        warnings.push_back("--rate above the B210 maximum of 61.44 Msps");
    }
    if (opts.rate < 200e3) {
        warnings.push_back("--rate below the B210 minimum of 200 ksps");
    }
    if (opts.gain > 10.0) {
        warnings.push_back("--gain above the local 10 dB guideline; use enough attenuation");
    }
    if (opts.duration > 30.0) {
        warnings.push_back("--duration above the local 30 s guideline; check the RF chain");
    }
    if (opts.mcr > 0.0 && opts.mcr < opts.rate) {
        warnings.push_back("--mcr is below --rate; the requested sample rate may not be met");
    }
    if (opts.start_delay == 0.0) {
        warnings.push_back("--start-delay is 0; the timed start may already be late");
    }
    return warnings;
}

bool args_has_serial(const std::string& args, std::string* serial) {
    std::stringstream stream(args);
    std::string token;
    while (std::getline(stream, token, ',')) {
        const std::string cleaned = trim_copy(token);
        const std::size_t eq = cleaned.find('=');
        if (eq == std::string::npos) {
            continue;
        }
        if (trim_copy(cleaned.substr(0, eq)) != "serial") {
            continue;
        }
        const std::string value = trim_copy(cleaned.substr(eq + 1));
        if (serial != nullptr) {
            *serial = value;
        }
        return !value.empty();
    }
    return false;
}

bool serial_is_whitelisted(const std::string& serial) {
    return serial == kWhitelistedSerial;
}

std::optional<double> parse_gain_command(const std::string& line) {
    std::string text;
    text.reserve(line.size());
    for (char ch : line) {
        if (ch != ' ' && ch != '\t' && ch != '\r' && ch != '\n') {
            text.push_back(ch);
        }
    }
    constexpr const char* kPrefix = "gain=";
    if (text.size() <= 4) {
        return std::nullopt;
    }
    for (int i = 0; i < 5; ++i) {
        char c = text[i];
        if (c >= 'A' && c <= 'Z') {
            c = static_cast<char>(c - 'A' + 'a');
        }
        if (c != kPrefix[i]) {
            return std::nullopt;
        }
    }
    try {
        std::size_t used = 0;
        const double value = std::stod(text.substr(5), &used);
        if (used != text.size() - 5) {
            return std::nullopt;
        }
        return value;
    } catch (const std::exception&) {
        return std::nullopt;
    }
}

double clamp_tx_gain(double gain_db) {
    if (!(gain_db == gain_db)) {  // NaN
        return 0.0;
    }
    if (gain_db < 0.0) {
        return 0.0;
    }
    if (gain_db > 89.75) {
        return 89.75;
    }
    return gain_db;
}

std::string usage_text() {    return
        "gnss-tx - IQ16 file replay to an SDR (active: uhd / USRP B210)\n"
        "\n"
        "Usage:\n"
        "  gnss-tx --args \"serial=2548123\" --file out/rf.iq --rate 5000000 \\\n"
        "          --freq 1575420000 --gain 0 --bandwidth 5000000 --duration 30 \\\n"
        "          [--driver uhd] [--tx] [--loop] [--start-delay 3] [--mcr 40000000]\n"
        "  gnss-tx --follow-dir /path/stream --rate 5000000 --duration 28800 \\\n"
        "          --freq 1575420000 --gain 0 --bandwidth 5000000 --tx\n"
        "\n"
        "Options:\n"
        "  --driver <name>    SDR driver (default: uhd; planned: hackrf, bladerf, pluto, limesdr, uhd_x310)\n"
        "  --args <str>       Driver/UHD device args (default: serial=2548123)\n"
        "  --file <path>      IQ16 input: interleaved int16 little-endian I/Q\n"
        "  --follow-dir <dir> Play chunk_000001.iq, chunk_000002.iq, ... as they appear;\n"
        "                     chunks are deleted after playback (live mode)\n"
        "  --control-file <path>  Live control file polled off the send path;\n"
        "                     `gain=<dB>` changes TX gain without restarting the stream\n"
        "  --rate <hz>        TX sample rate (default: 5000000)\n"
        "  --freq <hz>        TX center frequency (default: 1575420000)\n"
        "  --gain <db>        TX gain, 0 .. 89.75 (default: 0)\n"
        "  --bandwidth <hz>   TX analog bandwidth, 200 kHz .. 56 MHz (default: 5000000)\n"
        "  --duration <s>     Transmission duration (default: 30)\n"
        "  --start-delay <s>  Timed-start delay from now (default: 3)\n"
        "  --mcr <hz>         Master clock rate; 0 or omitted = UHD default\n"
        "  --send-frame-size <bytes>  UHD USB3 frame size in BYTES (default: 8192;\n"
        "                     B210 max 2040 sc16 samples = 8176 B + 16 B CHDR)\n"
        "  --num-send-frames <n>      UHD TX buffered frames (default: 512)\n"
        "  --channel <0|1>    TX channel (0 = TX/RX A, 1 = TX/RX B; default 0)\n"
        "  --loop             Repeat the file until --duration is reached\n"
        "  --realtime         Request UHD real-time thread priority (off by default)\n"
        "  --tx               Actually transmit (requires GNSS_ALLOW_TX=1)\n"
        "  --dry-run          Validate only; this is the default (device is not opened)\n"
        "  -h, --help         Show this help\n"
        "\n"
        "Safety:\n"
        "  The default is dry-run: no device is opened and no RF is emitted.\n"
        "  --tx requires GNSS_ALLOW_TX=1 and --args serial=2548123.\n"
        "  Use a conducted or shielded output with >= 40 dB attenuation; never an antenna.\n";
}

std::string format_count(std::uint64_t value) {
    const std::string digits = std::to_string(value);
    std::string out;
    out.reserve(digits.size() + digits.size() / 3);
    int count = 0;
    for (auto it = digits.rbegin(); it != digits.rend(); ++it) {
        if (count != 0 && count % 3 == 0) {
            out.push_back(',');
        }
        out.push_back(*it);
        ++count;
    }
    std::reverse(out.begin(), out.end());
    return out;
}

std::string format_hz(double hz) {
    std::ostringstream out;
    if (hz >= 10e9) {
        out << std::fixed << std::setprecision(6) << hz / 1e9 << " GHz";
    } else if (hz >= 1e6) {
        out << std::fixed << std::setprecision(3) << hz / 1e6 << " MHz";
    } else if (hz >= 1e3) {
        out << std::fixed << std::setprecision(3) << hz / 1e3 << " kHz";
    } else {
        out << std::fixed << std::setprecision(0) << hz << " Hz";
    }
    return out.str();
}

std::string format_sps(double sps) {
    std::ostringstream out;
    if (sps >= 1e6) {
        out << std::fixed << std::setprecision(3) << sps / 1e6 << " Msps";
    } else if (sps >= 1e3) {
        out << std::fixed << std::setprecision(3) << sps / 1e3 << " ksps";
    } else {
        out << std::fixed << std::setprecision(0) << sps << " sps";
    }
    return out.str();
}

std::string format_seconds(double seconds) {
    std::ostringstream out;
    out << std::fixed << std::setprecision(3) << seconds << " s";
    return out.str();
}

}  // namespace gnss_tx
