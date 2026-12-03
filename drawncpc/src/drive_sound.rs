//! The sound of the CPC 6128's 3-inch drive, made in code (no free recording exists): the motor's
//! hum and whine spinning up and down, a tick for every head step, and a soft rustle while the
//! disk is read. The emulator reports what the drive does; the sound runs on the audio thread.
//! Every part has a setting, tuned by ear against the real drive.

use crate::i18n::n_;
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
pub const KNOBS: [Knob; 10] = [
    Knob { name: n_("Motor pitch"), unit: "Hz", min: 40.0, max: 250.0, step: 1.0, default: 110.0 },
    Knob { name: n_("Motor hum"), unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 20.0 },
    Knob { name: n_("Motor whine"), unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 6.0 },
    Knob { name: n_("Spin-up"), unit: "ms", min: 50.0, max: 1500.0, step: 10.0, default: 430.0 },
    Knob { name: n_("Step tick"), unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 40.0 },
    Knob { name: n_("Tick tone"), unit: "Hz", min: 300.0, max: 5000.0, step: 10.0, default: 350.0 },
    Knob { name: n_("Tick brass"), unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 55.0 },
    Knob { name: n_("Tick length"), unit: "ms", min: 1.0, max: 30.0, step: 0.5, default: 20.0 },
    Knob { name: n_("Step rate"), unit: "ms", min: 2.0, max: 30.0, step: 1.0, default: 12.0 },
    Knob { name: n_("Read rustle"), unit: "%", min: 0.0, max: 100.0, step: 1.0, default: 6.0 },
];

const PITCH: usize = 0;
const HUM: usize = 1;
const WHINE: usize = 2;
const SPIN_UP: usize = 3;
const TICK: usize = 4;
const TICK_TONE: usize = 5;
const TICK_BRASS: usize = 6;
const TICK_LENGTH: usize = 7;
const STEP_RATE: usize = 8;
const RUSTLE: usize = 9;

/// What the drive does and how it sounds, shared between the frame loop and the audio thread.
pub struct DriveState {
    motor_on: AtomicBool,
    reading: AtomicBool,
    steps: AtomicU32,
    knobs: [AtomicU32; KNOBS.len()],
}

impl DriveState {
    pub fn new() -> Arc<Self> {
        Arc::new(DriveState {
            motor_on: AtomicBool::new(false),
            reading: AtomicBool::new(false),
            steps: AtomicU32::new(0),
            knobs: std::array::from_fn(|i| AtomicU32::new(KNOBS[i].default.to_bits())),
        })
    }

    /// Once per emulator step: the motor, whether the disk is read, the head steps made.
    pub fn report(&self, motor_on: bool, reading: bool, steps: u32) {
        self.motor_on.store(motor_on, Relaxed);
        self.reading.store(reading, Relaxed);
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
    /// Ticks still to play, and samples until the next one may start.
    pending_steps: u32,
    until_next_step: f32,
    tick_env: f32,
    tick_phase: f32,
    /// The step's low thump under the tick.
    thump_phase: f32,
    /// The brass note's attack, 0 .. 1.
    brass_attack: f32,
    rustle: f32,
    rustle_low: f32,
    rustle_band: f32,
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
            pending_steps: 0,
            until_next_step: 0.0,
            tick_env: 0.0,
            tick_phase: 0.0,
            thump_phase: 0.0,
            brass_attack: 0.0,
            rustle: 0.0,
            rustle_low: 0.0,
            rustle_band: 0.0,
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
        let (tick, tick_tone, tick_length) = (k(TICK) / 100.0, k(TICK_TONE), k(TICK_LENGTH) / 1000.0);
        let (step_rate, rustle_level) = (k(STEP_RATE) / 1000.0, k(RUSTLE) / 100.0);
        let brass = k(TICK_BRASS) / 100.0;
        // Brass harmonics stay under half the sample rate (no aliasing on high tones).
        let harmonics = ((self.rate * 0.5 / tick_tone) as usize).clamp(1, 8);
        // About 3 ms to blow the note up.
        let brass_rise = 1.0 / (self.rate * 0.003);
        let motor_on = s.motor_on.load(Relaxed);
        let reading = s.reading.load(Relaxed);
        self.pending_steps += s.steps.swap(0, Relaxed);
        let dt = 1.0 / self.rate;
        // The motor speeds up over the spin-up time and runs down a little slower.
        let accel = dt / spin_up.max(0.01);
        let tick_decay = (-dt / tick_length.max(0.0005)).exp();
        let rustle_target = if reading { 1.0 } else { 0.0 };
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

            // Head steps: one tick each, spaced by the step rate, so a long seek ticks in a row.
            self.until_next_step -= 1.0;
            if self.pending_steps > 0 && self.until_next_step <= 0.0 {
                self.pending_steps -= 1;
                self.until_next_step = step_rate * self.rate;
                self.tick_env = 1.0;
                self.tick_phase = 0.0;
                self.thump_phase = 0.0;
                self.brass_attack = 0.0;
            }
            self.tick_phase = (self.tick_phase + tick_tone * dt).fract();
            self.thump_phase = (self.thump_phase + 245.0 * dt).fract();
            // A tone, a 245 Hz thump and noise; 0.31 keeps the peak of the plain tick.
            let click = self.tick_env * ((TAU * self.tick_phase).sin() * 0.7 + (TAU * self.thump_phase).sin() * 0.7 + white * 2.5) * 0.31;
            // A brass note at the tick tone on top: its harmonics fall off as 1/n, and the upper
            // ones fade first as the note dies, as a trumpet's do.
            let mut horn = 0.0;
            if brass > 0.0 && self.tick_env > 1e-4 {
                self.brass_attack = (self.brass_attack + brass_rise).min(1.0);
                let env = self.tick_env * self.brass_attack;
                let fade = env.sqrt();
                let mut weight = 1.0;
                for n in 1..=harmonics {
                    let n = n as f32;
                    horn += weight / n * (TAU * n * self.tick_phase).sin();
                    weight *= fade;
                }
                horn *= env * 0.5;
            }
            self.tick_env *= tick_decay;

            // Reading: a soft band of noise while the controller works.
            self.rustle += (rustle_target - self.rustle) * 0.002;
            self.rustle_low += (white - self.rustle_low) * 0.02;
            self.rustle_band += ((white - self.rustle_low) - self.rustle_band) * 0.25;
            let read = self.rustle * rustle_level * self.rustle_band * 0.485;

            *out = motor + tick * (click + brass * horn) + read;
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

        state.report(true, false, 0);
        for _ in 0..10 {
            synth.fill(&mut buffer);
        }
        let motor = energy(&buffer);
        assert!(motor > 1e-4, "no motor hum: {motor}");

        state.report(false, false, 0);
        for _ in 0..30 {
            synth.fill(&mut buffer);
        }
        assert!(energy(&buffer) < motor / 100.0, "the motor did not run down");

        state.report(false, false, 3);
        synth.fill(&mut buffer);
        assert!(energy(&buffer) > 1e-4, "no step ticks");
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
