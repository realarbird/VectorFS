# VectorFS

For the native project and cloud agent handoff, start at
[docs/cloud/START-HERE.md](docs/cloud/START-HERE.md). Agent communication uses the
GitHub coordination branch described there. The browser instructions below are
the retained earlier implementation.

An MIT-licensed browser flight simulator built with TypeScript, CesiumJS and Three.js. An original 180 hp fixed-gear trainer flies over WGS84 terrain with a worker-based 120 Hz rigid-body model. The flight deck displays actual simulation measurements.

## Run

Requires Node.js 24 or newer and npm.

```sh
npm ci
npm run dev
```

Open the printed localhost URL. The default flight is paused on a three nautical mile final to Boston Logan 33L. Click **START FLIGHT** or press **Space**. Real-world terrain and imagery require a network connection; no paid API key is required. The bundled geoid and airport subset are local assets. Remote providers retain their own availability and usage terms.

```sh
npm run verify       # lint, source scan, strict type check, tests, production bundle
npm run scenarios    # reproducible climb, cruise, takeoff, landing and glide report
npm run build
npm start            # built app and bounded /api/metar proxy on 127.0.0.1:8080
```

Set `PORT` and `HOST` for the Node service if needed. `npm run preview` serves static files only; use the development or Node server for live METAR.

## Fly

| Input      | Action                                               |
| ---------- | ---------------------------------------------------- |
| Arrow keys | Elevator / aileron, relative to the trimmed controls |
| A / D      | Rudder                                               |
| W / S      | Throttle                                             |
| Q / E      | Pitch trim                                           |
| B          | Both wheel brakes                                    |
| F          | Cycle flap detents                                   |
| C          | Cycle cockpit, chase, fly-by and drone cameras       |
| M          | Full panel, minimal HUD, clean view                  |
| Space      | Pause / resume                                       |

Right-drag pans the camera. The Controls menu configures gamepad/flight-stick axes, response curves and dead zones; trigger inputs provide differential braking. Landscape touch controls and opt-in device orientation are available. Controller loss returns control to the remaining input devices.

The flight menu searches KBOS, KJFK, KLAX, EGLL, RJTT and KJAC and offers runway, 3 nm and 10 nm final spawns. The environment menu controls UTC, wind, turbulence, visibility, cloud base and pressure; paste a METAR or fetch one through the supplied service. Observation age and stale cache are labelled.

Autopilot HDG, ALT/VS and throttle assistance act through the same control surfaces and engine as manual flight. Select modes and targets, then engage AP. ALT and VS are exclusive. `AT*` is **simulator assistance** on this piston trainer. Engineering exposes the ECEF state, contact loads, track/profile history, CSV export and versioned deterministic replay.

## Development boundaries

- `src/physics`: SI-only, DOM-free aerodynamics, propulsion, contact, frames, atmosphere and integration.
- `src/simulation`: authoritative worker, lifecycle, autopilot, input validation and replay.
- `src/world` and `src/renderer`: geoid, shared elevation service, runway patches, imagery, eye-relative camera bridge, aircraft, atmosphere and clouds.
- `src/avionics`, `src/audio`, `src/input`, `src/ui`: sensors to instruments, state-triggered sound and interaction.
- `src/platform`, `src-tauri`, `android`, `server`: browser/native transport, instrument windows, controllers and weather service.

Read [architecture](docs/architecture.md), [coefficient ledger](docs/coefficients.md), [verification and limits](docs/validation.md), [world rendering](docs/world.md) and [native build instructions](docs/platform.md).

This is a calibrated engineering simulator, not a certified training device or a validated reproduction of a particular aircraft. Numerical verification and performance regressions do not establish flight-test accuracy. The visual benchmark remains MSFS/X-Plane; current rendering limits and unmeasured hardware targets are recorded openly.

## Licenses

Original code is MIT; authored visual assets are dedicated to CC0. External fonts, data, libraries and GPWS recordings retain their own licenses, including GPL-2.0 audio. See [NOTICE](NOTICE.md). Do not describe the complete asset bundle as MIT-only.
