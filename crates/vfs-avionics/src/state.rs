//! Cockpit avionics state, radio/GPS/transponder channels, and lagged instrument dynamics.
//!
//! Maps directly to the `avionics` and `inst` channels in
//! `assets-src/aircraft/trainer180/interaction_map.toml` and drives both the 3D cockpit
//! instrument atlas and the detached 2D displays.

use vfs_core::geodesy::Geodetic;
use vfs_core::math::{DEG, FOOT, KNOT, clamp, wrap_pi, wrap360};
use vfs_core::systems::{ElectricalLoadKind, SystemsDefinition, SystemsFrame};
use vfs_core::types::{AutopilotCommand, SensorFrame, SimulationSnapshot, Weather};

use crate::gps::DirectTo;
use crate::signals::Signals;

/// Pound-mass to US gallons of 100LL Avgas (`6.0 lb/gal` = `2.721554 kg/gal`).
pub const KG_PER_US_GAL_100LL: f64 = 2.721_554;

/// Standard sea-level pressure in hectopascals.
pub const STD_QNH_HPA: f64 = 1013.25;
/// Pascals in a pound per square inch.
const PA_PER_PSI: f64 = 6_894.757;
/// Pascals in an inch of mercury.
const PA_PER_INHG: f64 = 3_386.389;

/// Course deviation source selected on the GPS/NAV unit (`nav.cdi_source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CdiSource {
    Gps,
    Vloc,
}

/// VOR/LOC/GPS TO-FROM ambiguity flag state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToFromFlag {
    To,
    From,
    Off,
}

/// Glareshield annunciator lamp test & brightness mode (`inst.annun_mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnunMode {
    Dim,
    Brt,
    Test,
}

/// Transponder mode selector (`avionics.xpdr_mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum XpdrMode {
    Off,
    Stby,
    On,
    Alt,
}

impl XpdrMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Stby => "STBY",
            Self::On => "ON",
            Self::Alt => "ALT",
        }
    }
}

/// Upper digital display line of the Davtron M803 chronometer (`inst.clock_top_select`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockTopMode {
    BusVolts,
    OatCelsius,
    OatFahrenheit,
}

/// Lower digital display line of the Davtron M803 chronometer (`inst.clock_mode_cycle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockBottomMode {
    Utc,
    FlightTimer,
}

/// Lightweight airport waypoint for the ND and cockpit moving-map GPS.
#[derive(Clone, Debug, PartialEq)]
pub struct NavAirport {
    pub icao: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub elevation_m: f64,
}

/// Lightweight runway threshold pair for the ND and cockpit moving-map GPS.
#[derive(Clone, Debug, PartialEq)]
pub struct NavRunway {
    pub id: String,
    pub lat: f64,
    pub lon: f64,
    pub end_lat: f64,
    pub end_lon: f64,
    pub heading_deg: f64,
    pub elevation_m: f64,
}

impl Default for NavRunway {
    fn default() -> Self {
        Self::kjac_rwy_19()
    }
}

impl NavRunway {
    /// Jackson Hole (`KJAC`) Runway 19 (`194°`, `6,300 x 150 ft`, `6,451 ft MSL`).
    pub fn kjac_rwy_19() -> Self {
        Self {
            id: "19".to_owned(),
            lat: 43.6156 * DEG,
            lon: -110.7347 * DEG,
            end_lat: 43.5990 * DEG,
            end_lon: -110.7408 * DEG,
            heading_deg: 194.0,
            elevation_m: 1966.3,
        }
    }
}

/// Default Teton region airports (`KJAC`, `KDIJ`, `KAFO`) for moving-map rendering.
pub fn default_teton_airports() -> Vec<NavAirport> {
    vec![
        NavAirport {
            icao: "KJAC".to_owned(),
            name: "Jackson Hole".to_owned(),
            lat: 43.6073 * DEG,
            lon: -110.7377 * DEG,
            elevation_m: 1966.3,
        },
        NavAirport {
            icao: "KDIJ".to_owned(),
            name: "Driggs-Reed Memorial".to_owned(),
            lat: 43.7428 * DEG,
            lon: -111.0978 * DEG,
            elevation_m: 1898.3,
        },
        NavAirport {
            icao: "KAFO".to_owned(),
            name: "Afton Municipal".to_owned(),
            lat: 42.7114 * DEG,
            lon: -110.9422 * DEG,
            elevation_m: 1896.2,
        },
    ]
}

