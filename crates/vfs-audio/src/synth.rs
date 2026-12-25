//! The synthesizer. Every sound is made from the cue: there are no recorded samples.
//!
//! The engine is a four-cylinder four-stroke, so it fires twice a crank revolution, and the
//! propeller has two blades, so its blade-pass rate is the same `rpm / 30` Hz. Each firing is a
//! short pulse into three exhaust resonances, with a little cylinder-to-cylinder imbalance and
//! more cycle-to-cycle spread at low manifold pressure, which gives the idle its lope. The
//! propeller is a harmonic series on the blade-pass rate that gets richer as the tip Mach number
//! rises. Without combustion the same pulses are weak compression chuffs, which is what cranking
//! and a windmilling engine sound like.

use std::f32::consts::TAU;

use crate::cue::{Cue, Listener, toggle};
use crate::dsp::{
    Biquad, Noise, Shape, Smooth, advance, band, below, coefficient, decay, noise_gain, smoothstep,
};
use crate::radio::Voice;

/// Below this a gear leg is off the ground, as in the sensor model's weight-on-wheels test.
const CONTACT_N: f32 = 50.0;
/// Coefficients of swept filters are recomputed this often, in samples.
const RETUNE: u32 = 32;
const KNOCKS: usize = 12;
const HARMONICS: usize = 8;

/// A short percussive event: a decaying, gliding sine plus a band of decaying noise.
#[derive(Debug, Clone, Copy)]
struct Knock {
    phase: f32,
    frequency: f32,
    glide: f32,
    tone: f32,
    tone_decay: f32,
    noise: f32,
    noise_decay: f32,
    filter: Biquad,
    noise_gain: f32,
    cabin: f32,
    exterior: f32,
    /// -1 left to 1 right.
    pan: f32,
}

impl Knock {
    const IDLE: Self = Self {
        phase: 0.0,
        frequency: 0.0,
        glide: 1.0,
        tone: 0.0,
        tone_decay: 0.0,
        noise: 0.0,
        noise_decay: 0.0,
        filter: Biquad::ZERO,
        noise_gain: 0.0,
        cabin: 0.0,
        exterior: 0.0,
        pan: 0.0,
    };

    fn live(&self) -> bool {
        self.tone > 1e-4 || self.noise > 1e-4
    }
}

/// Kinds of knock, each with its own tuning.
#[derive(Debug, Clone, Copy)]
enum Kind {
    Toggle,
    Breaker,
    Detent,
    Selector,
    Contactor,
    Solenoid,
    Touchdown,
    Squeal,
    Bump,
    Crunch,
}

struct Tuning {
    /// Tone frequency, Hz, and the ratio it glides to over the tone's decay.
    tone: (f32, f32),
    tone_seconds: f32,
    /// Noise band centre, Hz, and quality.
    band: (f32, f32),
    noise_seconds: f32,
    /// Share of the level in the tone rather than the noise.
    tonal: f32,
    cabin: f32,
    exterior: f32,
    pan: f32,
}

