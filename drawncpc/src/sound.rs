//! The app's sound through the drawnui-audio add-on: the CPC sound chip as a stream the emulator
//! fills, the drive sound as a generator, each switchable, the drive's settings kept on disk.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use drawnui_audio::{Audio, AudioGenerator, AudioStream, Layout};
use drawncpc_core::AudioSink;

use crate::drive_sound::{DriveState, DriveSynth};
use crate::ym::Tune;

/// The chip's level in the mix, leaving room for the drive.
const CHIP_VOLUME: f32 = 0.6;

/// The drive sound's volume until the user moves its slider, in %.
const DRIVE_VOLUME: f32 = 10.0;

pub struct Sound {
    audio: Option<Audio>,
    chip: Option<AudioStream>,
    rate: Option<f32>,
    pub drive: Arc<DriveState>,
    drive_voice: Option<AudioGenerator>,
    pub chip_on: bool,
    /// The CPC sound's volume, 0 to 100 %.
    pub chip_volume: f32,
    pub drive_on: bool,
    /// The drive sound's volume, 0 to 100 %.
    pub drive_volume: f32,
    file: Option<PathBuf>,
    /// The chip's queue after the last frame's steps, to see whether the device takes samples.
    queued_after: f32,
    /// The .YM tune playing (the tune player), rendered on the sound thread; the CPC is muted
    /// meanwhile.
    tune: Arc<Mutex<Option<Tune>>>,
    tune_voice: Option<AudioGenerator>,
}

