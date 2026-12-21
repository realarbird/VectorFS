# Platform and Service Subsystems

*A record of the web build, removed from the tree in M8 part 8 (docs/design/m8-web-retire.md). The code it describes is at the `web-final` tag, and at `a30c6a97`, the removal's parent.*

Covers `src/platform/**`, `server/**`, `src-tauri/**`, `android/**`, `capacitor.config.ts`, and `tests/platform/**`.

## Build prerequisites

Use Node.js 24+ and Rust 1.99.1 (the verified toolchain) with Cargo. The npm and Cargo lockfiles pin build inputs; use `npm ci` and `cargo test --locked`.

- macOS: install Xcode Command Line Tools, including the macOS SDK and linker. Run `npm run tauri -- dev` for development or `npm run tauri -- build --bundles app` for a local release application. Distribution signing/notarization is separate.
- Windows: install Visual Studio 2022 Build Tools with Desktop development with C++, the MSVC toolchain and Windows SDK, Rust's MSVC target, and Microsoft Edge WebView2 Runtime. Run `npm run tauri -- build`; the CI matrix also checks Windows compilation.
- Android: install JDK 21, Android SDK platform 36, build-tools 36.0.0 and command-line tools. Set `JAVA_HOME` to JDK 21 and `ANDROID_HOME` to the SDK **before** entering the Android directory. `java --version` should report 21. Android Studio can provide SDK/device management. Run `npm run android:sync`, then `cd android` and `./gradlew --no-daemon assembleDebug` (or `gradlew.bat` on Windows). The debug APK is under `android/app/build/outputs/apk/debug/`.

The development Mac used workspace-local Rust and Temurin toolchains under `.cache/`; those generated downloads are intentionally excluded from source control. SDKs and toolchains must be installed on a fresh machine. No global shell profile was changed.

## Architecture overview

VectorFS runs across three tiers with a single TypeScript codebase and native platform wrappers:

```
+-----------------------------------------------------------------------------------+
|                                 VectorFS Frontend                                 |
|               (Cesium Terrarium/Esri, Three PBR Aircraft, Canvas Avionics)        |
+-----------------------------------------------------------------------------------+
       |                                      |                                |
       v                                      v                                v
 [Web Browser]                       [Tauri 2 Desktop]                [Capacitor 8 Android]
 - Node static server                - Rust crate (gilrs 120 Hz)      - Single-display touch/gyro
 - BroadcastChannel bus              - IPC events (vectorfs://)       - CapacitorHttp bypass
 - Same-origin /api/metar            - Local disk tile cache (1 GB)   - Local filesystem tile cache
 - Cache Storage API                 - Native detached windows        - LocalStorage METAR cache
```

### Runtime detection (`src/platform/runtime.ts`)

`detectRuntime()` probes environment globals without side effects, making it safe to load in the main browser thread, inside Web Workers, and under headless Node.js test environments:

- `'tauri'`: `globalThis.__TAURI_INTERNALS__ !== undefined`
- `'capacitor'`: `globalThis.Capacitor?.isNativePlatform?.() === true`
- `'web'`: Default fallback

---

## Production server and METAR proxy (`server/`)

Written using 100% native Node.js built-ins (`node:http`, `node:fs`, `node:stream`). Zero production dependencies.

### Security and static serving (`server/index.mjs`)

- **Content-Security-Policy (CSP):** Restricts script, worker, and asset execution while permitting Cesium and Three tile endpoints:
  ```http
  default-src 'self'; base-uri 'self'; object-src 'none'; frame-ancestors 'none';
  script-src 'self' 'wasm-unsafe-eval' blob:; worker-src 'self' blob:;
  style-src 'self' 'unsafe-inline';
  img-src 'self' data: blob: https://server.arcgisonline.com https://gibs.earthdata.nasa.gov https://elevation-tiles-prod.s3.amazonaws.com;
  connect-src 'self' data: blob: https://server.arcgisonline.com https://gibs.earthdata.nasa.gov https://elevation-tiles-prod.s3.amazonaws.com;
  font-src 'self' data:; media-src 'self' blob:
  ```
- **Path traversal prevention:** `resolveStaticPath` enforces that all decoded request paths are absolute POSIX paths rooted inside `dist/`. It rejects dotfile segments (`..`, `.`), NUL bytes, and backslashes. Symbolic link target escapes outside `dist/` are trapped using `realpath()` and returned as `404 Not Found`.
- **Cache validation:** File modification times and sizes generate weak ETags (`W/"<size>-<mtime>"`). Matching `If-None-Match` requests return `304 Not Modified` with no body transfer.
- **HTTP Methods:** Only `GET` and `HEAD` are permitted on static assets; other methods return `405 Method Not Allowed` with an `Allow: GET, HEAD` header.

### METAR proxy (`server/metar.mjs`)

