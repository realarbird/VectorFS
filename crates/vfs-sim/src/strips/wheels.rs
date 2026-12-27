//! Version 2 of the airplane, the strips' own: version 1 on wheels that meet the handbooks' wheelbase,
//! propeller clearance and 5° nose-up at once (docs/design/m7-stance-plan.md). Every airplane without
//! the strips keeps version 1's.
use vfs_core::math::Vec3;
use vfs_core::types::{AircraftDefinition, Provenance, ProvenanceStatus};

pub(crate) const VERSION: u32 = 2;

/// The wheels' centers with the struts out, m from the datum: the nose's, and the right main's.
const NOSE: Vec3 = [1.324, 0.0, 0.976];
const MAIN: Vec3 = [-0.327, 1.275, 0.788];

/// `a` on version 2's wheels. Nothing else about it changes but its number and its sources.
pub(crate) fn version_2(mut a: AircraftDefinition) -> AircraftDefinition {
    a.version = VERSION;
    a.gear[0].position = NOSE;
    a.gear[1].position = [MAIN[0], -MAIN[1], MAIN[2]];
    a.gear[2].position = MAIN;
    let source = "Cessna 172S Nav III handbook, pages 1-4, 1-5 and 6-5 and Section 6's equipment list; \
                  Reims/Cessna F 172N handbook, pages 1.2 and 1.4";
    let method = "The wheels' stations and track as printed. Their heights are solved for, so that at full \
                  fuel on version 1's own struts the airplane stands 5 degrees nose-up with the propeller \
                  11 1/4 in clear.";
    let from = Provenance {
        source: source.to_owned(),
        method: method.to_owned(),
        status: ProvenanceStatus::Published,
    };
    a.provenance.insert("wheel-positions".to_owned(), from);
    a
}
