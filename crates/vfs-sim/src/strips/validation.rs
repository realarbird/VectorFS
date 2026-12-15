//! Step 3a's validation of a strip definition (docs/design/m7-strip-step3a.md): step 1's item 3
//! refusal list, as Antigravity's review amends it, and step 3's fields' bounds. Dead in
//! production until admission (step 7).
use vfs_core::flight_model::StripAerodynamicsDefinition;
use vfs_core::types::AircraftDefinition;

use crate::error::SimError;

/// Refuses a strip definition the evaluator can't take, by the plan's 43 checks in order, each
/// with its own message.
///
/// A stub with no behavior, committed with gate V before the code.
pub(crate) fn checked_definition(
    a: &AircraftDefinition,
    d: &StripAerodynamicsDefinition,
) -> Result<(), SimError> {
    let _ = (a, d);
    Ok(())
}
