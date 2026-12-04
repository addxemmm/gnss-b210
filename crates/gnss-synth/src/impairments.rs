//! Optional physical-channel and RF impairments.
//!
//! Everything in this module is composable and **off by default**: when
//! [`Impairments::default`] is used the synthesizer performs no extra numeric
//! work, so the baseline IQ stream stays bit-identical.
//!
//! The impairments are split by where they act:
//!
//! * [`ElevCn0Model`] and [`MaskSector`] scale (or zero) a channel's amplitude
//!   per millisecond.  [`apply_channel_impairments`] evaluates the satellite
//!   geometry on the same 1 ms grid the planner uses and stores the resulting
//!   gain in [`crate::plan::MsStep::amp_scale`].
//! * [`MultipathConfig`] adds a second, delayed and Doppler-shifted replica of
//!   every visible channel while the samples are rendered.
//! * [`JammerSpec`] injects a complex CW tone or deterministic complex AWGN
//!   inside a closed-open window `[start_s, end_s)` and is accounted for in the
//!   AGC budget so the int16 output does not clip.

use anyhow::{bail, Result};

use crate::plan::Channel;
use crate::trajectory::RxPath;

/// Zenith gain (dB) of the [`ElevCn0Model::Hemisphere`] model.
pub const HEMISPHERE_ZENITH_DB: f64 = 0.0;
/// Lowest elevation (deg) the hemisphere model is calibrated at.
pub const HEMISPHERE_MIN_EL_DEG: f64 = 5.0;
/// Gain (dB) at [`HEMISPHERE_MIN_EL_DEG`].
pub const HEMISPHERE_MIN_EL_DB: f64 = -8.0;

/// Elevation-dependent C/N0 (antenna-gain) model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ElevCn0Model {
    /// No elevation dependence (baseline).
    #[default]
    Off,
    /// Smooth patch-antenna roll-off: 0 dB at zenith, about -8 dB at 5 deg.
    Hemisphere,
}

impl ElevCn0Model {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Hemisphere => "hemisphere",
        }
    }

    /// Parse the `--elev-cn0-model` value.
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "off" | "none" => Ok(Self::Off),
            "hemisphere" | "patch" => Ok(Self::Hemisphere),
            other => bail!("invalid --elev-cn0-model '{other}'; expected off|hemisphere"),
        }
    }

    /// Gain in dB at `el_deg` above the local horizon.
    ///
    /// The hemisphere model uses `-8 * ((90 - el) / 85)^2`, clamped to
    /// `[0, 90]` deg elevation.  It is 0 dB at zenith, -8 dB at 5 deg and
    /// decreases monotonically towards the horizon.
    pub fn gain_db(self, el_deg: f64) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Hemisphere => {
                let el = el_deg.clamp(0.0, 90.0);
                let x = (90.0 - el) / (90.0 - HEMISPHERE_MIN_EL_DEG);
                if x <= 0.0 {
                    HEMISPHERE_ZENITH_DB
                } else {
                    HEMISPHERE_MIN_EL_DB * x * x
                }
            }
        }
    }

    /// Linear amplitude gain at `el_deg`.
    pub fn gain_linear(self, el_deg: f64) -> f64 {
        10f64.powf(self.gain_db(el_deg) / 20.0)
    }
}

/// Azimuth sector below which a satellite is masked.
///
/// `az1 <= az2` is a plain sector; `az1 > az2` wraps through north, so
/// `330:30:40` covers 330..360 and 0..30 deg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskSector {
    pub az1_deg: f64,
    pub az2_deg: f64,
    pub min_elev_deg: f64,
}