fn tuning(kind: Kind) -> Tuning {
    // Panel switches and the key sit left of centre in front of the pilot.
    let panel = |tone, tone_seconds, band, noise_seconds, tonal| Tuning {
        tone,
        tone_seconds,
        band,
        noise_seconds,
        tonal,
        cabin: 1.0,
        exterior: 0.0,
        pan: -0.35,
    };
    match kind {
        Kind::Toggle => panel((2_900.0, 0.8), 0.004, (4_200.0, 2.0), 0.003, 0.5),
        Kind::Breaker => panel((1_150.0, 0.9), 0.007, (2_400.0, 2.0), 0.004, 0.6),
        Kind::Detent => panel((1_900.0, 0.85), 0.005, (3_200.0, 2.5), 0.004, 0.5),
        Kind::Selector => Tuning { pan: 0.0, ..panel((420.0, 0.8), 0.025, (1_400.0, 1.5), 0.012, 0.7) },
        Kind::Contactor => {
            Tuning { exterior: 0.15, pan: 0.2, ..panel((165.0, 0.85), 0.03, (900.0, 1.2), 0.01, 0.75) }
        }
        Kind::Solenoid => {
            Tuning { exterior: 0.3, pan: 0.0, ..panel((210.0, 0.8), 0.04, (1_100.0, 1.2), 0.015, 0.7) }
        }
        Kind::Touchdown => Tuning {
            tone: (95.0, 0.35),
            tone_seconds: 0.11,
            band: (180.0, 0.9),
            noise_seconds: 0.05,
            tonal: 0.7,
            cabin: 1.0,
            exterior: 0.8,
            pan: 0.0,
        },
        Kind::Squeal => Tuning {
            tone: (2_100.0, 0.92),
            tone_seconds: 0.07,
            band: (2_600.0, 3.0),
            noise_seconds: 0.09,
            tonal: 0.35,
            cabin: 0.6,
            exterior: 1.0,
            pan: 0.0,
        },
        Kind::Bump => Tuning {
            tone: (70.0, 0.7),
            tone_seconds: 0.05,
            band: (140.0, 1.0),
            noise_seconds: 0.025,
            tonal: 0.7,
            cabin: 1.0,
            exterior: 0.6,
            pan: 0.0,
        },
        Kind::Crunch => Tuning {
            tone: (120.0, 0.3),
            tone_seconds: 0.35,
            band: (700.0, 0.6),
            noise_seconds: 0.6,
            tonal: 0.3,
            cabin: 1.0,
            exterior: 1.0,
            pan: 0.0,
        },
    }
}

/// The engine and propeller.
#[derive(Debug, Clone)]
struct Engine {
    /// Turns of the four-stroke cycle, two crank revolutions per turn.
    cycle: f32,
    slot: u8,
    /// Blade-pass phase in turns.
    blade: f32,
    pulse: f32,
    pulse_decay: f32,
    /// Fixed cylinder-to-cylinder imbalance.
    imbalance: [f32; 4],
    exhaust: [Biquad; 3],
    crackle: Biquad,
    mechanical: Biquad,
    mechanical_gain: f32,
}

/// Every level here is tuned so that a full-power cabin mix sits near 0.3 RMS before the soft
/// limiter, with the rest in proportion to it.
pub struct Synth {
    rate: f32,
    cue: Cue,
    /// The cue the edges were last taken against.
    seen: Option<Cue>,
    noise: Noise,
    left: Noise,
    right: Noise,
    engine: Engine,
    knocks: [Knock; KNOCKS],
    next_knock: usize,
    counter: u32,
    // Smoothed controls.
    master: Smooth,
    cabin: Smooth,
    rpm: Smooth,
    combustion: Smooth,
    load: Smooth,
    roughness: Smooth,
    starter: Smooth,
    tip: Smooth,
    airspeed: Smooth,
    slip: Smooth,
    flaps: Smooth,
    stall: Smooth,
    rolling: Smooth,
    fan: Smooth,
    pump: Smooth,
    flap_motor: Smooth,
    /// Turn coordinator gyro speed, 0 stopped to 1 at speed.
    gyro: f32,
    gyro_up: f32,
    gyro_down: f32,
    flap_rate: f32,
    /// Propeller harmonic amplitudes for the current tip Mach number.
    harmonics: [f32; HARMONICS],
    // Phases.
    starter_phase: f32,
    gyro_phase: f32,
    pump_phase: f32,
    motor_phase: f32,
    horn_phase: f32,
    // Noise filters, swept every RETUNE samples.
    wind_cabin: [Biquad; 2],
    wind_exterior: [Biquad; 2],
    whistle: Biquad,
    buffet: Biquad,
    tyres: Biquad,
    grind: Biquad,
    fan_band: Biquad,
    horn_band: Biquad,
    cabin_engine: Biquad,
    exterior_engine: Biquad,
    prop_noise: Biquad,
    radio: Voice,
}

