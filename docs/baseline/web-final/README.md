# Web build baseline

Screenshots of the Cesium and Three.js build at tag `web-final`, taken on 2026-11-03 before the native rewrite. Gate reviews compare native renders against these.

## How they were taken

- `npm run dev`, in the Claude desktop app's browser pane on the Apple M4 MacBook Pro.
- The viewport was 1440x900, captured at the pane's 800x458 scale, in clean view with the flight paused. Each shot waited at least 10 s after the flight loaded, so some far tiles were still loading.
- Esri World Imagery, Terrarium DEM, date 2026-11-02. Weather is the default (wind calm, 18% cloud at 6000 ft, 50 km visibility) unless the table says otherwise.

| # | File | Airport, position | Camera | UTC | Weather |
| --- | --- | --- | --- | --- | --- |
| 1 | `01-kjac-19-3nm-chase-midday.png` | KJAC 19, 3 nm final | Chase | 19:00 | Default |
| 2 | `02-kjac-19-3nm-cockpit-midday.png` | KJAC 19, 3 nm final | Cockpit | 19:00 | Default |
| 3 | `03-kjac-19-threshold-chase-midday.png` | KJAC 19, threshold | Chase | 19:00 | Default |
| 4 | `04-kjac-19-10nm-drone-morning.png` | KJAC 19, 10 nm final | Drone | 16:00 | Default |
| 5 | `05-kjac-19-3nm-chase-sunrise.png` | KJAC 19, 3 nm final | Chase | 14:10 | Default |
| 6 | `06-kbos-33l-3nm-chase-sunset.png` | KBOS 33L, 3 nm final | Chase | 21:25 | Default |
| 7 | `07-kbos-33l-threshold-chase-night.png` | KBOS 33L, threshold | Chase | 01:00 | Default |
| 8 | `08-kbos-33l-10nm-chase-above-overcast.png` | KBOS 33L, 10 nm final | Chase | 17:00 | 95% at 1500 ft |
| 9 | `09-kjfk-10nm-chase-midday.png` | KJFK default runway, 10 nm final | Chase | 17:00 | Default |
| 10 | `10-klax-3nm-chase-haze.png` | KLAX default runway, 3 nm final | Chase | 20:00 | 15 km visibility |
| 11 | `11-egll-3nm-chase-overcast.png` | EGLL default runway, 3 nm final | Chase | 12:00 | 80% at 2000 ft, 10 km |
| 12 | `12-rjtt-10nm-chase-after-sunset.png` | RJTT default runway, 10 nm final | Chase | 07:30 | Default |
| 13 | `13-ui-full-panel-kjac.jpg` | KJAC 19, 3 nm final, full panel UI | Chase | 19:00 | Default |

## What they show

- **Low-level ground** is blurred imagery with no detail texture, no trees and no buildings (1, 3, 11).
- **Light:** at sunrise, sunset and night the ground goes black while the aircraft stays lit as if by day (5, 6, 7, 12). There's no aerial perspective on the aircraft.
- **Night airport:** no runway or approach lights are visible at KBOS (7).
- **Water** is flat imagery colour (9, 10).
- **Cockpit** is a dark slab with a cowling and no panel or controls (2).
- **Overcast** reads as uniform fog rather than a cloud deck (8).
- **UI** is a dashboard around a small flight view (13).

The web weather form also rejects its own default QNH (1013.25 against a 0.1 step), so the capture script set 1013.2.

## The web build's docs

When the web build was removed (M8 part 8, docs/design/m8-web-retire.md), the docs that described
only it moved here, as records:
- `platform.md`: the browser, Tauri and Android shells, the Node server and their tests;
- `architecture.md`: the TypeScript physics worker;
- `world.md`: the TypeScript world and renderer;
- `verification-2026-11-01.md`: the first part of `docs/validation.md`, the web build's record;
- `verification.json`: the same record's figures.

The code they describe is at the `web-final` tag. The removal's parent, `a30c6a97`, holds the same
TypeScript byte for byte, and the generators written after the tag (see their outputs' READMEs).