/// Interactive cockpit avionics and bezel settings matching `interaction_map.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct AvionicsState {
    /// Altimeter Kollsman barometric window in hPa (`948.0..=1050.0`, `inst.altimeter_qnh_hpa`).
    pub altimeter_qnh_hpa: f64,
    /// Attitude indicator miniature-aircraft pitch offset (`-1.0..=1.0` -> `±7 deg`, `inst.attitude_ref_offset`).
    pub attitude_ref_offset: f64,
    /// Directional gyro cage push-knob (`inst.dg_caged`).
    pub dg_caged: bool,
    /// What the directional gyro reads over the true heading, degrees: how it was set, by the
    /// compass at the start or by hand since, and its drift (`inst.dg_drift_corr_rad`).
    pub dg_drift_deg: f64,
    /// How far its knob has been turned by hand, degrees.
    pub dg_turned_deg: f64,
    /// VOR/LOC 1 omni-bearing selector course in degrees (`0.0..360.0`, `nav.obs1_course_deg`).
    pub obs1_course_deg: f64,
    /// Exhaust gas temperature reference bug (`0.0..=1.0`, `inst.egt_ref_bug`).
    pub egt_ref_bug: f64,
    /// Glareshield annunciator lamp test & dim mode (`inst.annun_mode`).
    pub annun_mode: AnnunMode,
    /// Clock upper line mode (`inst.clock_top_select`).
    pub clock_top_mode: ClockTopMode,
    /// Clock lower line mode (`inst.clock_mode_cycle`).
    pub clock_bottom_mode: ClockBottomMode,
    /// Audio panel COM 1 transmit select (`avionics.audio_com1`).
    pub audio_com1: bool,
    /// Audio panel NAV 1 Morse ident monitor (`avionics.audio_nav1_id`).
    pub audio_nav1_id: bool,
    /// Audio panel marker beacon monitor (`avionics.audio_mkr`).
    pub audio_mkr: bool,
    /// COM 1 volume (`0.0..=1.0`, `avionics.com1_volume`).
    pub com1_volume: f64,
    /// COM 1 active frequency in integer kHz (`118_000..=136_975`, 25-kHz spacing).
    pub com1_active_khz: u32,
    /// COM 1 standby frequency in integer kHz (`avionics.com1_stby_khz`).
    pub com1_stby_khz: u32,
    /// NAV 1 active frequency in integer kHz (`108_000..=117_950`, 50-kHz spacing).
    pub nav1_active_khz: u32,
    /// NAV 1 standby frequency in integer kHz (`avionics.nav1_stby_khz`).
    pub nav1_stby_khz: u32,
    /// Course deviation indicator source (`nav.cdi_source`).
    pub cdi_source: CdiSource,
    /// Where the GPS leads; `None` with nowhere entered.
    pub direct: Option<DirectTo>,
    /// Moving-map range zoom in nautical miles (`2 | 5 | 10 | 20 | 40`, `avionics.map_range_nm`).
    pub map_range_nm: u32,
    /// Transponder mode (`avionics.xpdr_mode`).
    pub xpdr_mode: XpdrMode,
    /// Transponder octal code (`0o0000..=0o7777`, default `0o1200` = `640`, `avionics.xpdr_code`).
    pub xpdr_code: u16,
    /// Transponder active digit cursor (`0..=3`, `avionics.xpdr_cursor`).
    pub xpdr_cursor: u8,
    /// Transponder IDENT pulse active (`avionics.xpdr_ident`).
    pub xpdr_ident: bool,
    /// How much longer it is, seconds.
    pub xpdr_ident_s: f64,
    /// Total engine Hobbs / recording tach hours.
    pub hobbs_hours: f64,
    /// Elapsed flight timer in seconds.
    pub flight_timer_sec: f64,
    /// Electrical master battery switch (`elec.master_bat`).
    pub master_bat: bool,
    /// Electrical master alternator switch (`elec.master_alt`).
    pub master_alt: bool,
    /// Avionics master switch (`elec.avionics_master`).
    pub avionics_master: bool,
    /// Fuel-injected mixture vernier control (`0.0..=1.0`, `engine.mixture`).
    pub mixture: f64,
}

impl Default for AvionicsState {
    fn default() -> Self {
        Self {
            altimeter_qnh_hpa: 1020.0,
            attitude_ref_offset: 0.0,
            dg_caged: false,
            dg_drift_deg: 0.0,
            dg_turned_deg: 0.0,
            obs1_course_deg: 194.0,
            egt_ref_bug: 0.68,
            annun_mode: AnnunMode::Brt,
            clock_top_mode: ClockTopMode::BusVolts,
            clock_bottom_mode: ClockBottomMode::Utc,
            audio_com1: true,
            audio_nav1_id: false,
            audio_mkr: false,
            com1_volume: 0.80,
            com1_active_khz: 118_075, // KJAC Tower
            com1_stby_khz: 125_100,   // Salt Lake Center
            nav1_active_khz: 115_400, // JAC VOR/DME
            nav1_stby_khz: 109_100,   // I-JAC ILS Rwy 19
            cdi_source: CdiSource::Gps,
            direct: None,
            map_range_nm: 10,
            xpdr_mode: XpdrMode::Alt,
            xpdr_code: 0o1200,
            xpdr_cursor: 0,
            xpdr_ident: false,
            xpdr_ident_s: 0.0,
            hobbs_hours: 412.6,
            flight_timer_sec: 1_125.0,
            master_bat: true,
            master_alt: true,
            avionics_master: true,
            mixture: 0.82,
        }
    }
}

impl AvionicsState {
    /// Swaps COM 1 active and standby frequencies (`avionics.com1_swap`).
    pub fn swap_com1(&mut self) {
        std::mem::swap(&mut self.com1_active_khz, &mut self.com1_stby_khz);
    }

    /// Swaps NAV 1 active and standby frequencies (`avionics.nav1_swap`).
    pub fn swap_nav1(&mut self) {
        std::mem::swap(&mut self.nav1_active_khz, &mut self.nav1_stby_khz);
    }

