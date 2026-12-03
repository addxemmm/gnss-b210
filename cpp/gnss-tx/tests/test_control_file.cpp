#include "options.hpp"

#include <iostream>
#include <optional>

namespace {

int failures = 0;

void expect_eq(const std::optional<double>& got, const std::optional<double>& want,
               const char* label) {
    const bool same = (got.has_value() == want.has_value()) &&
                      (!got.has_value() || *got == *want);
    if (!same) {
        std::cerr << "FAIL " << label << ": got " << (got ? std::to_string(*got) : "null")
                  << " want " << (want ? std::to_string(*want) : "null") << "\n";
        ++failures;
    }
}

void expect_near(double got, double want, const char* label) {
    if (!(got == want)) {
        std::cerr << "FAIL " << label << ": got " << got << " want " << want << "\n";
        ++failures;
    }
}

}  // namespace

int main() {
    using gnss_tx::clamp_tx_gain;
    using gnss_tx::parse_gain_command;

    expect_eq(parse_gain_command("gain=65.5"), 65.5, "simple");
    expect_eq(parse_gain_command("GAIN=70"), 70.0, "uppercase");
    expect_eq(parse_gain_command("  gain = 89.75 \r\n"), 89.75, "spaces/crlf");
    expect_eq(parse_gain_command("gain=0"), 0.0, "zero");
    expect_eq(parse_gain_command(""), std::nullopt, "empty");
    expect_eq(parse_gain_command("# gain=60"), std::nullopt, "comment");
    expect_eq(parse_gain_command("gain="), std::nullopt, "no value");
    expect_eq(parse_gain_command("gain=12db"), std::nullopt, "unit suffix");
    expect_eq(parse_gain_command("gain=abc"), std::nullopt, "not a number");

    expect_near(clamp_tx_gain(45.0), 45.0, "clamp inside");
    expect_near(clamp_tx_gain(-3.0), 0.0, "clamp low");
    expect_near(clamp_tx_gain(95.0), 89.75, "clamp high");
    expect_near(clamp_tx_gain(0.0), 0.0, "clamp zero");
    expect_near(clamp_tx_gain(89.75), 89.75, "clamp max");

    if (failures == 0) {
        std::cout << "control_file: parse + clamp OK\n";
        return 0;
    }
    return 1;
}
