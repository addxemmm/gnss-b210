//! Core GNSS primitives: time, coordinates, broadcast orbits, C/A codes and
//! LNAV message encoding.
//!
//! This is the clean-room core. It intentionally does not depend on UHD;
//! the transmitter is a separate C++ process.

pub mod atmo;
pub mod b1c_codes;
pub mod b2a_codes;
pub mod b2b_codes;
pub mod bcnav1;
mod bcnav1_tables;
pub mod bcnav2;
pub mod bcnav2_decode;
pub mod bcnav3;
pub mod bcnav3_decode;
pub mod beidou;
pub mod beidou_codes;
pub mod ca;
pub mod cnav;
pub mod cnav2;
mod cnav2_tables;
pub mod coords;
pub mod fnav;
pub mod galileo;
pub mod galileo_codes;
pub mod glonass;
pub mod glonass_codes;
pub mod gnav;
pub mod gps_l2c_codes;
pub mod gps_l5_codes;
pub mod l1c_codes;
mod l1c_tables;
pub mod lnav;
pub mod orbit;
pub mod rinex;
pub mod time;

pub use atmo::{
    atmo_delays_s, klobuchar_delay_s, saastamoinen_delay_s, AtmoConfig, IonoModel, TropoModel,
};
pub use b1c_codes::{
    b1c_code, b1c_code_bits, b1c_pilot_secondary, B1C_CARRIER, B1C_CHIPS, B1C_CHIP_RATE,
    B1C_CODE_PERIOD, B1C_MIN_SAMPLE_RATE, B1C_SECONDARY_CHIPS, B1C_SECONDARY_CHIP_SECONDS,
    B1C_SECONDARY_PERIOD,
};
pub use b2a_codes::{
    b2a_code, b2a_code_bits, b2a_pilot_secondary, B2A_CARRIER, B2A_CHIPS, B2A_CHIP_RATE,
    B2A_DATA_SECONDARY, B2A_MIN_SAMPLE_RATE, B2A_PILOT_SECONDARY_CHIPS,
};
pub use b2b_codes::{
    b2b_code, b2b_code_bits, is_b2b_prn, B2B_CARRIER, B2B_CHIPS, B2B_CHIP_RATE, B2B_MIN_SAMPLE_RATE,
};
pub use bcnav1::{
    build_frame as build_bcnav1_frame, decode_frame as decode_bcnav1_frame, Bcnav1Message,
    DecodedBcnav1, B1C_FRAME_SECONDS, B1C_FRAME_SYMBOLS, B1C_SYMBOL_RATE,
};
pub use bcnav2::{Bcnav2Message, B2A_FRAME_BITS, B2A_FRAME_SECONDS, B2A_SYMBOL_RATE};
pub use bcnav2_decode::{decode_frame, DecodeError, DecodedBcnav2};
pub use bcnav3::{Bcnav3Message, BdtUtc, B2B_FRAME_SECONDS, B2B_FRAME_SYMBOLS, B2B_SYMBOL_RATE};
pub use bcnav3_decode::{decode_frame as decode_bcnav3_frame, DecodedBcnav3};
pub use beidou::{BeidouEph, D1Message, B2I_CARRIER, B3I_CARRIER};
pub use beidou_codes::{b1i_code, b3i_code, B1I_CHIPS, B1I_CHIP_RATE, B3I_CHIPS, B3I_CHIP_RATE};
pub use ca::{ca_code, ca_code_bits, CA_CHIPS, CA_CHIP_RATE};
pub use cnav::{CnavMessage, CNAV_MESSAGE_SECONDS, CNAV_SYMBOLS};
pub use cnav2::{
    build_frame as build_cnav2_frame, decode_frame as decode_cnav2_frame, Cnav2Message,
    CNAV2_FRAME_SECONDS, CNAV2_FRAME_SYMBOLS, CNAV2_SYMBOL_RATE,
};
pub use coords::{az_el, ecef_to_lla, lla_to_ecef, C, WGS84_A, WGS84_F};
pub use fnav::{FnavMessage, FNAV_PAGE_BITS, FNAV_PAGE_SECONDS, FNAV_SYMBOL_RATE};
pub use galileo::{GalileoEph, GalileoIono, GalileoUtc, InavMessage, E5A_CARRIER, E5B_CARRIER};
pub use galileo_codes::{
    e1_code, e1c_secondary, e5a_code, e5a_pilot_secondary, e5b_code, e5b_pilot_secondary,
    E5A_CHIPS, E5A_CHIP_RATE, E5A_I_SECONDARY, E5B_CHIPS, E5B_CHIP_RATE,
};
pub use glonass::{
    glonass_carrier_hz, glonass_l2_carrier_hz, solve_glonass_geometry, GlonassEph,
    GLONASS_L1_DFREQ_HZ, GLONASS_L1_FREQ_HZ, GLONASS_L2_DFREQ_HZ, GLONASS_L2_FREQ_HZ,
    GLONASS_UTC_OFFSET_S,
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
pub use l1c_codes::{
    l1c_code, l1c_code_bits, l1c_pilot_secondary, L1C_CARRIER, L1C_CHIPS, L1C_CHIP_RATE,
    L1C_CODE_PERIOD, L1C_SECONDARY_CHIPS, L1C_SECONDARY_CHIP_SECONDS,
};
pub use lnav::{build_subframe, decode_subframe, NavMessage};
pub use orbit::{
    doppler_from_delay_rate, doppler_from_delay_rate_at, solve_geometry, Geometry, SatState,
};
pub use rinex::{Ephemeris, IonoParams, RinexNav, UtcParams};
pub use time::{format_utc, parse_utc, utc_str_to_gps, GpsTime};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
