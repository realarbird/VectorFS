//! The held-out rows' cells and the reveal, and the ones that fly in the air
//! (docs/design/m7-held-out-evaluation.md). The take-offs and landings, and the one evaluation, are the
//! ground fit's (`ground::taxi::air::fit::held_out`). Test-only.
use std::collections::BTreeMap;

use serde::Deserialize;
use sha2::{Digest, Sha256};

use vfs_core::math::{Vec3, norm, sub};

use super::super::flight::Harness;
use super::rows::{Airborne, Condition, GPH, NM, REDLINE_RPM, measure};
use crate::dynamics::PHYSICS_DT;
use crate::handbook::{
    FOOT, Flown, GROSS_WEIGHT_LB, KNOT, POUND, SpeedPilot, WingLeveler, msl_for_pressure_altitude,
    oat_deviation,
};

/// The candidates by place (docs/design/m7-calibration-candidates.md), as the script wrote them.
const CANDIDATES: &str = include_str!("../../../../../docs/design/m7-calibration-candidates/candidates.csv");
const HEAD: &str = "index,page,figure,weight_lb,altitude_ft,rpm,temperature,channel";

/// A climb that hasn't reached its altitude by then hasn't flown, s.
const LONGEST_CLIMB_S: f64 = 90.0 * 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Channel {
    TakeOffRoll,
    TakeOffOver50Ft,
    LandingRoll,
    ClimbRate,
    TimeToClimb,
    FuelToClimb,
    DistanceToClimb,
    /// At full throttle, the fastest level speed. At another RPM, the RPM that holds the speed.
    Cruise,
    FuelFlow,
}

/// The channels by their names in the list.
const CHANNELS: [(&str, Channel); 9] = [
    ("take-off ground roll, ft", Channel::TakeOffRoll),
    ("take-off over 50 ft, ft", Channel::TakeOffOver50Ft),
    ("landing ground roll, ft", Channel::LandingRoll),
    ("climb rate, fpm", Channel::ClimbRate),
    ("time to climb, min", Channel::TimeToClimb),
    ("fuel to climb, gal", Channel::FuelToClimb),
    ("distance to climb, NM", Channel::DistanceToClimb),
    ("cruise, KTAS", Channel::Cruise),
    ("cruise fuel flow, gph", Channel::FuelFlow),
];

/// One cell of the handbook's tables, by place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cell {
    pub(crate) index: usize,
    /// Its line in the list.
    pub(crate) line: String,
    pub(crate) figure: String,
    pub(crate) weight_lb: f64,
    /// Pressure altitude, ft.
    pub(crate) altitude_ft: f64,
    /// A cruise row's.
    pub(crate) rpm: Option<f64>,
    /// The temperature's deviation from standard, K.
    pub(crate) delta: f64,
    pub(crate) channel: Channel,
}

impl Cell {
    fn read(line: &str) -> Result<Self, String> {
        let bad = |what: &str| format!("the list's line {line}: {what}");
        let parts: Vec<&str> = line.splitn(8, ',').collect();
        let [index, _page, figure, weight, altitude, rpm, temperature, channel] =
            <[&str; 8]>::try_from(parts).map_err(|_| bad("not eight fields"))?;
        let number = |text: &str| text.parse::<f64>().map_err(|_| bad("a number"));
        let altitude_ft = number(altitude)?;
        let delta = match temperature {
            "standard" => 0.0,
            "20 C below standard" => -20.0,
            "20 C above standard" => 20.0,
            other => oat_deviation(
                altitude_ft,
                number(other.strip_suffix(" C").ok_or_else(|| bad("a temperature"))?)?,
            ),
        };
        let channel = channel.trim_matches('"');
        let (_, channel) =
            *CHANNELS.iter().find(|(name, _)| *name == channel).ok_or_else(|| bad("an unknown channel"))?;
        let cruise = matches!(channel, Channel::Cruise | Channel::FuelFlow);
        if cruise == rpm.is_empty() {
            return Err(bad("an RPM is a cruise row's"));
        }
        let own = match channel {
            Channel::TakeOffRoll | Channel::TakeOffOver50Ft => figure == "5-5",
            Channel::LandingRoll => figure == "5-11",
            Channel::ClimbRate => figure == "5-6" || figure == "5-7",
            Channel::TimeToClimb | Channel::FuelToClimb | Channel::DistanceToClimb => figure == "5-7",
            Channel::Cruise | Channel::FuelFlow => figure == "5-8",
        };
        let weight_lb = number(weight)?;
        if !own || (weight_lb != GROSS_WEIGHT_LB && figure != "5-5") {
            return Err(bad("another figure's channel or weight"));
        }
        Ok(Self {
            index: index.parse().map_err(|_| bad("an index"))?,
            line: line.to_owned(),
            figure: figure.to_owned(),
            weight_lb,
            altitude_ft,
            rpm: if cruise { Some(number(rpm)?) } else { None },
            delta,
            channel,
        })
    }

