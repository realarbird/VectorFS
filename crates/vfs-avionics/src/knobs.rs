//! What each of the panel's knobs, buttons and switches does to it, by the channel that
//! `assets-src/aircraft/trainer180/interaction_map.toml` gives it. They belong to the panel and
//! not to the flight controls, so they aren't recorded.

use vfs_core::math::{DEG, wrap_pi, wrap360};

use crate::state::{AnnunMode, AvionicsState, CdiSource, ClockBottomMode, ClockTopMode, XpdrMode};

/// The avionics controls that do nothing: there's no flight plan, and no emergency transmitter.
pub const WITHOUT_EFFECT: [&str; 2] = ["avionics.elt_on", "avionics.gps_fpl_page"];

/// How long the transponder identifies after its button is pressed, seconds.
const IDENT_S: f64 = 18.0;
const MAP_RANGES_NM: [u32; 5] = [2, 5, 10, 20, 40];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    AltimeterSetting,
    AttitudeBars,
    GyroCage,
    GyroSet,
    CourseSelector,
    EgtPointer,
    AnnunciatorMode,
    ClockUpper,
    ClockLower,
    ComTransmit,
    NavIdent,
    MarkerAudio,
    ComVolume,
    ComMhz,
    ComKhz,
    ComFlip,
    NavMhz,
    NavKhz,
    NavFlip,
    CourseSource,
    DirectTo,
    MapRange,
    TransponderMode,
    TransponderIdent,
    TransponderVfr,
    TransponderCursor,
    TransponderDigit,
}

impl Knob {
    /// The control of `channel`; `input_mode` tells apart two knobs on one frequency.
    pub fn of(channel: &str, input_mode: Option<&str>) -> Option<Self> {
        let mhz = input_mode == Some("freq_mhz");
        Some(match channel {
            "inst.altimeter_qnh_hpa" => Self::AltimeterSetting,
            "inst.attitude_ref_offset" => Self::AttitudeBars,
            "inst.dg_caged" => Self::GyroCage,
            "inst.dg_drift_corr_rad" => Self::GyroSet,
            "nav.obs1_course_deg" => Self::CourseSelector,
            "inst.egt_ref_bug" => Self::EgtPointer,
            "inst.annun_mode" => Self::AnnunciatorMode,
            "inst.clock_top_select" => Self::ClockUpper,
            "inst.clock_mode_cycle" => Self::ClockLower,
            "avionics.audio_com1" => Self::ComTransmit,
            "avionics.audio_nav1_id" => Self::NavIdent,
            "avionics.audio_mkr" => Self::MarkerAudio,
            "avionics.com1_volume" => Self::ComVolume,
            "avionics.com1_stby_khz" if mhz => Self::ComMhz,
            "avionics.com1_stby_khz" => Self::ComKhz,
            "avionics.com1_swap" => Self::ComFlip,
            "avionics.nav1_stby_khz" if mhz => Self::NavMhz,
            "avionics.nav1_stby_khz" => Self::NavKhz,
            "avionics.nav1_swap" => Self::NavFlip,
            "nav.cdi_source" => Self::CourseSource,
            "avionics.gps_direct_to" => Self::DirectTo,
            "avionics.map_range_nm" => Self::MapRange,
            "avionics.xpdr_mode" => Self::TransponderMode,
            "avionics.xpdr_ident" => Self::TransponderIdent,
            "avionics.xpdr_vfr" => Self::TransponderVfr,
            "avionics.xpdr_cursor" => Self::TransponderCursor,
            "avionics.xpdr_code" => Self::TransponderDigit,
            _ => return None,
        })
    }

    /// Whether it has a few named or numbered positions to turn through.
    pub fn has_positions(self) -> bool {
        matches!(self, Self::AnnunciatorMode | Self::MapRange | Self::TransponderMode)
    }

