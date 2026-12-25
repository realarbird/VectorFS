//! The world map's airports (docs/design/m8-every-airport.md), from the database the app carries.
//! Nothing here is asked for until the map is opened.

use std::cmp::Reverse;

use vfs_core::math::{DEG, FOOT};
use vfs_ui::{AirportChoice, AirportSize, AirportSource, ChartPoint, RunwayChoice};
use vfs_world::airports::Airport;
use vfs_world::catalogue::table::Kind;
use vfs_world::catalogue::{Entry, catalogue};
use vfs_world::dress::{Dress, EdgeLights, Surface};

use crate::{flight, ui, world};

/// `vfs_world`'s catalogue, as the map asks for it.
pub struct Database;

impl AirportSource for Database {
    fn search(&self, query: &str, limit: usize) -> Vec<AirportChoice> {
        catalogue().search(query, limit).into_iter().map(listed).collect()
    }

    fn nearest(&self, lat: f64, lon: f64, limit: usize) -> Vec<AirportChoice> {
        let near = catalogue().nearest_of(lat * DEG, lon * DEG, limit, |entry| entry.usable());
        near.into_iter().map(|(entry, _)| listed(entry)).collect()
    }

    fn find(&self, code: &str) -> Option<AirportChoice> {
        catalogue().by_exact_code(code).map(listed)
    }

    fn points(&self) -> Vec<ChartPoint> {
        let mut entries: Vec<(Entry, Option<(f64, f32)>)> =
            catalogue().entries().map(|entry| (entry, longest(entry))).collect();
        let length = |of: &Option<(f64, f32)>| of.map_or(0, |(metres, _)| metres as u32);
        entries.sort_by_key(|(entry, of)| (entry.row().kind, Reverse(length(of)), entry.index));
        entries
            .into_iter()
            .map(|(entry, longest)| ChartPoint {
                code: entry.code().to_owned(),
                name: entry.row().name.clone(),
                at: degrees(entry),
                size: match entry.row().kind {
                    Kind::Large => AirportSize::Large,
                    Kind::Medium => AirportSize::Medium,
                    Kind::Small => AirportSize::Small,
                },
                usable: longest.is_some(),
                heading: longest.map_or(0.0, |(_, heading)| heading),
            })
            .collect()
    }
}

fn degrees(entry: Entry) -> [f64; 2] {
    entry.row().at.map(|v| f64::from(v) / 1e7)
}

/// The longest runway's length, metres, and true heading, degrees: near enough to draw a line by.
fn longest(entry: Entry) -> Option<(f64, f32)> {
    let runways = entry.row().runways.iter().map(|runway| {
        let [from, to] = runway.ends.map(|end| end.map(|v| f64::from(v) / 1e7));
        let east = ((to[1] - from[1] + 180.0).rem_euclid(360.0) - 180.0) * (from[0] * DEG).cos();
        let north = to[0] - from[0];
        (north.hypot(east) * 111_195.0, east.atan2(north).to_degrees() as f32)
    });
    runways.max_by(|a, b| a.0.total_cmp(&b.0))
}

/// An airport of the catalogue as the map lists it.
fn listed(entry: Entry) -> AirportChoice {
    let row = entry.row();
    let place = match (row.city.as_str(), entry.country()) {
        ("", country) => country.to_owned(),
        (city, country) => format!("{city}, {country}"),
    };
    let choice = entry.airport().map(|airport| choice(&airport));
    let choice = choice.unwrap_or_else(|| AirportChoice {
        icao: entry.code().to_owned(),
        name: row.name.clone(),
        elevation_ft: row.elevation.map_or(0, |dm| (f64::from(dm) / 10.0 / FOOT).round() as i32),
        unusable: Some("No usable runway".to_owned()),
        ..Default::default()
    });
    AirportChoice { place, at: degrees(entry), ..choice }
}

/// An airport as the map lists it, but for its city and country.
pub fn choice(airport: &Airport) -> AirportChoice {
    let feet = |metres: f64| ui::finite_or(metres / FOOT, 0.0).round() as i32;
    AirportChoice {
        icao: airport.icao.clone(),
        name: airport.name.clone(),
        elevation_ft: feet(airport.elevation),
        runways: (airport.runways.iter())
            .map(|r| RunwayChoice {
                id: r.id.clone(),
                heading_true_deg: ui::normalize_deg(r.heading / DEG).round() as i32 % 360,
                length_ft: feet(r.length),
                width_ft: feet(r.width),
                surface: r.dress.as_ref().map_or(String::new(), |dress| surface(dress.surface)),
                lights: r.dress.as_ref().map_or(String::new(), lights),
                final_nm: flight::final_nm(r),
                estimated: r.dress.as_ref().map_or(String::new(), estimated),
            })
            .collect(),
        at: [airport.lat / DEG, airport.lon / DEG],
        first_runway: world::first_runway(airport),
        ..Default::default()
    }
}

fn surface(surface: Surface) -> String {
    match surface {
        Surface::Unknown => "surface unknown".to_owned(),
        known => known.name().to_lowercase(),
    }
}