    /// Whether it's flown from the ground.
    pub(crate) fn on_the_ground(&self) -> bool {
        matches!(self.channel, Channel::TakeOffRoll | Channel::TakeOffOver50Ft | Channel::LandingRoll)
    }

    /// Whether it needs its row's published speed beside its value.
    fn needs_ktas(&self) -> bool {
        self.channel == Channel::FuelFlow && self.rpm != Some(REDLINE_RPM)
    }

    /// Whether what's judged is the RPM that holds the published speed.
    fn by_rpm(&self) -> bool {
        self.channel == Channel::Cruise && self.rpm != Some(REDLINE_RPM)
    }

    /// The policy's tolerance, or the reading uncertainty where that's larger, for a handbook's `value`
    /// (docs/design/m7-calibration-policy.md, sections 1, 2 and 4).
    fn u(&self, value: f64) -> f64 {
        let (tolerance, reading) = match self.channel {
            Channel::TakeOffRoll => (0.10 * value, 2.5),
            Channel::TakeOffOver50Ft | Channel::LandingRoll => (0.15 * value, 2.5),
            Channel::ClimbRate => (0.10 * value, 2.5),
            Channel::TimeToClimb => (0.10 * value, 0.5),
            Channel::FuelToClimb => (0.15 * value, 0.05),
            Channel::DistanceToClimb => (0.10 * value, 0.5),
            Channel::Cruise if self.by_rpm() => (75.0, 0.0),
            Channel::Cruise => (1.0, 0.5),
            Channel::FuelFlow => (0.10 * value, 0.05),
        };
        tolerance.max(reading)
    }
}

/// Every candidate, in the list's order.
pub(crate) fn candidates() -> Result<Vec<Cell>, String> {
    let mut lines = CANDIDATES.lines();
    if lines.next() != Some(HEAD) {
        return Err("the list's head isn't the script's".into());
    }
    let cells: Vec<Cell> = lines.map(Cell::read).collect::<Result<_, _>>()?;
    match cells.iter().enumerate().find(|(i, c)| c.index != i + 1) {
        Some((_, c)) => Err(format!("the list's indices skip at {}", c.index)),
        None => Ok(cells),
    }
}

/// What a cell's flight reads beside its place: the climbs' KIAS by altitude, ft, from their two
/// figures, and the published KTAS by index, of the fuel flows' rows and of the cruise speeds.
#[derive(Clone, Debug, Default)]
pub(crate) struct Inputs {
    pub(crate) climb_kias: BTreeMap<String, Vec<(f64, f64)>>,
    pub(crate) ktas: BTreeMap<usize, f64>,
}

impl Inputs {
    /// A figure's KIAS at an altitude, on straight lines between the figure's own.
    fn kias(&self, figure: &str, altitude_ft: f64) -> Result<f64, String> {
        let speeds = self.climb_kias.get(figure).ok_or_else(|| format!("no speeds for figure {figure}"))?;
        between(speeds, altitude_ft)
            .ok_or_else(|| format!("figure {figure} has no speed at {altitude_ft} ft"))
    }
}

/// `points`' value at `x` on straight lines between them, x rising; nothing outside them.
fn between(points: &[(f64, f64)], x: f64) -> Option<f64> {
    if let Some((_, y)) = points.iter().find(|(at, _)| *at == x) {
        return Some(*y);
    }
    let after = points.iter().position(|(at, _)| *at > x).filter(|i| *i > 0)?;
    let ((x0, y0), (x1, y1)) = (points[after - 1], points[after]);
    Some(y0 + (y1 - y0) * (x - x0) / (x1 - x0))
}

