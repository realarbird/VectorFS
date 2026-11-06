//! Offline checks of the synthesizer: what it makes, from which inputs, and that it stays sane.

use vfs_audio::cue::toggle;
use vfs_audio::dsp::{Biquad, Shape};
use vfs_audio::{Cue, Listener, Synth};

const RATE: f32 = 48_000.0;

/// Renders `seconds` of the cue to mono, re-sending it at 60 Hz as the app does.
fn render(synth: &mut Synth, cue: Cue, seconds: f32) -> Vec<f32> {
    let frames = (seconds * RATE) as usize;
    (0..frames)
        .map(|i| {
            if i % 800 == 0 {
                synth.set_cue(cue);
            }
            let (l, r) = synth.frame();
            0.5 * (l + r)
        })
        .collect()
}

fn settled(cue: Cue, seconds: f32) -> Vec<f32> {
    let mut synth = Synth::new(RATE);
    render(&mut synth, cue, 2.0);
    render(&mut synth, cue, seconds)
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

/// Amplitude of the component at `frequency`, by a windowed single-bin DFT.
fn magnitude(x: &[f32], frequency: f32) -> f32 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let p = std::f64::consts::TAU * f64::from(frequency) * i as f64 / f64::from(RATE);
        re += f64::from(*v) * w * p.cos();
        im += f64::from(*v) * w * p.sin();
    }
    (re.hypot(im) / n) as f32
}

fn running(rpm: f32, load: f32) -> Cue {
    let mut c = Cue::silent();
    c.active = true;
    c.combusting = true;
    c.rpm = rpm;
    c.load = load;
    c.tip_mach = std::f32::consts::PI * 1.93 * rpm / 60.0 / 340.0;
    c.key = 3;
    c
}

#[test]
fn cold_and_dark_is_silent() {
    let mut c = Cue::silent();
    c.active = true;
    assert!(rms(&settled(c, 1.0)) < 1e-6);
}

#[test]
fn the_engine_note_is_the_firing_rate_twice_a_revolution() {
    for rpm in [1_200.0f32, 2_400.0] {
        let x = settled(running(rpm, 0.6), 2.0);
        let firing = rpm / 30.0;
        let note = magnitude(&x, firing);
        for off in [0.5, 1.5, 2.5] {
            let between = magnitude(&x, firing * off);
            assert!(note > 4.0 * between, "{rpm} rpm: {note} at {firing} Hz, {between} at x{off}");
        }
    }
}

#[test]
fn full_power_is_much_louder_than_idle() {
    let idle = rms(&settled(running(700.0, 0.05), 1.0));
    let full = rms(&settled(running(2_650.0, 1.0), 1.0));
    assert!(idle > 0.01, "idle {idle}");
    assert!(full > 3.0 * idle, "idle {idle}, full {full}");
    assert!(full < 0.5, "full {full}");
}

#[test]
fn outside_hears_more_propeller_than_the_cabin() {
    let cabin = rms(&settled(running(2_500.0, 0.9), 1.0));
    let mut outside = running(2_500.0, 0.9);
    outside.listener = Listener::Exterior;
    let outside = rms(&settled(outside, 1.0));
    assert!(outside > 1.15 * cabin, "cabin {cabin}, outside {outside}");
}

#[test]
fn cranking_needs_the_starter() {
    let mut cranking = Cue::silent();
    cranking.active = true;
    cranking.rpm = 160.0;
    cranking.starter = 0.8;
    cranking.key = 4;
    let x = settled(cranking, 1.0);
    assert!(rms(&x) > 0.02, "cranking {}", rms(&x));
    // The motor's whine sits near 150 + 1.1 rpm Hz, a little lower on compression strokes.
    let whine = (150.0 + 1.1 * 160.0) * 0.8f32.sqrt();
    let near = (0..40).map(|i| magnitude(&x, whine * (0.85 + 0.005 * i as f32))).fold(0.0, f32::max);
    assert!(near > 5.0 * magnitude(&x, whine * 2.6), "no starter whine near {whine} Hz");
    let mut dead = cranking;
    dead.starter = 0.0;
    dead.rpm = 0.0;
    assert!(rms(&settled(dead, 1.0)) < 1e-6);
}

#[test]
fn the_gyro_spins_up_audibly_inside_only() {
    let mut c = Cue::silent();
    c.active = true;
    c.gyro_powered = true;
    c.toggles = toggle::MASTER_BATTERY;
    let mut synth = Synth::new(RATE);
    let early = rms(&render(&mut synth, c, 2.0)[48_000..]);
    render(&mut synth, c, 25.0);
    let spun = rms(&render(&mut synth, c, 1.0));
    assert!(spun > 2e-3 && spun > 1.5 * early, "early {early}, spun {spun}");
    let mut outside = c;
    outside.listener = Listener::Exterior;
    let mut synth = Synth::new(RATE);
    render(&mut synth, outside, 25.0);
    assert!(rms(&render(&mut synth, outside, 1.0)) < 1e-5);
}

