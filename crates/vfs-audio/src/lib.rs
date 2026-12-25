//! Engine, propeller, wind, tyre, warning, cockpit and radio sound, synthesized from the simulation.
//!
//! The app builds a [`Cue`] from each snapshot and hands it to a [`Speaker`]. The [`Synth`]
//! behind it is plain code with no device, so tests and the `render` example drive it offline.

pub mod cue;
pub mod dsp;
pub mod radio;
pub mod speaker;
pub mod synth;
pub mod wav;

pub use cue::{Cue, Listener};
pub use radio::{Beacon, Radio};
pub use speaker::{AudioError, Speaker};
pub use synth::Synth;
