#include "hackrf_convert.hpp"

#include <cassert>
#include <complex>
#include <cstdint>

using gnss_tx::convert_sc16_to_sc8;
using gnss_tx::sc16_to_sc8;

int main() {
    assert(sc16_to_sc8(0) == 0);
    assert(sc16_to_sc8(255) == 0);
    assert(sc16_to_sc8(-256) == -1);
    assert(sc16_to_sc8(32767) == 127);
    assert(sc16_to_sc8(-32768) == -128);
    assert(sc16_to_sc8(32768 - 1) == 127);

    const std::complex<std::int16_t> src[] = {
        {0, 255}, {-256, 32767}, {-32768, 512},
    };
    std::int8_t dst[6] = {};
    convert_sc16_to_sc8(src, dst, 3);
    assert(dst[0] == 0 && dst[1] == 0);
    assert(dst[2] == -1 && dst[3] == 127);
    assert(dst[4] == -128 && dst[5] == 2);
    return 0;
}
