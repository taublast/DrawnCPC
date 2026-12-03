//! The sound of the CPC 6128's 3-inch drive: the motor's hum and whine spinning up and down, made
//! in code, and the head stepping, played from two short clips: one step on its own (track to
//! track while a disk is read), and a seek, the stepper buzzing across many tracks. The
//! emulator reports what the drive does; the sound runs on the audio thread.

use std::f32::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// One setting: name, unit, range and the value it starts at.
pub struct Knob {
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub default: f32,
}

/// The settings, in the order of the sound: the motor first, then the head.
pub const KNOBS: [Knob; 5] = [
    Knob { name: "Motor pitch", unit: "Hz", min: 40.0, max: 250.0, step: 1.0, default: 110.0 },
    Knob { name: "Motor hum", unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 35.0 },
    Knob { name: "Motor whine", unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 12.0 },
    Knob { name: "Spin-up", unit: "ms", min: 50.0, max: 1500.0, step: 10.0, default: 350.0 },
    Knob { name: "Step tick", unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 60.0 },
];

const PITCH: usize = 0;
const HUM: usize = 1;
const WHINE: usize = 2;
const SPIN_UP: usize = 3;
const TICK: usize = 4;

/// The clips, 48 kHz mono 16-bit WAV, peak -6 dBFS: a single step, and a seek of 60 steps
/// 12.17 ms apart whose steady part (50 to 650 ms) loops for longer seeks.
const STEP_WAV: &[u8] = include_bytes!("../sounds/drive_step.wav");
const SEEK_WAV: &[u8] = include_bytes!("../sounds/drive_seek.wav");
const CLIP_RATE: f32 = 48_000.0;
const SEEK_STEP_MS: f32 = 12.17;
const LOOP_FROM_MS: f32 = 50.0;
const LOOP_TO_MS: f32 = 650.0;
const LOOP_FADE_MS: f32 = 20.0;
const SEEK_FADE_MS: f32 = 40.0;
/// Steps closer than this to the previous one belong to a seek.
const SEEK_GAP_MS: f32 = 30.0;
/// Single steps ringing at once.
const VOICES: usize = 8;
/// The clips peak at 0.5; at the default level a step peaks where the old tick did.
const CLIP_GAIN: f32 = 2.0;

/// What the drive does and how it sounds, shared between the frame loop and the audio thread.
pub struct DriveState {
    motor_on: AtomicBool,
    steps: AtomicU32,
    knobs: [AtomicU32; KNOBS.len()],
}

impl DriveState {
    pub fn new() -> Arc<Self> {
        Arc::new(DriveState {
            motor_on: AtomicBool::new(false),
            steps: AtomicU32::new(0),
            knobs: std::array::from_fn(|i| AtomicU32::new(KNOBS[i].default.to_bits())),
        })
    }

    /// Once per emulator step: the motor and the head steps made.
    pub fn report(&self, motor_on: bool, steps: u32) {
        self.motor_on.store(motor_on, Relaxed);
        if steps > 0 {
            self.steps.fetch_add(steps, Relaxed);
        }
    }

    pub fn knob(&self, i: usize) -> f32 {
        f32::from_bits(self.knobs[i].load(Relaxed))
    }

    pub fn set_knob(&self, i: usize, value: f32) {
        let k = &KNOBS[i];
        self.knobs[i].store(value.clamp(k.min, k.max).to_bits(), Relaxed);
    }

    /// The knobs as "name=value" lines, to keep them.
    pub fn save_text(&self) -> String {
        KNOBS.iter().enumerate().map(|(i, k)| format!("{}={}", k.name, self.knob(i))).collect::<Vec<_>>().join("\n")
    }

    /// Reads "name=value" lines; unknown or broken ones are skipped.
    pub fn load_text(&self, text: &str) {
        for line in text.lines() {
            if let Some((name, value)) = line.split_once('=')
                && let Some(i) = KNOBS.iter().position(|k| k.name == name.trim())
                && let Ok(value) = value.trim().parse::<f32>()
            {
                self.set_knob(i, value);
            }
        }
    }
}

/// The samples of a 16-bit mono WAV, -1 to 1.
fn wav_samples(wav: &[u8]) -> Vec<f32> {
    let mut at = 12;
    while at + 8 <= wav.len() {
        let len = u32::from_le_bytes([wav[at + 4], wav[at + 5], wav[at + 6], wav[at + 7]]) as usize;
        if &wav[at..at + 4] == b"data" {
            let data = &wav[at + 8..(at + 8 + len).min(wav.len())];
            return data.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        }
        at += 8 + len + (len & 1);
    }
    Vec::new()
}

