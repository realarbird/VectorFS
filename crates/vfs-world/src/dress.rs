//! What a runway end is dressed in: its surface, paint and lights, as far as its source says
//! (docs/design/m8-every-airport.md). The six typed-in airports have none, and are drawn as they
//! always were.

use serde::{Deserialize, Serialize};

/// What a runway is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Surface {
    Asphalt,
    Concrete,
    Gravel,
    Dirt,
    Grass,
    Snow,
    /// Said to be unpaved, and no more.
    Unpaved,
    /// The source doesn't say, or says something nobody can read.
    Unknown,
}

impl Surface {
    pub const ALL: [Self; 8] = [
        Self::Asphalt,
        Self::Concrete,
        Self::Gravel,
        Self::Dirt,
        Self::Grass,
        Self::Snow,
        Self::Unpaved,
        Self::Unknown,
    ];

    pub fn paved(self) -> bool {
        matches!(self, Self::Asphalt | Self::Concrete)
    }

    /// Its name, as the reference table and the screens give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Asphalt => "Asphalt",
            Self::Concrete => "Concrete",
            Self::Gravel => "Gravel",
            Self::Dirt => "Dirt",
            Self::Grass => "Grass",
            Self::Snow => "Snow",
            Self::Unpaved => "Unpaved",
            Self::Unknown => "Unknown",
        }
    }
}

/// The paint at one end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Paint {
    None,
    /// The number alone.
    Numbers,
    /// The number and a centerline.
    Basic,
    /// Those, threshold bars and an aiming point.
    NonPrecision,
    /// Those, touchdown zone bars and side stripes.
    Precision,
}

/// A runway's edge lights. A runway with them has threshold and end lights too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EdgeLights {
    Low,
    Medium,
    High,
    /// The source says only that the runway is lit.
    Lit,
}

/// An approach path indicator: four units or two, on one side.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Papi {
    pub units: u8,
    pub right: bool,
    /// The path it shows, degrees.
    pub angle: f64,
}

/// The approach lighting systems with a published layout to draw them from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApproachSystem {
    Mals,
    Malsf,
    Malsr,
    Ssalr,
    Alsf1,
    Alsf2,
}

/// One runway end's surface, paint and lights, how long a final its ground allows, and what about
/// it is estimated.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dress {
    pub surface: Surface,
    /// Whether the FAA lists this end's fixtures: its paint and lights then follow the FAA's
    /// circulars, and any other runway's follow ICAO's standard.
    pub faa: bool,
    pub paint: Paint,
    pub edge_lights: Option<EdgeLights>,
    pub centerline_lights: bool,
    pub touchdown_lights: bool,
    /// Runway end identifier lights: a pair of flashers beside the threshold.
    pub identifier_lights: bool,
    pub papi: Option<Papi>,
    pub approach: Option<ApproachSystem>,
    /// Nautical miles of final the ground leaves clear, at most 3; 0 for none.
    pub final_nm: u8,
    pub estimated_heights: bool,
    pub estimated_width: bool,
}

/// A runway shorter than this has only its number and centerline painted, where its paint is
/// inferred: ICAO's code numbers 1 and 2.
pub const LONG_RUNWAY_M: f64 = 1_200.0;

/// One end's fixtures as the FAA's codes give them, `|` between: marking type, slope indicator,
/// its angle, approach lights, end identifier lights, centerline lights, touchdown zone lights.
/// Empty where the runway isn't the FAA's, which is not the same as the FAA listing nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fixtures<'a>(pub &'a str);

impl<'a> Fixtures<'a> {
    fn field(self, index: usize) -> &'a str {
        self.0.split('|').nth(index).unwrap_or("")
    }

    pub fn known(self) -> bool {
        !self.0.is_empty()
    }

    fn paint(self) -> Paint {
        match self.field(0) {
            "PIR" => Paint::Precision,
            "NPI" => Paint::NonPrecision,
            "BSC" => Paint::Basic,
            "NRS" => Paint::Numbers,
            _ => Paint::None,
        }
    }

    fn papi(self) -> Option<Papi> {
        let (units, right) = match self.field(1) {
            "P4L" => (4, false),
            "P4R" => (4, true),
            "P2L" => (2, false),
            "P2R" => (2, true),
            _ => return None,
        };
        let angle = self.field(2).parse().ok().filter(|a| (2.0..=7.0).contains(a));
        Some(Papi { units, right, angle: angle.unwrap_or(3.0) })
    }

    fn approach(self) -> Option<ApproachSystem> {
        Some(match self.field(3) {
            "MALS" => ApproachSystem::Mals,
            "MALSF" => ApproachSystem::Malsf,
            "MALSR" => ApproachSystem::Malsr,
            "SSALR" => ApproachSystem::Ssalr,
            "ALSF1" => ApproachSystem::Alsf1,
            "ALSF2" => ApproachSystem::Alsf2,
            _ => return None,
        })
    }

    /// Whether the FAA lists a slope indicator or approach lights here that aren't drawn.
    pub fn undrawn(self) -> bool {
        let listed = |index| !matches!(self.field(index), "" | "NONE" | "N");
        listed(1) && self.papi().is_none() || listed(3) && self.approach().is_none()
    }
}

