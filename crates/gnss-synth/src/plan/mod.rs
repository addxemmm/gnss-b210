//! Signal planning: satellite selection and per-millisecond phase/code state.
//!
//! The carrier and code are advanced by two-point interpolation between
//! consecutive 1 ms epochs.  These epochs are derived from the light-time
//! solution, so code phase, Doppler and data bits are all consistent with the
//! broadcast ephemeris.

mod beidou;
mod common;
mod galileo;
mod glonass;
mod gps;
mod qzss;

#[cfg(test)]
mod tests;

pub use beidou::{
    build_beidou_b1c_channels, build_beidou_b2a_channels, build_beidou_b2b_channels,
    build_beidou_b2i_channels, build_beidou_channels, select_beidou, select_beidou_b2i,
};
pub(crate) use common::replan_with_baseband_offset;
pub use common::{
    satellite_az_el, truth_rows, Channel, ChannelSetup, GnssSystem, MsStep, NavSource, Subcarrier,
    TruthRow,
};
pub use galileo::{
    build_galileo_channels, build_galileo_e5a_channels, build_galileo_e5b_channels, select_galileo,
};
pub use glonass::{build_glonass_channels, build_glonass_g2_channels, select_glonass};
pub use gps::{
    build_channels, build_gps_l1c_channels, build_gps_l2c_channels, build_gps_l5_channels,
    select_channels,
};
pub use qzss::{build_qzss_channels, select_qzss};