/// A clip read at a fractional position, between samples.
fn sample_at(clip: &[f32], pos: f32) -> f32 {
    let i = pos as usize;
    match (clip.get(i), clip.get(i + 1)) {
        (Some(a), Some(b)) => a + (b - a) * pos.fract(),
        (Some(a), None) => *a,
        _ => 0.0,
    }
}

/// A seek playing: where in the clip, the clip time its steps still cover, and the fade-out.
struct Seek {
    pos: f32,
    left: f32,
    fade: f32,
}

/// The synthesizer on the audio thread; `fill` is the generator's callback.
pub struct DriveSynth {
    state: Arc<DriveState>,
    rate: f32,
    /// 0 stopped .. 1 at full speed.
    speed: f32,
    phase: f32,
    whine_phase: f32,
    wobble_phase: f32,
    noise: u32,
    hum_noise: f32,
    /// The clips, the single steps ringing (clip positions), the seek playing, and the
    /// output samples since the last step.
    step_clip: Vec<f32>,
    seek_clip: Vec<f32>,
    singles: Vec<f32>,
    seek: Option<Seek>,
    since_step: f32,
}

impl DriveSynth {
    pub fn new(state: Arc<DriveState>, rate: f32) -> Self {
        DriveSynth {
            state,
            rate,
            speed: 0.0,
            phase: 0.0,
            whine_phase: 0.0,
            wobble_phase: 0.0,
            noise: 0x1234_5678,
            hum_noise: 0.0,
            step_clip: wav_samples(STEP_WAV),
            seek_clip: wav_samples(SEEK_WAV),
            singles: Vec::with_capacity(VOICES),
            seek: None,
            since_step: f32::MAX,
        }
    }

