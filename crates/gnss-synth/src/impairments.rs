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

use anyhow::{bail, Context, Result};

use crate::plan::{Channel, GnssSystem};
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

/// One satellite identifier used by [`MultipathSelector::Svs`].
///
/// `system == None` matches the PRN in any constellation (useful in
/// single-system scenarios); `system == Some(..)` matches system + PRN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SvId {
    pub system: Option<GnssSystem>,
    pub prn: u8,
}

impl SvId {
    /// Parse `G02`, `GPS07`, `GPS:07`, `C12`, `E05`, `R01`, `J03` or a bare PRN.
    pub fn parse(token: &str) -> Result<Self> {
        let token = token.trim();
        if token.is_empty() {
            bail!("empty satellite selector token");
        }
        let split = token
            .find(|c: char| c.is_ascii_digit())
            .ok_or_else(|| anyhow::anyhow!("expected SYSTEM+PRN e.g. G02, got '{token}'"))?;
        let (prefix, digits) = token.split_at(split);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            bail!("expected SYSTEM+PRN e.g. G02, got '{token}'");
        }
        let prn: u8 = digits
            .parse()
            .map_err(|_| anyhow::anyhow!("invalid PRN in '{token}'"))?;
        if prn == 0 {
            bail!("PRN must be >= 1 in '{token}'");
        }
        let prefix = prefix.trim();
        let system = if prefix.is_empty() {
            None
        } else {
            Some(parse_system_prefix(prefix).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown system prefix '{prefix}' in '{token}'; expected G/GPS, C/BDS, E/GAL, R/GLO or J/QZSS"
                )
            })?)
        };
        Ok(Self { system, prn })
    }

    /// True when this identifier selects `(system, prn)`.
    pub fn matches(&self, system: GnssSystem, prn: u8) -> bool {
        self.prn == prn && self.system.is_none_or(|wanted| wanted == system)
    }

    /// Canonical label (`G02`, `C12`, ...), or a two-digit bare PRN.
    pub fn label(&self) -> String {
        match self.system {
            Some(system) => format!("{}{:02}", system_prefix(system), self.prn),
            None => format!("{:02}", self.prn),
        }
    }

    fn validate(&self) -> Result<()> {
        if self.prn == 0 {
            bail!("satellite selector PRN must be >= 1");
        }
        Ok(())
    }
}

fn system_prefix(system: GnssSystem) -> char {
    match system {
        GnssSystem::Gps => 'G',
        GnssSystem::Beidou => 'C',
        GnssSystem::Galileo => 'E',
        GnssSystem::Glonass => 'R',
        GnssSystem::Qzss => 'J',
    }
}

fn parse_system_prefix(prefix: &str) -> Option<GnssSystem> {
    let cleaned: String = prefix
        .chars()
        .filter(|c| !matches!(c, ':' | '-' | '_' | ' '))
        .collect::<String>()
        .to_ascii_uppercase();
    match cleaned.as_str() {
        "G" | "GPS" => Some(GnssSystem::Gps),
        "C" | "BDS" | "BD" | "BEIDOU" => Some(GnssSystem::Beidou),
        "E" | "GAL" | "GALILEO" => Some(GnssSystem::Galileo),
        "R" | "GLO" | "GLONASS" => Some(GnssSystem::Glonass),
        "J" | "QZSS" => Some(GnssSystem::Qzss),
        _ => None,
    }
}

/// Channel selector for [`MultipathConfig`].
#[derive(Clone, Debug, Default, PartialEq)]
pub enum MultipathSelector {
    /// Every channel (default, backwards-compatible with `--multipath` alone).
    #[default]
    All,
    /// Only the listed system+PRN identifiers.
    Svs(Vec<SvId>),
    /// Only channels whose elevation is below `max_elev_deg` (e.g. `elev<35`).
    ElevBelow(f64),
}