    /// Turns it `clicks` clockwise, each worth `step` in the map's units where it has no
    /// positions of its own. A button isn't turned.
    pub fn turn(self, panel: &mut AvionicsState, clicks: i32, step: f64) {
        let by = f64::from(clicks) * step;
        let around = |value: u32, count: u32| (value as i32 + clicks).rem_euclid(count as i32) as u32;
        match self {
            Self::AltimeterSetting => {
                panel.altimeter_qnh_hpa = (panel.altimeter_qnh_hpa + by).clamp(948.0, 1050.0);
            }
            Self::AttitudeBars => {
                panel.attitude_ref_offset = (panel.attitude_ref_offset + by).clamp(-1.0, 1.0);
            }
            Self::GyroSet => {
                panel.dg_drift_deg += by / DEG;
                panel.dg_turned_deg += by / DEG;
            }
            Self::CourseSelector => panel.obs1_course_deg = wrap360(panel.obs1_course_deg + by),
            Self::EgtPointer => panel.egt_ref_bug = (panel.egt_ref_bug + by).clamp(0.0, 1.0),
            Self::ComVolume => panel.com1_volume = (panel.com1_volume + by).clamp(0.0, 1.0),
            Self::AnnunciatorMode => {
                let modes = [AnnunMode::Dim, AnnunMode::Brt, AnnunMode::Test];
                panel.annun_mode = moved(&modes, panel.annun_mode, clicks);
            }
            Self::MapRange => panel.map_range_nm = moved(&MAP_RANGES_NM, panel.map_range_nm, clicks),
            Self::TransponderMode => {
                let modes = [XpdrMode::Off, XpdrMode::Stby, XpdrMode::On, XpdrMode::Alt];
                panel.xpdr_mode = moved(&modes, panel.xpdr_mode, clicks);
            }
            // The two knobs of a frequency each go round by themselves, carrying nothing over.
            Self::ComMhz => {
                let (mhz, khz) = (panel.com1_stby_khz / 1000, panel.com1_stby_khz % 1000);
                panel.com1_stby_khz = (118 + around(mhz - 118, 19)) * 1000 + khz;
            }
            Self::ComKhz => {
                let (mhz, khz) = (panel.com1_stby_khz / 1000, panel.com1_stby_khz % 1000);
                panel.com1_stby_khz = mhz * 1000 + around(khz / 25, 40) * 25;
            }
            Self::NavMhz => {
                let (mhz, khz) = (panel.nav1_stby_khz / 1000, panel.nav1_stby_khz % 1000);
                panel.nav1_stby_khz = (108 + around(mhz - 108, 10)) * 1000 + khz;
            }
            Self::NavKhz => {
                let (mhz, khz) = (panel.nav1_stby_khz / 1000, panel.nav1_stby_khz % 1000);
                panel.nav1_stby_khz = mhz * 1000 + around(khz / 50, 20) * 50;
            }
            Self::TransponderCursor => panel.xpdr_cursor = around(u32::from(panel.xpdr_cursor), 4) as u8,
            Self::TransponderDigit => {
                // The cursor counts from the left.
                let shift = 9 - 3 * u32::from(panel.xpdr_cursor.min(3));
                let digit = around(u32::from(panel.xpdr_code >> shift & 7), 8) as u16;
                panel.xpdr_code = panel.xpdr_code & !(7 << shift) | digit << shift;
            }
            Self::GyroCage
            | Self::ClockUpper
            | Self::ClockLower
            | Self::ComTransmit
            | Self::NavIdent
            | Self::MarkerAudio
            | Self::ComFlip
            | Self::NavFlip
            | Self::CourseSource
            | Self::DirectTo
            | Self::TransponderIdent
            | Self::TransponderVfr => {}
        }
    }

    /// Presses it, and says whether it's a button at all. Direct-to's place has to be asked for,
    /// which isn't done here.
    pub fn press(self, panel: &mut AvionicsState) -> bool {
        match self {
            Self::GyroCage => panel.dg_caged = !panel.dg_caged,
            Self::ClockUpper => panel.cycle_clock_top(),
            Self::ClockLower => panel.cycle_clock_bottom(),
            Self::ComTransmit => panel.audio_com1 = !panel.audio_com1,
            Self::NavIdent => panel.audio_nav1_id = !panel.audio_nav1_id,
            Self::MarkerAudio => panel.audio_mkr = !panel.audio_mkr,
            Self::ComFlip => panel.swap_com1(),
            Self::NavFlip => panel.swap_nav1(),
            Self::CourseSource => panel.cycle_cdi_source(),
            Self::DirectTo => {}
            Self::TransponderIdent => (panel.xpdr_ident, panel.xpdr_ident_s) = (true, IDENT_S),
            Self::TransponderVfr => panel.set_xpdr_vfr(),
            _ => return false,
        }
        true
    }

