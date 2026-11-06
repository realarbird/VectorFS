//! Small real-time signal blocks. None of them allocates, so they are safe in the output callback.

use std::f32::consts::TAU;

/// xorshift32 white noise. Seeded, so offline renders are repeatable.
#[derive(Debug, Clone)]
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }

    /// Uniform in [-1, 1).
    pub fn white(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.white() + 1.0) * 0.5
    }

    /// Roughly normal with unit standard deviation (sum of four uniforms).
    pub fn gauss(&mut self) -> f32 {
        (self.unit() + self.unit() + self.unit() + self.unit() - 2.0) * 1.732_050_8
    }
}

/// One-pole approach to a target, for parameters that arrive at frame rate.
#[derive(Debug, Clone, Copy)]
pub struct Smooth {
    pub value: f32,
    coefficient: f32,
}

impl Smooth {
    pub fn new(seconds: f32, rate: f32, value: f32) -> Self {
        Self { value, coefficient: coefficient(seconds, rate) }
    }

    pub fn step(&mut self, target: f32) -> f32 {
        self.value += (target - self.value) * self.coefficient;
        self.value
    }
}

/// The per-sample coefficient of a one-pole lag with time constant `seconds`.
pub fn coefficient(seconds: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (seconds.max(1e-5) * rate)).exp()
}

/// The per-sample multiplier of an exponential decay with time constant `seconds`.
pub fn decay(seconds: f32, rate: f32) -> f32 {
    (-1.0 / (seconds.max(1e-5) * rate)).exp()
}

/// RBJ biquad in transposed direct form II. Retuning keeps the state, so a swept filter
/// doesn't click.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum Shape {
    LowPass,
    HighPass,
    /// Constant 0 dB peak gain.
    BandPass,
}

impl Biquad {
    /// Passes nothing.
    pub const ZERO: Self = Self { b0: 0.0, b1: 0.0, b2: 0.0, a1: 0.0, a2: 0.0, z1: 0.0, z2: 0.0 };

    pub fn new(shape: Shape, rate: f32, frequency: f32, q: f32) -> Self {
        let mut filter = Self::default();
        filter.tune(shape, rate, frequency, q);
        filter
    }

    pub fn tune(&mut self, shape: Shape, rate: f32, frequency: f32, q: f32) {
        let w0 = TAU * frequency.clamp(5.0, 0.45 * rate) / rate;
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q.max(0.05));
        let a0 = 1.0 + alpha;
        let (b0, b1, b2) = match shape {
            Shape::LowPass => ((1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0),
            Shape::HighPass => ((1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0),
            Shape::BandPass => (alpha, 0.0, -alpha),
        };
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = -2.0 * cos / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        // Keep denormals and a blown-up state out of the callback.
        if !y.is_finite() || y.abs() < 1e-20 {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return if y.is_finite() { y } else { 0.0 };
        }
        y
    }
}

/// The factor that brings band-limited white noise back to about unit RMS: white noise in
/// [-1, 1) has RMS 0.577 over the whole band, and a filter keeps only its share of it.
pub fn noise_gain(rate: f32, bandwidth: f32) -> f32 {
    let share = (bandwidth / (0.5 * rate)).clamp(1e-4, 1.0);
    (1.732 / share.sqrt()).min(60.0)
}

/// Bandwidth that a two-pole band-pass of centre `frequency` and quality `q` lets through.
pub fn band(frequency: f32, q: f32) -> f32 {
    1.571 * frequency / q
}

/// Bandwidth that a Butterworth low-pass at `cutoff` lets through.
pub fn below(cutoff: f32) -> f32 {
    1.11 * cutoff
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Advances a phase in turns and wraps it to [0, 1).
pub fn advance(phase: &mut f32, frequency: f32, rate: f32) {
    *phase += frequency / rate;
    if *phase >= 1.0 {
        *phase -= phase.floor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn noise_is_uniform_and_repeatable() {
        let mut a = Noise::new(7);
        let mut b = Noise::new(7);
        let samples: Vec<f32> = (0..100_000).map(|_| a.white()).collect();
        assert!(samples.iter().all(|x| (-1.0..1.0).contains(x)));
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        assert!(mean.abs() < 0.01, "mean {mean}");
        assert!((rms(&samples) - 0.577).abs() < 0.01);
        assert_eq!(samples[..10], (0..10).map(|_| b.white()).collect::<Vec<_>>()[..]);
    }

    #[test]
    fn band_limited_noise_is_normalized_to_about_unit_rms() {
        let rate = 48_000.0;
        for (shape, frequency, q, bandwidth) in [
            (Shape::BandPass, 2_000.0, 3.0, band(2_000.0, 3.0)),
            (Shape::BandPass, 120.0, 1.5, band(120.0, 1.5)),
            (Shape::LowPass, 400.0, 0.707, below(400.0)),
        ] {
            let mut noise = Noise::new(3);
            let mut filter = Biquad::new(shape, rate, frequency, q);
            let gain = noise_gain(rate, bandwidth);
            let out: Vec<f32> = (0..96_000).map(|_| filter.process(noise.white()) * gain).collect();
            let level = rms(&out[4_800..]);
            assert!((0.7..1.4).contains(&level), "{shape:?} {frequency} Hz: rms {level}");
        }
    }

    #[test]
    fn filters_survive_nonsense_input() {
        let mut filter = Biquad::new(Shape::BandPass, 48_000.0, 100.0, 2.0);
        assert_eq!(filter.process(f32::NAN), 0.0);
        assert!(filter.process(1.0).is_finite());
    }
}