impl Synth {
    pub fn new(rate: f32) -> Self {
        let rate = rate.max(8_000.0);
        let mut noise = Noise::new(0x05ee_d172);
        let imbalance = [0; 4].map(|_| noise.gauss() * 0.06);
        let smooth = |seconds| Smooth::new(seconds, rate, 0.0);
        let bp = |frequency, q| Biquad::new(Shape::BandPass, rate, frequency, q);
        let lp = |frequency| Biquad::new(Shape::LowPass, rate, frequency, 0.707);
        Self {
            rate,
            cue: Cue::silent(),
            seen: None,
            noise,
            left: Noise::new(0x1ef7),
            right: Noise::new(0x7e57),
            engine: Engine {
                cycle: 0.0,
                slot: 0,
                blade: 0.0,
                pulse: 0.0,
                pulse_decay: decay(0.0022, rate),
                imbalance,
                exhaust: [bp(95.0, 1.3), bp(240.0, 2.2), bp(660.0, 3.0)],
                crackle: Biquad::new(Shape::HighPass, rate, 2_200.0, 0.707),
                mechanical: bp(2_300.0, 1.5),
                mechanical_gain: noise_gain(rate, band(2_300.0, 1.5)),
            },
            knocks: [Knock::IDLE; KNOCKS],
            next_knock: 0,
            counter: 0,
            master: smooth(0.12),
            cabin: Smooth::new(0.25, rate, 1.0),
            rpm: smooth(0.04),
            combustion: smooth(0.08),
            load: smooth(0.06),
            roughness: smooth(0.3),
            starter: smooth(0.05),
            tip: smooth(0.05),
            airspeed: smooth(0.08),
            slip: smooth(0.1),
            flaps: smooth(0.1),
            stall: smooth(0.06),
            rolling: smooth(0.08),
            fan: smooth(1.5),
            pump: smooth(0.15),
            flap_motor: smooth(0.05),
            gyro: 0.0,
            gyro_up: coefficient(14.0, rate),
            gyro_down: coefficient(45.0, rate),
            flap_rate: 0.0,
            harmonics: [0.0; HARMONICS],
            starter_phase: 0.0,
            gyro_phase: 0.0,
            pump_phase: 0.0,
            motor_phase: 0.0,
            horn_phase: 0.0,
            wind_cabin: [lp(300.0), lp(300.0)],
            wind_exterior: [lp(800.0), lp(800.0)],
            whistle: bp(2_400.0, 9.0),
            buffet: lp(45.0),
            tyres: lp(120.0),
            grind: bp(1_300.0, 1.2),
            fan_band: lp(700.0),
            horn_band: bp(1_900.0, 2.0),
            cabin_engine: lp(950.0),
            exterior_engine: lp(7_000.0),
            prop_noise: bp(900.0, 0.8),
            radio: Voice::new(rate),
        }
    }

    pub fn rate(&self) -> f32 {
        self.rate
    }

    /// Takes the latest cue. Edges (switches, touchdowns, flap travel) are found against the cue
    /// before it, so a cue seen twice changes nothing.
    pub fn set_cue(&mut self, cue: Cue) {
        let cue = cue.sanitized();
        if self.seen != Some(cue) {
            if let Some(seen) = self.seen {
                self.edges(&seen, &cue);
            }
            self.seen = Some(cue);
        }
        self.radio.hear(cue.radio);
        self.cue = cue;
    }