/// The reveal, as `handbook.py reveal` writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    salt: String,
    cells: Vec<Value>,
    /// (altitude, ft, KIAS) by figure.
    climb_kias: BTreeMap<String, Vec<(f64, f64)>>,
    /// The published KTAS of each fuel flow's row that needs it, by the fuel flow's index.
    cruise_ktas: BTreeMap<usize, f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Value {
    line: String,
    value: f64,
}

/// The picked cells with the handbook's values, and what their flights read.
pub(crate) struct Revealed {
    pub(crate) cells: Vec<(Cell, f64)>,
    pub(crate) inputs: Inputs,
}

/// The reveal's text, if it's the sealed selection's (section 4's refusals).
pub(crate) fn revealed(text: &str, selection: &str) -> Result<Revealed, String> {
    let file: File = serde_json::from_str(text).map_err(|e| format!("the reveal doesn't read: {e}"))?;
    let all = candidates()?;
    let mut cells = vec![];
    for Value { line, value } in file.cells {
        let cell = all.iter().find(|c| c.line == line).ok_or_else(|| format!("no candidate is {line}"))?;
        let good = value > 0.0 && value.is_finite();
        if !good {
            return Err(format!("{line}: {value} isn't a value"));
        }
        cells.push((cell.clone(), value));
    }
    if !cells.is_sorted_by(|(a, _), (b, _)| a.index < b.index) {
        return Err("the cells aren't in order, once each".into());
    }
    let listed: Vec<String> = cells.iter().map(|(c, _)| c.index.to_string()).collect();
    let hash = format!("{:x}", Sha256::digest(format!("{}:{}", listed.join(","), file.salt)));
    if hash != selection {
        return Err(format!("the selection's hash is {hash}, not the sealed {selection}"));
    }
    let needed: Vec<usize> = cells.iter().filter(|(c, _)| c.needs_ktas()).map(|(c, _)| c.index).collect();
    if file.cruise_ktas.keys().copied().collect::<Vec<_>>() != needed {
        return Err(format!("the published speeds are {:?}'s, not {needed:?}'s", file.cruise_ktas.keys()));
    }
    let mut ktas = file.cruise_ktas;
    ktas.extend(cells.iter().filter(|(c, _)| c.channel == Channel::Cruise).map(|(c, v)| (c.index, *v)));
    let inputs = Inputs { climb_kias: file.climb_kias, ktas };
    for (figure, speeds) in &inputs.climb_kias {
        if !speeds.is_sorted_by(|a, b| a.0 < b.0) {
            return Err(format!("figure {figure}'s speeds aren't in order"));
        }
    }
    Ok(Revealed { cells, inputs })
}

/// A cell's prediction on `h`, for the channels flown in the air. A cruise speed below full throttle
/// gives the RPM that holds it.
pub(crate) fn in_the_air(h: &Harness, cell: &Cell, inputs: &Inputs) -> Result<f64, String> {
    let (ft, delta) = (cell.altitude_ft, cell.delta);
    let msl = msl_for_pressure_altitude(ft * FOOT, delta);
    let steady = |row: usize| {
        let condition = if cell.rpm == Some(REDLINE_RPM) {
            Condition::LevelSpeed { msl, delta }
        } else {
            let ktas = *inputs.ktas.get(&cell.index).ok_or("no published speed")?;
            Condition::Cruise { msl, delta, ktas }
        };
        Ok(measure(h, condition, true)?[row].value)
    };
    match cell.channel {
        Channel::ClimbRate => {
            let kias = inputs.kias(&cell.figure, ft)?;
            Ok(measure(h, Condition::Climb { kias, start_msl: msl - 100.0, delta }, true)?[0].value)
        }
        Channel::Cruise => steady(0),
        Channel::FuelFlow => steady(1),
        Channel::TimeToClimb => Ok(from_sea_level(h, ft, inputs)?.minutes),
        Channel::FuelToClimb => Ok(from_sea_level(h, ft, inputs)?.gallons),
        Channel::DistanceToClimb => Ok(from_sea_level(h, ft, inputs)?.nautical_miles),
        Channel::TakeOffRoll | Channel::TakeOffOver50Ft | Channel::LandingRoll => {
            Err("it's flown from the ground".into())
        }
    }
}