    /// Lets go of it: the lamp test springs back.
    pub fn release(self, panel: &mut AvionicsState) {
        if self == Self::AnnunciatorMode && panel.annun_mode == AnnunMode::Test {
            panel.annun_mode = AnnunMode::Brt;
        }
    }

    /// Where it stands, in the map's units, a named position by its number; `None` for a button
    /// that comes straight back.
    pub fn stands(self, panel: &AvionicsState) -> Option<f64> {
        let on = |on: bool| f64::from(u8::from(on));
        Some(match self {
            Self::AltimeterSetting => panel.altimeter_qnh_hpa,
            Self::AttitudeBars => panel.attitude_ref_offset,
            Self::GyroCage => on(panel.dg_caged),
            Self::GyroSet => wrap_pi(panel.dg_turned_deg * DEG),
            Self::CourseSelector => panel.obs1_course_deg,
            Self::EgtPointer => panel.egt_ref_bug,
            Self::AnnunciatorMode => f64::from(panel.annun_mode as u8),
            Self::ComTransmit => on(panel.audio_com1),
            Self::NavIdent => on(panel.audio_nav1_id),
            Self::MarkerAudio => on(panel.audio_mkr),
            Self::ComVolume => panel.com1_volume,
            Self::ComMhz | Self::ComKhz => f64::from(panel.com1_stby_khz),
            Self::NavMhz | Self::NavKhz => f64::from(panel.nav1_stby_khz),
            Self::CourseSource => on(panel.cdi_source == CdiSource::Vloc),
            Self::MapRange => f64::from(panel.map_range_nm),
            Self::TransponderMode => f64::from(panel.xpdr_mode as u8),
            Self::TransponderCursor => f64::from(panel.xpdr_cursor),
            Self::TransponderDigit => f64::from(panel.xpdr_code),
            Self::ClockUpper
            | Self::ClockLower
            | Self::ComFlip
            | Self::NavFlip
            | Self::DirectTo
            | Self::TransponderIdent
            | Self::TransponderVfr => return None,
        })
    }

    /// What it's set to, for the pointer's label.
    pub fn says(self, panel: &AvionicsState) -> Option<String> {
        let on = |on: bool| if on { "on" } else { "off" }.to_owned();
        Some(match self {
            Self::AltimeterSetting => {
                format!("{:.2} inHg, {:.1} hPa", panel.altimeter_qnh_hpa / 33.863_89, panel.altimeter_qnh_hpa)
            }
            Self::AttitudeBars => format!("{:+.0}%", panel.attitude_ref_offset * 100.0),
            Self::GyroCage => if panel.dg_caged { "caged" } else { "free" }.to_owned(),
            Self::CourseSelector => format!("{:03.0}°", panel.obs1_course_deg.round().rem_euclid(360.0)),
            Self::AnnunciatorMode => match panel.annun_mode {
                AnnunMode::Dim => "dim",
                AnnunMode::Brt => "bright",
                AnnunMode::Test => "lamp test",
            }
            .to_owned(),
            Self::ClockUpper => match panel.clock_top_mode {
                ClockTopMode::BusVolts => "volts",
                ClockTopMode::OatCelsius => "outside air, °C",
                ClockTopMode::OatFahrenheit => "outside air, °F",
            }
            .to_owned(),
            Self::ClockLower => match panel.clock_bottom_mode {
                ClockBottomMode::Utc => "UTC",
                ClockBottomMode::FlightTimer => "flight time",
            }
            .to_owned(),
            Self::ComTransmit => on(panel.audio_com1),
            Self::NavIdent => on(panel.audio_nav1_id),
            Self::MarkerAudio => on(panel.audio_mkr),
            Self::ComVolume => format!("{:.0}%", panel.com1_volume * 100.0),
            Self::ComMhz | Self::ComKhz | Self::ComFlip => AvionicsState::format_com_khz(panel.com1_stby_khz),
            Self::NavMhz | Self::NavKhz | Self::NavFlip => AvionicsState::format_nav_khz(panel.nav1_stby_khz),
            Self::CourseSource => match panel.cdi_source {
                CdiSource::Gps => "GPS",
                CdiSource::Vloc => "VLOC",
            }
            .to_owned(),
            Self::DirectTo => panel.direct.as_ref()?.ident.clone(),
            Self::MapRange => format!("{} NM", panel.map_range_nm),
            Self::TransponderMode => panel.xpdr_mode.label().to_lowercase(),
            Self::TransponderCursor => format!("digit {}", panel.xpdr_cursor + 1),
            Self::TransponderDigit => panel.xpdr_octal_string(),
            Self::GyroSet | Self::EgtPointer | Self::TransponderIdent | Self::TransponderVfr => return None,
        })
    }
}