    fn edges(&mut self, before: &Cue, now: &Cue) {
        if !now.active {
            return;
        }
        let changed = before.toggles ^ now.toggles;
        if changed & toggle::MASTER_BATTERY != 0 && now.toggles & toggle::MASTER_BATTERY != 0 {
            self.knock(Kind::Contactor, 0.4);
        }
        if changed != 0 {
            self.knock(Kind::Toggle, 0.3);
        }
        if before.breakers_closed != now.breakers_closed {
            self.knock(Kind::Breaker, 0.3);
        }
        if before.key != now.key {
            self.knock(Kind::Detent, 0.3);
        }
        if before.fuel_selector != now.fuel_selector {
            self.knock(Kind::Selector, 0.5);
        }
        if before.starter <= 0.05 && now.starter > 0.05 {
            self.knock(Kind::Solenoid, 0.6);
        }
        if now.crashed && !before.crashed {
            self.knock(Kind::Crunch, 1.0);
            self.knock(Kind::Touchdown, 1.0);
        }
        let elapsed = (now.time - before.time) as f32;
        if elapsed > 0.0 && elapsed < 1.0 {
            self.flap_rate = (now.flaps - before.flaps).abs() / elapsed;
            for (was, is) in before.gear_loads.iter().zip(now.gear_loads) {
                if *was < CONTACT_N && is >= CONTACT_N {
                    let firmness = (now.sink.max(before.sink) / 2.5).clamp(0.08, 1.0);
                    self.knock(Kind::Touchdown, 0.55 * firmness);
                    let skid = smoothstep(10.0, 30.0, now.ground_speed);
                    if skid > 0.0 {
                        self.knock(Kind::Squeal, 0.35 * skid * firmness.sqrt());
                    }
                }
            }
        } else if elapsed != 0.0 {
            // A jump in time (a new flight, a replay seek) is not flap travel.
            self.flap_rate = 0.0;
        }
    }

    fn knock(&mut self, kind: Kind, level: f32) {
        let t = tuning(kind);
        let rate = self.rate;
        // Reuse a finished slot, else the oldest.
        let slot = (0..KNOCKS)
            .map(|i| (self.next_knock + i) % KNOCKS)
            .find(|&i| !self.knocks[i].live())
            .unwrap_or(self.next_knock);
        self.next_knock = (slot + 1) % KNOCKS;
        let jitter = 1.0 + 0.04 * self.noise.white();
        self.knocks[slot] = Knock {
            phase: 0.0,
            frequency: t.tone.0 * jitter,
            glide: t.tone.1.powf(1.0 / (t.tone_seconds * rate)),
            tone: level * t.tonal,
            tone_decay: decay(t.tone_seconds, rate),
            noise: level * (1.0 - t.tonal),
            noise_decay: decay(t.noise_seconds, rate),
            filter: Biquad::new(Shape::BandPass, rate, t.band.0 * jitter, t.band.1),
            noise_gain: noise_gain(rate, band(t.band.0, t.band.1)) * 0.5,
            cabin: t.cabin,
            exterior: t.exterior,
            pan: t.pan,
        };
    }

    fn retune(&mut self) {
        let rate = self.rate;
        let v = self.airspeed.value;
        for filter in &mut self.wind_cabin {
            filter.tune(Shape::LowPass, rate, 140.0 + 8.0 * v, 0.707);
        }
        for filter in &mut self.wind_exterior {
            filter.tune(Shape::LowPass, rate, 350.0 + 30.0 * v, 0.707);
        }
        let g = self.rolling.value;
        self.tyres.tune(Shape::LowPass, rate, 60.0 + 6.0 * g, 0.707);
        // The starter's gear mesh whines higher as the crank speeds up.
        let mesh = 900.0 + 2.5 * self.rpm.value.min(400.0);
        self.grind.tune(Shape::BandPass, rate, mesh, 1.2);
        // Harmonics fall off steeply at low tip speed and stay strong as the tip nears Mach 1.
        let exponent = 2.4 - 1.5 * smoothstep(0.35, 0.85, self.tip.value);
        for (n, amplitude) in self.harmonics.iter_mut().enumerate() {
            *amplitude = 1.0 / ((n + 1) as f32).powf(exponent);
        }
    }