/// A climb's time, fuel and distance over the ground from sea level.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Climbed {
    minutes: f64,
    gallons: f64,
    nautical_miles: f64,
}

/// Where a climb passes a height: the time, s, the fuel aboard, kg, and the distance flown over the
/// ground since it began, m.
struct Passed {
    time: f64,
    fuel: f64,
    flown: f64,
}

/// The distance over the ground, m at the first's radius, between two places.
fn over_the_ground(a: Vec3, b: Vec3) -> f64 {
    let (apart, ra, rb) = (norm(sub(a, b)), norm(a), norm(b));
    ((apart * apart - (rb - ra).powi(2)).max(0.0) * ra / rb).sqrt()
}

/// Figure 5-7's climb to `to_ft`: full throttle, flaps up, standard air, at the figure's KIAS
/// (section 3). Nothing holds its heading, as nothing does in the climb rates' flights, and at this
/// power it turns by some 100 degrees in nine minutes. So the distance is added up along its path.
fn from_sea_level(h: &Harness, to_ft: f64, inputs: &Inputs) -> Result<Climbed, String> {
    const FIGURE: &str = "5-7";
    let (mut flight, _) = Airborne::trimmed(h, inputs.kias(FIGURE, 0.0)?, -120.0, 0.0, true)?;
    let c = flight.controls;
    let mut pilot = SpeedPilot::new(0.0, flight.sensors().pitch + 0.08, c.elevator);
    let wings = WingLeveler { base_aileron: c.aileron, base_rudder: c.rudder };
    flight.controls.throttle = 1.0;
    let mut flown = 0.0;
    let mut passing = |flight: &mut Airborne, height: f64| -> Result<Passed, String> {
        let mut before = flight.sensors().msl;
        loop {
            let (time, fuel, position) = (flight.state().time, flight.state().fuel, flight.state().position);
            if time > LONGEST_CLIMB_S {
                return Err(format!("{:.0} ft after {:.0} min", before / FOOT, time / 60.0));
            }
            let kias = inputs.kias(FIGURE, (before / FOOT).max(0.0))?;
            pilot.aim(kias * KNOT);
            flight.fly_with(PHYSICS_DT, |f| {
                f.controls.elevator = pilot.elevator(f);
                wings.apply(f);
            })?;
            let (now, s) = (flight.sensors().msl, flight.state());
            let from = flown;
            flown += over_the_ground(position, s.position);
            if before < height && now >= height {
                let part = (height - before) / (now - before);
                let at = |from: f64, to: f64| from + part * (to - from);
                return Ok(Passed { time: at(time, s.time), fuel: at(fuel, s.fuel), flown: at(from, flown) });
            }
            before = now;
        }
    };
    let start = passing(&mut flight, 0.0)?;
    let end = passing(&mut flight, to_ft * FOOT)?;
    Ok(Climbed {
        minutes: (end.time - start.time) / 60.0,
        gallons: (start.fuel - end.fuel) / (6.0 * POUND),
        nautical_miles: (end.flown - start.flown) / NM,
    })
}

/// A cell as judged.
#[derive(Clone, Debug)]
pub(crate) struct Judged {
    pub(crate) cell: Cell,
    /// What the prediction is held against: the handbook's value, or a cruise row's RPM.
    pub(crate) against: f64,
    pub(crate) u: f64,
    pub(crate) predicted: Result<f64, String>,
}

impl Judged {
    pub(crate) fn new(cell: Cell, value: f64, predicted: Result<f64, String>) -> Self {
        let against = if cell.by_rpm() { cell.rpm.expect("a cruise row's") } else { value };
        Self { u: cell.u(value), against, cell, predicted }
    }

    /// Within its tolerance. A flight that failed isn't, and nor is a NaN.
    pub(crate) fn passes(&self) -> bool {
        self.predicted.as_ref().is_ok_and(|p| (p - self.against).abs() <= self.u)
    }

    pub(crate) const HEAD: &str =
        "the cell | judged by | the handbook's | predicted | off | of its tolerance | verdict";