impl MultipathSelector {
    /// Parse `all`, a comma-separated SV list (`G02,G07,C12,E05`) or
    /// `elev<DEG`.
    pub fn parse(spec: &str) -> Result<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            bail!("invalid --multipath-sv '': selector is empty");
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower == "all" {
            return Ok(Self::All);
        }
        if let Some(rest) = lower
            .strip_prefix("elev<")
            .or_else(|| lower.strip_prefix("el<"))
        {
            if rest.contains(',') {
                bail!(
                    "invalid --multipath-sv '{spec}': elev<DEG cannot be combined with an SV list"
                );
            }
            let max_elev_deg: f64 = rest.trim().parse().map_err(|_| {
                anyhow::anyhow!("invalid elevation threshold in --multipath-sv '{spec}'")
            })?;
            if !(max_elev_deg.is_finite() && (0.0..=90.0).contains(&max_elev_deg)) {
                bail!(
                    "invalid --multipath-sv '{spec}': elevation threshold must be within 0..=90 deg"
                );
            }
            return Ok(Self::ElevBelow(max_elev_deg));
        }
        if lower.starts_with("elev<") || lower.starts_with("el<") || lower.contains('<') {
            bail!("invalid --multipath-sv '{spec}'; expected G02,G07,... or elev<DEG");
        }
        let mut svs = Vec::new();
        for token in trimmed.split(',') {
            let id = SvId::parse(token)
                .map_err(|err| anyhow::anyhow!("invalid --multipath-sv '{spec}': {err}"))?;
            if !svs.contains(&id) {
                svs.push(id);
            }
        }
        if svs.is_empty() {
            bail!("invalid --multipath-sv '{spec}': selector is empty");
        }
        Ok(Self::Svs(svs))
    }

    /// Short machine-readable kind for `manifest.json`.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Svs(_) => "sv_list",
            Self::ElevBelow(_) => "elev_below",
        }
    }

    /// Canonical selector string for `manifest.json`.
    pub fn spec_string(&self) -> String {
        match self {
            Self::All => "all".to_string(),
            Self::Svs(svs) => svs.iter().map(SvId::label).collect::<Vec<_>>().join(","),
            Self::ElevBelow(deg) => format!("elev<{deg}"),
        }
    }

    /// Selected SV labels (empty for [`Self::All`] and [`Self::ElevBelow`]).
    pub fn sv_labels(&self) -> Vec<String> {
        match self {
            Self::Svs(svs) => svs.iter().map(SvId::label).collect(),
            _ => Vec::new(),
        }
    }

    /// Elevation threshold for [`Self::ElevBelow`].
    pub fn max_elev_deg(&self) -> Option<f64> {
        match self {
            Self::ElevBelow(deg) => Some(*deg),
            _ => None,
        }
    }

    /// True when `(system, prn)` is selected by an SV-list selector.  For
    /// [`Self::All`] this is always true; [`Self::ElevBelow`] is evaluated per
    /// millisecond against elevation.
    pub fn matches_channel(&self, system: GnssSystem, prn: u8) -> bool {
        match self {
            Self::All => true,
            Self::Svs(svs) => svs.iter().any(|id| id.matches(system, prn)),
            // The per-ms gate is applied from elevation; assume eligible here.
            Self::ElevBelow(_) => true,
        }
    }

    fn validate(&self) -> Result<()> {
        match self {
            Self::All => Ok(()),
            Self::Svs(svs) => {
                if svs.is_empty() {
                    bail!("multipath selector SV list must not be empty");
                }
                for id in svs {
                    id.validate()?;
                }
                Ok(())
            }
            Self::ElevBelow(deg) => {
                if !(deg.is_finite() && (0.0..=90.0).contains(deg)) {
                    bail!("multipath elevation threshold must be finite and within 0..=90 deg");
                }
                Ok(())
            }
        }
    }
}

/// Two-ray specular multipath: one attenuated, delayed, slowly drifting echo.
#[derive(Clone, Debug, PartialEq)]
pub struct MultipathConfig {
    /// Echo delay in C/A chips (`> 0`).
    pub delay_chips: f64,
    /// Echo attenuation in dB (`>= 0`).
    pub atten_db: f64,
    /// Additional echo Doppler relative to the direct path (Hz).
    pub dopp_hz: f64,
    /// Channels that receive the echo (default: all channels).
    pub selector: MultipathSelector,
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
            selector: MultipathSelector::All,
        })
    }

    /// Attach a [`MultipathSelector`] parsed from `--multipath-sv`.
    pub fn with_selector(mut self, selector: MultipathSelector) -> Self {
        self.selector = selector;
        self
    }

    /// Linear amplitude gain of the echo relative to the direct ray.
    pub fn gain_linear(&self) -> f64 {
        10f64.powf(-self.atten_db / 20.0)
    }
}