    /// Sets transponder squawk code to VFR `1200` (`0o1200`, `avionics.xpdr_vfr`).
    pub fn set_xpdr_vfr(&mut self) {
        self.xpdr_code = 0o1200;
    }

    /// Formats a 4-digit octal squawk code (e.g. `0o1200` -> `"1200"`).
    pub fn xpdr_octal_string(&self) -> String {
        format!("{:04o}", self.xpdr_code & 0o7777)
    }

    /// Formats a COM frequency in kHz as `"118.075"` or `"125.100"`.
    pub fn format_com_khz(khz: u32) -> String {
        format!("{}.{:03}", khz / 1000, khz % 1000)
    }

    /// Formats a NAV frequency in kHz as `"115.40"` or `"109.10"`.
    pub fn format_nav_khz(khz: u32) -> String {
        format!("{}.{:02}", khz / 1000, (khz % 1000) / 10)
    }

    /// Cycles the CDI navigation source between `GPS` and `VLOC` (`nav.cdi_source`).
    pub fn cycle_cdi_source(&mut self) {
        self.cdi_source = match self.cdi_source {
            CdiSource::Gps => CdiSource::Vloc,
            CdiSource::Vloc => CdiSource::Gps,
        };
    }

    /// Cycles the Davtron clock upper display mode (`VOLTS -> OAT °C -> OAT °F`).
    pub fn cycle_clock_top(&mut self) {
        self.clock_top_mode = match self.clock_top_mode {
            ClockTopMode::BusVolts => ClockTopMode::OatCelsius,
            ClockTopMode::OatCelsius => ClockTopMode::OatFahrenheit,
            ClockTopMode::OatFahrenheit => ClockTopMode::BusVolts,
        };
    }

    /// Cycles the Davtron clock lower display mode (`UTC <-> FLT`).
    pub fn cycle_clock_bottom(&mut self) {
        self.clock_bottom_mode = match self.clock_bottom_mode {
            ClockBottomMode::Utc => ClockBottomMode::FlightTimer,
            ClockBottomMode::FlightTimer => ClockBottomMode::Utc,
        };
    }
}

/// First-order lagged and instrument-error-compensated readings driving all 13 steam gauges
/// and 6 digital displays.
#[derive(Clone, Debug, PartialEq)]
pub struct InstrumentReadings {
    initialized: bool,
    /// What comes from outside the aircraft, set before each update.
    pub signals: Signals,
    /// Indicated airspeed in knots (`KIAS`), pitot-lagged (`tau = 0.12 s`).
    pub ias_knots: f64,
    /// True airspeed in knots (`KTAS`).
    pub tas_knots: f64,
    /// Ground speed in knots (`GS`).
    pub ground_speed_knots: f64,
    /// Indicated altitude in feet (`FT`), adjusted by Kollsman `altimeter_qnh_hpa`.
    pub indicated_altitude_ft: f64,
    /// Pressure altitude in feet (`PA`), referenced to `1013.25 hPa` for Mode C transponder.
    pub pressure_altitude_ft: f64,
    /// Radio / radar altitude above ground in feet (`AGL`).
    pub agl_ft: f64,
    /// Vertical speed in feet per minute (`FPM`), capsule-lagged (`tau = 2.8 s`).
    pub vsi_fpm: f64,
    /// Attitude indicator bank angle in degrees (`+` right wing down).
    pub roll_deg: f64,
    /// Attitude indicator pitch angle in degrees (`+` nose up), including low-vacuum sag.
    pub pitch_deg: f64,
    /// Directional gyro heading in degrees (`0..360`): magnetic as set, then with its drift.
    pub dg_heading_deg: f64,
    /// True heading in degrees (`0..360`).
    pub true_heading_deg: f64,
    /// Ground track in degrees (`0..360`).
    pub track_deg: f64,
    /// Wet magnetic compass card heading in degrees (`0..360`), with turning dip & fluid damping.
    pub wet_compass_deg: f64,
    /// Turn coordinator indicated turn rate in degrees per second (`±3.0 deg/s` = 2-min standard rate).
    pub turn_rate_deg_per_sec: f64,
    /// Inclinometer slip/skid ball deflection (`-1.0..=1.0`, `1.0` = one ball width).
    pub slip_ball: f64,
    /// Course deviation indicator horizontal needle deflection in dots (`-2.5..=2.5`).
    pub cdi_deflection_dots: f64,
    /// Glideslope vertical needle deflection in dots (`-2.5..=2.5`, `+` = glideslope above aircraft).
    pub gs_deflection_dots: f64,
    /// TO / FROM / OFF flag on CDI 1.
    pub cdi_to_from: ToFromFlag,
    /// Whether glideslope signal is valid (no red `GS` flag).
    pub gs_valid: bool,
    /// What NAV 1's station sends in Morse, once it's heard.
    pub nav_ident: Option<String>,
    /// The DME on NAV 1's frequency: its ident and slant range, nautical miles.
    pub dme: Option<(String, f64)>,
    /// Distance to active waypoint/threshold in nautical miles.
    pub active_distance_nm: f64,
    /// Magnetic bearing to active waypoint/threshold in degrees (`0..360`).
    pub active_bearing_deg: f64,
    /// The magnetic track of the GPS's line here, degrees (`0..360`).
    pub active_track_deg: f64,
    /// Active waypoint identifier (e.g. `"KJAC"`).
    pub active_waypoint_id: String,
    /// Engine propeller speed in RPM (`0..=3000`).
    pub rpm: f64,
    /// Left wing tank fuel quantity in US gallons (`0..=26.5`).
    pub fuel_left_gal: f64,
    /// Right wing tank fuel quantity in US gallons (`0..=26.5`).
    pub fuel_right_gal: f64,
    /// Exhaust gas temperature in degrees Fahrenheit (`1000..=1600 °F`).
    pub egt_fahrenheit: f64,
    /// Fuel flow in US gallons per hour (`0..=18.0 GPH`).
    pub fuel_flow_gph: f64,
    /// Engine oil temperature in degrees Fahrenheit (`75..=245 °F`).
    pub oil_temp_fahrenheit: f64,
    /// Engine oil pressure in PSI (`0..=115 PSI`).
    pub oil_press_psi: f64,
    /// Vacuum suction in inches of mercury (`0..=7.0 inHg`, normal `4.5..=5.5`).
    pub vacuum_inhg: f64,
    /// Alternator charging current in amperes (`-60..=60 A`).
    pub ammeter_amps: f64,
    /// Main electrical bus voltage (`0.0..=28.8 V`).
    pub bus_volts: f64,
    /// Outside air temperature in degrees Celsius.
    pub oat_celsius: f64,
    /// Current aircraft geodetic location.
    pub location: Geodetic,
    /// Current autopilot command state.
    pub autopilot: AutopilotCommand,
    /// Current weather state.
    pub weather: Weather,
    /// Sensor validity flag.
    pub sensors_valid: bool,
    /// Warning/caution flags for the glareshield annunciator strip.
    pub low_fuel_l: bool,
    pub low_fuel_r: bool,
    pub low_oil_press: bool,
    pub low_vacuum: bool,
    pub low_volts: bool,
    pub stall_warning: bool,
    /// Which panel devices have power.
    pub power: PanelPower,
}