/// The position `clicks` on from `now` in `positions`, stopping at either end.
fn moved<T: Copy + PartialEq>(positions: &[T], now: T, clicks: i32) -> T {
    let at = positions.iter().position(|p| *p == now).unwrap_or(0) as i32;
    positions[at.saturating_add(clicks).clamp(0, positions.len() as i32 - 1) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_go_round_without_a_carry() {
        let mut panel =
            AvionicsState { nav1_stby_khz: 117_950, com1_stby_khz: 136_975, ..Default::default() };
        Knob::NavKhz.turn(&mut panel, 1, 50.0);
        Knob::ComKhz.turn(&mut panel, 1, 25.0);
        assert_eq!((panel.nav1_stby_khz, panel.com1_stby_khz), (117_000, 136_000));
        Knob::NavMhz.turn(&mut panel, 1, 1000.0);
        Knob::ComMhz.turn(&mut panel, 1, 1000.0);
        assert_eq!((panel.nav1_stby_khz, panel.com1_stby_khz), (108_000, 118_000));
        Knob::NavKhz.turn(&mut panel, -1, 50.0);
        Knob::NavMhz.turn(&mut panel, -1, 1000.0);
        assert_eq!(panel.nav1_stby_khz, 117_950);
        let active = panel.nav1_active_khz;
        assert!(Knob::NavFlip.press(&mut panel));
        assert_eq!((panel.nav1_active_khz, panel.nav1_stby_khz), (117_950, active));
    }

    #[test]
    fn a_transponder_code_is_dialed_digit_by_digit() {
        let mut panel = AvionicsState::default();
        for (digit, from) in [(7, 1), (5, 2), (0, 0), (0, 0)] {
            Knob::TransponderDigit.turn(&mut panel, digit - from, 1.0);
            Knob::TransponderCursor.turn(&mut panel, 1, 1.0);
        }
        assert_eq!((panel.xpdr_octal_string().as_str(), panel.xpdr_cursor), ("7500", 0));
        Knob::TransponderDigit.turn(&mut panel, 1, 1.0);
        assert_eq!(panel.xpdr_octal_string(), "0500");
        assert!(Knob::TransponderVfr.press(&mut panel));
        assert_eq!(panel.xpdr_octal_string(), "1200");
    }

    #[test]
    fn the_lamp_test_springs_back_and_ends_stop() {
        let mut panel = AvionicsState::default();
        Knob::AnnunciatorMode.turn(&mut panel, 5, 0.0);
        assert_eq!(panel.annun_mode, AnnunMode::Test);
        Knob::AnnunciatorMode.release(&mut panel);
        assert_eq!(panel.annun_mode, AnnunMode::Brt);
        Knob::MapRange.turn(&mut panel, 9, 0.0);
        assert_eq!(panel.map_range_nm, 40);
        Knob::CourseSelector.turn(&mut panel, -200, 1.0);
        assert_eq!(panel.obs1_course_deg, 354.0);
    }
}