/// 360-degree piecewise-linear urban horizon skyline mask.
///
/// Points are sorted by azimuth in `[0, 360)`; the segment between the last
/// and first azimuth wraps across north (`360° -> 0°`).  A satellite is masked
/// when its elevation is strictly below the interpolated skyline threshold.
#[derive(Clone, Debug, PartialEq)]
pub struct HorizonProfile {
    points: Vec<(f64, f64)>,
    source: String,
}

impl HorizonProfile {
    /// Parse inline `AZ:EL,AZ:EL,...` or `@FILE` containing one `AZ,EL` /
    /// `AZ:EL` pair per non-comment line.
    pub fn parse(spec: &str) -> Result<Self> {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            bail!("invalid --horizon-profile '': spec is empty");
        }
        if let Some(path) = trimmed.strip_prefix('@') {
            let path = path.trim();
            if path.is_empty() {
                bail!("invalid --horizon-profile '@': missing file path");
            }
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("cannot read horizon profile {path}"))?;
            let mut pairs = Vec::new();
            for (line_no, raw) in text.lines().enumerate() {
                let line = raw.split('#').next().unwrap_or("").trim();
                if line.is_empty() {
                    continue;
                }
                let pair = parse_horizon_pair(line)
                    .with_context(|| format!("horizon profile {path} line {}", line_no + 1))?;
                pairs.push(pair);
            }
            Self::from_pairs(pairs, trimmed.to_string())
        } else {
            let mut pairs = Vec::new();
            for token in trimmed.split(',') {
                let token = token.trim();
                if token.is_empty() {
                    bail!("invalid --horizon-profile '{spec}': empty entry");
                }
                let pair = parse_horizon_pair(token)
                    .with_context(|| format!("invalid --horizon-profile '{spec}'"))?;
                pairs.push(pair);
            }
            Self::from_pairs(pairs, trimmed.to_string())
        }
    }

    /// Build a profile from validated `(az_deg, min_elev_deg)` pairs.
    pub fn from_pairs(mut points: Vec<(f64, f64)>, source: impl Into<String>) -> Result<Self> {
        if points.is_empty() {
            bail!("horizon profile has no az:el points");
        }
        for &(az, el) in &points {
            if !(az.is_finite() && (0.0..=360.0).contains(&az)) {
                bail!("horizon profile azimuth {az} must be within 0..=360 deg");
            }
            if !(el.is_finite() && (0.0..=90.0).contains(&el)) {
                bail!("horizon profile elevation {el} must be within 0..=90 deg");
            }
        }
        let mut normalized: Vec<(f64, f64)> = points
            .drain(..)
            .map(|(az, el)| (if az == 360.0 { 0.0 } else { az }, el))
            .collect();
        normalized.sort_by(|a, b| a.0.total_cmp(&b.0));
        for w in normalized.windows(2) {
            if (w[1].0 - w[0].0).abs() < 1e-9 {
                bail!("horizon profile has duplicate azimuth {:.3} deg", w[0].0);
            }
        }
        Ok(Self {
            points: normalized,
            source: source.into(),
        })
    }

    /// Sorted `(az_deg, min_elev_deg)` vertices.
    pub fn points(&self) -> &[(f64, f64)] {
        &self.points
    }

    /// Original `--horizon-profile` spec (inline or `@path`).
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Continuous skyline elevation threshold at `az_deg`, with wrap-around
    /// across `360° -> 0°`.
    pub fn elevation_at(&self, az_deg: f64) -> f64 {
        let pts = &self.points;
        if pts.len() == 1 {
            return pts[0].1;
        }
        let az = az_deg.rem_euclid(360.0);
        match pts.binary_search_by(|p| p.0.total_cmp(&az)) {
            Ok(i) => pts[i].1,
            Err(i) => {
                let (a, b) = if i == 0 {
                    (
                        (pts[pts.len() - 1].0 - 360.0, pts[pts.len() - 1].1),
                        (pts[0].0, pts[0].1),
                    )
                } else if i == pts.len() {
                    (
                        (pts[pts.len() - 1].0, pts[pts.len() - 1].1),
                        (pts[0].0 + 360.0, pts[0].1),
                    )
                } else {
                    (pts[i - 1], pts[i])
                };
                let span = b.0 - a.0;
                let f = if span > 0.0 { (az - a.0) / span } else { 0.0 };
                a.1 + (b.1 - a.1) * f
            }
        }
    }

    /// True when a satellite at `(az_deg, el_deg)` is below the skyline.
    pub fn masks(&self, az_deg: f64, el_deg: f64) -> bool {
        el_deg < self.elevation_at(az_deg)
    }

    /// Reject configurations the synthesizer cannot honour.
    pub fn validate(&self) -> Result<()> {
        if self.points.is_empty() {
            bail!("horizon profile has no az:el points");
        }
        let mut prev: Option<f64> = None;
        for &(az, el) in &self.points {
            if !(az.is_finite() && (0.0..360.0).contains(&az)) {
                bail!("horizon profile azimuth {az} must be within 0..360 deg");
            }
            if !(el.is_finite() && (0.0..=90.0).contains(&el)) {
                bail!("horizon profile elevation {el} must be within 0..=90 deg");
            }
            if let Some(p) = prev {
                if az <= p {
                    bail!("horizon profile azimuths must be strictly increasing");
                }
            }
            prev = Some(az);
        }
        Ok(())
    }
}