/// Which panel devices have power to work and light up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PanelPower {
    pub annunciators: bool,
    pub turn_coordinator: bool,
    pub nav_com: bool,
    pub gps: bool,
    pub transponder: bool,
    pub autopilot: bool,
}

impl PanelPower {
    /// For an aircraft whose systems have no circuits: the lamps and the turn coordinator have
    /// power while the bus is alive, whichever source feeds it, and the radios while the avionics
    /// master is on too.
    fn of_switches(avionics: &AvionicsState, bus_volts: f64) -> Self {
        let main = bus_volts > 0.0;
        let radios = main && avionics.avionics_master;
        Self {
            annunciators: main,
            turn_coordinator: main,
            nav_com: radios,
            gps: radios,
            transponder: radios,
            autopilot: radios,
        }
    }

    /// From the circuits `systems` reports, each radio by the load `definition` wires it to: the
    /// nav/com, the transponder, and the GPS as the avionics feed's own load. `None` without
    /// circuits or the definition that names their loads.
    pub fn of_systems(systems: &SystemsFrame, definition: Option<&SystemsDefinition>) -> Option<Self> {
        let circuits = systems.electrical.circuits.as_ref()?;
        let loads = &definition?.electrical.loads;
        let powered = |device: fn(&ElectricalLoadKind) -> bool| {
            loads.iter().find(|l| device(&l.consumer)).is_some_and(|l| {
                1_u64.checked_shl(u32::from(l.slot)).is_some_and(|bit| circuits.powered_loads & bit != 0)
            })
        };
        Some(Self {
            annunciators: circuits.annunciators_powered,
            turn_coordinator: circuits.turn_coordinator_powered,
            autopilot: circuits.autopilot_powered,
            nav_com: powered(|k| matches!(k, ElectricalLoadKind::NavCom { .. })),
            gps: powered(|k| matches!(k, ElectricalLoadKind::Avionics { .. })),
            transponder: powered(|k| matches!(k, ElectricalLoadKind::Transponder { .. })),
        })
    }
}

