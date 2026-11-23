// gnss-tx: minimal UHD transmitter skeleton.
// Default is dry-run. Actual RF transmission requires GNSS_ALLOW_TX=1 and
// explicit --tx; the safety layer in the web backend enforces FPGA/serial checks.

#include <uhd/usrp/multi_usrp.hpp>

#include <cstdlib>
#include <iostream>
#include <string>

static bool flag(int argc, char** argv, const std::string& name) {
    for (int i = 1; i < argc; ++i) {
        if (std::string(argv[i]) == name) return true;
    }
    return false;
}

static std::string value(int argc, char** argv, const std::string& name,
                         const std::string& def) {
    for (int i = 1; i + 1 < argc; ++i) {
        if (std::string(argv[i]) == name) return argv[i + 1];
    }
    return def;
}

int main(int argc, char** argv) {
    if (flag(argc, argv, "--help") || flag(argc, argv, "-h")) {
        std::cout << "gnss-tx --args serial=2548123 [--file out.iq] "
                     "[--rate 5000000] [--freq 1575420000] [--gain 0] "
                     "[--tx]\n"
                  << "Default: dry-run (no RF).\n";
        return 0;
    }

    const std::string args = value(argc, argv, "--args", "type=b200");
    const std::string file = value(argc, argv, "--file", "");
    const double rate = std::stod(value(argc, argv, "--rate", "5000000"));
    const double freq = std::stod(value(argc, argv, "--freq", "1575420000"));
    const double gain = std::stod(value(argc, argv, "--gain", "0"));
    const bool tx = flag(argc, argv, "--tx");

    std::cout << "gnss-tx skeleton\n";
    std::cout << "args=" << args << " rate=" << rate << " freq=" << freq
              << " gain=" << gain << " file=" << file << " tx=" << tx << "\n";

    if (!tx) {
        std::cout << "dry-run: device not opened, no RF.\n";
        return 0;
    }

    const char* allow = std::getenv("GNSS_ALLOW_TX");
    if (!allow || std::string(allow) != "1") {
        std::cerr << "refusing TX: GNSS_ALLOW_TX != 1\n";
        return 2;
    }

    // NOTE: Stage G adds the streaming loop. For now, open and report only.
    auto usrp = uhd::usrp::multi_usrp::make(args);
    auto info = usrp->get_usrp_tx_info();
    std::cout << "device: " << usrp->get_mboard_name() << " serial "
              << info["mboard_serial"] << "\n";
    std::cout << "NO STREAM IMPLEMENTED (Stage G).\n";
    return 0;
}