fn parse_horizon_pair(token: &str) -> Result<(f64, f64)> {
    let (az_str, el_str) = if let Some((a, b)) = token.split_once(':') {
        (a, b)
    } else if let Some((a, b)) = token.split_once(',') {
        (a, b)
    } else {
        bail!("expected AZ:EL or AZ,EL, got '{token}'");
    };
    let az = parse_f64(az_str, "azimuth", token)?;
    let el = parse_f64(el_str, "elevation", token)?;
    if !(0.0..=360.0).contains(&az) {
        bail!("invalid azimuth {az} in '{token}': must be within 0..=360 deg");
    }
    if !(0.0..=90.0).contains(&el) {
        bail!("invalid elevation {el} in '{token}': must be within 0..=90 deg");
    }
    Ok((if az == 360.0 { 0.0 } else { az }, el))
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
    pub horizon_profile: Option<HorizonProfile>,
    pub multipath: Option<MultipathConfig>,
    pub jammers: Vec<JammerSpec>,
}

impl Impairments {
    /// True when nothing is enabled, i.e. the baseline synthesizer path.
    pub fn is_off(&self) -> bool {
        self.elev_cn0_model == ElevCn0Model::Off
            && self.mask_sectors.is_empty()
            && self.horizon_profile.is_none()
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
        self.elev_cn0_model != ElevCn0Model::Off
            || !self.mask_sectors.is_empty()
            || self.horizon_profile.is_some()
    }