impl Default for InstrumentReadings {
    fn default() -> Self {
        Self {
            initialized: false,
            signals: Signals::default(),
            ias_knots: 78.0,
            tas_knots: 87.0,
            ground_speed_knots: 81.0,
            indicated_altitude_ft: 7_340.0,
            pressure_altitude_ft: 7_150.0,
            agl_ft: 889.0,
            vsi_fpm: -420.0,
            roll_deg: -1.5,
            pitch_deg: 2.2,
            dg_heading_deg: 194.0,
            true_heading_deg: 194.0,
            track_deg: 193.0,
            wet_compass_deg: 194.0,
            turn_rate_deg_per_sec: -0.2,
            slip_ball: 0.02,
            cdi_deflection_dots: 0.15,
            gs_deflection_dots: -0.10,
            cdi_to_from: ToFromFlag::To,
            gs_valid: true,
            active_distance_nm: 3.1,
            active_bearing_deg: 194.0,
            active_track_deg: 194.0,
            nav_ident: None,
            dme: None,
            active_waypoint_id: "KJAC".to_owned(),
            rpm: 2_380.0,
            fuel_left_gal: 19.2,
            fuel_right_gal: 19.0,
            egt_fahrenheit: 1_415.0,
            fuel_flow_gph: 8.6,
            oil_temp_fahrenheit: 184.0,
            oil_press_psi: 74.0,
            vacuum_inhg: 5.0,
            ammeter_amps: 4.0,
            bus_volts: 28.1,
            oat_celsius: 4.0,
            location: Geodetic { lat: 43.6533 * DEG, lon: -110.7300 * DEG, altitude: 2_237.2 },
            autopilot: AutopilotCommand {
                enabled: true,
                heading_hold: true,
                vertical_mode: vfs_core::types::VerticalMode::VerticalSpeed,
                throttle_hold: false,
                heading: 194.0,
                altitude: 6_500.0 * FOOT,
                vertical_speed: -400.0 * FOOT / 60.0,
                airspeed: 78.0 * KNOT,
                guide: None,
            },
            weather: Weather {
                wind_direction: 210.0,
                wind_speed: 8.0 * KNOT,
                qnh: 1020.0,
                ..Weather::default()
            },
            sensors_valid: true,
            low_fuel_l: false,
            low_fuel_r: false,
            low_oil_press: false,
            low_vacuum: false,
            low_volts: false,
            stall_warning: false,
            power: PanelPower {
                annunciators: true,
                turn_coordinator: true,
                nav_com: true,
                gps: true,
                transponder: true,
                autopilot: true,
            },
        }
    }
}

/// Which way a loose mass, the slip ball or the fuel in a tank, goes across the aircraft for the
/// sensors' `slip`, radians towards the right. `slip` is the side force's angle from the aircraft's
/// up, positive where the airframe is pushed to the right, as full right rudder in level flight
/// does (+0.04 in the trainer); a loose mass lags against that push, to the left, the outside of
/// the skid, as the pilot steps on the ball. The web build drew the ball with the side force, on
/// the wrong side.
pub(crate) fn ball_against(slip: f64) -> f64 {
    -slip
}

fn low_pass(current: f64, target: f64, dt: f64, tau: f64) -> f64 {
    if dt <= 0.0 || tau <= 0.0 {
        return target;
    }
    let alpha = 1.0 - (-dt / tau).exp();
    current + (target - current) * alpha
}

fn low_pass_angle_deg(current: f64, target: f64, dt: f64, tau: f64) -> f64 {
    if dt <= 0.0 || tau <= 0.0 {
        return wrap360(target);
    }
    let delta = wrap_pi((target - current) * DEG) / DEG;
    let alpha = 1.0 - (-dt / tau).exp();
    wrap360(current + delta * alpha)
}

impl InstrumentReadings {
    /// Builds steady-state [`InstrumentReadings`] directly from a [`SensorFrame`] using standard
    /// sea-level QNH (`1013.25 hPa`) and default [`AvionicsState`].
    pub fn from_sensors(sensors: &SensorFrame) -> Self {
        let avionics = AvionicsState { altimeter_qnh_hpa: STD_QNH_HPA, ..AvionicsState::default() };
        Self::from_sensors_with(sensors, &avionics)
    }

    /// Builds steady-state [`InstrumentReadings`] from `sensors` and `avionics`.
    pub fn from_sensors_with(sensors: &SensorFrame, avionics: &AvionicsState) -> Self {
        let mut readings = Self::default();
        let mut av = avionics.clone();
        readings.update_from_sensors(sensors, &mut av, 0.0, None, None);
        readings
    }

    /// Builds steady-state [`InstrumentReadings`] from a [`SimulationSnapshot`].
    pub fn from_snapshot(snapshot: &SimulationSnapshot) -> Self {
        let mut readings = Self::default();
        let mut av = AvionicsState::default();
        if let Some(ctx) = &snapshot.context {
            av.altimeter_qnh_hpa = ctx.weather.qnh;
        }
        readings.update(snapshot, &mut av, 0.0);
        readings
    }

    /// Steps all instrument needles, capsule lags, gyro drift, and engine gauges by `dt` seconds
    /// from `snapshot` and `avionics`. With the aircraft's systems in the
    /// snapshot, the switches are the simulator's, and the engine, fuel and electrical gauges and
    /// their annunciators read its systems rather than estimating from RPM.
    pub fn update(&mut self, snapshot: &SimulationSnapshot, avionics: &mut AvionicsState, dt: f64) {
        self.update_wired(snapshot, None, avionics, dt);
    }

    /// [`Self::update`] for an aircraft wired as `definition` says, so each radio has power only
    /// while the circuit of its own load does.
    pub fn update_wired(
        &mut self,
        snapshot: &SimulationSnapshot,
        definition: Option<&SystemsDefinition>,
        avionics: &mut AvionicsState,
        dt: f64,
    ) {
        if let Some(systems) = &snapshot.systems {
            let switches = systems.controls.electrical;
            avionics.master_bat = switches.master_battery;
            avionics.master_alt = switches.master_alternator;
            avionics.avionics_master = switches.avionics_master;
            avionics.mixture = systems.controls.engine.mixture;
        }
        self.step(
            &snapshot.sensors,
            avionics,
            dt,
            Some(snapshot.autopilot),
            snapshot.context.as_ref().map(|c| c.weather),
            snapshot.systems.as_ref(),
            definition,
        );
    }