    /// One stereo sample in [-1, 1].
    pub fn frame(&mut self) -> (f32, f32) {
        let rate = self.rate;
        if self.counter.is_multiple_of(RETUNE) {
            self.retune();
        }
        self.counter = self.counter.wrapping_add(1);
        let cue = self.cue;
        let master = self.master.step(if cue.active { 1.0 } else { 0.0 });
        let cabin = self.cabin.step(if cue.listener == Listener::Cabin { 1.0 } else { 0.0 });
        let outside = 1.0 - cabin;
        let crashed = cue.crashed;
        let rpm = self.rpm.step(if crashed { 0.0 } else { cue.rpm });
        let combustion = self.combustion.step(if cue.combusting { 1.0 } else { 0.0 });
        let load = self.load.step(cue.load);
        let roughness = self.roughness.step(cue.roughness);
        let starter = self.starter.step(cue.starter);
        let tip = self.tip.step(if crashed { 0.0 } else { cue.tip_mach });
        let airspeed = self.airspeed.step(if crashed { 0.0 } else { cue.airspeed });
        let slip = self.slip.step(cue.sideslip.abs());
        let flaps = self.flaps.step(cue.flaps);
        let stall = self.stall.step(cue.stall);
        let on_ground = cue.gear_loads.iter().any(|&load| load >= CONTACT_N);
        let rolling = self.rolling.step(if on_ground && !crashed { cue.ground_speed } else { 0.0 });
        let fan = self.fan.step(if cue.avionics_powered { 1.0 } else { 0.0 });
        let pump = self.pump.step(if cue.fuel_pump_running { 1.0 } else { 0.0 });
        let moving = cue.flap_motor_powered && self.flap_rate > 0.01;
        let flap_motor = self.flap_motor.step(if moving { 1.0 } else { 0.0 });
        let gyro_target = if cue.gyro_powered { 1.0 } else { 0.0 };
        let k = if gyro_target > self.gyro { self.gyro_up } else { self.gyro_down };
        self.gyro += (gyro_target - self.gyro) * k;

        let mut mono_cabin = 0.0;
        let mut mono_exterior = 0.0;

        // Engine and propeller.
        let (exhaust, mechanical, compression) = self.engine_sample(rpm, combustion, load, roughness);
        let blade_rate = rpm / 30.0;
        advance(&mut self.engine.blade, blade_rate, rate);
        let mut prop = 0.0;
        for (n, amplitude) in self.harmonics.iter().enumerate() {
            let f = (n + 1) as f32;
            if f * blade_rate > 0.45 * rate {
                break;
            }
            prop += (TAU * f * self.engine.blade).sin() * amplitude;
        }
        let prop_level = 0.16 * (tip / 0.8).powi(3) * (0.45 + 0.55 * load);
        let whoosh = self.prop_noise.process(self.noise.white())
            * noise_gain(rate, band(900.0, 0.8))
            * (0.6 + 0.4 * (TAU * self.engine.blade).sin());
        let prop = prop_level * (prop + 0.25 * whoosh);
        let engine = exhaust + mechanical + compression;
        mono_cabin += self.cabin_engine.process(engine + 0.7 * prop) * 0.9;
        mono_exterior += self.exterior_engine.process(engine + 1.4 * prop);

        // Starter motor: a whine whose pitch sags on each compression stroke, and gear grind.
        if starter > 1e-3 {
            let sag = 1.0 - 0.1 * self.compression_phase();
            let whine_rate = (150.0 + 1.1 * rpm.min(400.0)) * sag * starter.min(1.0).sqrt();
            advance(&mut self.starter_phase, whine_rate, rate);
            let p = TAU * self.starter_phase;
            let whine = p.sin() + 0.5 * (2.0 * p).sin() + 0.25 * (3.0 * p).sin();
            let grind = self.grind.process(self.noise.white()) * noise_gain(rate, band(1_300.0, 1.2));
            let s = starter * (0.05 * whine + 0.025 * grind);
            mono_cabin += s;
            mono_exterior += 0.5 * s;
        }

        // Turn coordinator gyro, heard only inside.
        if self.gyro > 1e-3 {
            advance(&mut self.gyro_phase, 30.0 + 370.0 * self.gyro, rate);
            let p = TAU * self.gyro_phase;
            mono_cabin += 0.009 * self.gyro.sqrt() * (p.sin() + 0.35 * (2.0 * p).sin());
        }
        if fan > 1e-3 {
            let hiss = self.fan_band.process(self.noise.white()) * noise_gain(rate, below(700.0));
            mono_cabin += 0.004 * fan * hiss;
        }
        // Auxiliary fuel pump: a buzz under the panel.
        if pump > 1e-3 {
            advance(&mut self.pump_phase, 155.0, rate);
            let p = TAU * self.pump_phase;
            let buzz = (p.sin() + 0.6 * (2.0 * p).sin() + 0.4 * (3.0 * p).sin() + 0.25 * (5.0 * p).sin())
                * (0.8 + 0.2 * self.noise.white());
            mono_cabin += 0.012 * pump * buzz;
        }
        // Flap motor while the flaps travel.
        if flap_motor > 1e-3 {
            advance(&mut self.motor_phase, 410.0, rate);
            let p = TAU * self.motor_phase;
            let whine = p.sin() + 0.4 * (2.0 * p).sin() + 0.15 * self.noise.white();
            mono_cabin += 0.03 * flap_motor * whine;
            mono_exterior += 0.008 * flap_motor * whine;
        }

        // Pneumatic stall horn: a reed that needs airflow.
        let horn = smoothstep(0.0, 0.2, stall) * smoothstep(12.0, 20.0, airspeed);
        if horn > 1e-3 {
            advance(&mut self.horn_phase, 1_050.0 + 120.0 * horn, rate);
            let reed = 2.0 * self.horn_phase - 1.0;
            let voiced = self.horn_band.process(reed) * 2.2;
            mono_cabin += 0.09 * horn * voiced;
            mono_exterior += 0.01 * horn * voiced;
        }

        // Stall buffet and flap rumble, felt more than heard.
        let q = (airspeed / 55.0).powi(2);
        let rumble = self.buffet.process(self.noise.white()) * noise_gain(rate, below(45.0));
        let buffet = (0.12 * stall * stall + 0.02 * flaps) * q.min(1.5);
        mono_cabin += buffet * rumble;
        mono_exterior += 0.5 * buffet * rumble;

        // Tyres rolling, with bumps that come faster as the speed builds.
        if rolling > 0.05 {
            let roll = self.tyres.process(self.noise.white()) * noise_gain(rate, below(60.0 + 6.0 * rolling));
            let level = 0.035 * (rolling / 15.0).min(1.5);
            mono_cabin += level * roll;
            mono_exterior += 0.7 * level * roll;
            if self.noise.unit() < rolling * 0.25 / rate {
                let size = self.noise.unit();
                self.knock(Kind::Bump, 0.04 + 0.06 * size * (rolling / 20.0).min(1.0));
            }
        }

        // Knocks, panned.
        let (mut left, mut right) = (0.0, 0.0);
        for knock in &mut self.knocks {
            if !knock.live() {
                continue;
            }
            advance(&mut knock.phase, knock.frequency, rate);
            let tone = knock.tone * (TAU * knock.phase).sin();
            let noise = knock.noise * knock.filter.process(self.noise.white()) * knock.noise_gain;
            knock.frequency *= knock.glide;
            knock.tone *= knock.tone_decay;
            knock.noise *= knock.noise_decay;
            let s = (tone + noise) * (cabin * knock.cabin + outside * knock.exterior);
            left += s * (1.0 - knock.pan).min(1.0);
            right += s * (1.0 + knock.pan).min(1.0);
        }

        // Wind, decorrelated left and right.
        let wind_level = (0.07 * q * (1.0 + 5.0 * slip)).min(0.3);
        let (mut wind_l, mut wind_r) = (0.0, 0.0);
        if wind_level > 1e-4 {
            let gain_cabin = noise_gain(rate, below(140.0 + 8.0 * airspeed));
            let gain_exterior = noise_gain(rate, below(350.0 + 30.0 * airspeed));
            let (l, r) = (self.left.white(), self.right.white());
            let inside = [self.wind_cabin[0].process(l), self.wind_cabin[1].process(r)];
            let out = [self.wind_exterior[0].process(l), self.wind_exterior[1].process(r)];
            let whistle = self.whistle.process(self.noise.white())
                * noise_gain(rate, band(2_400.0, 9.0))
                * smoothstep(0.03, 0.15, slip);
            let blend = |i: usize| {
                wind_level
                    * (cabin * (0.8 * inside[i] * gain_cabin + 0.08 * whistle)
                        + outside * 1.6 * out[i] * gain_exterior)
            };
            wind_l = blend(0);
            wind_r = blend(1);
        }

        let mut mono = cabin * mono_cabin + outside * mono_exterior;
        // Nothing on the radio leaves the rest as it is, bit for bit.
        if let Some(radio) = self.radio.sample() {
            mono += cabin * radio;
        }
        let l = master * (mono + wind_l + left);
        let r = master * (mono + wind_r + right);
        (limit(l), limit(r))
    }