/// A runway end's lights in few words. Outside the US the source says only whether there are any.
fn lights(dress: &Dress) -> String {
    let edge = match dress.edge_lights {
        Some(EdgeLights::Low) => "low lights",
        Some(EdgeLights::Medium) => "medium lights",
        Some(EdgeLights::High) => "high lights",
        Some(EdgeLights::Lit) => "lit",
        None => "unlit",
    };
    let approach = dress.approach.map(|system| format!("{system:?}").to_uppercase());
    let papi = dress.papi.is_some().then(|| "PAPI".to_owned());
    [Some(edge.to_owned()), approach, papi].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

/// Which of a runway's values nobody has measured.
fn estimated(dress: &Dress) -> String {
    match (dress.estimated_heights, dress.estimated_width) {
        (true, true) => "elevation and width".to_owned(),
        (true, false) => "elevation".to_owned(),
        (false, true) => "width".to_owned(),
        (false, false) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_lists_what_the_database_holds() {
        let found = |code: &str| Database.find(code).unwrap_or_else(|| panic!("{code}"));
        // A gravel strip nobody lights.
        let strip = found("00AN");
        assert_eq!(strip.place, "King Salmon, United States");
        let end = &strip.runways[0];
        assert_eq!((end.surface.as_str(), end.lights.as_str()), ("gravel", "unlit"));
        // Denver's 16R has what the FAA lists for it.
        let denver = found("KDEN");
        let end = denver.runways.iter().find(|r| r.id == "16R").unwrap();
        assert_eq!(end.facts(), "15\u{202f}996 × 200 ft · concrete · high lights, MALSR, PAPI · 3 nm final");
        // Paro's hills leave no final, to either end.
        assert!(found("VQPR").runways.iter().all(|r| r.final_nm == 0));
        // The six are as the app has them typed in, and go by the same code.
        let jackson = found("KJAC");
        assert_eq!(jackson.runways[jackson.first_runway].id, "19");
        assert_eq!(jackson.place, "Jackson, United States");
        // Nearest first, all to be flown from.
        let near = Database.nearest(jackson.at[0], jackson.at[1], 6);
        assert_eq!(near[0].icao, "KJAC");
        assert!(near.len() == 6 && near.iter().all(|a| a.unusable.is_none() && !a.runways.is_empty()));
    }

    #[test]
    fn every_airport_is_on_the_chart_the_largest_first_and_the_unusable_say_why() {
        let points = Database.points();
        assert_eq!(points.len(), catalogue().len());
        assert!(points.windows(2).all(|pair| pair[0].size <= pair[1].size));
        let shut = catalogue().entries().find(|entry| !entry.usable()).expect("some have no runway");
        let shut = Database.find(&shut.row().ident).unwrap();
        assert_eq!(shut.unusable.as_deref(), Some("No usable runway"));
        // The line a symbol has is its longest runway's: Denver's 16R/34L runs due south.
        let denver = points.iter().find(|p| p.code == "KDEN").unwrap();
        assert!(((denver.heading + 90.0).rem_euclid(180.0) - 90.0).abs() < 1.0, "{}", denver.heading);
        // Each of a chart's codes finds the airport it stands for.
        for point in points.iter().step_by(97) {
            let found = Database.find(&point.code).unwrap();
            assert_eq!((found.icao.as_str(), found.at), (point.code.as_str(), point.at));
        }
    }

    /// Gate 6: `cargo test --release -p vfs-app budgets -- --ignored --nocapture`, alone.
    #[test]
    #[ignore = "a timing, for a release build with nothing else running"]
    fn the_budgets_hold() {
        let median = |mut run: Box<dyn FnMut() + '_>| {
            let mut times: Vec<f64> = (0..20)
                .map(|_| {
                    let started = std::time::Instant::now();
                    run();
                    started.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            times.sort_by(f64::total_cmp);
            times[10]
        };
        let decode = median(Box::new(|| drop(vfs_world::catalogue::Catalogue::read())));
        println!("decode {decode:.1} ms");
        let queries = ["international", "a", "united states", "KDEN", "são paulo", "51.47, -0.45", "zzzzzz"];
        let slowest = queries
            .map(|query| {
                let took = median(Box::new(move || drop(Database.search(query, 50))));
                println!("search {query:?} {took:.2} ms");
                took
            })
            .into_iter()
            .fold(0.0, f64::max);
        let mut map = vfs_ui::WorldMapPlanner::new();
        map.set_airport_source(std::sync::Arc::new(Database));
        map.set_flown("EDDF", "07C");
        let (mut scene, mut fonts) = (vfs_ui::vello::Scene::new(), vfs_ui::UiFonts::new());
        let started = std::time::Instant::now();
        map.build_scene(&mut scene, &mut fonts, 1_920, 1_080);
        println!("opening the map {:.1} ms", started.elapsed().as_secs_f64() * 1e3);
        let mut worst: f64 = 0.0;
        for zoom in 0..24 {
            let took = median(Box::new(|| map.build_scene(&mut scene, &mut fonts, 1_920, 1_080)));
            println!("chart, {zoom} steps out {took:.2} ms");
            worst = worst.max(took);
            map.zoom_chart(-1.0);
        }
        assert!(decode <= 50.0 && slowest <= 5.0 && worst <= 4.0, "{decode} {slowest} {worst}");
    }
}
