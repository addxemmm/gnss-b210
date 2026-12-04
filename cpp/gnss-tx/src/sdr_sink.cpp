#include "sdr_sink.hpp"

#include "options.hpp"
#include "tx_engine.hpp"

#if defined(GNSS_TX_ENABLE_HACKRF) && GNSS_TX_ENABLE_HACKRF
#include "hackrf_sink.hpp"
#endif

#include <algorithm>
#include <stdexcept>

namespace gnss_tx {

bool is_startup_timeout_window(double elapsed_s, double start_delay_s,
                               double send_timeout_s) {
    return start_delay_s > 0.0 && elapsed_s < start_delay_s + send_timeout_s;
}

void record_send_timeout(TxStats& stats, double elapsed_s, double start_delay_s,
                         double send_timeout_s) {
    if (is_startup_timeout_window(elapsed_s, start_delay_s, send_timeout_s)) {
        ++stats.startup_timeouts;
    } else {
        ++stats.send_timeouts;
    }
}

const std::vector<std::string>& active_driver_names() {
#if defined(GNSS_TX_ENABLE_HACKRF) && GNSS_TX_ENABLE_HACKRF
    static const std::vector<std::string> kActive = {"uhd", "hackrf"};
#else
    static const std::vector<std::string> kActive = {"uhd"};
#endif
    return kActive;
}

const std::vector<std::string>& planned_driver_names() {
#if defined(GNSS_TX_ENABLE_HACKRF) && GNSS_TX_ENABLE_HACKRF
    static const std::vector<std::string> kPlanned = {
        "bladerf", "pluto", "limesdr", "uhd_x310",
    };
#else
    static const std::vector<std::string> kPlanned = {
        "hackrf", "bladerf", "pluto", "limesdr", "uhd_x310",
    };
#endif
    return kPlanned;
}

bool is_active_driver(const std::string& driver) {
    const auto& names = active_driver_names();
    return std::find(names.begin(), names.end(), driver) != names.end();
}

bool is_planned_driver(const std::string& driver) {
    const auto& names = planned_driver_names();
    return std::find(names.begin(), names.end(), driver) != names.end();
}

std::string format_driver_list(const std::vector<std::string>& drivers) {
    std::string out;
    for (std::size_t i = 0; i < drivers.size(); ++i) {
        if (i > 0) {
            out += ", ";
        }
        out += drivers[i];
    }
    return out;
}

std::unique_ptr<SdrSink> create_sdr_sink(const Options& opts) {
    if (opts.driver == "uhd") {
        return std::make_unique<UhdB210Sink>(opts);
    }
    if (opts.driver == "hackrf") {
#if defined(GNSS_TX_ENABLE_HACKRF) && GNSS_TX_ENABLE_HACKRF
        return std::make_unique<HackrfSink>(opts);
#else
        throw std::runtime_error(
            "HackRF driver is not compiled in; rebuild gnss-tx with "
            "-DGNSS_TX_ENABLE_HACKRF=ON and libhackrf installed");
#endif
    }
    if (is_planned_driver(opts.driver)) {
        throw std::runtime_error(
            "SDR driver '" + opts.driver + "' is planned but not yet implemented "
            "(active: " + format_driver_list(active_driver_names()) +
            "; planned: " + format_driver_list(planned_driver_names()) + ")");
    }
    throw std::runtime_error(
        "unknown SDR driver '" + opts.driver + "' "
        "(active: " + format_driver_list(active_driver_names()) +
        "; planned: " + format_driver_list(planned_driver_names()) + ")");
}

}  // namespace gnss_tx
