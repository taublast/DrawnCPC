//! The sound of the CPC 6128's 3-inch drive, made in code (no free recording exists): the motor's
//! hum and whine spinning up and down, and a knock for every head step. A real drive makes no
//! sound of its own while it reads: a load is heard as the spin and the steps between tracks.
//! The emulator reports what the drive does; the sound runs on the audio thread. The step is a
//! model fitted to a recording of a real 6128 drive; the other parts are tuned by ear.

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

/// The settings, in the order of the sound: the motor first, then the head, then reading.
pub const KNOBS: [Knob; 6] = [
    Knob { name: "Motor pitch", unit: "Hz", min: 40.0, max: 250.0, step: 1.0, default: 110.0 },
    Knob { name: "Motor hum", unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 35.0 },
    Knob { name: "Motor whine", unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 12.0 },
    Knob { name: "Spin-up", unit: "ms", min: 50.0, max: 1500.0, step: 10.0, default: 350.0 },
    Knob { name: "Head step", unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 100.0 },
    Knob { name: "Step rate", unit: "ms", min: 2.0, max: 30.0, step: 0.25, default: 12.25 },
];

const PITCH: usize = 0;
const HUM: usize = 1;
const WHINE: usize = 2;
const SPIN_UP: usize = 3;
const STEP: usize = 4;
const STEP_RATE: usize = 5;

/// A head step, fitted to a healthy 6128 drive: the stepper tooth hits and bounces once (time in
/// ms, strength), each hit ringing the drive's body at a set of modes (Hz, strength, decay in ms).
/// A step on its own is a dry knock; inside a seek the stepper buzzes at the step rate, so a step
/// that follows another within `SEEK_MS` rings with the seek's modes. The modes below `THUMP_HZ`
/// ring the same way at every step, the higher ones vary a little from step to step.
const HITS: [(f32, f32); 2] = [(0.0, 1.0), (2.4, 0.45)];
const SINGLE_MODES: [(f32, f32, f32); 41] = [
    (110.0, 0.06, 30.0), (152.0, 0.086, 30.0), (265.0, 0.047, 30.0), (288.0, 0.063, 30.0),
    (312.0, 0.079, 30.0), (338.0, 0.096, 30.0), (366.0, 0.128, 30.0), (396.0, 0.1, 30.0),
    (504.0, 0.154, 26.0), (546.0, 0.154, 26.0), (591.0, 0.129, 26.0), (641.0, 0.131, 26.0),
    (694.0, 0.189, 26.0), (752.0, 0.188, 26.0), (814.0, 0.142, 26.0), (882.0, 0.145, 26.0),
    (956.0, 0.191, 26.0), (1036.0, 0.281, 26.0), (1122.0, 0.102, 26.0), (1216.0, 0.094, 22.0),
    (1317.0, 0.095, 22.0), (1427.0, 0.11, 22.0), (1546.0, 0.114, 22.0), (1674.0, 0.096, 22.0),
    (1814.0, 0.128, 22.0), (1965.0, 0.106, 22.0), (2129.0, 0.068, 22.0), (2307.0, 0.215, 22.0),
    (2499.0, 0.078, 22.0), (2707.0, 0.322, 22.0), (2933.0, 0.221, 22.0), (3178.0, 0.901, 16.0),
    (3443.0, 0.287, 16.0), (3730.0, 0.269, 16.0), (4041.0, 1.0, 16.0), (4378.0, 0.067, 16.0),
    (5138.0, 0.06, 16.0), (5566.0, 0.115, 16.0), (6030.0, 0.16, 16.0), (7668.0, 0.22, 16.0),
    (9000.0, 0.198, 16.0),
];
const SEEK_MODES: [(f32, f32, f32); 32] = [
    (140.0, 0.526, 24.0), (152.0, 0.846, 24.0), (245.0, 0.447, 24.0), (312.0, 0.045, 24.0),
    (465.0, 0.499, 20.0), (504.0, 0.282, 20.0), (591.0, 0.677, 20.0), (641.0, 0.644, 20.0),
    (752.0, 0.187, 20.0), (1036.0, 0.387, 20.0), (1122.0, 0.157, 20.0), (1216.0, 0.074, 16.0),
    (1317.0, 0.103, 16.0), (1427.0, 0.96, 16.0), (1546.0, 0.493, 16.0), (1674.0, 0.395, 16.0),
    (1814.0, 0.768, 16.0), (1965.0, 0.13, 16.0), (2129.0, 0.098, 16.0), (2307.0, 1.0, 16.0),
    (2707.0, 0.57, 16.0), (3178.0, 0.509, 12.0), (3443.0, 0.067, 12.0), (3730.0, 0.256, 12.0),
    (4041.0, 0.308, 12.0), (4378.0, 0.302, 12.0), (4743.0, 0.047, 12.0), (5138.0, 0.14, 12.0),
    (5566.0, 0.28, 12.0), (6030.0, 0.441, 12.0), (7668.0, 0.261, 12.0), (9000.0, 0.212, 12.0),
];
const THUMP_HZ: f32 = 800.0;
const SEEK_MS: f32 = 30.0;
/// A step lasts 100 ms; a few variants of each, picked at random, so a seek never sounds looped.
const STEP_MS: f32 = 100.0;
const VARIANTS: usize = 8;
/// Steps ringing at once: a seek's tails (100 ms) overlap the next steps (about 12 ms apart).
const VOICES: usize = 16;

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