    /// Reject configurations the synthesizer cannot honour.
    pub fn validate(&self, sample_rate: f64) -> Result<()> {
        if let Some(mp) = &self.multipath {
            if !(mp.delay_chips.is_finite() && mp.delay_chips > 0.0) {
                bail!("multipath delay_chips must be finite and > 0");
            }
            if !(mp.atten_db.is_finite() && mp.atten_db >= 0.0) {
                bail!("multipath atten_db must be finite and >= 0");
            }
            if !mp.dopp_hz.is_finite() {
                bail!("multipath dopp_hz must be finite");
            }
            mp.selector.validate()?;
        }
        if let Some(profile) = &self.horizon_profile {
            profile.validate()?;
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
    pub multipath_ms: usize,
    pub min_elev_deg: f64,
    pub max_elev_deg: f64,
    /// Mean amplitude gain (dB) over the visible milliseconds.
    pub mean_gain_db: Option<f64>,
}

/// Evaluate elevation gain, azimuth/horizon masking and multipath gating on the
/// 1 ms grid.
///
/// Returns one summary per channel when the geometry grid is needed.  When no
/// elevation/mask/horizon impairment and no elevation-gated multipath is
/// configured this is a no-op and the channel steps keep `amp_scale == 1.0`
/// and `mp_scale == 1.0` (except for an explicit SV-list multipath selector,
/// which only toggles `mp_scale` and needs no geometry).
pub fn apply_channel_impairments(
    channels: &mut [Channel],
    impairments: &Impairments,
    start_abs: f64,
    path: &RxPath,
) -> Vec<SvImpairment> {
    let mp_elev_threshold = impairments
        .multipath
        .as_ref()
        .and_then(|mp| mp.selector.max_elev_deg());
    let needs_geom = impairments.needs_epoch_gains() || mp_elev_threshold.is_some();
    if !needs_geom {
        // An explicit SV-list multipath selector needs no geometry; an `all`
        // selector leaves the planner's `mp_scale == 1.0` untouched.
        if let Some(mp) = &impairments.multipath {
            if matches!(mp.selector, MultipathSelector::Svs(_)) {
                for channel in channels.iter_mut() {
                    let enabled = mp
                        .selector
                        .matches_channel(channel.system, channel.setup.prn);
                    let scale = if enabled { 1.0 } else { 0.0 };
                    for step in &mut channel.steps {
                        step.mp_scale = scale;
                    }
                }
            }
        }
        return Vec::new();
    }
    let mut report = Vec::with_capacity(channels.len());
    for channel in channels {
        let total_ms = channel.steps.len();
        let mut masked_ms = 0usize;
        let mut multipath_ms = 0usize;
        let mut visible_ms = 0usize;
        let mut min_el = f64::INFINITY;
        let mut max_el = f64::NEG_INFINITY;
        let mut gain_sum = 0.0f64;
        let sv_selected = impairments.multipath.as_ref().map(|mp| {
            mp.selector
                .matches_channel(channel.system, channel.setup.prn)
        });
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
                .any(|sector| sector.masks(az_deg, el_deg))
                || impairments
                    .horizon_profile
                    .as_ref()
                    .is_some_and(|profile| profile.masks(az_deg, el_deg));
            let scale = if masked { 0.0 } else { gain };
            if masked {
                masked_ms += 1;
            } else {
                visible_ms += 1;
                gain_sum += gain;
            }
            channel.steps[k].amp_scale = scale as f32;

            let mp_scale = match &impairments.multipath {
                None => 1.0f32,
                Some(mp) => match &mp.selector {
                    MultipathSelector::All => 1.0,
                    MultipathSelector::Svs(_) => {
                        if sv_selected.unwrap_or(true) {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    MultipathSelector::ElevBelow(max_elev_deg) => {
                        if el_deg < *max_elev_deg {
                            1.0
                        } else {
                            0.0
                        }
                    }
                },
            };
            if mp_scale != 0.0 && impairments.multipath.is_some() {
                multipath_ms += 1;
            }
            channel.steps[k].mp_scale = mp_scale;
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
            multipath_ms,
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

        let imp = Impairments {
            horizon_profile: Some(HorizonProfile::parse("0:10,180:10").unwrap()),
            ..Impairments::default()
        };
        assert!(!imp.is_off());
        assert!(imp.needs_epoch_gains());
        let imp = Impairments {
            multipath: Some(
                MultipathConfig::parse("1.5:6:0")
                    .unwrap()
                    .with_selector(MultipathSelector::ElevBelow(35.0)),
            ),
            ..Impairments::default()
        };
        assert!(!imp.is_off());
        assert!(imp.validate(2_046_000.0).is_ok());
    }

    #[test]
    fn multipath_selector_parses_sv_lists_and_elevation() {
        let all = MultipathSelector::parse("all").unwrap();
        assert_eq!(all, MultipathSelector::All);
        assert_eq!(all.spec_string(), "all");
        assert!(all.matches_channel(GnssSystem::Gps, 2));

        let sel = MultipathSelector::parse("G02,G07,C12,E05, GPS:07").unwrap();
        assert_eq!(sel.kind(), "sv_list");
        assert_eq!(sel.spec_string(), "G02,G07,C12,E05");
        assert_eq!(sel.sv_labels(), vec!["G02", "G07", "C12", "E05"]);
        assert!(sel.matches_channel(GnssSystem::Gps, 2));
        assert!(sel.matches_channel(GnssSystem::Gps, 7));
        assert!(sel.matches_channel(GnssSystem::Beidou, 12));
        assert!(sel.matches_channel(GnssSystem::Galileo, 5));
        assert!(!sel.matches_channel(GnssSystem::Glonass, 2));
        assert!(!sel.matches_channel(GnssSystem::Gps, 3));

        let names = MultipathSelector::parse("BDS12,GALILEO05,GLONASS01,QZSS03").unwrap();
        assert_eq!(names.spec_string(), "C12,E05,R01,J03");
        assert!(names.matches_channel(GnssSystem::Beidou, 12));
        assert!(names.matches_channel(GnssSystem::Qzss, 3));

        let bare = MultipathSelector::parse("02").unwrap();
        assert!(bare.matches_channel(GnssSystem::Gps, 2));
        assert!(bare.matches_channel(GnssSystem::Galileo, 2));

        let elev = MultipathSelector::parse("elev<35").unwrap();
        assert_eq!(elev, MultipathSelector::ElevBelow(35.0));
        assert_eq!(elev.kind(), "elev_below");
        assert_eq!(elev.spec_string(), "elev<35");
        assert_eq!(elev.max_elev_deg(), Some(35.0));

        for bad in [
            "",
            "elev<",
            "elev<abc",
            "elev<-1",
            "elev<91",
            "elev<35,G02",
            "X02",
            "G0",
            "G",
            "G02,",
        ] {
            assert!(
                MultipathSelector::parse(bad).is_err(),
                "{bad:?} should fail"
            );
        }

        let mp = MultipathConfig::parse("1.5:6:0.5")
            .unwrap()
            .with_selector(elev);
        assert_eq!(mp.selector, MultipathSelector::ElevBelow(35.0));
    }

    #[test]
    fn horizon_profile_interpolates_with_wraparound() {
        let p = HorizonProfile::parse("300:30,60:10,180:20").unwrap();
        assert_eq!(p.points().len(), 3);
        assert_eq!(p.points()[0], (60.0, 10.0));
        // 0 deg is halfway between 300 (30 deg) and 60+360 (10 deg) -> 20 deg.
        assert!((p.elevation_at(0.0) - 20.0).abs() < 1e-12);
        assert!((p.elevation_at(360.0) - 20.0).abs() < 1e-12);
        assert!((p.elevation_at(330.0) - 25.0).abs() < 1e-12);
        assert!((p.elevation_at(30.0) - 15.0).abs() < 1e-12);
        assert!((p.elevation_at(60.0) - 10.0).abs() < 1e-12);
        assert!((p.elevation_at(120.0) - 15.0).abs() < 1e-12);
        assert!((p.elevation_at(300.0) - 30.0).abs() < 1e-12);
        // Continuity across the north wrap.
        assert!((p.elevation_at(359.999) - p.elevation_at(0.001)).abs() < 1e-3);
        assert!(p.masks(0.0, 19.9));
        assert!(!p.masks(0.0, 20.0));
        assert!(!p.masks(0.0, 25.0));

        let p360 = HorizonProfile::parse("360:40,90:10").unwrap();
        assert!(p360
            .points()
            .iter()
            .any(|&(az, el)| az == 0.0 && el == 40.0));
        assert!((p360.elevation_at(0.0) - 40.0).abs() < 1e-12);

        let single = HorizonProfile::parse("123:33").unwrap();
        assert_eq!(single.elevation_at(0.0), 33.0);
        assert_eq!(single.elevation_at(200.0), 33.0);
    }

    #[test]
    fn horizon_profile_file_and_validation() {
        let path = std::env::temp_dir().join("gnss_synth_horizon_test.txt");
        std::fs::write(&path, "# skyline\n\n0,15 # north\n90:22.5\n270, 8\n").unwrap();
        let spec = format!("@{}", path.display());
        let p = HorizonProfile::parse(&spec).unwrap();
        assert_eq!(p.points(), &[(0.0, 15.0), (90.0, 22.5), (270.0, 8.0)]);
        assert_eq!(p.source(), spec);
        std::fs::remove_file(&path).ok();

        for bad in [
            "",
            "@",
            "0",
            "10:20,",
            ":10",
            "10:",
            "-1:10",
            "361:10",
            "10:91",
            "10:-1",
            "10:NaN",
            "360:10,0:20",
            "10:20:30",
        ] {
            assert!(HorizonProfile::parse(bad).is_err(), "{bad:?} should fail");
        }
        let empty_path = std::env::temp_dir().join("gnss_synth_horizon_empty.txt");
        std::fs::write(&empty_path, "# only comments\n\n").unwrap();
        assert!(HorizonProfile::parse(&format!("@{}", empty_path.display())).is_err());
        std::fs::remove_file(&empty_path).ok();
    }
}