    pub(crate) fn text(&self) -> String {
        let by = if self.cell.by_rpm() { "the RPM at the published speed" } else { "the value" };
        let head = format!("{} | {by} | {}", self.cell.line, self.against);
        let verdict = if self.passes() { "within" } else { "MISS" };
        match &self.predicted {
            Ok(p) => {
                let off = p - self.against;
                format!("{head} | {p:.4} | {off:+.4} | {:+.3} of {:.4} | {verdict}", off / self.u, self.u)
            }
            Err(why) => format!("{head} | failed: {why} | - | - | {verdict}"),
        }
    }
}

pub(crate) mod tests {
    use super::super::super::flight::Harness;
    use super::super::rows;
    use super::super::{estimates, overlaid};
    use super::*;
    use crate::handbook::{kcas_to_ktas, poh_aircraft};

    /// Climb speeds near the training edition's, KIAS, for a figure whose own aren't revealed.
    pub(crate) fn stand_in_speeds() -> BTreeMap<String, Vec<(f64, f64)>> {
        let by_thousand = |step: usize| -> Vec<(f64, f64)> {
            let own = [(0.0, 74.0), (2000.0, 73.0), (6000.0, 73.0), (8000.0, 72.0), (12000.0, 72.0)];
            (0..=12)
                .step_by(step)
                .map(|k| 1000.0 * k as f64)
                .map(|ft| (ft, between(&own, ft).unwrap()))
                .collect()
        };
        BTreeMap::from([("5-6".to_owned(), by_thousand(2)), ("5-7".to_owned(), by_thousand(1))])
    }

    fn at_the_estimates() -> Harness {
        overlaid(poh_aircraft(), &estimates()).expect("the overlay builds")
    }

    /// Gate HE2: each of the 560 lines is one cell, with what its place says.
    #[test]
    fn he2_every_candidate_is_read() {
        let cells = candidates().expect("the list reads");
        assert_eq!(cells.len(), 560);
        let count = |channel| cells.iter().filter(|c| c.channel == channel).count();
        let counts = CHANNELS.map(|(_, channel)| count(channel));
        assert_eq!(counts, [131, 131, 40, 31, 9, 12, 10, 98, 98]);
        let weights = [2550.0, 2400.0, 2200.0].map(|w| cells.iter().filter(|c| c.weight_lb == w).count());
        assert_eq!(weights, [380, 90, 90]);
        let cell = |index: usize| &cells[index - 1];
        let (first, light, cruise) = (cell(1), cell(83), cell(325));
        assert_eq!((first.altitude_ft, first.rpm, &first.figure[..]), (0.0, None, "5-5"));
        assert!((first.delta - -5.0).abs() < 1e-9, "10 C at sea level: {}", first.delta);
        assert_eq!((light.weight_lb, light.channel), (2400.0, Channel::TakeOffRoll));
        assert_eq!((cruise.altitude_ft, cruise.rpm, cruise.delta), (2000.0, Some(2550.0), -20.0));
        assert!(cells.iter().all(|c| c.delta.abs() < 50.0));
        // A temperature falls with height, so the same one is further over standard there.
        let landing = |ft: f64| {
            let mut found = cells.iter().filter(|c| c.channel == Channel::LandingRoll && c.altitude_ft == ft);
            found.find(|c| c.line.contains(",20 C,")).expect("a landing at 20 C").delta
        };
        // 6.5 K a kilometer, to the geopotential height's hundredth of a degree.
        assert!((landing(0.0) - 5.0).abs() < 1e-9 && (landing(6000.0) - 5.0 - 6.0 * 1.9812).abs() < 1e-2);
        for bad in [
            "1,5-15,5-5,2550,0,,10 C,\"a new channel\"",
            "1,5-15,5-5,2550,0,,10 F,\"take-off ground roll, ft\"",
            "1,5-15,5-5,2550,0,2700,10 C,\"take-off ground roll, ft\"",
            "1,5-20,5-8,2550,0,,standard,\"cruise, KTAS\"",
            "1,5-24,5-11,2400,0,,10 C,\"landing ground roll, ft\"",
            "1,5-15,5-6,2550,0,,10 C,\"take-off ground roll, ft\"",
            "1,5-15,5-5,2550",
        ] {
            assert!(Cell::read(bad).is_err(), "{bad}");
        }
    }