    /// Moves the engine, fuel and electrical needles towards what `systems` measures, with only
    /// the needles' own lag over `dt` seconds.
    fn read_gauges(&mut self, systems: &SystemsFrame, dt: f64) {
        let fahrenheit = |kelvin: f64| (kelvin - 273.15) * 1.8 + 32.0;
        let tanks = &systems.fuel.tanks;
        let gallons = |id: &str| {
            tanks
                .iter()
                .find(|t| t.id == id)
                .map_or(0.0, |t| clamp(t.quantity_kg / KG_PER_US_GAL_100LL, 0.0, 26.5))
        };
        let engine = &systems.engine;
        self.fuel_left_gal = low_pass(self.fuel_left_gal, gallons("left"), dt, 1.2);
        self.fuel_right_gal = low_pass(self.fuel_right_gal, gallons("right"), dt, 1.2);
        let gph = clamp(engine.fuel_flow_kg_s * 3_600.0 / KG_PER_US_GAL_100LL, 0.0, 18.0);
        self.fuel_flow_gph = low_pass(self.fuel_flow_gph, gph, dt, 0.35);
        self.egt_fahrenheit = low_pass(self.egt_fahrenheit, fahrenheit(engine.egt_k), dt, 0.5);
        self.oil_temp_fahrenheit =
            low_pass(self.oil_temp_fahrenheit, fahrenheit(engine.oil_temperature_k), dt, 1.0);
        self.oil_press_psi = low_pass(self.oil_press_psi, engine.oil_pressure_pa / PA_PER_PSI, dt, 0.3);
        self.ammeter_amps = low_pass(self.ammeter_amps, systems.electrical.battery_current_a, dt, 0.2);
        self.bus_volts = systems.electrical.main_bus_v;
    }

    /// Lights the annunciators `systems` calls for, or all of them under lamp test.
    fn read_lamps(&mut self, systems: &SystemsFrame, avionics: &AvionicsState) {
        let (tanks, lamps) = (&systems.fuel.tanks, &systems.annunciators);
        let test_all = avionics.annun_mode == AnnunMode::Test && self.power.annunciators;
        let low = |id: &str| {
            tanks
                .iter()
                .position(|t| t.id == id)
                .is_some_and(|i| i < 8 && lamps.low_fuel_tanks & (1 << i) != 0)
        };
        self.low_fuel_l = test_all || low("left");
        self.low_fuel_r = test_all || low("right");
        self.low_oil_press = test_all || lamps.low_oil_pressure;
        self.low_volts = test_all || lamps.low_voltage;
        // Until the aircraft models its vacuum system, the lamp follows the estimated suction.
        self.low_vacuum = test_all
            || match lamps.low_vacuum {
                Some(low) => low || lamps.high_vacuum == Some(true),
                None => self.vacuum_inhg < 3.8 || self.vacuum_inhg > 6.0,
            };
    }

    /// Steps all instrument needles, capsule lags, gyro drift, and engine gauges by `dt` seconds
    /// from a [`SensorFrame`].
    pub fn update_from_sensors(
        &mut self,
        s: &SensorFrame,
        avionics: &mut AvionicsState,
        dt: f64,
        autopilot_override: Option<AutopilotCommand>,
        weather_override: Option<Weather>,
    ) {
        self.step(s, avionics, dt, autopilot_override, weather_override, None, None);
    }