impl Sound {
    /// `audio` `None`: no sound device, the emulator runs silent. `file`: where the settings live.
    pub fn new(audio: Option<Audio>, file: Option<PathBuf>) -> Self {
        let drive = DriveState::new();
        let tune = Arc::new(Mutex::new(None::<Tune>));
        let mut sound = Sound { audio, chip: None, rate: None, drive: drive.clone(), drive_voice: None, chip_on: true, chip_volume: 100.0, drive_on: true, drive_volume: DRIVE_VOLUME, file, queued_after: 0.0, tune: tune.clone(), tune_voice: None };
        if let Some(audio) = &sound.audio {
            let rate = audio.sample_rate() as f32;
            let chip = audio.stream(Layout::Mono, 100);
            chip.set_volume(CHIP_VOLUME);
            let mut synth = DriveSynth::new(drive, rate);
            sound.drive_voice = Some(audio.generator(Layout::Mono, move |buffer| synth.fill(buffer)));
            sound.tune_voice = Some(audio.generator(Layout::Mono, move |buffer| match tune.lock().ok().as_deref_mut().and_then(Option::as_mut) {
                Some(tune) => tune.fill(buffer),
                None => buffer.fill(0.0),
            }));
            (sound.rate, sound.chip) = (Some(rate), Some(chip));
        }
        if let Some(text) = sound.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) {
            sound.load(&text);
        }
        sound.apply();
        sound
    }

    fn load(&mut self, text: &str) {
        for line in text.lines() {
            match line.split_once('=') {
                Some(("CPC sound", v)) => self.chip_on = v.trim() != "0",
                Some(("CPC volume", v)) => self.chip_volume = v.trim().parse::<f32>().map_or(100.0, |v| v.clamp(0.0, 100.0)),
                Some(("Drive sound", v)) => self.drive_on = v.trim() != "0",
                Some(("Drive volume", v)) => self.drive_volume = v.trim().parse::<f32>().map_or(DRIVE_VOLUME, |v| v.clamp(0.0, 100.0)),
                _ => {}
            }
        }
        self.drive.load_text(text);
    }

    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let text = format!("CPC sound={}\nCPC volume={}\nDrive sound={}\nDrive volume={}\n{}", self.chip_on as u8, self.chip_volume, self.drive_on as u8, self.drive_volume, self.drive.save_text());
        let _ = std::fs::write(file, text);
    }

    /// The switches onto the voices; the CPC is silent while a tune plays.
    fn apply(&self) {
        let tune = self.tune.lock().is_ok_and(|t| t.is_some());
        if let Some(chip) = &self.chip {
            chip.set_volume(if self.chip_on && !tune { CHIP_VOLUME * self.chip_volume / 100.0 } else { 0.0 });
        }
        if let Some(voice) = &self.drive_voice {
            voice.set_volume(if self.drive_on { self.drive_volume / 100.0 } else { 0.0 });
        }
    }

    /// The rate tunes are rendered at: the sound device's.
    pub fn rate(&self) -> u32 {
        self.rate.map_or(44_100, |r| r as u32)
    }

    /// The tune to play (`None`: none, the CPC is heard again).
    pub fn set_tune(&self, tune: Option<Tune>) {
        if let Ok(mut now) = self.tune.lock() {
            *now = tune;
        }
        self.apply();
    }

    /// `act` on the tune playing, if there is one.
    pub fn with_tune<R>(&self, act: impl FnOnce(&mut Tune) -> R) -> Option<R> {
        self.tune.lock().ok()?.as_mut().map(act)
    }

    pub fn set_chip_on(&mut self, on: bool) {
        self.chip_on = on;
        self.apply();
        self.save();
    }

    pub fn set_drive_on(&mut self, on: bool) {
        self.drive_on = on;
        self.apply();
        self.save();
    }

    pub fn set_chip_volume(&mut self, volume: f32) {
        self.chip_volume = volume;
        self.apply();
        self.save();
    }

    pub fn set_drive_volume(&mut self, volume: f32) {
        self.drive_volume = volume;
        self.apply();
        self.save();
    }

    pub fn set_paused(&self, paused: bool) {
        if let Some(audio) = &self.audio {
            audio.set_paused(paused);
        }
    }

    /// The emulator steps of this frame, one more or less to keep the chip's queue between 40 and
    /// 90 ms: the sound card's clock leads while it plays, so the sound neither breaks up nor lags.
    /// A device that takes no samples (paused, stalled, a test output) never holds the CPC back:
    /// it then runs on the frame clock alone.
    pub fn pace(&self, steps: u32) -> u32 {
        let Some(queued) = self.queued_ms() else { return steps };
        let pulling = queued + 0.5 < self.queued_after;
        match () {
            _ if queued > 90.0 && pulling && steps > 0 => steps - 1,
            _ if queued < 40.0 => steps + 1,
            _ => steps,
        }
    }

    /// After the frame's steps: the queue to compare the next frame with.
    pub fn stepped(&mut self) {
        self.queued_after = self.queued_ms().unwrap_or(0.0);
    }

    fn queued_ms(&self) -> Option<f32> {
        if !self.audio.as_ref()?.is_running() {
            return None;
        }
        self.chip.as_ref().map(|c| c.queued_ms())
    }

    /// The sink the emulator writes the chip's samples into.
    pub fn sink(&self) -> ChipSink<'_> {
        ChipSink { stream: self.chip.as_ref(), rate: self.rate }
    }

    #[cfg(test)]
    pub fn audio(&self) -> Option<&Audio> {
        self.audio.as_ref()
    }
}

pub struct ChipSink<'a> {
    stream: Option<&'a AudioStream>,
    rate: Option<f32>,
}

impl AudioSink for ChipSink<'_> {
    fn get_sample_rate(&self) -> Option<f32> {
        self.rate
    }
    fn play_audio(&self) {}
    fn pause_audio(&self) {}
    fn add_sample(&self, sample: f32) {
        if let Some(stream) = self.stream {
            stream.push(sample);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_volumes_are_kept_and_read_back() {
        let file = std::env::temp_dir().join(format!("drawncpc-sound-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        assert_eq!(Sound::new(None, Some(file.clone())).drive_volume, DRIVE_VOLUME);
        Sound::new(None, Some(file.clone())).set_drive_volume(40.0);
        Sound::new(None, Some(file.clone())).set_chip_volume(70.0);
        let again = Sound::new(None, Some(file.clone()));
        assert_eq!((again.drive_volume, again.chip_volume), (40.0, 70.0));
        assert!(again.drive_on);
        let _ = std::fs::remove_file(&file);
    }
}