    fn white(&mut self) -> f32 {
        // xorshift: cheap, no allocation, good enough for noise.
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        (self.noise as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    /// Fills a mono buffer.
    pub fn fill(&mut self, buffer: &mut [f32]) {
        let s = &self.state;
        let k = |i| s.knob(i);
        let (pitch, hum, whine, spin_up) = (k(PITCH), k(HUM) / 100.0, k(WHINE) / 100.0, k(SPIN_UP) / 1000.0);
        let tick = k(TICK) / 100.0 * CLIP_GAIN;
        let motor_on = s.motor_on.load(Relaxed);
        let steps = s.steps.swap(0, Relaxed);
        let dt = 1.0 / self.rate;
        // The motor speeds up over the spin-up time and runs down a little slower.
        let accel = dt / spin_up.max(0.01);
        self.start_steps(steps);
        // Clip samples per output sample: the clips are 48 kHz, the device may differ.
        let advance = CLIP_RATE / self.rate;
        for out in buffer.iter_mut() {
            self.speed = if motor_on { (self.speed + accel).min(1.0) } else { (self.speed - accel * 0.6).max(0.0) };
            // Motor: a hum that rises with the speed, rough with filtered noise, swelling once
            // per turn of the disk (300 rpm, 5 Hz), and a thin whine above it.
            let f = pitch * (0.35 + 0.65 * self.speed);
            self.phase = (self.phase + f * dt).fract();
            self.whine_phase = (self.whine_phase + f * 17.0 * dt).fract();
            self.wobble_phase = (self.wobble_phase + 5.0 * self.speed * dt).fract();
            let white = self.white();
            self.hum_noise += (white - self.hum_noise) * 0.05;
            let wobble = 1.0 + 0.25 * (TAU * self.wobble_phase).sin();
            let body = (TAU * self.phase).sin() * 0.6 + (TAU * 2.0 * self.phase).sin() * 0.25 + self.hum_noise * 0.8;
            let motor = self.speed * (hum * body * wobble + whine * 0.3 * (TAU * self.whine_phase).sin());

            // Head steps: the clips.
            self.since_step += 1.0;
            let head = self.head_sample(advance);

            *out = motor + tick * head;
        }
    }

    /// Steps the emulator made: several at once, or one close after the last, are a seek (the
    /// seek clip, started or carried on); a step on its own plays the single-step clip.
    fn start_steps(&mut self, steps: u32) {
        if steps == 0 {
            return;
        }
        let close = self.since_step <= SEEK_GAP_MS / 1000.0 * self.rate;
        self.since_step = 0.0;
        let covers = steps as f32 * SEEK_STEP_MS / 1000.0 * CLIP_RATE;
        match self.seek.as_mut() {
            Some(seek) if close && seek.fade >= 1.0 => seek.left += covers,
            _ if steps > 1 || close => self.seek = Some(Seek { pos: 0.0, left: covers, fade: 1.0 }),
            _ => {
                if self.singles.len() == VOICES {
                    self.singles.remove(0);
                }
                self.singles.push(0.0);
            }
        }
    }

    /// The head's next output sample: the single steps summed, plus the seek.
    fn head_sample(&mut self, advance: f32) -> f32 {
        let mut out = 0.0;
        for pos in self.singles.iter_mut() {
            out += sample_at(&self.step_clip, *pos);
            *pos += advance;
        }
        let len = self.step_clip.len() as f32;
        self.singles.retain(|&pos| pos < len);
        let clip = &self.seek_clip;
        if let Some(seek) = self.seek.as_mut() {
            let ms = CLIP_RATE / 1000.0;
            let (from, to, cross) = (LOOP_FROM_MS * ms, LOOP_TO_MS * ms, LOOP_FADE_MS * ms);
            let mut v = sample_at(clip, seek.pos);
            // Longer than the clip: the steady part loops, crossfaded into its start.
            let looping = seek.pos + seek.left + SEEK_FADE_MS * ms > clip.len() as f32;
            if looping && seek.pos >= to - cross {
                let x = (seek.pos - (to - cross)) / cross;
                v = v * (1.0 - x) + sample_at(clip, seek.pos - (to - from)) * x;
            }
            out += v * (seek.fade * TAU / 4.0).sin().powi(2);
            seek.pos += advance;
            if looping && seek.pos >= to {
                seek.pos -= to - from;
            }
            seek.left -= advance;
            // The steps are covered: a cos^2 fade-out.
            if seek.left <= 0.0 {
                seek.fade -= advance / (SEEK_FADE_MS * ms);
            }
            if seek.fade <= 0.0 || seek.pos >= clip.len() as f32 {
                self.seek = None;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(buffer: &[f32]) -> f32 {
        buffer.iter().map(|s| s * s).sum::<f32>() / buffer.len() as f32
    }

    #[test]
    fn silent_when_idle_hum_when_the_motor_runs_ticks_for_steps() {
        let state = DriveState::new();
        let mut synth = DriveSynth::new(state.clone(), 48_000.0);
        let mut buffer = vec![0.0; 4800];
        synth.fill(&mut buffer);
        assert_eq!(energy(&buffer), 0.0, "idle drive makes sound");

        state.report(true, 0);
        for _ in 0..10 {
            synth.fill(&mut buffer);
        }
        let motor = energy(&buffer);
        assert!(motor > 1e-4, "no motor hum: {motor}");

        state.report(false, 0);
        for _ in 0..30 {
            synth.fill(&mut buffer);
        }
        assert!(energy(&buffer) < motor / 100.0, "the motor did not run down");

        state.report(false, 3);
        synth.fill(&mut buffer);
        assert!(energy(&buffer) > 1e-4, "no step ticks");
    }

    #[test]
    fn the_clips_load_and_a_long_seek_loops_then_fades_out() {
        let state = DriveState::new();
        let mut synth = DriveSynth::new(state.clone(), 44_100.0);
        assert_eq!((synth.step_clip.len(), synth.seek_clip.len()), (2880, 37929));
        // A single step plays the single-step clip.
        state.report(false, 1);
        synth.fill(&mut vec![0.0; 441]);
        assert_eq!((synth.singles.len(), synth.seek.is_some()), (1, false));
        // 100 steps (1.22 s, then a 40 ms fade) outlast the 0.79 s clip: still playing after 1 s,
        // silent from 1.3 s.
        let mut synth = DriveSynth::new(state.clone(), 44_100.0);
        state.report(false, 100);
        let mut second = vec![0.0; 44_100];
        synth.fill(&mut second);
        assert!(synth.seek.is_some(), "the seek stopped at the end of the clip");
        assert!(energy(&second[40_000..]) > 1e-5);
        let mut after = vec![0.0; 17_640];
        synth.fill(&mut after);
        assert!(synth.seek.is_none());
        assert_eq!(energy(&after[13_230..]), 0.0);
    }

    #[test]
    fn knobs_survive_a_save_and_load_and_stay_in_range() {
        let state = DriveState::new();
        state.set_knob(PITCH, 90.0);
        state.set_knob(TICK, 1000.0);
        let text = state.save_text();
        let other = DriveState::new();
        other.load_text(&text);
        assert_eq!(other.knob(PITCH), 90.0);
        assert_eq!(other.knob(TICK), 100.0);
    }
}
