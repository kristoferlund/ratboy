//! Sound: the console's samples, queued for the speakers.
//!
//! The core makes 44.1 kHz stereo as it runs. Each frame's samples go into a
//! short queue that the audio device drains on its own thread, resampled to
//! whatever rate the device runs at. The queue is kept short so sound stays
//! in step with the picture: when the game pauses the queue runs dry and the
//! device plays silence, and when the device falls behind the oldest samples
//! are dropped rather than heard late. Sound effects play over it, each from
//! start to end.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};

use crate::sfx::Samples;

/// The core's output rate.
const SOURCE_RATE: f64 = 44_100.0;
/// The most audio queued ahead, in stereo frames: about 80 ms.
const MAX_QUEUED: usize = 3_528;
/// Overall loudness: the console at full volume is harsh through headphones.
const VOLUME: f32 = 0.5;

/// What is yet to be heard: the console's queue, with sound effects over it.
#[derive(Default)]
struct Mixer {
    queue: VecDeque<[f32; 2]>,
    /// The console's last sample. When the queue runs dry it fades from here,
    /// so the sound settles to silence instead of stopping with a click.
    last: [f32; 2],
    effects: Vec<std::vec::IntoIter<[f32; 2]>>,
}

impl Mixer {
    fn next(&mut self) -> [f32; 2] {
        self.last = self
            .queue
            .pop_front()
            .unwrap_or(self.last.map(|sample| sample * 0.95));
        let mut sum = self.last;
        self.effects.retain_mut(|effect| {
            let Some([left, right]) = effect.next() else {
                return false;
            };
            sum[0] += left * VOLUME;
            sum[1] += right * VOLUME;
            true
        });
        sum.map(|sample| sample.clamp(-1.0, 1.0))
    }
}

type Shared = Arc<Mutex<Mixer>>;

pub struct Audio {
    mixer: Shared,
    // Dropping the stream stops the sound, so it lives as long as this does.
    _stream: Stream,
}

impl Audio {
    /// Open the default output device. `None` when there is none, or it will
    /// not play: the emulator simply runs silent.
    pub fn open() -> Option<Self> {
        let device = cpal::default_host().default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let config = supported.config();
        let mixer = Shared::default();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, &config, mixer.clone()),
            SampleFormat::I16 => build::<i16>(&device, &config, mixer.clone()),
            SampleFormat::U16 => build::<u16>(&device, &config, mixer.clone()),
            SampleFormat::I32 => build::<i32>(&device, &config, mixer.clone()),
            _ => None,
        }?;
        stream.play().ok()?;
        Some(Self {
            mixer,
            _stream: stream,
        })
    }

    /// Queue interleaved stereo samples from the core.
    pub fn push(&self, samples: &[i16]) {
        let Ok(mut mixer) = self.mixer.lock() else {
            return;
        };
        let queue = &mut mixer.queue;
        for frame in samples.chunks_exact(2) {
            // The core sums four channels of 0–15 and centres the result, so
            // its samples swing about ±60, not across the whole i16 range.
            let scale = |s: i16| (f32::from(s) / 64.0 * VOLUME).clamp(-1.0, 1.0);
            queue.push_back([scale(frame[0]), scale(frame[1])]);
        }
        let excess = queue.len().saturating_sub(MAX_QUEUED);
        queue.drain(..excess);
    }

    /// Play a sound effect over whatever else is heard.
    pub fn play(&self, samples: Samples) {
        if let Ok(mut mixer) = self.mixer.lock() {
            mixer.effects.push(samples.into_iter());
        }
    }

    /// Drop whatever is queued, so nothing stale plays after a jump in the
    /// game: a loaded state, a reset, turbo.
    pub fn clear(&self) {
        if let Ok(mut mixer) = self.mixer.lock() {
            mixer.queue.clear();
            mixer.effects.clear();
        }
    }
}

fn build<T>(device: &cpal::Device, config: &StreamConfig, mixer: Shared) -> Option<Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels).max(1);
    let step = SOURCE_RATE / f64::from(config.sample_rate);
    // Linear interpolation between the two source frames either side of the
    // current position, which advances `step` source frames per output frame.
    let mut position = 0.0_f64;
    let mut previous = [0.0_f32; 2];
    let mut current = [0.0_f32; 2];
    device
        .build_output_stream(
            *config,
            move |out: &mut [T], _| {
                let mut mixer = mixer.lock().ok();
                for frame in out.chunks_mut(channels) {
                    position += step;
                    while position >= 1.0 {
                        position -= 1.0;
                        previous = current;
                        current = mixer.as_mut().map_or([0.0; 2], |mixer| mixer.next());
                    }
                    let t = position as f32;
                    let left = previous[0] + (current[0] - previous[0]) * t;
                    let right = previous[1] + (current[1] - previous[1]) * t;
                    for (channel, sample) in frame.iter_mut().enumerate() {
                        let value = match channel {
                            0 => left,
                            1 => right,
                            _ => (left + right) / 2.0,
                        };
                        let value = if channels == 1 {
                            (left + right) / 2.0
                        } else {
                            value
                        };
                        *sample = T::from_sample(value);
                    }
                }
            },
            |_| {},
            None,
        )
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_play_over_the_game_and_then_are_gone() {
        let mut mixer = Mixer::default();
        mixer.queue.extend([[0.25, 0.25]; 3]);
        mixer.effects.push(vec![[1.0, 0.0]].into_iter());
        assert_eq!(mixer.next(), [0.25 + VOLUME, 0.25]);
        assert_eq!(mixer.next(), [0.25, 0.25]);
        assert!(mixer.effects.is_empty());
        // Heard with no game running too, and never past full volume.
        mixer.queue.clear();
        mixer.last = [0.0; 2];
        mixer.effects.push(vec![[9.0, -9.0]].into_iter());
        assert_eq!(mixer.next(), [1.0, -1.0]);
        assert_eq!(mixer.next(), [0.0, 0.0]);
    }
}
