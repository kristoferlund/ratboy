//! The intro's sound effects, worked out sample by sample from sines,
//! squares, and noise, much as the console itself makes its sounds.

use std::f32::consts::{PI, TAU};

/// Samples a second, the rate the console's own sound runs at.
const RATE: f32 = 44_100.0;

/// A stereo sound, ready to play.
pub type Samples = Vec<[f32; 2]>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    /// Something heavy lands.
    Boom,
    /// It bounces and lands again, `0` hardest.
    Thud(u8),
    /// A shine runs over the letters.
    Shine,
    /// A blade across the screen.
    Slash,
    /// One stroke of a drawing, each a note above the last.
    Stroke(u8),
    /// The drawing is done.
    Done,
    /// Something fast comes in from the left and stops.
    DashIn,
    Squeak,
    /// It leaves to the right.
    DashOut,
    /// The games are up.
    Ready,
}

impl Sound {
    pub fn samples(self) -> Samples {
        match self {
            Self::Boom => boom(0.6, 1.0),
            Self::Thud(bounce) => boom(0.25, 0.4 / f32::from(bounce + 1)),
            Self::Shine => swoosh(0.5, 0.4, (700.0, 5_000.0), (-0.7, 0.7)),
            Self::Slash => swoosh(0.28, 0.55, (6_000.0, 900.0), (0.6, -0.6)),
            Self::Stroke(step) => {
                // Up a pentatonic scale, where any two notes sound well.
                let scale = [0, 2, 4, 7, 9, 12];
                notes(&[scale[usize::from(step) % scale.len()]], 0.0, 0.10, 0.22)
            }
            Self::Done => notes(&[12, 16, 19, 24], 0.055, 0.35, 0.22),
            Self::DashIn => swoosh(0.45, 0.6, (900.0, 3_200.0), (-1.0, 0.0)),
            Self::Squeak => squeak(),
            Self::DashOut => swoosh(0.5, 0.6, (900.0, 4_500.0), (0.0, 1.0)),
            Self::Ready => notes(&[19, 31], 0.08, 0.6, 0.25),
        }
    }
}

/// `seconds` of whatever `at` gives for each moment.
fn render(seconds: f32, mut at: impl FnMut(f32) -> [f32; 2]) -> Samples {
    (0..(seconds * RATE) as u32)
        .map(|i| at(i as f32 / RATE))
        .collect()
}

/// White noise from a shift register, like the console's noise channel.
struct Noise(u16);

impl Noise {
    fn next(&mut self) -> f32 {
        let bit = (self.0 ^ (self.0 >> 1)) & 1;
        self.0 = (self.0 >> 1) | (bit << 14);
        if self.0 & 1 == 0 { 1.0 } else { -1.0 }
    }
}

/// A low tone falling fast, with a crack of noise as it hits. Overdriven, so
/// it also carries on speakers too small for the tone itself.
fn boom(seconds: f32, level: f32) -> Samples {
    let mut noise = Noise(0x7fff);
    let (mut phase, mut low) = (0.0, 0.0);
    render(seconds, |t| {
        phase += TAU * (48.0 + 150.0 * (-t * 16.0).exp()) / RATE;
        let body = (phase.sin() * 2.5 * (-t * 7.0).exp()).tanh();
        low += (noise.next() - low) * 0.18;
        let crack = low * (-t * 32.0).exp();
        let fade = ((seconds - t) / 0.03).min(1.0);
        let sample = (body * 0.55 + crack * 0.45) * fade * level;
        [sample, sample]
    })
}

/// Air rushing past: noise through a narrow band that glides over `pitch`,
/// from one side to the other as `pan` goes from -1, left, to 1, right.
fn swoosh(seconds: f32, level: f32, pitch: (f32, f32), pan: (f32, f32)) -> Samples {
    let mut noise = Noise(0x5a5a);
    let (mut low, mut band) = (0.0, 0.0);
    render(seconds, |t| {
        let u = t / seconds;
        let center = pitch.0 * (pitch.1 / pitch.0).powf(u);
        let cutoff = 2.0 * (PI * center / RATE).sin();
        low += cutoff * band;
        let high = noise.next() - low - 0.6 * band;
        band += cutoff * high;
        let sample = (band * (PI * u).sin().powf(1.5) * 0.7).tanh() * level;
        let side = pan.0 + (pan.1 - pan.0) * u;
        [
            sample * ((1.0 - side) / 2.0).sqrt(),
            sample * ((1.0 + side) / 2.0).sqrt(),
        ]
    })
}

/// Square notes, `gap` seconds apart, in semitones above A4, each ringing out
/// over `ring`.
fn notes(semitones: &[u8], gap: f32, ring: f32, level: f32) -> Samples {
    let seconds = gap * (semitones.len() - 1) as f32 + ring;
    render(seconds, |t| {
        // One voice: a new note cuts off the last, as on one channel.
        let index = if gap > 0.0 {
            ((t / gap) as usize).min(semitones.len() - 1)
        } else {
            0
        };
        let since = t - index as f32 * gap;
        let pitch = 440.0 * 2.0_f32.powf(f32::from(semitones[index]) / 12.0);
        // A quarter of each wave up: the console's thin, reedy square.
        let wave = if (since * pitch).fract() < 0.25 {
            1.0
        } else {
            -1.0 / 3.0
        };
        let envelope = (since / 0.002).min(1.0) * (1.0 - since / ring).max(0.0).powi(2);
        let sample = wave * envelope * level;
        [sample, sample]
    })
}

/// Two quick chirps.
fn squeak() -> Samples {
    const CHIRP: f32 = 0.07;
    let mut phase = 0.0;
    render(CHIRP * 2.6, |t| {
        let (u, up) = if t < CHIRP {
            (t / CHIRP, 0.0)
        } else {
            ((t - CHIRP * 1.4) / (CHIRP * 1.2), 500.0)
        };
        if !(0.0..1.0).contains(&u) {
            return [0.0; 2];
        }
        phase += TAU * (2_100.0 + up + 1_300.0 * (PI * u).sin()) / RATE;
        let sample = (phase.sin() + 0.3 * (2.0 * phase).sin()) * (PI * u).sin() * 0.2;
        [sample, sample]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Sound; 12] = [
        Sound::Boom,
        Sound::Thud(0),
        Sound::Thud(1),
        Sound::Shine,
        Sound::Slash,
        Sound::Stroke(0),
        Sound::Stroke(5),
        Sound::Done,
        Sound::DashIn,
        Sound::Squeak,
        Sound::DashOut,
        Sound::Ready,
    ];

    #[test]
    fn every_sound_is_heard_and_none_clips_or_clicks() {
        for sound in ALL {
            let samples = sound.samples();
            let peak = samples
                .iter()
                .flatten()
                .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
            assert!((0.1..1.0).contains(&peak), "{sound:?} peaks at {peak}");
            let last = samples.last().expect("some samples");
            assert!(last[0].abs() < 0.02 && last[1].abs() < 0.02, "{sound:?}");
        }
    }

    #[test]
    fn the_dash_goes_from_the_middle_to_the_right() {
        let samples = Sound::DashOut.samples();
        let power = |part: &[[f32; 2]], side: usize| -> f32 {
            part.iter().map(|sample| sample[side].powi(2)).sum()
        };
        let end = &samples[samples.len() * 3 / 4..];
        assert!(power(end, 1) > 4.0 * power(end, 0));
    }
}