    /// A training row's cell: its place, written as the list writes one.
    pub(crate) fn placed(line: &str) -> Cell {
        Cell::read(line).expect("a place")
    }

    /// Gate HE1 in the air: at the training rows' places the evaluation gives the air fit's own
    /// predictions, to the bit: the seven climbs and the eleven cruises, each with its fuel flow. The
    /// fit's are on version 1's wheels and the evaluation's on the strips' own.
    #[test]
    fn he1_the_air_s_training_rows_are_the_fit_s() {
        let (all, own) = (rows::rows(), rows::predict(&at_the_estimates()).expect("they fly"));
        let h = overlaid(crate::stance::worn(poh_aircraft()), &estimates()).expect("the overlay builds");
        assert_ne!(h.a.version, poh_aircraft().version);
        let fits = |source: &str, channel: rows::Channel| {
            let at = all.iter().position(|r| r.source == source && r.channel == channel);
            own[at.unwrap_or_else(|| panic!("no row is {source}"))].value
        };
        let (mut climbs, mut cruises) = (0, 0);
        let mut inputs = Inputs { climb_kias: stand_in_speeds(), ktas: BTreeMap::new() };
        for (ft, kias, oat, _) in rows::reference::CLIMB {
            let cell = placed(&format!("1,5-18,5-6,2550,{ft:.0},,{oat:.0} C,\"climb rate, fpm\""));
            assert_eq!(inputs.kias("5-6", ft), Ok(kias));
            let source = format!("figure 5-6, page 5-17: {ft:.0} ft, {kias:.0} KIAS, {oat:.0} C");
            let got = in_the_air(&h, &cell, &inputs).expect("it climbs");
            assert_eq!(got.to_bits(), fits(&source, rows::Channel::Climb).to_bits(), "{source}");
            climbs += 1;
        }
        for (ft, rpm, delta, ktas, _) in rows::reference::CRUISE {
            let words = match delta {
                -20.0 => "20 C below standard",
                20.0 => "20 C above standard",
                _ => "standard",
            };
            let source =
                format!("figure 5-8, pages 5-19 and 5-20: {ft:.0} ft, {rpm:.0} RPM, ISA {delta:+.0} C");
            let full = rpm == REDLINE_RPM;
            let first = if full { rows::Channel::LevelSpeed } else { rows::Channel::CruiseRpm };
            for (name, channel) in
                [("cruise, KTAS", first), ("cruise fuel flow, gph", rows::Channel::FuelFlow)]
            {
                let cell = placed(&format!("1,5-20,5-8,2550,{ft:.0},{rpm:.0},{words},\"{name}\""));
                assert_eq!(
                    (cell.needs_ktas(), cell.by_rpm()),
                    (!full && name.contains("flow"), !full && name.contains("KTAS"))
                );
                inputs.ktas = if full { BTreeMap::new() } else { BTreeMap::from([(1, ktas)]) };
                let got = in_the_air(&h, &cell, &inputs).expect("it cruises");
                assert_eq!(got.to_bits(), fits(&source, channel).to_bits(), "{source}, {name}");
            }
            cruises += 1;
        }
        assert_eq!((climbs, cruises), (7, 11));
    }