Proxies the National Weather Service Aviation Weather Center (AWC) API (`https://aviationweather.gov/api/data/metar`) to provide live meteorological observations to same-origin clients without browser CORS violations:

- **Station validation:** Rejects anything not strictly matching `^[A-Z][A-Z0-9]{3}$`.
- **Memory safety:** Streaming body reader aborts and fails with HTTP `502` if an upstream response exceeds 64 KB (`MAX_BODY_BYTES`), preventing memory exhaustion attacks from untrusted upstream relays.
- **Two-tier caching:**
  - **Fresh cache (5 minutes):** Repeated requests within 5 minutes return the cached observation without hitting upstream.
  - **Stale fallback (6 hours):** When upstream network requests fail, times out, or upstream rate limits are exhausted, the proxy serves the last known good observation marked with `stale: true`.
- **Request deduplication:** Concurrent in-flight requests for the same station are coalesced into a single upstream fetch.
- **Failure backoff (30 seconds):** Failed station lookups record a backoff timestamp to prevent hammering upstream servers.
- **Rate limiting:**
  - Upstream budget: 60 requests/minute.
  - Client budget: 30 requests/minute per IP address (enforced with a bounded 4096-entry sliding window). Returns HTTP `429` with a `Retry-After` header when exceeded.

---

## Desktop shell (`src-tauri/`)

Tauri 2 application wrapping the compiled Vite web assets with native operating system capabilities.

### Gamepad and flight controller streaming (`src-tauri/src/controllers.rs`)

- Runs `gilrs 0.11` on a dedicated background OS thread polling at 8 ms intervals (~120 Hz).
- Translates hardware axes and buttons into the standard W3C Gamepad API format (17 standard buttons and 6 analog axes). Left and right stick vertical axes are inverted so that upward yoke/stick deflection matches browser convention.
- Emits controller state over the Tauri event channel `vectorfs://controller`.
- `InputManager` hooks into native controller events when running under Tauri, receiving low-latency axis and button streams at 120 Hz without relying on browser Gamepad API polling.

### Offline elevation tile cache (`src-tauri/src/tiles.rs`)

- Intercepts requests for Mapzen Terrarium PNG tiles (`elevation-tiles-prod.s3.amazonaws.com`).
- Stores tiles on disk under the application cache directory (`tiles/{z}/{x}/{y}.png`).
- Writes are performed atomically using PID-tagged temporary files (`.tmp`) before renaming.
- A background task monitors total cache disk usage and enforces a 1 GB cap (`MAX_CACHE_BYTES`), trimming the oldest tiles first when the quota is reached.

### Worker-safe tile bridge (`src/platform/tiles.ts`)

- In native shells (Tauri and Capacitor Android), Web Workers lack access to `window.__TAURI_INTERNALS__` or `window.Capacitor`.
- `attachTileHost(worker | port, transport)` hosts tile queries on the main thread and responds across `postMessage` transferring `ArrayBuffer` payloads with zero copy. Tracks active `AbortController` instances per request ID and cleans them up upon completion or when an explicit `vectorfs:tile_cancel` event arrives.
- `createWorkerTileTransport(target, enabled)` creates an asynchronous `TileTransport` callable inside `DedicatedWorkerGlobalScope`. Since Web Workers lack `window` and native runtime detection flags, the main thread communicates `nativeTiles` during worker initialization. Cancellation via `AbortSignal` immediately posts `vectorfs:tile_cancel` to terminate the host-side fetch without resource leaks.

### Native METAR client (`src-tauri/src/metar.rs`)

- Provides an asynchronous `fetch_metar` command backed by `reqwest 0.12` and `rustls`.
- Persists observations on disk to ensure offline flight capability after initial load.
- Automatically falls back to RFC 3339 `reportTime` timestamps if integer epoch `obsTime` is omitted.

### Detached instrument panel (`src-tauri/src/main.rs`)

- Handles the `open_instruments` command to open a separate 960x560 instrument window displaying the PFD and ND.
- Focuses the existing instrument window if already opened.

---

## Android shell (`android/`)

Capacitor 8 project targeting Android SDK 36 (Android 15) with minimum SDK 24 (Android 7.0):

- **Package ID:** `dev.vectorfs.simulator`
- **Single-display design:** Detached instrument popup requests return an informative error instructing the user that detached panels require the desktop or browser builds.
- **Offline elevation tiles:** Uses `@capacitor/filesystem` under `Directory.Cache/tiles/{z}/{x}/{y}.png` and `@capacitor/core` `CapacitorHttp` to bypass WebView CORS restrictions. Cache size is bounded on two layers:
  1. **Application-level LRU eviction:** `src/platform/tiles.ts` tracks cached tiles in an LRU queue capped at 1,024 tiles (`MAX_CAPACITOR_CACHED_TILES`, ~30–50 MB) and automatically deletes evicted files from disk.
  2. **Operating system storage quotas:** Android's `StorageManager` automatically manages and purges `Directory.Cache` (`context.cacheDir`) when device storage is constrained.
