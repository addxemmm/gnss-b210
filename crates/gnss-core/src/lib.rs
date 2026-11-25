//! Core GNSS primitives: time, coordinates, broadcast orbits, C/A codes and
//! LNAV message encoding.
//!
//! This is the clean-room core. It intentionally does not depend on UHD;
//! the transmitter is a separate C++ process.

pub mod beidou;
pub mod beidou_codes;
pub mod ca;
pub mod coords;
pub mod galileo;
pub mod galileo_codes;
pub mod lnav;
pub mod orbit;
pub mod rinex;
pub mod time;

pub use beidou::{BeidouEph, D1Message, B3I_CARRIER};
pub use beidou_codes::{b1i_code, b3i_code, B1I_CHIPS, B1I_CHIP_RATE, B3I_CHIPS, B3I_CHIP_RATE};
pub use ca::{ca_code, ca_code_bits, CA_CHIPS, CA_CHIP_RATE};
pub use coords::{az_el, ecef_to_lla, lla_to_ecef, C, WGS84_A, WGS84_F};
pub use galileo::{GalileoEph, GalileoIono, GalileoUtc, InavMessage, E5B_CARRIER};
pub use galileo_codes::{
    e1_code, e1c_secondary, e5b_code, e5b_pilot_secondary, E5B_CHIPS, E5B_CHIP_RATE,
};
pub use lnav::{build_subframe, decode_subframe, NavMessage};
pub use orbit::{
    doppler_from_delay_rate, doppler_from_delay_rate_at, solve_geometry, Geometry, SatState,
};
pub use rinex::{Ephemeris, IonoParams, RinexNav, UtcParams};
pub use time::{format_utc, parse_utc, utc_str_to_gps, GpsTime};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