impl Dress {
    /// An end's dress from its source's words. `edge` is the FAA's intensity code, or for the
    /// rest of the world "1" for a lit runway and "0" for one that isn't.
    pub fn new(surface: Surface, edge: &str, end: Fixtures, length: f64, final_nm: u8) -> Self {
        let edge_lights = match edge {
            "LOW" => Some(EdgeLights::Low),
            "MED" => Some(EdgeLights::Medium),
            "HIGH" => Some(EdgeLights::High),
            "1" if !end.known() => Some(EdgeLights::Lit),
            _ => None,
        };
        let paint = if !surface.paved() {
            Paint::None
        } else if end.known() {
            end.paint()
        } else if length >= LONG_RUNWAY_M {
            Paint::NonPrecision
        } else {
            Paint::Basic
        };
        Self {
            surface,
            faa: end.known(),
            paint,
            edge_lights,
            centerline_lights: end.field(5) == "Y",
            touchdown_lights: end.field(6) == "Y",
            identifier_lights: end.field(4) == "Y",
            papi: end.papi(),
            approach: end.approach(),
            final_nm,
            estimated_heights: false,
            estimated_width: false,
        }
    }

    /// Whether the end has a light of any kind.
    pub fn lit(&self) -> bool {
        self.edge_lights.is_some()
            || self.centerline_lights
            || self.touchdown_lights
            || self.identifier_lights
            || self.papi.is_some()
            || self.approach.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_faas_codes_give_only_what_they_list() {
        let end = Dress::new(Surface::Asphalt, "HIGH", Fixtures("PIR|P4L|2.85|MALSR|N|Y|N"), 3000.0, 3);
        assert_eq!(end.paint, Paint::Precision);
        assert_eq!(end.papi, Some(Papi { units: 4, right: false, angle: 2.85 }));
        assert_eq!(end.approach, Some(ApproachSystem::Malsr));
        assert!(end.faa && end.centerline_lights && !end.touchdown_lights && !end.identifier_lights);
        // Nothing listed is nothing, however long the runway.
        let bare = Dress::new(Surface::Asphalt, "-", Fixtures("||||||"), 3000.0, 3);
        assert_eq!(bare.paint, Paint::None);
        assert!(!bare.lit());
        // A system with no layout to draw is left out, and counted.
        let odd = Fixtures("BSC|V4L|3|ODALS|||");
        assert!(odd.undrawn() && odd.papi().is_none() && odd.approach().is_none());
        assert!(!Fixtures("BSC|P2L|3||N|N|N").undrawn());
    }

    #[test]
    fn elsewhere_a_paved_runway_is_painted_by_its_length_and_an_unpaved_one_never() {
        let paint = |surface, length| Dress::new(surface, "1", Fixtures(""), length, 3).paint;
        assert_eq!(paint(Surface::Concrete, 1_200.0), Paint::NonPrecision);
        assert_eq!(paint(Surface::Asphalt, 1_199.0), Paint::Basic);
        for surface in Surface::ALL.into_iter().filter(|s| !s.paved()) {
            assert_eq!(paint(surface, 3_000.0), Paint::None, "{surface:?}");
        }
        let lit = Dress::new(Surface::Grass, "1", Fixtures(""), 900.0, 3);
        assert_eq!(lit.edge_lights, Some(EdgeLights::Lit));
        assert!(!lit.faa && lit.papi.is_none() && lit.approach.is_none());
        assert!(!Dress::new(Surface::Grass, "0", Fixtures(""), 900.0, 3).lit());
    }

    /// The FAA's paint codes on an unpaved runway don't paint it.
    #[test]
    fn a_listed_marking_on_grass_isnt_painted() {
        assert_eq!(Dress::new(Surface::Grass, "-", Fixtures("BSC||||||"), 900.0, 3).paint, Paint::None);
    }
}
