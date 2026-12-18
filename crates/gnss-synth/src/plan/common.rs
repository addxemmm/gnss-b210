//! Shared planning types and per-millisecond signal state.

use gnss_core::atmo::{atmo_delays_s, AtmoConfig};
use gnss_core::bcnav1::Bcnav1Message;
use gnss_core::bcnav2::Bcnav2Message;
use gnss_core::bcnav3::Bcnav3Message;
use gnss_core::beidou::D1Message;
use gnss_core::cnav::CnavMessage;
use gnss_core::cnav2::Cnav2Message;
use gnss_core::fnav::FnavMessage;
use gnss_core::galileo::{GalileoEph, InavMessage};
use gnss_core::glonass::{solve_glonass_geometry, GlonassEph};
use gnss_core::gnav::GlonassNav;
use gnss_core::lnav::NavMessage;
use gnss_core::orbit::{doppler_from_delay_rate_at, solve_geometry, Geometry};
use gnss_core::rinex::Ephemeris;
use gnss_core::time::GpsTime;

use crate::trajectory::RxPath;

/// Satellite system that owns a channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GnssSystem {
    Gps,
    Qzss,
    Galileo,
    Beidou,
    Glonass,
}

impl GnssSystem {
    pub fn as_str(self) -> &'static str {
        match self {
            GnssSystem::Gps => "GPS",
            GnssSystem::Qzss => "QZSS",
            GnssSystem::Galileo => "Galileo",
            GnssSystem::Beidou => "BeiDou",
            GnssSystem::Glonass => "GLONASS",
        }
    }
}

/// Navigation-data source for a channel.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum NavSource {
    Gps(NavMessage),
    /// Galileo E1-B: one I/NAV symbol per 4 ms code period.
    GalileoData(InavMessage),
    /// Galileo E5a-I: one F/NAV symbol per 20 ms, multiplied by the 20-chip
    /// data secondary code.
    GalileoFnavData(FnavMessage),
    /// Pilot secondary code applied once per `chip_ms` milliseconds
    /// (Galileo E1-C/E5a-Q/E5b-Q, BeiDou B2a-P).
    GalileoPilotSecondary {
        code: Vec<i8>,
        chip_ms: f64,
    },
    /// GPS L5 I5 data: CNAV symbols at 100 sps with the I5 NH10 overlay.
    GpsL5Data(CnavMessage),
    /// GPS L2C CM data: CNAV symbols at 50 sps, applied to CM chip slots only.
    GpsL2cData(CnavMessage),
    /// GPS L1C data: CNAV-2 symbols at 100 sps (one per 10 ms code period).
    GpsL1cData(Cnav2Message),
    /// BeiDou B1C data: B-CNAV1 symbols at 100 sps (one per 10 ms code period).
    B1cData(Bcnav1Message),
    /// BeiDou B1I/B3I D1: navigation bits XORed with the 20-bit NH code.
    BeidouData(D1Message),
    /// BeiDou B2a data: B-CNAV2 symbols at 200 sps with the fixed 5-chip
    /// `00010` data secondary code.
    B2aData(Bcnav2Message),
    /// BeiDou B2b data: B-CNAV3 symbols at 1000 sps (one per 1 ms code period).
    B2bData(Bcnav3Message),
    /// GLONASS G1 C/A: 100 sym/s GNAV strings (meander + relative coding).
    GlonassData(GlonassNav),
}

/// CBOC sub-carrier selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subcarrier {
    /// Plain BPSK (GPS L1 C/A).
    None,
    /// Galileo E1 at narrow sample rates: BOC(1,1) only.
    Boc11,
    /// Galileo E1-B: alpha*sc(1.023 MHz) + beta*sc(6.138 MHz).
    CbocB,
    /// Galileo E1-C: alpha*sc(1.023 MHz) - beta*sc(6.138 MHz).
    CbocC,
    /// GPS L1C pilot: TMBOC(6,1,4/33).  BOC(6,1) is used on chips 0, 4, 6 and
    /// 29 of every 33-chip block; the remaining chips use BOC(1,1).
    Tmboc,
    /// BeiDou B1C pilot: QMBOC(6,1,4/33).  A complex, unit-power sub-carrier
    /// `sqrt(29/33)*sc(1.023 MHz) + j*sqrt(4/33)*sc(6.138 MHz)`; the BOC(6,1)
    /// part sits in phase quadrature with the BOC(1,1) part, as in the ICD.
    Qmboc,
}