impl MaskSector {
    /// Parse `AZ1:AZ2:MIN_ELEV_DEG`.
    pub fn parse(spec: &str) -> Result<Self> {
        let parts: Vec<&str> = spec.split(':').collect();
        if parts.len() != 3 {
            bail!("invalid --mask-sector '{spec}'; expected AZ1:AZ2:MIN_ELEV_DEG");
        }
        let az1_deg = parse_f64(parts[0], "azimuth start", spec)?;
        let az2_deg = parse_f64(parts[1], "azimuth end", spec)?;
        let min_elev_deg = parse_f64(parts[2], "minimum elevation", spec)?;
        if !(0.0..=360.0).contains(&az1_deg) || !(0.0..=360.0).contains(&az2_deg) {
            bail!("invalid --mask-sector '{spec}': azimuths must be within 0..=360 deg");
        }
        if !(0.0..=90.0).contains(&min_elev_deg) {
            bail!("invalid --mask-sector '{spec}': min elevation must be within 0..=90 deg");
        }
        Ok(Self {
            az1_deg,
            az2_deg,
            min_elev_deg,
        })
    }

    /// True when `az_deg` lies inside the (possibly wrap-around) sector.
    pub fn contains_az(&self, az_deg: f64) -> bool {
        let az = az_deg.rem_euclid(360.0);
        if self.az1_deg <= self.az2_deg {
            az >= self.az1_deg && az <= self.az2_deg
        } else {
            az >= self.az1_deg || az <= self.az2_deg
        }
    }

    /// True when a satellite at `(az_deg, el_deg)` is masked by this sector.
    pub fn masks(&self, az_deg: f64, el_deg: f64) -> bool {
        el_deg < self.min_elev_deg && self.contains_az(az_deg)
    }
}

/// Two-ray specular multipath: one attenuated, delayed, slowly drifting echo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MultipathConfig {
    /// Echo delay in C/A chips (`> 0`).
    pub delay_chips: f64,
    /// Echo attenuation in dB (`>= 0`).
    pub atten_db: f64,
    /// Additional echo Doppler relative to the direct path (Hz).
    pub dopp_hz: f64,
}

impl MultipathConfig {
    /// Parse `DELAY_CHIPS:ATTEN_DB:DOPP_HZ`.
    pub fn parse(spec: &str) -> Result<Self> {
        let parts: Vec<&str> = spec.split(':').collect();
        if parts.len() != 3 {
            bail!("invalid --multipath '{spec}'; expected DELAY_CHIPS:ATTEN_DB:DOPP_HZ");
        }
        let delay_chips = parse_f64(parts[0], "delay", spec)?;
        let atten_db = parse_f64(parts[1], "attenuation", spec)?;
        let dopp_hz = parse_f64(parts[2], "Doppler", spec)?;
        if delay_chips <= 0.0 {
            bail!("invalid --multipath '{spec}': delay_chips must be > 0");
        }
        if atten_db < 0.0 {
            bail!("invalid --multipath '{spec}': atten_db must be >= 0");
        }
        Ok(Self {
            delay_chips,
            atten_db,
            dopp_hz,
        })
    }

    /// Linear amplitude gain of the echo relative to the direct ray.
    pub fn gain_linear(&self) -> f64 {
        10f64.powf(-self.atten_db / 20.0)
    }
}

/// Waveform of a [`JammerSpec`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JammerKind {
    /// Complex CW tone at `offset_hz`.
    Cw,
    /// Deterministic complex AWGN centred on `offset_hz`.
    Band,
}

impl JammerKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cw => "cw",
            Self::Band => "band",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cw" => Ok(Self::Cw),
            "band" | "awgn" | "noise" => Ok(Self::Band),
            other => bail!("invalid jammer kind '{other}'; expected cw|band"),
        }
    }
}

/// One jammer active inside the closed-open window `[start_s, end_s)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JammerSpec {
    pub kind: JammerKind,
    /// CW tone frequency, or centre of the noise band (Hz, baseband).
    pub offset_hz: f64,
    /// J/S ratio in dB relative to the nominal composite signal power.
    pub jsr_db: f64,
    pub start_s: f64,
    pub end_s: f64,
}