/// Cheap random numbers: no allocation, good enough for noise and variation.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    /// -1 to 1.
    fn white(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }

    /// A normal draw with spread `sd` (Box-Muller).
    fn normal(&mut self, sd: f32) -> f32 {
        let u = self.next().max(1e-7);
        sd * (-2.0 * u.ln()).sqrt() * (TAU * self.next()).cos()
    }
}

/// One head step at `rate` ringing `modes`, peak 0.5 (-6 dBFS), its hits and higher modes varied a
/// little by `noise`.
fn head_step(rate: f32, modes: &[(f32, f32, f32)], noise: &mut Noise) -> Vec<f32> {
    let n = (STEP_MS / 1000.0 * rate) as usize;
    // What one hit rings.
    let mut ring = vec![0.0f32; n];
    for &(hz, amp, tau) in modes {
        let (hz, phase) = if hz < THUMP_HZ { (hz, 0.0) } else { (hz * (1.0 + noise.normal(0.004)), TAU * noise.next()) };
        let tau = tau / 1000.0;
        for (i, v) in ring.iter_mut().enumerate() {
            let t = i as f32 / rate;
            *v += amp * (-t / tau).exp() * (TAU * hz * t + phase).sin();
        }
    }
    // The hits, each ringing from where it lands.
    let mut step = vec![0.0f32; n];
    for &(ms, amp) in &HITS {
        let at = (ms * (1.0 + noise.normal(0.06)) / 1000.0 * rate) as usize;
        let amp = amp * (1.0 + noise.normal(0.06));
        for (v, r) in step.iter_mut().skip(at).zip(&ring) {
            *v += amp * r;
        }
    }
    // A second-order Butterworth high-pass at 130 Hz: no rumble at the step rate.
    let w = TAU * 130.0 / rate;
    let (cos, alpha) = (w.cos(), w.sin() / 2.0f32.sqrt());
    let a0 = 1.0 + alpha;
    let (b0, b1, a1, a2) = ((1.0 + cos) / 2.0 / a0, -(1.0 + cos) / a0, -2.0 * cos / a0, (1.0 - alpha) / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for v in step.iter_mut() {
        let y = b0 * *v + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, *v, y1, y);
        *v = y;
    }
    // Faded over the last 20 ms, then set to its peak.
    let fade = (0.020 * rate) as usize;
    for (k, v) in step.iter_mut().skip(n - fade).enumerate() {
        *v *= ((k as f32 / fade as f32) * TAU / 4.0).cos().powi(2);
    }
    let peak = step.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
    step.iter_mut().for_each(|v| *v *= 0.5 / peak);
    step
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
    noise: Noise,
    hum_noise: f32,
    /// Head steps made at the start (the single steps, then the seek's), and the steps ringing
    /// now: variant and sample.
    steps: Vec<Vec<f32>>,
    voices: Vec<(usize, usize)>,
    /// Steps still to play, and samples until the next one may start.
    pending_steps: u32,
    until_next_step: f32,
    /// Samples since the last step started.
    since_step: f32,
}

impl DriveSynth {
    pub fn new(state: Arc<DriveState>, rate: f32) -> Self {
        let mut noise = Noise(6128);
        let mut steps: Vec<Vec<f32>> = (0..VARIANTS).map(|_| head_step(rate, &SINGLE_MODES, &mut noise)).collect();
        steps.extend((0..VARIANTS).map(|_| head_step(rate, &SEEK_MODES, &mut noise)));
        DriveSynth {
            state,
            rate,
            speed: 0.0,
            phase: 0.0,
            whine_phase: 0.0,
            wobble_phase: 0.0,
            noise: Noise(0x1234_5678),
            hum_noise: 0.0,
            steps,
            voices: Vec::with_capacity(VOICES),
            pending_steps: 0,
            until_next_step: 0.0,
            since_step: f32::MAX,
        }
    }