- **Sensors:** Supports touch yoke and device orientation (HTML5 Gyroscope/DeviceOrientation API) mapped to aircraft roll and pitch angles.

---

## Detached telemetry bus (`src/platform/snapshots.ts`)

Facilitates real-time transmission of primary simulation state to secondary instrument windows:

- **Transport:**
  - Browser: `BroadcastChannel('vectorfs:instruments')`
  - Tauri: IPC event `vectorfs://instruments`
- **NaN / Infinity preservation:** JSON serialization normally coerces `NaN` and `Infinity` into `null`. `encodeMessage` and `decodeMessage` use `#NaN`, `#Infinity`, and `#-Infinity` sentinels to guarantee uninitialized or out-of-bounds terrain sensors do not corrupt telemetry frames.
- **Adaptive throttling:** The publisher remains dormant until a subscriber announces itself with a `{ type: 'subscribe' }` heartbeat. Once connected, snapshots stream at ~30 Hz (33 ms). If no subscriber heartbeat is received for 5 seconds, transmission halts to conserve CPU and GPU cycles.
- **Context delivery:** Worker snapshots carry the authoritative `{ airport, runway, weather }` context so detached instrument panels display true QNH barometric pressure and runway headings without hardcoding.

---

## Verification commands

### 1. Platform unit and integration tests (Vitest)

```bash
./node_modules/.bin/vitest run tests/platform
```

Runs 16 platform tests across 3 suites:

- `tests/platform/static-server.test.ts`: Path traversal attacks, ETag matching, static serving, symlink escape defense, and CSP header verification.
- `tests/platform/metar-server.test.ts`: Upstream parsing, observation timestamps, deduplication, cache freshness, stale fallback, memory caps, and rate limits.
- `tests/platform/runtime-and-snapshots.test.ts`: Runtime detection, native controller event streams, NaN encoding across IPC, BroadcastChannel and Tauri bus handshakes, and tile transport validation.

### 2. TypeScript and Lint verification

```bash
./node_modules/.bin/tsc --noEmit
./node_modules/.bin/oxlint src/platform tests/platform
node scripts/scan-banned.mjs
```

### 3. Rust crate checks and unit tests

```bash
CARGO_HOME=.cache/cargo RUSTUP_HOME=.cache/rustup PATH=".cache/cargo/bin:$PATH" cargo check --manifest-path src-tauri/Cargo.toml
CARGO_HOME=.cache/cargo RUSTUP_HOME=.cache/rustup PATH=".cache/cargo/bin:$PATH" cargo test --manifest-path src-tauri/Cargo.toml
```

Compiles with 0 warnings/errors and runs all 7 native unit tests in `src-tauri/src/metar.rs` and `src-tauri/src/tiles.rs`.

### 4. Production server startup

```bash
npm run build
npm start
```

Starts the production server at `http://127.0.0.1:8080/` serving the optimized bundle and active `/api/metar` proxy.

### 5. Android build

```bash
npm run android:sync
cd android
./gradlew --no-daemon assembleDebug
```

---

## Limitations

1. **Android single display:** The Android shell does not support multi-window instrument detachment; mobile users fly using the integrated primary flight display and touch yoke.
2. **Upstream weather limits:** Aviation Weather Center is a public service. Rapid airport switching across more than 60 distinct stations per minute will trigger the proxy's rate-budget throttle (`503 Weather service budget exhausted`) to protect upstream availability.
3. **Terrarium tile coverage:** Mapzen Terrarium elevation tiles cover landmasses up to zoom level 15. Missing tiles and extreme polar latitudes can be unavailable. Physics waits for resident contact data rather than inventing a sea-level contact surface.
4. **Desktop gamepad hotplugging:** On macOS, disconnect events from specific Bluetooth controllers require a brief poll cycle to register in `gilrs`. Reloading the page in Tauri automatically triggers an idempotent resync of connected pads.

## Integration hardening

The initialize command explicitly passes native tile capability from the main thread to the worker. Worker tile messages use a transferable ArrayBuffer bridge with request cancellation; native globals are never inferred inside a DedicatedWorker. Browser raw tiles are bounded to 512 entries of at most 1 MiB. Android scans persisted files at startup, trims to 128 MiB/1024 tiles, and repeats trimming every 16 writes (bounded temporary overshoot of 16 MiB). A cache quota/write failure disables further writes for that session while acquired tiles remain usable. The in-memory contact caches use 128 decoded tiles on coarse-pointer devices and 512 on desktop.

Android uses sensor landscape orientation, a 30 Hz presentation target, a DPR ceiling of 1, lower terrain visual LOD and smaller shadows. Actual Pixel-7 sustained performance and hardware input latency remain unmeasured.
