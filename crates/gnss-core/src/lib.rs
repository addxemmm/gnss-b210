//! Core GNSS primitives: time, coordinates, broadcast orbits, C/A codes and
//! LNAV message encoding.
//!
//! This is the clean-room core. It intentionally does not depend on UHD;
//! the transmitter is a separate C++ process.

pub mod ca;
pub mod coords;
pub mod galileo;
pub mod galileo_codes;
pub mod lnav;
pub mod orbit;
pub mod rinex;
pub mod time;

pub use ca::{ca_code, ca_code_bits, CA_CHIPS, CA_CHIP_RATE};
pub use coords::{az_el, ecef_to_lla, lla_to_ecef, C, WGS84_A, WGS84_F};
pub use galileo::{GalileoEph, GalileoIono, GalileoUtc, InavMessage};
pub use lnav::{build_subframe, decode_subframe, NavMessage};
pub use orbit::{doppler_from_delay_rate, solve_geometry, Geometry, SatState};
pub use rinex::{Ephemeris, IonoParams, RinexNav, UtcParams};
pub use time::{format_utc, parse_utc, utc_str_to_gps, GpsTime};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
