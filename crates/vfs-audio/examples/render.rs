//! Renders a scripted flight to a WAV file: cold and dark, master on, start, run-up, take-off,
//! a look from outside, cruise, flaps, a stall warning, landing and shutdown.
//!
//! `cargo run -p vfs-audio --example render -- out.wav`

use std::fs::File;
use std::io::BufWriter;

use vfs_audio::cue::toggle;
use vfs_audio::{Cue, Listener, Synth, wav};

const RATE: u32 = 48_000;
/// Cues arrive at this frame rate, as they do from the app.
const FRAME: f64 = 1.0 / 60.0;
pub const LENGTH: f64 = 84.0;

fn ramp(t: f64, start: f64, end: f64, from: f32, to: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0.0, 1.0) as f32;
    from + (to - from) * x
}

/// The scripted cue at time `t`.
pub fn script(t: f64) -> Cue {
    let mut c = Cue::silent();
    c.time = t;
    c.active = true;
    let master = (3.0..80.0).contains(&t);
    if master {
        c.toggles |= toggle::MASTER_BATTERY | toggle::MASTER_ALTERNATOR;
        c.gyro_powered = true;
    }
    if (6.0..78.0).contains(&t) {
        c.toggles |= toggle::AVIONICS_MASTER;
        c.avionics_powered = true;
    }
    if (8.0..10.5).contains(&t) {
        c.toggles |= toggle::AUX_PUMP;
        c.fuel_pump_running = true;
    }
    c.key = match t {
        t if t < 11.0 => 0,
        t if t < 11.2 => 1,
        t if t < 11.4 => 2,
        t if t < 11.6 => 3,
        t if t < 14.0 => 4,
        t if t < 76.0 => 3,
        _ => 0,
    };
    let cranking = (11.6..14.0).contains(&t);
    let running = (13.6..76.0).contains(&t);
    c.starter = if cranking { 0.8 } else { 0.0 };
    c.combusting = running;
    c.rpm = match t {
        t if t < 11.6 => 0.0,
        t if t < 13.6 => ramp(t, 11.6, 12.0, 0.0, 160.0),
        t if t < 16.0 => ramp(t, 13.6, 14.4, 160.0, 1_150.0).min(ramp(t, 14.4, 16.0, 1_150.0, 800.0)),
        t if t < 18.0 => ramp(t, 16.0, 18.0, 800.0, 1_800.0),
        t if t < 22.0 => 1_800.0 - if (19.0..20.5).contains(&t) { 90.0 } else { 0.0 },
        t if t < 24.0 => ramp(t, 22.0, 23.0, 1_800.0, 900.0),
        t if t < 48.0 => ramp(t, 24.0, 26.0, 900.0, 2_450.0),
        t if t < 62.0 => 2_350.0,
        t if t < 76.0 => ramp(t, 62.0, 64.0, 2_350.0, 850.0),
        t => ramp(t, 76.0, 79.0, 850.0, 0.0),
    };
    if (19.0..20.5).contains(&t) {
        c.roughness = 0.25;
    }
    c.load = match t {
        t if t < 16.0 => 0.05,
        t if t < 22.0 => 0.55,
        t if t < 24.0 => 0.1,
        t if t < 48.0 => ramp(t, 24.0, 26.0, 0.1, 1.0),
        t if t < 62.0 => 0.72,
        _ => 0.05,
    };
    c.airspeed = match t {
        t if t < 24.0 => 0.0,
        t if t < 36.0 => ramp(t, 24.0, 36.0, 0.0, 30.0),
        t if t < 48.0 => ramp(t, 36.0, 40.0, 30.0, 38.0),
        t if t < 54.0 => ramp(t, 48.0, 52.0, 38.0, 52.0),
        t if t < 61.0 => ramp(t, 54.0, 60.0, 52.0, 24.0),
        t if t < 64.0 => ramp(t, 61.0, 64.0, 26.0, 28.0),
        t => ramp(t, 64.0, 74.0, 28.0, 3.0),
    };
    c.ground_speed = c.airspeed;
    let tip = std::f32::consts::PI * 1.93 * c.rpm / 60.0;
    c.tip_mach = tip.hypot(c.airspeed) / 340.0;
    c.flaps = ramp(t, 54.0, 58.0, 0.0, 0.66);
    c.flap_motor_powered = master;
    c.stall = ramp(t, 57.5, 60.0, 0.0, 0.35).min(ramp(t, 60.0, 61.0, 0.35, 0.0));
    let on_ground = t < 36.0 || t >= 64.0;
    c.gear_loads = if on_ground { [2_500.0, 4_000.0, 4_000.0] } else { [0.0; 3] };
    c.sink = if (62.0..64.1).contains(&t) { 1.4 } else { 0.0 };
    c.listener = if (40.0..46.0).contains(&t) { Listener::Exterior } else { Listener::Cabin };
    c
}

fn main() -> std::io::Result<()> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "vfs-audio-render.wav".to_owned());
    let mut synth = Synth::new(RATE as f32);
    let frames = (LENGTH * f64::from(RATE)) as usize;
    let per_cue = (FRAME * f64::from(RATE)) as usize;
    let mut samples = vec![0.0; frames * 2];
    for (i, frame) in samples.chunks_mut(2).enumerate() {
        if i % per_cue == 0 {
            synth.set_cue(script(i as f64 / f64::from(RATE)));
        }
        let (l, r) = synth.frame();
        frame[0] = l;
        frame[1] = r;
    }
    // Loudness per second, so the script can be checked without listening.
    for (second, chunk) in samples.chunks(2 * RATE as usize).enumerate() {
        let rms = (chunk.iter().map(|x| x * x).sum::<f32>() / chunk.len() as f32).sqrt();
        let peak = chunk.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        println!("{second:3} s  rms {rms:.4}  peak {peak:.3}");
    }
    wav::write(BufWriter::new(File::create(&path)?), &samples, 2, RATE)?;
    println!("wrote {path}");
    Ok(())
}
