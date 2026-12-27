//! The last prepared strip definition, one on each thread (docs/design/m7-strip-step6.md, item 3).
//! A tick checks and prepares its definition a dozen times, and it hasn't changed since the last.
//!
//! The key is all that the checks and `prepare` read: the definition, the wing's area and the
//! propeller's diameter, compared bit by bit, so an answer depends on the arguments alone. Only a
//! definition that passed every check is kept. This admits nothing: `live` asks its guard first.
use std::cell::RefCell;
use std::rc::Rc;

use vfs_core::flight_model::{
    BodyElementDefinition, ControlSpanDefinition, LagDefinition, LiftingSurfaceDefinition, PanelDefinition,
    PropellerFactorsDefinition, PropwashDefinition, SectionPolarDefinition, StallWarningDefinition,
    StripAerodynamicsDefinition, WingBodyInterferenceDefinition,
};
use vfs_core::types::AircraftDefinition;

use super::geometry::Prepared;
use super::validation::checked_prepared;
use crate::error::SimError;

struct Kept {
    definition: StripAerodynamicsDefinition,
    wing_area: f64,
    prop_diameter: f64,
    prepared: Rc<Prepared>,
}

thread_local! {
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// How many definitions this thread has checked and prepared here.
    pub(super) static PREPARED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Test-only: forgets this thread's entry.
#[cfg(test)]
pub(super) fn clear() {
    KEPT.with(|k| *k.borrow_mut() = None);
}

/// `d` checked and prepared for `a`, or why it's refused.
pub(super) fn prepared(
    a: &AircraftDefinition,
    d: &StripAerodynamicsDefinition,
) -> Result<Rc<Prepared>, SimError> {
    KEPT.with(|kept| {
        if let Some(k) = &*kept.borrow()
            && same(k.wing_area, a.wing_area)
            && same(k.prop_diameter, a.prop_diameter)
            && same_definition(&k.definition, d)
        {
            return Ok(k.prepared.clone());
        }
        #[cfg(test)]
        PREPARED.with(|c| c.set(c.get() + 1));
        let prepared = Rc::new(checked_prepared(a, d)?);
        *kept.borrow_mut() = Some(Kept {
            definition: d.clone(),
            wing_area: a.wing_area,
            prop_diameter: a.prop_diameter,
            prepared: prepared.clone(),
        });
        Ok(prepared)
    })
}

// Bit for bit, where `==` would take 0 for -0. Each function names every field of its type, so a
// field added later doesn't compile until it's compared.

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

fn same_all<'a>(a: impl IntoIterator<Item = &'a f64>, b: impl IntoIterator<Item = &'a f64>) -> bool {
    a.into_iter().map(|x| x.to_bits()).eq(b.into_iter().map(|x| x.to_bits()))
}

