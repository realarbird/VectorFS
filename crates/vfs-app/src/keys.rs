//! Walkable keyboard-to-flight-input binding table.
//!
//! Kept in `vfs-app` (rather than `vfs-input`) because `vfs-input` does not depend on `winit`
//! and [`KeyCode`] is `winit`'s. Both [`flight_key`] and Gate 8.3's key-ownership invariant walk
//! [`FLIGHT_KEYS`], so any key added later is covered automatically without editing a copied list.

use vfs_input::Key;
use winit::keyboard::KeyCode;

/// Every keyboard binding that feeds flight controls or legacy flight actions.
pub(crate) const FLIGHT_KEYS: [(KeyCode, Key); 15] = [
    (KeyCode::ArrowUp, Key::Up),
    (KeyCode::ArrowDown, Key::Down),
    (KeyCode::ArrowLeft, Key::Left),
    (KeyCode::ArrowRight, Key::Right),
    (KeyCode::KeyA, Key::RudderLeft),
    (KeyCode::KeyD, Key::RudderRight),
    (KeyCode::KeyW, Key::ThrottleUp),
    (KeyCode::KeyS, Key::ThrottleDown),
    (KeyCode::KeyQ, Key::TrimDown),
    (KeyCode::KeyE, Key::TrimUp),
    (KeyCode::KeyB, Key::Brakes),
    (KeyCode::Space, Key::Pause),
    (KeyCode::KeyC, Key::Camera),
    (KeyCode::KeyM, Key::Panel),
    (KeyCode::KeyF, Key::Flaps),
];

/// Maps a physical key code to its [`vfs_input::Key`] by walking [`FLIGHT_KEYS`].
pub(crate) fn flight_key(code: KeyCode) -> Option<Key> {
    FLIGHT_KEYS.iter().find_map(|&(k, key)| (k == code).then_some(key))
}