    /// Gate HE4: the climb from sea level to 8,000 ft agrees with the climbs' own rates at each
    /// 1,000 ft: the time is the sum of 1/rate, and the distance and the fuel are that sum with each
    /// place's speed and fuel flow.
    #[test]
    fn he4_the_climb_from_sea_level_is_the_rates_sum() {
        let h = at_the_estimates();
        let inputs = Inputs { climb_kias: stand_in_speeds(), ktas: BTreeMap::new() };
        let flown = from_sea_level(&h, 8000.0, &inputs).expect("it climbs");
        let places: Vec<[f64; 3]> =
            super::super::optimizer::in_order(9, super::super::optimizer::threads(), |k| {
                let (ft, kias) = inputs.climb_kias["5-7"][k];
                let start_msl = ft * FOOT - 100.0;
                let fpm =
                    measure(&h, Condition::Climb { kias, start_msl, delta: 0.0 }, true).unwrap()[0].value;
                // The fuel flow of a full-throttle climb there, from a flight of its own.
                let (mut f, _) = Airborne::trimmed(&h, kias, start_msl, 0.0, true).unwrap();
                f.controls.throttle = 1.0;
                let (mut pilot, wings) = (
                    SpeedPilot::new(kias * KNOT, f.sensors().pitch + 0.08, f.controls.elevator),
                    WingLeveler { base_aileron: f.controls.aileron, base_rudder: f.controls.rudder },
                );
                f.fly_with(30.0, |f| {
                    f.controls.elevator = pilot.elevator(f);
                    wings.apply(f);
                })
                .unwrap();
                let gph = f.fuel_flow().unwrap() / GPH;
                [1.0 / fpm, kcas_to_ktas(kias, ft * FOOT, 0.0) / fpm / 60.0, gph / fpm / 60.0]
            });
        let sum = |j: usize| -> f64 { places.windows(2).map(|w| 1000.0 * 0.5 * (w[0][j] + w[1][j])).sum() };
        let close = |what: &str, flown: f64, summed: f64| {
            eprintln!("{what}: {:+.2}% off the sum", 100.0 * (flown / summed - 1.0));
            assert!((flown / summed - 1.0).abs() < 0.02, "{what}: {flown} flown, {summed} summed");
        };
        close("the time", flown.minutes, sum(0));
        close("the distance", flown.nautical_miles, sum(1));
        close("the fuel", flown.gallons, sum(2));
        // A shorter climb is the longer one's beginning.
        let lower = from_sea_level(&h, 1000.0, &inputs).expect("it climbs");
        assert!(lower.minutes < flown.minutes / 7.0 && lower.gallons < flown.gallons / 7.0, "{lower:?}");
    }

    /// A reveal made up for the tests: these candidates with made-up values, sealed. Its hash is beside
    /// it. The indices are a climb rate, a time to climb, a cruise speed, two fuel flows and a take-off.
    pub(crate) fn made_up(edit: impl Fn(&mut serde_json::Value)) -> (String, String) {
        let all = candidates().expect("the list reads");
        let picked =
            |test: &dyn Fn(&Cell) -> bool| all.iter().find(|c| test(c)).expect("a candidate").clone();
        let mut cells = [
            picked(&|c| c.channel == Channel::TakeOffRoll && c.weight_lb == 2200.0),
            picked(&|c| c.channel == Channel::ClimbRate),
            picked(&|c| c.channel == Channel::TimeToClimb),
            picked(&|c| c.channel == Channel::Cruise && c.rpm == Some(2400.0)),
            picked(&|c| c.channel == Channel::FuelFlow && c.rpm == Some(2400.0)),
            picked(&|c| c.channel == Channel::FuelFlow && c.rpm == Some(2700.0)),
        ];
        cells.sort_by_key(|c| c.index);
        let needs = cells.iter().find(|c| c.needs_ktas()).expect("one needs it").index;
        let listed: Vec<String> = cells.iter().map(|c| c.index.to_string()).collect();
        let hash = format!("{:x}", Sha256::digest(format!("{}:a salt", listed.join(","))));
        let values: Vec<_> = cells
            .iter()
            .map(|c| serde_json::json!({ "line": c.line, "value": 100.0 + c.index as f64 }))
            .collect();
        let mut file = serde_json::json!({
            "salt": "a salt", "cells": values, "climb_kias": stand_in_speeds(),
            "cruise_ktas": { needs.to_string(): 108.0 },
        });
        edit(&mut file);
        (file.to_string(), hash)
    }

