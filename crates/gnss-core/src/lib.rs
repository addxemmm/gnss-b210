//! Core GNSS primitives: time, coordinates, broadcast orbits, C/A codes and
//! LNAV message encoding.
//!
//! This is the clean-room core. It intentionally does not depend on UHD;
//! the transmitter is a separate C++ process.

pub mod beidou;
pub mod beidou_codes;
pub mod ca;
pub mod cnav;
pub mod coords;
pub mod fnav;
pub mod galileo;
pub mod galileo_codes;
pub mod glonass;
pub mod glonass_codes;
pub mod gnav;
pub mod gps_l2c_codes;
pub mod gps_l5_codes;
pub mod lnav;
pub mod orbit;
pub mod rinex;
pub mod time;

pub use beidou::{BeidouEph, D1Message, B3I_CARRIER};
pub use beidou_codes::{b1i_code, b3i_code, B1I_CHIPS, B1I_CHIP_RATE, B3I_CHIPS, B3I_CHIP_RATE};
pub use ca::{ca_code, ca_code_bits, CA_CHIPS, CA_CHIP_RATE};
pub use cnav::{CnavMessage, CNAV_MESSAGE_SECONDS, CNAV_SYMBOLS};
pub use coords::{az_el, ecef_to_lla, lla_to_ecef, C, WGS84_A, WGS84_F};
pub use fnav::{FnavMessage, FNAV_PAGE_BITS, FNAV_PAGE_SECONDS, FNAV_SYMBOL_RATE};
pub use galileo::{GalileoEph, GalileoIono, GalileoUtc, InavMessage, E5A_CARRIER, E5B_CARRIER};
pub use galileo_codes::{
    e1_code, e1c_secondary, e5a_code, e5a_pilot_secondary, e5b_code, e5b_pilot_secondary,
    E5A_CHIPS, E5A_CHIP_RATE, E5A_I_SECONDARY, E5B_CHIPS, E5B_CHIP_RATE,
};
pub use glonass::{
    glonass_carrier_hz, solve_glonass_geometry, GlonassEph, GLONASS_L1_DFREQ_HZ,
    GLONASS_L1_FREQ_HZ, GLONASS_UTC_OFFSET_S,
};
pub use glonass_codes::{
    glonass_code, glonass_code_bits, GLONASS_CHIPS, GLONASS_CHIP_RATE, GLONASS_CODE_PERIOD,
};
pub use gnav::{
    build_string, encode_symbols, hamming_parity, GlonassNav, GNAV_BITS, GNAV_PREAMBLE,
    GNAV_STRING_MS, GNAV_SYMBOLS,
};
pub use gps_l2c_codes::{
    l2c_cl_code, l2c_cm_code, l2c_composite_code, L2C_CARRIER, L2C_CHIP_RATE, L2C_CL_CHIPS,
    L2C_CM_CHIPS, L2C_CM_SLOT_PARITY, L2C_CODE_PERIOD, L2C_COMPOSITE_SLOTS,
};
pub use gps_l5_codes::{
    l5_code, L5I_NH10, L5Q_NH20, L5_CARRIER, L5_CHIPS, L5_CHIP_RATE, L5_CODE_PERIOD,
};
pub use lnav::{build_subframe, decode_subframe, NavMessage};
pub use orbit::{
    doppler_from_delay_rate, doppler_from_delay_rate_at, solve_geometry, Geometry, SatState,
};
pub use rinex::{Ephemeris, IonoParams, RinexNav, UtcParams};
pub use time::{format_utc, parse_utc, utc_str_to_gps, GpsTime};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