/// One selected satellite before planning.
#[derive(Clone, Debug)]
pub struct ChannelSetup {
    pub prn: u8,
    pub eph: Ephemeris,
    pub az: f64,
    pub el: f64,
    pub range: f64,
    pub range_rate: f64,
    pub doppler: f64,
    pub cn0_dbhz: f64,
}

/// Per-millisecond signal state for one satellite component.
#[derive(Clone, Copy, Debug)]
pub struct MsStep {
    /// Code phase at the start of the millisecond (chips, modulo code length).
    pub code0: f64,
    /// Code phase advance over the millisecond (chips, ~code length).
    pub code_span: f64,
    /// Carrier phase at the start of the millisecond (rad, 0..2pi).
    pub phase0: f64,
    /// Carrier phase advance over the millisecond (rad; includes the integer
    /// part so the NCO keeps the true Doppler).
    pub dphase: f64,
    /// Data/secondary-code polarity: +1 for logical 0, -1 for logical 1.
    pub bit_sign: f64,
    /// Per-millisecond amplitude scale from the optional elevation/mask
    /// impairments.  Exactly `1.0` when no impairment is configured, so the
    /// baseline samples are unaffected.
    pub amp_scale: f32,
    /// Per-millisecond multipath enable gate from `--multipath-sv`.
    /// Exactly `1.0` when no selector (or the `all` selector) is configured.
    pub mp_scale: f32,
}

/// A fully planned satellite component.
#[derive(Clone, Debug)]
pub struct Channel {
    pub setup: ChannelSetup,
    pub system: GnssSystem,
    /// Human-readable component name ("L1 C/A", "E1-B", "E1-C").
    pub signal: &'static str,
    pub gal_eph: Option<GalileoEph>,
    pub nav: NavSource,
    pub code: Vec<i8>,
    pub code_len: usize,
    pub chip_rate: f64,
    /// RF carrier frequency of this component (Hz).
    pub carrier_hz: f64,
    /// Carrier phase offset for quadrature components (rad).
    pub carrier_phase_offset: f64,
    /// Optional ionospheric/tropospheric delay configuration.
    pub atmo: AtmoConfig,
    /// True for pilot components (excluded from truth rows).
    pub is_pilot: bool,
    /// Complex-baseband offset of this component relative to the nominal
    /// capture centre (Hz).  GLONASS FDMA uses this for the `k * 562.5 kHz`
    /// channel offset; all other signals leave it at zero.
    pub baseband_offset_hz: f64,
    /// GLONASS ephemeris when this channel is a G1 C/A component.
    pub glonass_eph: Option<GlonassEph>,
    /// When set, the navigation-data sign is applied only to code chips whose
    /// index has this parity.  L2C uses `Some(0)`: data rides on the even CM
    /// slots, the odd CL slots stay data-free.
    pub data_chip_parity: Option<u8>,
    pub subcarrier: Subcarrier,
    /// Relative amplitude (noise sigma is 1.0 in the float domain).
    pub amplitude: f64,
    pub steps: Vec<MsStep>,
}

/// Re-run the per-millisecond planner after changing the complex-baseband
/// offset.  `build_*_channels` always plans with a zero offset, so wideband
/// mode must rebuild `MsStep.phase0/dphase` once the capture centre is known.
pub(crate) fn replan_with_baseband_offset(
    channel: &mut Channel,
    baseband_offset_hz: f64,
    start: GpsTime,
    path: &RxPath,
    n_ms: usize,
) {
    channel.baseband_offset_hz = baseband_offset_hz;
    channel.steps.clear();
    plan_channel(channel, start, path, n_ms);
}

