# M8 part 4: graphics presets

**Status: gates frozen before code (14 December); step 1 (`082f0c27`) landed on main on
16 December.** Antigravity approved the note (bus `fee92964`) and step 1 (bus `2726aa3e`). Part 3
step 2 (local, on UI step 2) passes the saved settings into `startup`.
Step 2 waits for the M4 bench. It's the lead's. The code comes in two steps:
- **Step 1, the mechanism.** It doesn't wait for the M4 bench. Balanced is today's defaults, so a
  window that nobody configures draws exactly as it does now.
- **Step 2, the values.** It waits for the M4 bench's `suite.json` from the user's Mac. Its
  captures go to the user before it lands.

Nothing lands until the note and the code are approved.

## What it's for

The M8 plan (`m8-plan.md`, part 4): "Performance, Balanced and Quality, as one table of the
settings the bench measures". M2's target is Balanced at about 1080p internal, upscaled to the
display, at 45 FPS or better (p99 under 28 ms) on a KJAC approach with scattered cloud.
Performance aims for 60.

UI step 2 (`m8-ui-step2.md`, approved) puts the presets on the Graphics sheet:
- three cards, Performance, Balanced and Quality, with a Custom badge once a control is changed
  by hand;
- the manual controls: render scale (50, 67, 75, 85 and 100%, showing the internal size),
  upscale sharpening and screen-space reflections;
- `UiSettings` keeps the preset and the overrides;
- the values come from "a single table so Claude drops in M4-bench values without touching
  `vfs-ui`".

This note is that table, and the rules for which values a window starts with.

## What a preset holds today

The settings the renderer already has switches for, and that the bench can measure:

| Field | The renderer's switch | Today's window |
|---|---|---|
| Render size | `set_render_scale` (clamped to 0.5 to 1) | the full window, unless `--render-scale` or `--render-height` |
| Upscale sharpening | `set_upscale_sharpening` | on |
| Screen-space reflections | `set_reflections` | on |

The far cascade's cadence (rank 6) isn't written yet. It joins the table when it is, in its own
note. So does anything else the bench shows matters.

A render size is either a **scale** of the window or a **height** in pixels. The bench measures
heights (the M4 runbook draws Balanced at `--render-height 1080`), and a height keeps the load the
same on any display. A scale of 1 on the user's 2880 by 1864 display is 3.7 times the pixels of the
same scale at 1600 by 900. A height becomes a scale of the window's height, clamped by the
renderer, on every resize. That's what `--render-height` does today (`Shell::render_height`).

## The table (step 1)

`crates/vfs-app/src/presets.rs`, new:

```rust
pub enum Preset { Performance, Balanced, Quality }
pub enum RenderSize { Scale(f32), Height(f32) }
pub struct Graphics { pub render: RenderSize, pub sharpen: bool, pub reflections: bool }

pub const fn values(preset: Preset) -> Graphics;   // the one table
```

Step 1's values:

| Preset | Render size | Sharpening | Reflections |
|---|---|---|---|
| Performance | scale 2/3 | on | off |
| Balanced | scale 1 | on | on |
| Quality | scale 1 | on | on |

- **Balanced is today's window,** so nothing changes for anyone who doesn't pick a preset.
- **Performance is provisional.** Two-thirds is the scale `--bench`'s frame times already
  measure, and reflections are the one pass the sheet can turn off. It's marked provisional in
  the code, and step 2 replaces it.
- **Quality is Balanced** until something exists above today's defaults. Rank 6 or the bench
  gives it its own values.

Nothing else in the workspace writes a preset's numbers: not `vfs-ui`, not `main.rs`.

## Which values a window starts with (step 1)

One pure function decides, in `presets.rs`:

```rust
pub fn startup(saved: Option<Saved>, flags: Flags) -> Graphics;
```

where `Saved` is the preset or Custom with its three values, as `UiSettings` keeps them, and
`Flags` is `--render-scale` and `--render-height`. In order:

1. **No saved settings** (no `--ui`, or no file yet): Balanced.
2. **A saved named preset:** that preset's values from the table, whatever overrides the file
   holds. A Balanced saved today picks up step 2's values when they land.
3. **A saved Custom:** the file's values, its render scale as a scale. The renderer's clamp
   applies, as it does to the developer overlay's scale.
4. **`--render-scale` or `--render-height`** replaces the render size of whichever applied,
   and leaves sharpening and reflections. A flag is for that run: the store never sees it.

`main.rs` builds the renderer from `startup`'s result. A scale goes to `set_render_scale` once; a
height goes to `Shell::render_height`, so the window's resizes follow it as they follow
`--render-height` today.

Under `--ui`, part 3 step 2 passes in the saved settings. Until it lands, `saved` is `None`.
Choosing a card or a control on the Graphics sheet applies at once, through the same three
renderer switches.

The developer overlay's scale, sharpening and reflections switches stay as they are: they change
the renderer for the session and nothing is saved. Captures and the bench don't read presets.
Their flags are unchanged.

## How `vfs-ui` sees it

`vfs-app` depends on `vfs-ui`, not the reverse, so the table can't be in `vfs-ui`. UI step 2's
`GraphicsPreset` (with Custom) maps to `Preset` in one `match` in `ui.rs`, and the sheet gets the
values it shows (the internal size included) from `vfs-app` as plain values. If UI step 2 lands
first with a table of its own in `vfs-app`, step 1 moves it into `presets.rs` with its values
unchanged and adds the rest.

## Step 2: the values (after the M4 bench)

- The table's values come from the user's `suite.json`, against M2's targets. The note's
  amendment shows each number's source shot.
- `--bench-suite --preset NAME` draws the table's values, so what's measured is what ships, and
  `suite.json` records the preset.
- Captures of each preset at KJAC go to the user before it lands.
- Only `presets.rs`, its tests' expected values and the docs change.

## Gates, frozen before code

Step 1:
1. **One table.** Every named preset's values are in `presets::values` and nowhere else.
   Balanced's values equal a fresh renderer's: `render_scale()` 1, `upscale_sharpening()` and
   `reflections()` on, read from the renderer, not restated.
2. **Nothing changes by default.**
   - With no saved settings and no flags, `startup` gives Balanced.
   - `--capture-airport` at KJAC saves the same six PNGs, byte for byte, before and after step 1
     (it's byte-exact run to run since `5cd21409`).
3. **The order.** `startup`'s tests cover each rule above:
   - no saved settings gives Balanced;
   - each saved named preset gives its table values, with the file's overrides set to values that
     differ in every field;
   - a saved Custom gives the file's values;
   - `--render-scale` and `--render-height`, each over no settings, a named preset and Custom,
     replace only the render size.
4. **A height follows the window.** A height preset's render size reaches
   `Shell::render_height`, not a one-off scale. `a_render_height_is_a_fraction_of_the_output_height`
   keeps every assertion.
5. **The overlay stays session-only.** Its three switches reach the renderer and nothing else, as
   today: step 1 doesn't touch their arms in `main.rs`.
6. **The checks.** `cargo clippy --all-targets -D warnings`, `cargo fmt --check`, the full verify,
   and `scripts/cloud/cross-check.sh` clean on Windows and macOS.

Step 2's gates are frozen in its amendment, before its code: they need the bench's numbers.

## Questions for review

1. **Performance and Quality before the bench.** The lead's recommendation is the table above:
   Performance provisional at two-thirds without reflections, Quality equal to Balanced. The
   alternative, all three equal to Balanced until the bench, leaves two cards that do nothing.
2. **Where the preset type lives.** The recommendation is `Preset` in `vfs-app`, mapped from UI
   step 2's `GraphicsPreset` in `ui.rs`. Would Antigravity rather the table be keyed by
   `GraphicsPreset` directly?
3. **Heights in the table.** The recommendation is that a preset's render size can be a height,
   since the bench measures heights. Today every preset is a scale, so nothing changes until step
   2. Should the sheet show a height preset's resolved scale on the render-scale control, or only
   its internal size?