impl JammerSpec {
    /// Parse `cw|band:OFFSET_HZ:JSR_DB:START_S:END_S`.
    pub fn parse(spec: &str) -> Result<Self> {
        let parts: Vec<&str> = spec.split(':').collect();
        if parts.len() != 5 {
            bail!("invalid --jammer '{spec}'; expected cw|band:OFFSET_HZ:JSR_DB:START_S:END_S");
        }
        let kind = JammerKind::parse(parts[0])?;
        let offset_hz = parse_f64(parts[1], "offset", spec)?;
        let jsr_db = parse_f64(parts[2], "J/S", spec)?;
        let start_s = parse_f64(parts[3], "start", spec)?;
        let end_s = parse_f64(parts[4], "end", spec)?;
        if start_s < 0.0 {
            bail!("invalid --jammer '{spec}': start_s must be >= 0");
        }
        if end_s <= start_s {
            bail!("invalid --jammer '{spec}': require 0 <= start_s < end_s");
        }
        Ok(Self {
            kind,
            offset_hz,
            jsr_db,
            start_s,
            end_s,
        })
    }

    /// True when the closed-open window contains `t_s`.
    pub fn active_at(&self, t_s: f64) -> bool {
        t_s >= self.start_s && t_s < self.end_s
    }

    /// Complex power of this jammer for a nominal composite signal power.
    pub fn complex_power(&self, signal_power: f64) -> f64 {
        signal_power * 10f64.powf(self.jsr_db / 10.0)
    }
}

/// All optional impairments.  [`Default`] means "all off".
#[derive(Clone, Debug, Default)]
pub struct Impairments {
    pub elev_cn0_model: ElevCn0Model,
    pub mask_sectors: Vec<MaskSector>,
    pub multipath: Option<MultipathConfig>,
    pub jammers: Vec<JammerSpec>,
}

impl Impairments {
    /// True when nothing is enabled, i.e. the baseline synthesizer path.
    pub fn is_off(&self) -> bool {
        self.elev_cn0_model == ElevCn0Model::Off
            && self.mask_sectors.is_empty()
            && self.multipath.is_none()
            && self.jammers.is_empty()
    }

    /// Worst-case (all windows simultaneously open) complex jammer power.
    pub fn worst_case_jammer_power(&self, signal_power: f64) -> f64 {
        self.jammers
            .iter()
            .map(|j| j.complex_power(signal_power))
            .sum()
    }

    /// True when the per-millisecond amplitude plan has to be evaluated.
    pub fn needs_epoch_gains(&self) -> bool {
        self.elev_cn0_model != ElevCn0Model::Off || !self.mask_sectors.is_empty()
    }

    /// Reject configurations the synthesizer cannot honour.
    pub fn validate(&self, sample_rate: f64) -> Result<()> {
        if let Some(mp) = self.multipath {
            if !(mp.delay_chips.is_finite() && mp.delay_chips > 0.0) {
                bail!("multipath delay_chips must be finite and > 0");
            }
            if !(mp.atten_db.is_finite() && mp.atten_db >= 0.0) {
                bail!("multipath atten_db must be finite and >= 0");
            }
            if !mp.dopp_hz.is_finite() {
                bail!("multipath dopp_hz must be finite");
            }
        }
        for sector in &self.mask_sectors {
            if !(sector.az1_deg.is_finite() && sector.az2_deg.is_finite()) {
                bail!("mask-sector azimuths must be finite");
            }
            if !(sector.min_elev_deg.is_finite() && (0.0..=90.0).contains(&sector.min_elev_deg)) {
                bail!("mask-sector min elevation must be within 0..=90 deg");
            }
        }
        for jammer in &self.jammers {
            if !(jammer.offset_hz.is_finite() && jammer.jsr_db.is_finite()) {
                bail!("jammer offset and J/S must be finite");
            }
            if !(jammer.start_s.is_finite()
                && jammer.end_s.is_finite()
                && jammer.start_s >= 0.0
                && jammer.end_s > jammer.start_s)
            {
                bail!("invalid jammer window {}:{}", jammer.start_s, jammer.end_s);
            }
            if jammer.offset_hz.abs() >= sample_rate / 2.0 {
                bail!(
                    "jammer offset {:.0} Hz must be within +/-{:.0} Hz (Nyquist)",
                    jammer.offset_hz,
                    sample_rate / 2.0
                );
            }
        }
        Ok(())
    }
}