    /// The share of a compression stroke the crank is in, 0 to 1, peaking just before each
    /// firing slot.
    fn compression_phase(&self) -> f32 {
        let within = (self.engine.cycle * 4.0).fract();
        let x = (within - 0.85) / 0.15;
        (1.0 - x * x).max(0.0)
    }

    fn engine_sample(&mut self, rpm: f32, combustion: f32, load: f32, roughness: f32) -> (f32, f32, f32) {
        let rate = self.rate;
        let e = &mut self.engine;
        advance(&mut e.cycle, rpm / 120.0, rate);
        let slot = ((e.cycle * 4.0) as u8).min(3);
        if slot != e.slot {
            e.slot = slot;
            if rpm > 20.0 {
                // Firing order 1-3-2-4 over the four slots.
                let cylinder = [0, 2, 1, 3][usize::from(slot)];
                let spread = 0.04 + 0.12 * (1.0 - load) + 0.3 * roughness;
                let misfire = self.noise.unit() < 0.15 * roughness * roughness;
                let fire = if misfire {
                    0.0
                } else {
                    combustion
                        * (0.3 + 0.7 * load)
                        * (1.0 + e.imbalance[cylinder] + spread * self.noise.gauss())
                };
                let chuff = 0.22 * (rpm / 250.0).min(1.0) * (1.0 - combustion);
                e.pulse = fire.max(0.0) + chuff;
            }
        }
        let excitation = e.pulse * (0.7 + 0.3 * self.noise.white());
        e.pulse *= e.pulse_decay;
        let resonant = e.exhaust[0].process(excitation)
            + 0.55 * e.exhaust[1].process(excitation)
            + 0.3 * e.exhaust[2].process(excitation);
        let crackle = e.crackle.process(excitation) * 0.12 * load * combustion;
        let level = 1.9;
        let exhaust = level * (resonant + crackle) * combustion.max(0.0);
        let compression = level * 0.6 * resonant * (1.0 - combustion);
        let mechanical = e.mechanical.process(self.noise.white())
            * e.mechanical_gain
            * 0.006
            * (rpm / 2_700.0).min(1.2)
            * (0.5 + 0.5 * (e.pulse / (0.3 + 0.7 * load)).min(1.0));
        (exhaust, mechanical, compression)
    }

    /// Fills an interleaved buffer of `channels` channels.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        for frame in out.chunks_mut(channels) {
            let (l, r) = self.frame();
            match frame {
                [mono] => *mono = 0.5 * (l + r),
                [first, second, rest @ ..] => {
                    *first = l;
                    *second = r;
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
    }
}

/// A soft limiter: transparent at low level, never past ±1.
fn limit(x: f32) -> f32 {
    if x.is_finite() { x.tanh() } else { 0.0 }
}
