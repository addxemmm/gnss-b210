// Pure sc16 -> sc8 conversion used by the HackRF sink.
#pragma once

#include <complex>
#include <cstddef>
#include <cstdint>

namespace gnss_tx {

// Shift right by 8 bits and saturate to the signed 8-bit range.  The shift
// alone already lands in [-128, 127] for every int16 input; the clamp keeps the
// contract explicit and makes the boundary tests meaningful.
inline std::int8_t sc16_to_sc8(std::int16_t value) {
    const int shifted = static_cast<int>(value) >> 8;
    if (shifted < -128) return -128;
    if (shifted > 127) return 127;
    return static_cast<std::int8_t>(shifted);
}

inline void convert_sc16_to_sc8(const std::complex<std::int16_t>* src,
                                std::int8_t* dst, std::size_t samples) {
    for (std::size_t i = 0; i < samples; ++i) {
        dst[2 * i] = sc16_to_sc8(src[i].real());
        dst[2 * i + 1] = sc16_to_sc8(src[i].imag());
    }
}

}  // namespace gnss_tx