fn parse_f64(value: &str, what: &str, spec: &str) -> Result<f64> {
    let parsed: f64 = value
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("invalid {what} in '{spec}'"))?;
    if !parsed.is_finite() {
        bail!("invalid {what} in '{spec}': must be finite");
    }
    Ok(parsed)
}

/// Per-satellite impairment summary recorded in `manifest.json`.
#[derive(Clone, Debug)]
pub struct SvImpairment {
    pub system: &'static str,
    pub signal: &'static str,
    pub prn: u8,
    pub total_ms: usize,
    pub masked_ms: usize,
    pub min_elev_deg: f64,
    pub max_elev_deg: f64,
    /// Mean amplitude gain (dB) over the visible milliseconds.
    pub mean_gain_db: Option<f64>,
}

/// Evaluate elevation gain and azimuth masking on the 1 ms grid.
///
/// Returns one summary per channel.  When no elevation/mask impairment is
/// configured this is a no-op and the channel steps keep `amp_scale == 1.0`.
pub fn apply_channel_impairments(
    channels: &mut [Channel],
    impairments: &Impairments,
    start_abs: f64,
    path: &RxPath,
) -> Vec<SvImpairment> {
    if !impairments.needs_epoch_gains() {
        return Vec::new();
    }
    let mut report = Vec::with_capacity(channels.len());
    for channel in channels {
        let total_ms = channel.steps.len();
        let mut masked_ms = 0usize;
        let mut visible_ms = 0usize;
        let mut min_el = f64::INFINITY;
        let mut max_el = f64::NEG_INFINITY;
        let mut gain_sum = 0.0f64;
        for k in 0..total_ms {
            let elapsed_s = k as f64 * 1e-3;
            let (az_deg, el_deg) =
                crate::plan::satellite_az_el(channel, start_abs, path, elapsed_s);
            min_el = min_el.min(el_deg);
            max_el = max_el.max(el_deg);
            let gain = impairments.elev_cn0_model.gain_linear(el_deg);
            let masked = impairments
                .mask_sectors
                .iter()
                .any(|sector| sector.masks(az_deg, el_deg));
            let scale = if masked { 0.0 } else { gain };
            if masked {
                masked_ms += 1;
            } else {
                visible_ms += 1;
                gain_sum += gain;
            }
            channel.steps[k].amp_scale = scale as f32;
        }
        let mean_gain_db = if visible_ms > 0 {
            Some(20.0 * (gain_sum / visible_ms as f64).log10())
        } else {
            None
        };
        report.push(SvImpairment {
            system: channel.system.as_str(),
            signal: channel.signal,
            prn: channel.setup.prn,
            total_ms,
            masked_ms,
            min_elev_deg: if min_el.is_finite() { min_el } else { 0.0 },
            max_elev_deg: if max_el.is_finite() { max_el } else { 0.0 },
            mean_gain_db,
        });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hemisphere_rolls_off_monotonically() {
        assert_eq!(ElevCn0Model::Off.gain_db(5.0), 0.0);
        assert!(ElevCn0Model::Hemisphere.gain_db(90.0).abs() < 1e-12);
        assert!((ElevCn0Model::Hemisphere.gain_db(5.0) - (-8.0)).abs() < 1e-9);
        let mut previous = f64::NEG_INFINITY;
        for tenth in 0..=900 {
            let el = tenth as f64 / 10.0;
            let db = ElevCn0Model::Hemisphere.gain_db(el);
            assert!(db >= previous - 1e-12, "gain not monotonic at {el} deg");
            assert!(db <= 0.0 + 1e-12, "gain above zenith at {el} deg");
            previous = db;
        }
        assert!(ElevCn0Model::Hemisphere.gain_linear(10.0) < 1.0);
    }

    #[test]
    fn mask_sector_parses_and_wraps() {
        let sector = MaskSector::parse("330:30:40").unwrap();
        assert!(sector.contains_az(350.0));
        assert!(sector.contains_az(10.0));
        assert!(sector.contains_az(0.0));
        assert!(sector.contains_az(330.0));
        assert!(sector.contains_az(30.0));
        assert!(!sector.contains_az(180.0));
        assert!(sector.masks(350.0, 20.0));
        assert!(!sector.masks(350.0, 45.0));
        assert!(!sector.masks(180.0, 20.0));

        let plain = MaskSector::parse("10:90:5").unwrap();
        assert!(plain.contains_az(10.0) && plain.contains_az(90.0));
        assert!(!plain.contains_az(100.0));

        assert!(MaskSector::parse("0:10").is_err());
        assert!(MaskSector::parse("0:10:91").is_err());
        assert!(MaskSector::parse("-1:10:5").is_err());
        assert!(MaskSector::parse("0:361:5").is_err());
        assert!(MaskSector::parse("NaN:10:5").is_err());
    }

    #[test]
    fn multipath_validates_and_computes_gain() {
        let mp = MultipathConfig::parse("1.5:6:0.5").unwrap();
        assert_eq!(mp.delay_chips, 1.5);
        assert!((mp.gain_linear() - 10f64.powf(-6.0 / 20.0)).abs() < 1e-12);
        assert!(MultipathConfig::parse("0:6:0").is_err());
        assert!(MultipathConfig::parse("-1:6:0").is_err());
        assert!(MultipathConfig::parse("1:-6:0").is_err());
        assert!(MultipathConfig::parse("1:6").is_err());
    }

    #[test]
    fn jammer_parses_windows_and_power() {
        let cw = JammerSpec::parse("cw:100000:20:2:6").unwrap();
        assert_eq!(cw.kind, JammerKind::Cw);
        assert!(cw.active_at(2.0));
        assert!(cw.active_at(5.999));
        assert!(!cw.active_at(6.0));
        assert!(!cw.active_at(1.999));
        let power = cw.complex_power(0.5);
        assert!((power / 0.5 - 100.0).abs() < 1e-9, "20 dB is 100x");

        let band = JammerSpec::parse("band:-50000:10:0:1").unwrap();
        assert_eq!(band.kind, JammerKind::Band);
        assert!(band.active_at(0.0));
        assert!(!band.active_at(1.0));

        assert!(JammerSpec::parse("cw:0:10:5:5").is_err());
        assert!(JammerSpec::parse("cw:0:10:-1:5").is_err());
        assert!(JammerSpec::parse("cw:NaN:10:0:5").is_err());
        assert!(JammerSpec::parse("sweep:0:10:0:5").is_err());
        assert!(JammerSpec::parse("cw:0:10").is_err());
    }

    #[test]
    fn default_impairments_are_off() {
        assert!(Impairments::default().is_off());
        let mut imp = Impairments {
            elev_cn0_model: ElevCn0Model::Hemisphere,
            ..Impairments::default()
        };
        assert!(!imp.is_off());
        imp.elev_cn0_model = ElevCn0Model::Off;
        imp.jammers
            .push(JammerSpec::parse("cw:1000:3:0:1").unwrap());
        assert!(!imp.is_off());
        assert!((imp.worst_case_jammer_power(2.0) - 2.0 * 10f64.powf(0.3)).abs() < 1e-12);
    }
}
