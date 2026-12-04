// Unit tests for startup-vs-steady-state send() timeout accounting (M14-2).
#include "sdr_sink.hpp"

#include <cstdint>
#include <iostream>

namespace {

int failures = 0;

void expect_true(bool got, const char* label) {
    if (!got) {
        std::cerr << "FAIL " << label << ": got false, want true\n";
        ++failures;
    }
}

void expect_false(bool got, const char* label) {
    if (got) {
        std::cerr << "FAIL " << label << ": got true, want false\n";
        ++failures;
    }
}

void expect_u64(std::uint64_t got, std::uint64_t want, const char* label) {
    if (got != want) {
        std::cerr << "FAIL " << label << ": got " << got << " want " << want
                  << "\n";
        ++failures;
    }
}

}  // namespace

int main() {
    using gnss_tx::TxStats;
    using gnss_tx::is_startup_timeout_window;
    using gnss_tx::record_send_timeout;

    constexpr double kTimeout = 0.5;
    constexpr double kDelay = 2.0;

    // Window predicate: only a positive start delay opens a startup window,
    // and its exclusive end is start_delay + send_timeout.
    expect_false(is_startup_timeout_window(0.1, 0.0, kTimeout), "no delay, early");
    expect_false(is_startup_timeout_window(0.1, -1.0, kTimeout), "negative delay");
    expect_true(is_startup_timeout_window(0.0, kDelay, kTimeout), "delay, t=0");
    expect_true(is_startup_timeout_window(0.5, kDelay, kTimeout), "delay, 0.5s");
    expect_true(is_startup_timeout_window(2.49, kDelay, kTimeout), "delay, 2.49s");
    expect_false(is_startup_timeout_window(2.5, kDelay, kTimeout), "delay, 2.5s");
    expect_false(is_startup_timeout_window(9.0, kDelay, kTimeout), "delay, 9s");

    // start_delay == 0: every timeout is a steady-state send_timeout.
    {
        TxStats stats;
        record_send_timeout(stats, 0.0, 0.0, kTimeout);
        record_send_timeout(stats, 0.5, 0.0, kTimeout);
        record_send_timeout(stats, 120.0, 0.0, kTimeout);
        expect_u64(stats.send_timeouts, 3, "zero delay -> send_timeouts");
        expect_u64(stats.startup_timeouts, 0, "zero delay -> no startup");
    }

    // start_delay == 2.0, send_timeout == 0.5: 0.5/2.49 are startup, boundary
    // 2.5 and later are steady state.
    {
        TxStats stats;
        record_send_timeout(stats, 0.5, kDelay, kTimeout);
        record_send_timeout(stats, 2.49, kDelay, kTimeout);
        expect_u64(stats.startup_timeouts, 2, "startup window count");
        expect_u64(stats.send_timeouts, 0, "startup window leaks none");
    }
    {
        TxStats stats;
        record_send_timeout(stats, 2.5, kDelay, kTimeout);
        record_send_timeout(stats, 7.0, kDelay, kTimeout);
        expect_u64(stats.send_timeouts, 2, "steady count at boundary+");
        expect_u64(stats.startup_timeouts, 0, "boundary not startup");
    }

    // Mixed sequence accumulates both counters independently.
    {
        TxStats stats;
        const double elapsed[] = {0.3, 1.0, 2.49, 2.5, 9.0};
        for (double t : elapsed) {
            record_send_timeout(stats, t, kDelay, kTimeout);
        }
        expect_u64(stats.startup_timeouts, 3, "mixed startup");
        expect_u64(stats.send_timeouts, 2, "mixed steady");
        expect_u64(stats.startup_timeouts + stats.send_timeouts, 5,
                   "mixed total");
    }

    if (failures == 0) {
        std::cout << "tx_stats: startup/steady timeout accounting OK\n";
        return 0;
    }
    return 1;
}
