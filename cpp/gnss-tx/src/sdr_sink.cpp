#include "sdr_sink.hpp"

#include "options.hpp"
#include "tx_engine.hpp"

#include <algorithm>
#include <stdexcept>

namespace gnss_tx {

const std::vector<std::string>& active_driver_names() {
    static const std::vector<std::string> kActive = {"uhd"};
    return kActive;
}

const std::vector<std::string>& planned_driver_names() {
    static const std::vector<std::string> kPlanned = {
        "hackrf", "bladerf", "pluto", "limesdr", "uhd_x310",
    };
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
