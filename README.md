# VectorFS

A native flight simulator in Rust. An original 180 hp fixed-gear trainer flies over streamed
real-world terrain, rendered with wgpu, and a flight starts at Jackson Hole (KJAC). The target is
macOS, through Metal. It also builds and runs on Windows and Linux.

For the project's state, its plan and the agents' handoff, start at
[docs/cloud/START-HERE.md](docs/cloud/START-HERE.md).

## Build and run

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.99.1).

```sh
cargo run --release -p vfs-app            # the developer window
cargo run --release -p vfs-app -- --ui    # the product UI: first run, hangar, world map, settings
```

Elevation, land cover and buildings are streamed and kept in a cache. Imagery is streamed and not
kept. So the first flight at a place needs the network, except at KJAC in a packaged app, which
carries a seed of the ground there ([docs/design/m8-offline-seed.md](docs/design/m8-offline-seed.md)).
The geoid, the airport list and the callout audio are bundled, in `public/assets`.

To build the app a user installs, see [docs/install.md](docs/install.md): `cargo xtask package`
writes `target/package/VectorFS.app` on a Mac.

## Check

```sh
cargo xtask verify    # formatting, the source scan, clippy with warnings denied, every test
```

What else is checked, and what has been measured, is in [docs/validation.md](docs/validation.md).

## Where things are

- `crates/vfs-core`: units, WGS84 geodesy and the f64 math every crate shares.
- `crates/vfs-sim`: the flight dynamics, systems, autopilot and replay, with the acceptance and
  golden-trace tests.
- `crates/vfs-world`, `vfs-terrain`, `vfs-scenery`, `vfs-airport`: tile fetching and the cache,
  the streamed terrain, the buildings, water and trees, and the airport.
- `crates/vfs-render`, `vfs-model`: the wgpu renderer, and the aircraft and scenery models.
- `crates/vfs-avionics`, `vfs-audio`, `vfs-input`, `vfs-ui`: the gauges and displays, sound,
  controls, and the menus and HUD.
- `crates/vfs-app`: the `vectorfs` binary.
- `assets-src`: the authored aircraft and airport assets. `xtask`: verify, package and the seed.
- `docs/design`: a note for each change, with its gates, written before its code.

The coefficient ledger is [docs/coefficients.md](docs/coefficients.md), and the renderer is
described in [docs/rendering.md](docs/rendering.md).

This is a calibrated engineering simulator, not a certified training device or a validated
reproduction of a particular aircraft. Numerical verification and performance regressions do not
establish flight-test accuracy.

## The web build

VectorFS began as a browser simulator in TypeScript, with CesiumJS and Three.js, and desktop and
Android shells. It was removed from the tree in M8 part 8
([docs/design/m8-web-retire.md](docs/design/m8-web-retire.md)). Its code is at the `web-final`
tag, and its docs and screenshots are in [docs/baseline/web-final](docs/baseline/web-final).

## Licenses

Original code is MIT; authored visual assets are dedicated to CC0. External fonts, data, libraries
and GPWS recordings retain their own licenses, including GPL-2.0 audio. See
[NOTICE](NOTICE.md). Do not describe the complete asset bundle as MIT-only.