#[test]
fn wind_grows_with_dynamic_pressure_and_sideslip() {
    let glide = |airspeed, sideslip| {
        let mut c = Cue::silent();
        c.active = true;
        c.airspeed = airspeed;
        c.sideslip = sideslip;
        rms(&settled(c, 1.0))
    };
    let slow = glide(25.0, 0.0);
    let fast = glide(50.0, 0.0);
    assert!(slow > 1e-3, "slow {slow}");
    assert!(fast > 3.0 * slow, "slow {slow}, fast {fast}");
    assert!(glide(50.0, 0.15) > 1.5 * fast);
}

fn above(x: &[f32], cutoff: f32) -> f32 {
    let mut filter = Biquad::new(Shape::HighPass, RATE, cutoff, 0.707);
    let y: Vec<f32> = x.iter().map(|v| filter.process(*v)).collect();
    rms(&y[4_800..])
}

#[test]
fn the_stall_horn_needs_airflow() {
    let horn = |airspeed| {
        let mut c = Cue::silent();
        c.active = true;
        c.airspeed = airspeed;
        c.stall = 0.4;
        above(&settled(c, 1.0), 900.0)
    };
    let sounding = horn(25.0);
    assert!(sounding > 0.02, "horn {sounding}");
    assert!(horn(5.0) < 1e-3);
    let mut quiet = Cue::silent();
    quiet.active = true;
    quiet.airspeed = 25.0;
    assert!(above(&settled(quiet, 1.0), 900.0) < 0.2 * sounding);
}

#[test]
fn a_touchdown_thumps_once() {
    let mut air = running(900.0, 0.05);
    air.airspeed = 28.0;
    air.ground_speed = 28.0;
    air.sink = 1.5;
    let mut synth = Synth::new(RATE);
    render(&mut synth, air, 2.0);
    let before = rms(&render(&mut synth, air, 0.25));
    let mut ground = air;
    ground.time = 0.1;
    ground.gear_loads = [0.0, 4_000.0, 4_000.0];
    let impact = rms(&render(&mut synth, ground, 0.25));
    assert!(impact > 1.5 * before, "before {before}, impact {impact}");
    // Later cues on the ground are not new touchdowns.
    let mut later = ground;
    later.time = 1.0;
    render(&mut synth, later, 1.0);
    let rolling = rms(&render(&mut synth, later, 0.25));
    assert!(rolling < 0.8 * impact, "rolling {rolling}, impact {impact}");
}

#[test]
fn switches_click_when_they_change_and_not_otherwise() {
    let mut off = Cue::silent();
    off.active = true;
    let mut synth = Synth::new(RATE);
    render(&mut synth, off, 0.5);
    let mut on = off;
    on.toggles = toggle::PITOT_HEAT;
    let click = peak(&render(&mut synth, on, 0.05));
    assert!(click > 0.05, "click {click}");
    let steady = peak(&render(&mut synth, on, 0.5));
    assert!(steady < 1e-3, "steady {steady}");
}

#[test]
fn pausing_fades_everything_out() {
    let mut synth = Synth::new(RATE);
    render(&mut synth, running(2_400.0, 0.8), 1.0);
    let mut paused = running(2_400.0, 0.8);
    paused.active = false;
    render(&mut synth, paused, 2.0);
    let level = rms(&render(&mut synth, paused, 0.5));
    assert!(level < 1e-5, "paused {level}");
}

#[test]
fn output_stays_finite_and_bounded_whatever_it_is_fed() {
    let mut synth = Synth::new(RATE);
    let wild = [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, -1e30, 0.0, 5_000.0];
    let mut c = running(2_700.0, 1.0);
    for (i, value) in wild.iter().cycle().take(60).enumerate() {
        c.time = i as f64 * 0.016;
        c.rpm = *value;
        c.load = *value;
        c.airspeed = *value;
        c.stall = *value;
        c.starter = *value;
        c.sink = *value;
        c.gear_loads = [*value; 3];
        c.crashed = i == 30;
        c.toggles = i as u64;
        synth.set_cue(c);
        for _ in 0..800 {
            let (l, r) = synth.frame();
            assert!(l.is_finite() && r.is_finite() && l.abs() <= 1.0 && r.abs() <= 1.0);
        }
    }
}

#[test]
fn render_fills_mono_stereo_and_surround_buffers() {
    for channels in [1, 2, 6] {
        let mut synth = Synth::new(RATE);
        synth.set_cue(running(2_000.0, 0.5));
        let mut out = vec![9.0; 480 * channels];
        synth.render(&mut out, channels);
        assert!(out.iter().all(|v| v.abs() <= 1.0));
        if channels == 6 {
            assert!(out.chunks(6).all(|frame| frame[2..].iter().all(|v| *v == 0.0)));
        }
    }
}