/// Upper bound on threads used for the per-millisecond geometry grid.  A live
/// chunk can be planned while the previous chunk is transmitting, so leave
/// headroom for UHD.
const MAX_PLAN_THREADS: usize = 8;
/// Keep very short chunks on the calling thread.
const MIN_STEPS_PER_PLAN_THREAD: usize = 1024;

pub(super) fn plan_channel(channel: &mut Channel, start: GpsTime, path: &RxPath, n_ms: usize) {
    let start_abs = start.absolute();
    // Geometry is the expensive part (three light-time solves per millisecond)
    // and each millisecond is independent, so evaluate the grid on several
    // cores.  The step builder below stays serial: it carries the previous
    // delay and the navigation-message state.
    let geoms = plan_geometry(channel, start_abs, path, n_ms);
    // (code delay, carrier delay, transmit time)
    let mut prev: Option<(f64, f64, f64)> = None;
    for (k, &(code_delay, carrier_delay, t_tx)) in geoms.iter().enumerate() {
        if let Some((code_delay0, carrier_delay0, tx0)) = prev {
            // Received baseband carrier phase is -2*pi*f_c*tau, so only the
            // *change* in propagation delay produces the Doppler; the 1 ms of
            // receiver time is not added to the carrier phase.
            let delay_delta = code_delay - code_delay0;
            let carrier_delta = carrier_delay - carrier_delay0;
            // Code phase is f_ca*(t - tau); over one millisecond the code
            // advances one code length minus the delay-rate contribution.
            let d_delay = 1e-3 - delay_delta;
            // Code phase at the start of this 1 ms step.  GPS/BDS codes repeat
            // every millisecond, so the elapsed-time term is a whole number of
            // code periods and can be omitted.  Galileo E1 has a 4 ms code
            // period, so dropping it would jump the code phase by a quarter
            // period every millisecond and destroy correlation.
            let code_period_s = channel.code_len as f64 / channel.chip_rate;
            let epoch_chips = if (code_period_s - 1.0e-3).abs() < 1.0e-9 {
                0.0
            } else {
                (k as f64 - 1.0) * 1.0e-3 * channel.chip_rate
            };
            let code0 =
                (epoch_chips - channel.chip_rate * code_delay0).rem_euclid(channel.code_len as f64);
            let code_span = channel.chip_rate * d_delay;
            // The nominal capture centre is 1602 MHz for GLONASS FDMA; each
            // satellite has its own carrier, so the complex baseband also
            // carries the `k * 562.5 kHz` channel offset.  For all other
            // signals `baseband_offset_hz` is zero.
            let offset_phase =
                std::f64::consts::TAU * channel.baseband_offset_hz * (k as f64 - 1.0) * 1.0e-3;
            let phase0 = (-std::f64::consts::TAU * channel.carrier_hz * carrier_delay0
                + offset_phase
                + channel.carrier_phase_offset)
                .rem_euclid(std::f64::consts::TAU);
            let dphase = -std::f64::consts::TAU * channel.carrier_hz * carrier_delta
                + std::f64::consts::TAU * channel.baseband_offset_hz * 1.0e-3;
            let bit_sign = match &mut channel.nav {
                NavSource::Gps(nav) => {
                    let bit = nav.bit_at(tx0 + 1.0e-3);
                    if bit == 0 {
                        -1.0
                    } else {
                        1.0
                    }
                }
                NavSource::GalileoData(nav) => {
                    // Sample the middle of the millisecond, not the next
                    // millisecond: E1-B symbols are 4 ms long.
                    let bit = nav.symbol_at(tx0 + 0.5e-3);
                    if bit == 0 {
                        -1.0
                    } else {
                        1.0
                    }
                }
                NavSource::GalileoFnavData(nav) => {
                    // F/NAV symbols are 20 ms long and carry the 20-chip
                    // E5a-I data secondary code.
                    nav.data_sign(tx0 + 0.5e-3)
                }
                NavSource::GalileoPilotSecondary { code, chip_ms } => {
                    let idx = ((tx0 + 0.5e-3) / (*chip_ms * 1.0e-3)).floor() as i64;
                    let v = code[idx.rem_euclid(code.len() as i64) as usize];
                    v as f64
                }
                NavSource::GpsL5Data(nav) => {
                    // 100 sps CNAV symbol with the 1 kchip/s I5 NH10 overlay.
                    nav.data_sign(tx0 + 0.5e-3)
                }
                NavSource::GpsL2cData(nav) => {
                    // 50 sps CNAV symbol (20 ms); the sign is gated onto the
                    // even CM chip slots by `data_chip_parity`.
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::GpsL1cData(nav) => {
                    // 100 sps CNAV-2 symbol (10 ms, one per code period).
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::B1cData(nav) => {
                    // 100 sps B-CNAV1 symbol (10 ms, one per code period).
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::BeidouData(nav) => {
                    // Sample the middle of the millisecond so the nav bit and
                    // the NH chip are unambiguously in the same 20 ms symbol.
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::B2aData(nav) => {
                    // 200 sps B-CNAV2 symbol with the 1 kchip/s secondary code.
                    nav.data_sign(tx0 + 0.5e-3)
                }
                NavSource::B2bData(nav) => {
                    // 1000 sps B-CNAV3 symbol: exactly one symbol per 1 ms
                    // code period, no secondary code.
                    nav.symbol_sign(tx0 + 0.5e-3)
                }
                NavSource::GlonassData(nav) => {
                    // 100 sym/s GNAV; each symbol occupies 10 ms.
                    nav.sign_at(tx0 + 0.5e-3)
                }
            };
            channel.steps.push(MsStep {
                code0,
                code_span,
                phase0,
                dphase,
                bit_sign,
                amp_scale: 1.0,
                mp_scale: 1.0,
            });
        }
        prev = Some((code_delay, carrier_delay, t_tx));
    }
}

/// Satellite azimuth/elevation of `channel` at `elapsed_s`, using the same
/// light-time solution as the per-millisecond planner.
pub fn satellite_az_el(
    channel: &Channel,
    start_abs: f64,
    path: &RxPath,
    elapsed_s: f64,
) -> (f64, f64) {
    let (rx, (lat, lon, _alt)) = path.ecef_lla_at(elapsed_s);
    let t_rx = start_abs + elapsed_s;
    let g = if let Some(geph) = &channel.glonass_eph {
        solve_glonass_geometry(geph, rx, t_rx, (lat, lon))
    } else {
        solve_geometry(&channel.setup.eph, rx, t_rx, (lat, lon))
    };
    (g.az, g.el)
}

/// Pseudorange delay and transmit time for every millisecond boundary.
pub(super) fn plan_geometry(
    channel: &Channel,
    start_abs: f64,
    path: &RxPath,
    n_ms: usize,
) -> Vec<(f64, f64, f64)> {
    let count = n_ms + 1;
    let mut geoms = vec![(0.0, 0.0, 0.0); count];
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(MAX_PLAN_THREADS)
        .min(count.div_ceil(MIN_STEPS_PER_PLAN_THREAD));
    if threads <= 1 {
        fill_geometry(&mut geoms, 0, channel, start_abs, path);
        return geoms;
    }
    let chunk = count.div_ceil(threads);
    std::thread::scope(|scope| {
        for (index, part) in geoms.chunks_mut(chunk).enumerate() {
            let base = index * chunk;
            scope.spawn(move || fill_geometry(part, base, channel, start_abs, path));
        }
    });
    geoms
}

pub(super) fn fill_geometry(
    out: &mut [(f64, f64, f64)],
    base: usize,
    channel: &Channel,
    start_abs: f64,
    path: &RxPath,
) {
    for (offset, slot) in out.iter_mut().enumerate() {
        let elapsed = (base + offset) as f64 * 1e-3;
        let (rx, (lat, lon, alt)) = path.ecef_lla_at(elapsed);
        let t_rx = start_abs + elapsed;
        let g = if let Some(geph) = &channel.glonass_eph {
            solve_glonass_geometry(geph, rx, t_rx, (lat, lon))
        } else {
            solve_geometry(&channel.setup.eph, rx, t_rx, (lat, lon))
        };
        if channel.atmo.is_off() {
            // Keep the baseline arithmetic untouched so IEEE-754 bits match.
            *slot = (g.delay, g.delay, g.t_tx);
        } else {
            let (iono, tropo) = atmo_delays_s(
                &channel.atmo,
                lat,
                lon,
                alt,
                g.az,
                g.el,
                t_rx.rem_euclid(604_800.0),
                channel.carrier_hz,
            );
            // The ionosphere delays the code (group velocity) and advances
            // the carrier; the troposphere delays both equally.
            *slot = (g.delay + tropo + iono, g.delay + tropo - iono, g.t_tx);
        }
    }
}

/// Receiver and satellite geometry sampled on the truth grid.
#[derive(Clone, Debug)]
pub struct TruthRow {
    pub elapsed_s: f64,
    pub utc: String,
    pub week: i32,
    pub tow: f64,
    pub lat: f64,
    pub lon: f64,
    pub alt: f64,
    pub ecef: [f64; 3],
    pub vel_enu: [f64; 3],
    pub system: &'static str,
    pub signal: &'static str,
    pub prn: u8,
    pub az_deg: f64,
    pub el_deg: f64,
    pub range_m: f64,
    pub range_rate_mps: f64,
    pub doppler_hz: f64,
    pub cn0_dbhz: f64,
    pub iono_m: f64,
    pub tropo_m: f64,
}

/// Build truth rows at the requested interval (seconds).
pub fn truth_rows(
    channels: &[Channel],
    start: GpsTime,
    duration: f64,
    path: &RxPath,
    interval: f64,
    leap_seconds: i32,
) -> Vec<TruthRow> {
    let steps = ((duration / interval) + 1e-9).floor() as usize;
    let mut rows = Vec::with_capacity((steps + 1) * channels.len());
    for j in 0..=steps {
        let elapsed = j as f64 * interval;
        if elapsed > duration + 1e-9 {
            break;
        }
        let (ecef, (lat, lon, alt)) = path.ecef_lla_at(elapsed);
        let vel = path.velocity_enu(elapsed);
        let t = start.add_seconds(elapsed);
        let utc = gnss_core::time::format_utc(&t, leap_seconds);
        for ch in channels {
            // The pilot component duplicates the data component's geometry.
            if ch.is_pilot {
                continue;
            }
            let g: Geometry = if let Some(geph) = &ch.glonass_eph {
                solve_glonass_geometry(geph, ecef, t.absolute(), (lat, lon))
            } else {
                solve_geometry(&ch.setup.eph, ecef, t.absolute(), (lat, lon))
            };
            let (iono_s, tropo_s) =
                atmo_delays_s(&ch.atmo, lat, lon, alt, g.az, g.el, t.tow, ch.carrier_hz);
            rows.push(TruthRow {
                elapsed_s: elapsed,
                utc: utc.clone(),
                week: t.week,
                tow: t.tow,
                lat,
                lon,
                alt,
                ecef,
                vel_enu: vel,
                system: ch.system.as_str(),
                signal: ch.signal,
                prn: ch.setup.prn,
                az_deg: g.az,
                el_deg: g.el,
                range_m: g.range,
                range_rate_mps: g.range_rate,
                doppler_hz: doppler_from_delay_rate_at(ch.carrier_hz, g.delay_rate),
                cn0_dbhz: ch.setup.cn0_dbhz,
                iono_m: iono_s * gnss_core::coords::C,
                tropo_m: tropo_s * gnss_core::coords::C,
            });
        }
    }
    rows
}