fn same_each<T>(a: &[T], b: &[T], same: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

fn same_definition(a: &StripAerodynamicsDefinition, b: &StripAerodynamicsDefinition) -> bool {
    let StripAerodynamicsDefinition {
        surfaces,
        polars,
        body,
        interference,
        stall_warning,
        propwash,
        lag,
        propeller,
    } = a;
    let BodyElementDefinition {
        drag_area_m2,
        drag_point_m,
        wing_height_roll_per_rad,
        side_force_per_rad,
        side_force_point_m,
        yaw_per_rad,
    } = body;
    let WingBodyInterferenceDefinition { fuselage_half_width_m, fin_sideslip_factor, fin_sideslip_fade } =
        interference;
    let StallWarningDefinition { surface, span_station_m, margin_rad } = stall_warning;
    let PropwashDefinition { hub_m, edge_band_m } = propwash;
    let LagDefinition { minimum_airspeed_mps } = lag;
    let PropellerFactorsDefinition { thrust_factor, power_factor, standing_thrust_factor } = propeller;
    same_each(surfaces, &b.surfaces, same_surface)
        && same_each(polars, &b.polars, same_polar)
        && same(*drag_area_m2, b.body.drag_area_m2)
        && same_all(drag_point_m, &b.body.drag_point_m)
        && same(*wing_height_roll_per_rad, b.body.wing_height_roll_per_rad)
        && same_all(side_force_per_rad.as_flattened(), b.body.side_force_per_rad.as_flattened())
        && same_all(
            side_force_point_m.as_slice().as_flattened(),
            b.body.side_force_point_m.as_slice().as_flattened(),
        )
        && same_all(yaw_per_rad.as_flattened(), b.body.yaw_per_rad.as_flattened())
        && same(*fuselage_half_width_m, b.interference.fuselage_half_width_m)
        && same(*fin_sideslip_factor, b.interference.fin_sideslip_factor)
        && same_all(fin_sideslip_fade.as_flattened(), b.interference.fin_sideslip_fade.as_flattened())
        && *surface == b.stall_warning.surface
        && same(*span_station_m, b.stall_warning.span_station_m)
        && same(*margin_rad, b.stall_warning.margin_rad)
        && same_all(hub_m, &b.propwash.hub_m)
        && same(*edge_band_m, b.propwash.edge_band_m)
        && same(*minimum_airspeed_mps, b.lag.minimum_airspeed_mps)
        && same(*thrust_factor, b.propeller.thrust_factor)
        && same(*power_factor, b.propeller.power_factor)
        && same(*standing_thrust_factor, b.propeller.standing_thrust_factor)
}

fn same_surface(a: &LiftingSurfaceDefinition, b: &LiftingSurfaceDefinition) -> bool {
    let LiftingSurfaceDefinition { id, kind, mirror_of, panels, strips, controls, reflected_at_root } = a;
    *id == b.id
        && *kind == b.kind
        && *mirror_of == b.mirror_of
        && same_each(panels, &b.panels, same_panel)
        && *strips == b.strips
        && same_each(controls, &b.controls, same_control)
        && *reflected_at_root == b.reflected_at_root
}

fn same_panel(a: &PanelDefinition, b: &PanelDefinition) -> bool {
    let PanelDefinition {
        root_leading_edge_m,
        tip_leading_edge_m,
        root_chord_m,
        tip_chord_m,
        root_incidence_rad,
        tip_incidence_rad,
        polar,
    } = a;
    same_all(root_leading_edge_m, &b.root_leading_edge_m)
        && same_all(tip_leading_edge_m, &b.tip_leading_edge_m)
        && same(*root_chord_m, b.root_chord_m)
        && same(*tip_chord_m, b.tip_chord_m)
        && same(*root_incidence_rad, b.root_incidence_rad)
        && same(*tip_incidence_rad, b.tip_incidence_rad)
        && *polar == b.polar
}

fn same_control(a: &ControlSpanDefinition, b: &ControlSpanDefinition) -> bool {
    let ControlSpanDefinition {
        control,
        span_start_m,
        span_end_m,
        chord_fraction,
        deflection_per_command_rad,
        angle_per_command_rad,
        large_deflection,
        cl_max_increment,
        lift_limit_change,
    } = a;
    *control == b.control
        && same(*span_start_m, b.span_start_m)
        && same(*span_end_m, b.span_end_m)
        && same(*chord_fraction, b.chord_fraction)
        && same(*deflection_per_command_rad, b.deflection_per_command_rad)
        && same(*angle_per_command_rad, b.angle_per_command_rad)
        && same_all(large_deflection.as_flattened(), b.large_deflection.as_flattened())
        && same_all(cl_max_increment.as_flattened(), b.cl_max_increment.as_flattened())
        && same_all(lift_limit_change.as_flattened(), b.lift_limit_change.as_flattened())
}

fn same_polar(a: &SectionPolarDefinition, b: &SectionPolarDefinition) -> bool {
    let SectionPolarDefinition { id, reynolds_number, alpha_rad, cl, cd, cm_quarter_chord } = a;
    *id == b.id
        && same(*reynolds_number, b.reynolds_number)
        && same_all(alpha_rad, &b.alpha_rad)
        && same_all(cl, &b.cl)
        && same_all(cd, &b.cd)
        && same_all(cm_quarter_chord, &b.cm_quarter_chord)
}
