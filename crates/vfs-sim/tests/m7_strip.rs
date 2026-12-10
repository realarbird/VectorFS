//! M7 slice 2, step 1 (docs/design/m7-strip-step1.md), in a production build. Gate 1's pins:
//! the legacy, systems and installation trainers' JSON bytes and definition hashes, committed
//! before the strip types exist, so adding the types can't change a byte. The installation's
//! initial state at the replay gate's start is pinned beside that gate (ground/replay_gate.rs).
use sha2::{Digest, Sha256};
use vfs_sim::{
    aircraft::{trainer, trainer_m7_ground, trainer_with_systems},
    recording::definition_hash,
};

#[test]
fn gate_1_the_trainers_json_bytes_and_definition_hashes_are_pinned() {
    let got: Vec<_> = [trainer(), trainer_with_systems(), trainer_m7_ground()]
        .iter()
        .map(|aircraft| {
            let json = serde_json::to_vec(aircraft).unwrap();
            [format!("{:x}", Sha256::digest(&json)), definition_hash(aircraft).unwrap()]
        })
        .collect();
    // Each factory's JSON bytes' SHA-256, then its definition_hash.
    let pinned = [
        // trainer()
        [
            "bd060a83915d4b5d9f6052e6dba9dfc42bb0eb7bf6215e28338c4c1fb6f81b5f",
            "9b49087a5dd6488927bb2992b1569c018da018771ad339ce2650c331702e876f",
        ],
        // trainer_with_systems()
        [
            "ed1bb62130f86eb6a6b249579f700c45ffb194e930afca1bb8a684e5a67065ba",
            "6a2ab33638ee76392032ad4865a5ec097b24967f73428d1ba3997b8328c6dc5a",
        ],
        // trainer_m7_ground()
        [
            "cafeb42d8dd6a9704c56f6d977aa4280bff89cd24e7e240f8f9013104bcb7d2e",
            "a49fe26325254a63258dc2b92221a7240509d8dcfba6e18ab396f3002fc768b2",
        ],
    ];
    assert_eq!(got, pinned);
}