    /// Fills a mono buffer.
    pub fn fill(&mut self, buffer: &mut [f32]) {
        let s = &self.state;
        let k = |i| s.knob(i);
        let (pitch, hum, whine, spin_up) = (k(PITCH), k(HUM) / 100.0, k(WHINE) / 100.0, k(SPIN_UP) / 1000.0);
        let (step_level, step_rate) = (k(STEP) / 100.0, k(STEP_RATE) / 1000.0);
        let motor_on = s.motor_on.load(Relaxed);
        self.pending_steps += s.steps.swap(0, Relaxed);
        let dt = 1.0 / self.rate;
        // The motor speeds up over the spin-up time and runs down a little slower.
        let accel = dt / spin_up.max(0.01);
        for out in buffer.iter_mut() {
            self.speed = if motor_on { (self.speed + accel).min(1.0) } else { (self.speed - accel * 0.6).max(0.0) };
            // Motor: a hum that rises with the speed, rough with filtered noise, swelling once
            // per turn of the disk (300 rpm, 5 Hz), and a thin whine above it.
            let f = pitch * (0.35 + 0.65 * self.speed);
            self.phase = (self.phase + f * dt).fract();
            self.whine_phase = (self.whine_phase + f * 17.0 * dt).fract();
            self.wobble_phase = (self.wobble_phase + 5.0 * self.speed * dt).fract();
            let white = self.noise.white();
            self.hum_noise += (white - self.hum_noise) * 0.05;
            let wobble = 1.0 + 0.25 * (TAU * self.wobble_phase).sin();
            let body = (TAU * self.phase).sin() * 0.6 + (TAU * 2.0 * self.phase).sin() * 0.25 + self.hum_noise * 0.8;
            let motor = self.speed * (hum * body * wobble + whine * 0.3 * (TAU * self.whine_phase).sin());
            // Head steps: one knock each, spaced by the step rate; a seek's knocks ring on together.
            self.until_next_step -= 1.0;
            self.since_step += 1.0;
            if self.pending_steps > 0 && self.until_next_step <= 0.0 {
                self.pending_steps -= 1;
                self.until_next_step = step_rate * self.rate;
                if self.voices.len() == VOICES {
                    self.voices.remove(0);
                }
                let seek = self.since_step <= SEEK_MS / 1000.0 * self.rate;
                self.since_step = 0.0;
                let variant = (self.noise.next() * VARIANTS as f32) as usize % VARIANTS + if seek { VARIANTS } else { 0 };
                self.voices.push((variant, 0));
            }
            let mut knock = 0.0;
            for (variant, at) in self.voices.iter_mut() {
                knock += self.steps[*variant][*at];
                *at += 1;
            }
            let steps = &self.steps;
            self.voices.retain(|&(variant, at)| at < steps[variant].len());
            *out = motor + step_level * knock;
        }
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
    fn a_head_step_is_a_100_ms_knock_at_minus_6_db_and_a_seek_sums_its_tails() {
        let mut noise = Noise(1);
        let step = head_step(48_000.0, &SINGLE_MODES, &mut noise);
        assert_eq!(step.len(), 4800);
        let peak = step.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 0.5).abs() < 1e-4, "peak {peak}");
        // Most of the energy is in the first 20 ms, the end is faded to silence.
        let (head, tail) = (energy(&step[..960]), energy(&step[3840..]));
        assert!(head > tail * 30.0, "head {head} tail {tail}");
        assert!(step[4799].abs() < 1e-3);
        // Ten steps 12 ms apart ring on together: louder than one step alone over the seek.
        let state = DriveState::new();
        let mut synth = DriveSynth::new(state.clone(), 48_000.0);
        let mut one = vec![0.0; 9600];
        state.report(false, 1);
        synth.fill(&mut one);
        let mut seek = vec![0.0; 9600];
        state.report(false, 10);
        synth.fill(&mut seek);
        assert!(energy(&seek) > energy(&one) * 5.0);
    }

    #[test]
    fn a_seek_starts_with_a_single_step_and_goes_on_with_seek_steps() {
        let state = DriveState::new();
        let mut synth = DriveSynth::new(state.clone(), 48_000.0);
        state.report(false, 2);
        synth.fill(&mut vec![0.0; 1200]);
        let kinds: Vec<bool> = synth.voices.iter().map(|&(variant, _)| variant >= VARIANTS).collect();
        assert_eq!(kinds, [false, true]);
        // A step 50 ms after the last one is a single step again.
        synth.fill(&mut vec![0.0; 2400]);
        state.report(false, 1);
        synth.fill(&mut vec![0.0; 10]);
        assert!(synth.voices.last().is_some_and(|&(variant, _)| variant < VARIANTS));
    }

    #[test]
    fn knobs_survive_a_save_and_load_and_stay_in_range() {
        let state = DriveState::new();
        state.set_knob(PITCH, 90.0);
        state.set_knob(STEP, 1000.0);
        let text = state.save_text();
        let other = DriveState::new();
        other.load_text(&text);
        assert_eq!(other.knob(PITCH), 90.0);
        assert_eq!(other.knob(STEP), 100.0);
    }
}