    /// Gate HE5, the reveal's part: it's read as written, and refused with anything else in it.
    #[test]
    fn he5_only_the_sealed_selection_is_read() {
        let (text, hash) = made_up(|_| ());
        let read = revealed(&text, &hash).expect("it reads");
        assert_eq!(read.cells.len(), 6);
        assert!(read.cells.iter().all(|(c, v)| *v == 100.0 + c.index as f64));
        // Its published speeds are the fuel flow's row's, and the cruise speed's own value.
        let by = |channel, rpm| {
            read.cells.iter().find(|(c, _)| c.channel == channel && c.rpm == Some(rpm)).unwrap()
        };
        let (speed, flow) = (by(Channel::Cruise, 2400.0), by(Channel::FuelFlow, 2400.0));
        assert_eq!(read.inputs.ktas, BTreeMap::from([(speed.0.index, speed.1), (flow.0.index, 108.0)]));

        let refused = |why: &str, edit: &dyn Fn(&mut serde_json::Value)| {
            let (text, hash) = made_up(edit);
            let said = revealed(&text, &hash).err().unwrap_or_else(|| panic!("{why}: it was read"));
            assert!(said.contains(why), "{why}: {said}");
        };
        let cells = |f: &mut serde_json::Value| f["cells"].as_array_mut().unwrap().clone();
        refused("not the sealed", &|f| f["salt"] = "another".into());
        refused("not the sealed", &|f| drop(f["cells"].as_array_mut().unwrap().remove(0)));
        refused("in order", &|f| f["cells"].as_array_mut().unwrap().swap(0, 1));
        refused("in order", &|f| {
            let again = cells(f)[0].clone();
            f["cells"].as_array_mut().unwrap().insert(0, again);
        });
        refused("no candidate is", &|f| f["cells"][0]["line"] = "1,another".into());
        refused("isn't a value", &|f| f["cells"][0]["value"] = (-1.0).into());
        refused("doesn't read", &|f| f["cells"][0]["value"] = serde_json::Value::Null);
        refused("doesn't read", &|f| f["note"] = "more".into());
        refused("the published speeds are", &|f| f["cruise_ktas"] = serde_json::json!({}));
        refused("the published speeds are", &|f| f["cruise_ktas"]["2"] = 100.0.into());
        refused("speeds aren't in order", &|f| f["climb_kias"]["5-7"].as_array_mut().unwrap().swap(0, 1));
    }

    /// The verdicts: the policy's tolerance on each channel to its edge and past it, a cruise row by its
    /// RPM, and a failed flight a miss.
    #[test]
    fn a_verdict_is_by_the_policy_s_tolerance() {
        let cell = |channel: &str, figure: &str, rpm: &str| {
            placed(&format!("1,5-1,{figure},2550,2000,{rpm},standard,\"{channel}\""))
        };
        for (channel, figure, rpm, value, against, u) in [
            ("take-off ground roll, ft", "5-5", "", 1000.0, 1000.0, 100.0),
            ("take-off over 50 ft, ft", "5-5", "", 1000.0, 1000.0, 150.0),
            ("landing ground roll, ft", "5-11", "", 600.0, 600.0, 90.0),
            ("climb rate, fpm", "5-7", "", 500.0, 500.0, 50.0),
            ("climb rate, fpm", "5-7", "", 20.0, 20.0, 2.5),
            ("time to climb, min", "5-7", "", 20.0, 20.0, 2.0),
            ("time to climb, min", "5-7", "", 4.0, 4.0, 0.5),
            ("fuel to climb, gal", "5-7", "", 2.0, 2.0, 0.3),
            ("distance to climb, NM", "5-7", "", 20.0, 20.0, 2.0),
            ("cruise, KTAS", "5-8", "2700", 120.0, 120.0, 1.0),
            ("cruise, KTAS", "5-8", "2400", 105.0, 2400.0, 75.0),
            ("cruise fuel flow, gph", "5-8", "2400", 8.0, 8.0, 0.8),
        ] {
            let judged = |off: f64| Judged::new(cell(channel, figure, rpm), value, Ok(against + off));
            let edge = judged(0.0);
            assert!(
                (edge.against, edge.u) == (against, edge.u) && (edge.u - u).abs() < 1e-12,
                "{channel}: {edge:?}"
            );
            for sign in [-1.0, 1.0] {
                assert!(judged(sign * u * (1.0 - 1e-9)).passes(), "{channel}");
                assert!(!judged(sign * u * (1.0 + 1e-9)).passes(), "{channel}");
            }
            assert!(!judged(f64::NAN).passes());
            let failed = Judged::new(cell(channel, figure, rpm), value, Err("it fell".into()));
            assert!(!failed.passes() && failed.text().ends_with("MISS") && failed.text().contains("it fell"));
        }
    }
}