    /// [`Self::update_from_sensors`], with the engine, fuel and electrical gauges and their
    /// annunciators reading `systems` when the aircraft has them, rather than estimates from RPM.
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        s: &SensorFrame,
        avionics: &mut AvionicsState,
        dt: f64,
        autopilot_override: Option<AutopilotCommand>,
        weather_override: Option<Weather>,
        systems: Option<&SystemsFrame>,
        definition: Option<&SystemsDefinition>,
    ) {
        let dt = dt.clamp(0.0, 1.0);
        let first = !self.initialized;
        let eff_dt = if first { 0.0 } else { dt };

        // 1. Airspeed & Pitot-Static Altimeter + VSI capsule lag. With the aircraft's pitot and
        // static lines, the instruments read the lines, blockages and the alternate source included.
        let lines = systems.and_then(|f| f.pitot_static);
        let target_ias = (lines.map_or(s.ias, |p| p.indicated_airspeed_mps) / KNOT).max(0.0);
        self.ias_knots = low_pass(self.ias_knots, target_ias, eff_dt, 0.12);
        self.tas_knots = (s.tas / KNOT).max(0.0);
        self.ground_speed_knots = (s.ground_speed / KNOT).max(0.0);

        let pa_ft = lines.map_or(s.pressure_altitude, |p| p.pressure_altitude_m) / FOOT;
        self.pressure_altitude_ft = pa_ft;
        let qnh = clamp(avionics.altimeter_qnh_hpa, 948.0, 1050.0);
        let kollsman_offset_ft = (1.0 - (STD_QNH_HPA / qnh).powf(0.190_263)) * 145_442.16;
        let target_alt_ft = pa_ft + kollsman_offset_ft;
        self.indicated_altitude_ft = low_pass(self.indicated_altitude_ft, target_alt_ft, eff_dt, 0.18);
        self.agl_ft = (s.agl / FOOT).max(0.0);

        let vertical_speed = lines.map_or(s.vertical_speed, |p| p.vertical_speed_mps);
        let target_fpm = clamp((vertical_speed / FOOT) * 60.0, -2_050.0, 2_050.0);
        self.vsi_fpm = low_pass(self.vsi_fpm, target_fpm, eff_dt, 2.8);

        // 2. Engine RPM, Vacuum Suction, Electrical Bus, Oil & EGT/Fuel Flow
        let target_rpm = clamp(s.rpm, 0.0, 3_000.0);
        self.rpm = low_pass(self.rpm, target_rpm, eff_dt, 0.10);
        if self.rpm > 300.0 && dt > 0.0 {
            avionics.hobbs_hours += (dt / 3_600.0) * (self.rpm / 2_400.0);
        }
        if self.ground_speed_knots > 25.0 && dt > 0.0 {
            avionics.flight_timer_sec += dt;
        }

        let target_vac = match systems.and_then(|f| f.vacuum) {
            Some(vacuum) => vacuum.suction_pa / PA_PER_INHG,
            None if self.rpm < 400.0 => 0.0,
            None => clamp(3.2 + (self.rpm - 700.0) / 1_650.0 * 1.9, 1.5, 5.4),
        };
        self.vacuum_inhg = low_pass(self.vacuum_inhg, target_vac, eff_dt, 0.6);

        // The outside air, not what a blocked static line says.
        let oat_c = 15.0 - 0.001_981_2 * (s.pressure_altitude / FOOT)
            + weather_override.map_or(0.0, |w| w.temperature_delta);
        self.oat_celsius = oat_c;
        let oat_f = oat_c * 1.8 + 32.0;
        if let Some(systems) = systems {
            self.read_gauges(systems, eff_dt);
        } else {
            let total_fuel_gal = (s.fuel / KG_PER_US_GAL_100LL).max(0.0);
            let half_gal = (total_fuel_gal * 0.5).min(26.5);
            // Slight slip-induced fuel unporting in the wing tanks: the fuel runs against the side
            // force, as the ball does (`ball_against`), so a right-rudder skid sends it left.
            let slosh = clamp(ball_against(s.slip) * 4.5, -1.8, 1.8);
            self.fuel_left_gal =
                low_pass(self.fuel_left_gal, clamp(half_gal - slosh, 0.0, 26.5), eff_dt, 1.2);
            self.fuel_right_gal =
                low_pass(self.fuel_right_gal, clamp(half_gal + slosh, 0.0, 26.5), eff_dt, 1.2);

            let target_gph = clamp((s.fuel_flow * 3_600.0) / KG_PER_US_GAL_100LL, 0.0, 18.0);
            self.fuel_flow_gph = low_pass(self.fuel_flow_gph, target_gph, eff_dt, 0.35);

            let mix = clamp(avionics.mixture, 0.0, 1.0);
            // Peak EGT (~1480 °F) occurs around mixture = 0.76; rich (1.0) runs ~100 °F cooler Rich-of-Peak
            let mix_bell = 1.0 - ((mix - 0.76) / 0.28).powi(2);
            let target_egt = if self.rpm < 400.0 || mix < 0.05 {
                1_000.0
            } else {
                clamp(1_120.0 + (self.rpm / 2_700.0) * 260.0 + mix_bell.max(0.0) * 115.0, 1_000.0, 1_580.0)
            };
            self.egt_fahrenheit = low_pass(self.egt_fahrenheit, target_egt, eff_dt, 1.8);

            let target_oil_t = if self.rpm < 400.0 {
                oat_f.max(75.0)
            } else {
                clamp(145.0 + (self.rpm / 2_500.0) * 44.0 + (oat_f - 59.0) * 0.35, 75.0, 240.0)
            };
            self.oil_temp_fahrenheit = low_pass(self.oil_temp_fahrenheit, target_oil_t, eff_dt, 12.0);

            let target_oil_p = if self.rpm < 300.0 {
                0.0
            } else {
                let temp_thin = ((self.oil_temp_fahrenheit - 180.0) * 0.18).clamp(-12.0, 15.0);
                clamp(32.0 + (self.rpm / 2_400.0) * 48.0 - temp_thin, 15.0, 105.0)
            };
            self.oil_press_psi = low_pass(self.oil_press_psi, target_oil_p, eff_dt, 0.45);

            let alt_online = avionics.master_bat && avionics.master_alt && self.rpm >= 850.0;
            self.bus_volts = if alt_online {
                28.1
            } else if avionics.master_bat {
                24.3
            } else {
                0.0
            };
            self.ammeter_amps = if alt_online {
                3.5
            } else if avionics.master_bat {
                -14.0
            } else {
                0.0
            };
        }

        self.power = systems
            .and_then(|systems| PanelPower::of_systems(systems, definition))
            .unwrap_or_else(|| PanelPower::of_switches(avionics, self.bus_volts));

        // 3. Attitude Indicator, Directional Gyro, Turn Coordinator & Wet Compass
        let vac_factor = clamp((self.vacuum_inhg - 2.0) / 2.5, 0.0, 1.0);
        let gyro_sag_pitch = (1.0 - vac_factor) * -18.0;
        let gyro_sag_roll = (1.0 - vac_factor) * 22.0;
        self.roll_deg = (s.roll / DEG) * vac_factor + gyro_sag_roll;
        self.pitch_deg = (s.pitch / DEG) * vac_factor + gyro_sag_pitch;

        let turned = wrap_pi((s.heading - self.true_heading_deg) * DEG) / DEG;
        self.true_heading_deg = wrap360(s.heading);
        self.track_deg = wrap360(s.track);
        if first {
            // Set to the compass before the flight, and not again by itself.
            avionics.dg_drift_deg -= self.signals.variation_deg;
        }
        if avionics.dg_caged && !first {
            // Caged, the card stays where it is as the aircraft turns, and goes on from there.
            avionics.dg_drift_deg -= turned;
        } else {
            // Realistic ~3 deg / 15 min gyro precession drift
            avionics.dg_drift_deg += dt * (3.0 / 900.0);
        }
        self.dg_heading_deg = wrap360(self.true_heading_deg + avionics.dg_drift_deg);

        // Electric turn coordinator rate gyro (standard rate = 3.0 deg/s)
        let raw_turn_deg_s =
            if self.power.turn_coordinator { (s.yaw_rate + 0.15 * s.roll_rate) / DEG } else { 0.0 };
        self.turn_rate_deg_per_sec =
            low_pass(self.turn_rate_deg_per_sec, clamp(raw_turn_deg_s, -6.5, 6.5), eff_dt, 0.25);

        let target_slip = clamp(ball_against(s.slip) / 0.12, -1.5, 1.5);
        self.slip_ball = low_pass(self.slip_ball, target_slip, eff_dt, 0.18);

        // Wet magnetic compass with northerly turning dip error
        let magnetic = self.signals.magnetic(self.true_heading_deg);
        let north_dip = -16.0 * s.roll.sin() * (magnetic * DEG).cos();
        if let Some(lag) = self.signals.compass_lag() {
            let target = wrap360(magnetic + north_dip);
            self.wet_compass_deg = low_pass_angle_deg(self.wet_compass_deg, target, eff_dt, 0.65 * lag);
        }

        // 4. The GPS's way, the course indicator and the glideslope.
        let leg = avionics.direct.as_ref().map(|direct| direct.leg(s.location));
        self.active_waypoint_id = avionics.direct.as_ref().map_or(String::new(), |d| d.ident.clone());
        self.active_distance_nm = leg.map_or(0.0, |leg| leg.distance_nm);
        self.active_bearing_deg = leg.map_or(0.0, |leg| self.signals.magnetic(leg.bearing_deg));
        self.active_track_deg = leg.map_or(0.0, |leg| self.signals.magnetic(leg.track_deg));

        let nav1 = self.power.nav_com.then_some(&self.signals.nav1);
        self.nav_ident = nav1.and_then(|nav| nav.ident.clone());
        self.dme = nav1.and_then(|nav| nav.dme.clone());
        let (needle, slope) = match avionics.cdi_source {
            CdiSource::Gps => {
                let shown = leg
                    .filter(|_| self.power.gps)
                    .map(|leg| (leg.dots, if leg.ahead { ToFromFlag::To } else { ToFromFlag::From }));
                (shown, None)
            }
            CdiSource::Vloc => (
                nav1.and_then(|nav| nav.course).map(|course| course.needle(avionics.obs1_course_deg)),
                nav1.and_then(|nav| nav.slope_dots),
            ),
        };
        // Without a signal the needles rest in the middle, under their flags.
        let (dots, to_from) = needle.unwrap_or((0.0, ToFromFlag::Off));
        self.cdi_deflection_dots = clamp(dots, -2.5, 2.5);
        self.cdi_to_from = to_from;
        self.gs_valid = slope.is_some();
        self.gs_deflection_dots = clamp(slope.unwrap_or(0.0), -2.5, 2.5);

        // The transponder's IDENT stops by itself.
        avionics.xpdr_ident_s = (avionics.xpdr_ident_s - dt).max(0.0);
        avionics.xpdr_ident &= avionics.xpdr_ident_s > 0.0;

        // 5. Annunciator Warnings & Snapshot Metadata
        self.location = s.location;
        if let Some(ap) = autopilot_override {
            self.autopilot = ap;
        }
        if let Some(w) = weather_override {
            self.weather = w;
        }
        self.sensors_valid = s.valid;

        let test_all = avionics.annun_mode == AnnunMode::Test && self.power.annunciators;
        if let Some(systems) = systems {
            self.read_lamps(systems, avionics);
        } else {
            self.low_fuel_l = test_all || self.fuel_left_gal < 5.0;
            self.low_fuel_r = test_all || self.fuel_right_gal < 5.0;
            self.low_oil_press = test_all || self.oil_press_psi < 25.0;
            self.low_vacuum = test_all || self.vacuum_inhg < 3.8 || self.vacuum_inhg > 6.0;
            self.low_volts = test_all || self.bus_volts < 25.0;
        }
        self.stall_warning = test_all || s.stall > 0.02;

        self.initialized = true;
    }
}
