//! The output device. The synthesizer runs inside the device callback; the app hands it a new
//! cue each frame through a mutex the callback only ever tries, so the callback never blocks.

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::cue::Cue;
use crate::synth::Synth;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("no audio output device")]
    NoDevice,
    #[error("audio output sample format {0:?} is not supported")]
    Format(SampleFormat),
    #[error(transparent)]
    Device(#[from] cpal::Error),
}

/// Plays the synthesizer on the default output device until dropped.
pub struct Speaker {
    cue: Arc<Mutex<Cue>>,
    sample_rate: u32,
    _stream: cpal::Stream,
}

impl Speaker {
    pub fn open() -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = host.default_output_device().ok_or(AudioError::NoDevice)?;
        let supported = device.default_output_config()?;
        let sample_rate = supported.sample_rate();
        let channels = usize::from(supported.channels());
        let config = supported.config();
        let cue = Arc::new(Mutex::new(Cue::silent()));
        let synth = Synth::new(sample_rate as f32);
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, channels, synth, cue.clone())?,
            SampleFormat::I16 => build::<i16>(&device, config, channels, synth, cue.clone())?,
            SampleFormat::U16 => build::<u16>(&device, config, channels, synth, cue.clone())?,
            SampleFormat::I32 => build::<i32>(&device, config, channels, synth, cue.clone())?,
            other => return Err(AudioError::Format(other)),
        };
        stream.play()?;
        log::info!("audio: {sample_rate} Hz, {channels} channels");
        Ok(Self { cue, sample_rate, _stream: stream })
    }

    pub fn set(&self, cue: Cue) {
        // A poisoned lock means the callback panicked; its stream is gone, so there is no one
        // to tell.
        if let Ok(mut shared) = self.cue.lock() {
            *shared = cue;
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    channels: usize,
    mut synth: Synth,
    cue: Arc<Mutex<Cue>>,
) -> Result<cpal::Stream, AudioError>
where
    T: SizedSample + FromSample<f32>,
{
    let stream = device.build_output_stream::<T, _, _>(
        config,
        move |data: &mut [T], _| {
            if let Ok(latest) = cue.try_lock() {
                synth.set_cue(*latest);
            }
            for frame in data.chunks_mut(channels) {
                let (l, r) = synth.frame();
                match frame {
                    [mono] => *mono = T::from_sample(0.5 * (l + r)),
                    [first, second, rest @ ..] => {
                        *first = T::from_sample(l);
                        *second = T::from_sample(r);
                        rest.fill(T::from_sample(0.0));
                    }
                    [] => {}
                }
            }
        },
        |error| log::warn!("audio stream: {error}"),
        None,
    )?;
    Ok(stream)
}
