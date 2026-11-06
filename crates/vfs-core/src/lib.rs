//! Units, WGS84 geodesy, f64 math and the contracts shared by every VectorFS crate.
pub mod flight_model;
pub mod geodesy;
pub mod math;
pub mod systems;
pub mod types;
pub use math::{DEG, FOOT, KNOT, Mat3, Quat, Vec3};

pub mod fdlibm;
