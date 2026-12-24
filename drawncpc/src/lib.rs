//! DrawnCPC: an Amstrad CPC 6128 emulator on DrawnUI for Rust: drawncpc-core runs the machine, this
//! crate shows its screen, feeds it the keyboard and plays its sound with the drive's.

mod basic;
mod cpc_keyboard;
mod debugger;
mod disk_start;
mod drive_sound;
mod helpers;
mod hexedit;
mod memmap;
mod i18n;
mod joystick;
mod keys;
#[cfg(all(feature = "links", not(target_os = "emscripten")))]
pub mod links;
mod menu;
mod music;
mod screen;
mod remote;
mod settings;
mod software;
mod sound;
mod tools;
mod tune;
mod typing;
mod update;
mod whatsnew;
#[cfg(target_os = "emscripten")]
mod web_pick;
mod ym;
mod zip;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod shaker;

use crate::i18n::{tr, trf};
use std::path::PathBuf;

use drawnui::prelude::*;
use drawnui::skia::{AlphaType, ColorType, Data, ImageInfo, images};
use drawncpc_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};
use drawncpc_core::system::{CpcModel, CrtcType, DiskDrives, SystemConfig};
use drawncpc_core::system::memory::RomSlot;
use drawnui_audio::Audio;
use drawncpc_core::{Driver, VideoSink};
use joystick::Joystick;
use menu::{Action, MenuState};
use screen::{KeyInput, Screen};
use sound::Sound;
use tune::TuneState;
use typing::{LineRecorder, Recent, Typer};

// The CPC 6128 system ROMs. © Amstrad, who allow them to be shipped with emulators.
const OS_ROM: &[u8] = include_bytes!("../roms/cpc6128_os.bin");
const BASIC_ROM: &[u8] = include_bytes!("../roms/cpc6128_basic.bin");
const AMSDOS_ROM: &[u8] = include_bytes!("../roms/cpc6128_amsdos.bin");
// The French 6128's: its own OS (AZERTY keyboard, accented characters) and BASIC; the same AMSDOS.
const FR_OS_ROM: &[u8] = include_bytes!("../roms/cpc6128_fr_os.bin");
const FR_BASIC_ROM: &[u8] = include_bytes!("../roms/cpc6128_fr_basic.bin");
const OS_464_ROM: &[u8] = include_bytes!("../roms/cpc464_os.bin");
const BASIC_464_ROM: &[u8] = include_bytes!("../roms/cpc464_basic.bin");
const FR_OS_464_ROM: &[u8] = include_bytes!("../roms/cpc464_fr_os.bin");
const FR_BASIC_464_ROM: &[u8] = include_bytes!("../roms/cpc464_fr_basic.bin");

/// The emulator runs in steps of one PAL frame (20 ms).
const STEP_US: f64 = 20_000.0;
/// At most this much emulated time per drawn frame: after a stall the machine slows, never races.
const MAX_CATCH_UP_US: f64 = 100_000.0;
/// A key stays down for at least this much emulated time: the CPC firmware scans the keyboard once
/// per frame (and wants it twice for a new key), so a quicker tap would never be seen.
const MIN_HOLD_US: f64 = 40_000.0;
/// Emulator steps from a reset to BASIC's Ready, with room (the 6128 needs about 1.5 s).
/// The browser has no Insert disk yet, so no autostart there.
#[cfg_attr(target_os = "emscripten", allow(dead_code))]
const BOOT_STEPS: u32 = 110;

const BAR: u32 = 0xFF1A1D27;
/// The drive LED, as on the 6128: a dim red glow while idle, bright red while the disk is read.
const LED_IDLE: u32 = 0xFF3A0B0B;
const LED_LIT: u32 = 0xFFFF3B2E;
const TEXT_DIM: u32 = 0xFF9AA1B5;
const BAR_HEIGHT: f32 = 48.0;

thread_local! {
    /// The CRTC type the settings chose.
    static CRTC: std::cell::Cell<CrtcType> = const { std::cell::Cell::new(CrtcType::Type0) };
}

/// The CPC of the model in use (`typing::model`): its OS and BASIC ROMs, AMSDOS; the chosen CRTC. A
/// 464 has 64 KB and one drive, as with the DDI-1 disk interface (which brought AMSDOS).
fn config() -> SystemConfig {
    let mut config = SystemConfig::default();
    config.crtc = CRTC.get();
    if typing::model().is_464() {
        config.model = CpcModel::Cpc464;
        config.disk_drives = DiskDrives::One;
    }
    let (os, basic) = typing::model().roms();
    config.roms.insert(RomSlot::Lower, os.to_vec());
    config.roms.insert(RomSlot::Upper(0), basic.to_vec());
    config.roms.insert(RomSlot::Upper(7), AMSDOS_ROM.to_vec());
    config
}

/// Keeps the last finished frame for the screen.
#[derive(Default)]
struct Video {
    frame: Vec<u8>,
    fresh: bool,
}

impl VideoSink for Video {
    fn draw_frame(&mut self, buffer: &[u8]) {
        let len = SCREEN_BUFFER_WIDTH * SCREEN_BUFFER_HEIGHT * 4;
        self.frame.clear();
        self.frame.extend_from_slice(&buffer[..len]);
        self.fresh = true;
    }
}

#[derive(Clone)]
pub struct Disk {
    pub image: Vec<u8>,
    pub path: PathBuf,
}

struct Held {
    key: &'static str,
    /// Emulated time since the press.
    age_us: f64,
    /// Let go, waiting for `MIN_HOLD_US`.
    released: bool,
}

/// A key that typed a character: the CPC key that types the same character, and whether the CPC's
/// Shift goes with it (`"` is Shift+2 on the CPC whatever the PC needs for it).
struct Typed {
    code: InputKey,
    key: &'static str,
    shift: bool,
    /// Pressed on the CPC: it waits until the CPC's Shift is as the character needs.
    pressed: bool,
    /// Let go on the PC; kept while the CPC key is still down (its shortest hold).
    up: bool,
}

pub struct App {
    driver: Driver,
    video: Video,
    pending_us: f64,
    /// The time the frames' rounding to whole refreshes left out (`refresh_us`).
    drift_us: f64,
    /// CPC keys held now, to release them all when the screen loses the keyboard.
    held: Vec<Held>,
    /// A Shift key is down on the PC.
    host_shift: bool,
    /// The joystick inputs a drag on the screen holds now (`screen::STICK_*`).
    stick: u8,
    /// Keys held that type characters, newest last: the newest decides the CPC's Shift.
    typed: Vec<Typed>,
    disk: Option<Disk>,
    /// The tape in the cassette deck; it plays whenever the CPC runs the motor.
    tape: Option<Disk>,
    /// The tape was put in after the disk: the top bar, Start and the LED are the tape's.
    tape_active: bool,
    /// The top bar's text as last shown (the tape's progress changes it while it plays).
    status_shown: String,
    /// The disk in drive A is music by its source's list (From Internet sets it for the next disk).
    disk_music: bool,
    next_disk_music: bool,
    /// The disks that came from titles listed as music, kept in the data folder (`music-disks.txt`).
    music_disks: helpers::MusicDisks,
    /// A music disk waiting for the program that plays it to load (`helpers`).
    helper_swap: Option<helpers::Swap>,
    /// The tune player's screen (`music`).
    music: music::Music,
    focused_once: bool,
    screen: Handle<Screen>,
    menu: MenuState,
    /// Command lines typed into the CPC from the menus.
    typer: Typer,
    /// The line the user is typing, and the lines typed before.
    recorder: LineRecorder,
    recent: Recent,
    /// File > Recent: the disks and tapes put in last.
    recent_media: RecentMedia,
    /// The name File > Recent shows for the next disk or tape put in (From Internet sets it).
    next_name: Option<String>,
    /// The address that starts the next disk or tape put in, when From Internet's Play put it in.
    next_link: Option<String>,
    /// The address that starts the disk or tape put in last (File > Copy link to this title).
    media_link: Option<String>,
    led: Handle<SkiaShape>,
    led_lit: bool,
    sound: Sound,
    tune: TuneState,
    joystick: Joystick,
    /// The PC keys of the CPC's special keys and of the menu bar (Settings > Keyboard).
    keymap: keys::KeyMap,
    settings: settings::Settings,
    /// The CPC's keyboard drawn under its screen, and what the pointer does on it.
    keyboard_view: Handle<SkiaLayout>,
    keyboard_button: Handle<SkiaShape>,
    reset_button: Handle<SkiaShape>,
    /// The CPC alone on the screen: the top bar and the CPC's keyboard hidden, the window or the
    /// browser fullscreen.
    pub fullscreen: bool,
    /// How long the button that leaves fullscreen still shows, in ms: a mouse move or a touch
    /// brings it for a moment (a phone has no Esc).
    fullscreen_exit_ms: f32,
    keyboard_height: f32,
    drawn_keys: cpc_keyboard::DrawnKeys,
    /// The Insert disk dialog, open on a thread of its own: the app keeps running while it is
    /// open (the menu that asked closes, the CPC goes on), and its answer comes here.
    #[cfg(not(target_os = "emscripten"))]
    disk_dialog: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,
    /// Where the disk last put in drive A is noted, to put it back at the next start.
    last_disk_file: Option<PathBuf>,
    /// The tuning panel's drive test: milliseconds into its three-second round.
    drive_test: Option<f32>,
    /// Emulated time since the disk in drive A was last checked for writes (`keep_written_disk`).
    disk_check_us: f64,
    /// Disk files backed up before their first write by the CPC (`<name>.dsk.bak`), this run.
    backed_up: Vec<PathBuf>,
    /// Freeze and the monitor screens.
    tools: tools::Tools,
    /// A newer release offered (desktop).
    update: update::Update,
    whats_new: whatsnew::WhatsNew,
    /// The CPC, with the tool screens over it.
    shell: Handle<SkiaShell>,
    /// The debugger screens' state.
    debugger: debugger::Debugger,
    /// The Software screens: the sources and their titles.
    software: software::Software,
    /// The window is in the background (phones): no sound.
    hidden: bool,
    /// The language picked in Settings ("": the system's), and where it is kept.
    pub language: &'static str,
    language_file: Option<PathBuf>,
    /// The window is built again before the next frame (a new language).
    rebuild: bool,
    /// What holds the window's content, built again on a new language.
    root: Handle<SkiaLayout>,
    /// Tools > Screenshot: the folder the desktop saves them in.
    pub screenshots: Screenshots,
}

/// Where screenshots go (desktop): the folder picked the first time, kept in a file.
#[derive(Default)]
pub struct Screenshots {
    pub folder: Option<PathBuf>,
    file: Option<PathBuf>,
    /// The folder dialog open now, and the picture waiting for its folder (none: Change folder…).
    #[cfg(not(target_os = "emscripten"))]
    pick: Option<(std::sync::mpsc::Receiver<Option<PathBuf>>, Option<Vec<u8>>)>,
}

impl App {
    /// `data`: the folder the recent lines and the sound settings are kept in (`None`: nothing is
    /// kept); `audio`: the sound output (`None`: silent).
    fn new(disk: Option<Disk>, data: Option<PathBuf>, audio: Option<Audio>) -> Self {
        // The browser keeps the settings, the typed lines and File > Recent (with its images) only:
        // its other disks have no paths to come back to, and its pictures load from addresses.
        let files = if cfg!(target_os = "emscripten") { None } else { data.clone() };
        // The CPC model comes first: it picks the ROMs and the keyboard.
        // Before anything below writes there: an earlier user is known by the files already kept.
        let whats_new = whatsnew::WhatsNew::load(data.as_deref());
        let keymap = keys::KeyMap::load(data.as_ref().map(|d| d.join("keys.txt")));
        typing::set_model(keymap.model);
        CRTC.set(keymap.crtc);
        let mut app = App {
            driver: Driver::with_config(config()),
            video: Video::default(),
            pending_us: 0.0,
            drift_us: 0.0,
            held: Vec::new(),
            host_shift: false,
            stick: 0,
            typed: Vec::new(),
            disk,
            tape: None,
            tape_active: false,
            status_shown: String::new(),
            disk_music: false,
            next_disk_music: false,
            music_disks: helpers::MusicDisks::load(files.as_ref().map(|d| d.join("music-disks.txt"))),
            helper_swap: None,
            music: music::Music::default(),
            focused_once: false,
            screen: Handle::default(),
            menu: MenuState::default(),
            typer: Typer::default(),
            recorder: LineRecorder::default(),
            recent: Recent::load(data.as_ref().map(|d| d.join("recent.txt"))),
            recent_media: RecentMedia::load(
                data.as_ref().map(|d| d.join("recent-media.txt")),
                data.as_ref().filter(|_| cfg!(target_os = "emscripten")).map(|d| d.join("recent")),
            ),
            next_name: None,
            next_link: None,
            media_link: None,
            led: Handle::default(),
            led_lit: false,
            sound: Sound::new(audio, data.as_ref().map(|d| d.join("sound.txt"))),
            tune: TuneState::default(),
            joystick: Joystick::load(data.as_ref().map(|d| d.join("joystick.txt"))),
            keymap,
            settings: settings::Settings::default(),
            keyboard_view: Handle::default(),
            keyboard_button: Handle::default(),
            reset_button: Handle::default(),
            fullscreen: false,
            fullscreen_exit_ms: 0.0,
            keyboard_height: 0.0,
            drawn_keys: cpc_keyboard::DrawnKeys::default(),
            last_disk_file: files.as_ref().map(|d| d.join("last-disk.txt")),
            #[cfg(not(target_os = "emscripten"))]
            disk_dialog: None,
            drive_test: None,
            disk_check_us: 0.0,
            backed_up: Vec::new(),
            tools: tools::Tools::default(),
            update: update::Update::default(),
            whats_new,
            shell: Handle::default(),
            debugger: debugger::Debugger::default(),
            software: software::Software::load(files).with_favorites(data.as_deref()),
            hidden: false,
            language: "",
            language_file: data.as_ref().map(|d| d.join("language.txt")),
            rebuild: false,
            root: Handle::default(),
            screenshots: Screenshots::default(),
        };
        // The language comes before the window is built: every text is made in it.
        let saved = app.language_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        app.language = i18n::LANGUAGES.iter().map(|(code, _)| *code).find(|code| *code == saved.trim()).unwrap_or("");
        i18n::set(app.language);
        if !cfg!(target_os = "emscripten") {
            app.screenshots.file = data.as_ref().map(|d| d.join("screenshot-folder.txt"));
            app.screenshots.folder = app.screenshots.file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| PathBuf::from(t.trim())).filter(|f| !f.as_os_str().is_empty());
        }
        // No disk asked for on the command line: the one in drive A last time, if it is still there.
        if app.disk.is_none() {
            app.disk = app.last_disk_file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|path| {
                let path = PathBuf::from(path.trim());
                std::fs::read(&path).ok().map(|image| Disk { image, path })
            });
        }
        app.insert_disk();
        // A disk From Internet put in last time keeps its link.
        app.media_link = app.disk.as_ref().and_then(|d| app.recent_media.link(&d.path));
        // File > Recent's first entry: the disk in drive A, from before Recent was kept.
        if app.recent_media.items.is_empty()
            && let Some(disk) = &app.disk
        {
            let name = disk.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            app.recent_media.add(&disk.path.clone(), &name);
        }
        app
    }

    fn insert_disk(&mut self) {
        if let Some(disk) = &self.disk {
            self.driver.load_disk(0, disk.image.clone(), disk.path.clone());
            if let Some(file) = &self.last_disk_file {
                if let Some(folder) = file.parent() {
                    let _ = std::fs::create_dir_all(folder);
                }
                let _ = std::fs::write(file, disk.path.to_string_lossy().as_bytes());
            }
        }
    }

    /// The top bar's line: what was put in last, the disk in drive A or the tape and how far it
    /// has played.
    fn disk_text(&self) -> String {
        if let Some(tape) = self.tape.as_ref().filter(|_| self.tape_active) {
            let name = tape.path.file_stem().map(|n| n.to_string_lossy()).unwrap_or_default();
            let at = (self.driver.tape_progress().unwrap_or(0.0) * 100.0) as u32;
            return trf("Tape: {name} · {at}%", &[("name", &short_name(&name)), ("at", &at.to_string())]);
        }
        match &self.disk {
            Some(disk) => trf("Drive A: {name}", &[("name", &short_name(&disk.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()))]),
            None => tr("Drive A: empty").into(),
        }
    }

    pub(crate) fn has_tape(&self) -> bool {
        self.tape.is_some()
    }

    pub(crate) fn tape_active(&self) -> bool {
        self.tape_active && self.tape.is_some()
    }

    fn insert_tape(&mut self) {
        match &self.tape {
            Some(tape) => {
                let _ = self.driver.insert_tape(&tape.image);
            }
            None => self.driver.eject_tape(),
        }
    }

    fn release_all(&mut self) {
        for held in self.held.drain(..) {
            self.driver.release_key(held.key);
        }
        self.typed.clear();
        self.host_shift = false;
    }

    /// The joystick follows a drag on the screen: inputs it now holds go down, those it let go
    /// come up; a tap is one shot of fire (held its shortest time).
    fn steer(&mut self, stick: u8, tap_fire: bool) {
        const INPUTS: [(u8, &str); 5] = [
            (screen::STICK_UP, "JoystickUp"),
            (screen::STICK_DOWN, "JoystickDown"),
            (screen::STICK_LEFT, "JoystickLeft"),
            (screen::STICK_RIGHT, "JoystickRight"),
            (screen::STICK_FIRE, "JoystickFire1"),
        ];
        for (bit, key) in INPUTS {
            match (self.stick & bit != 0, stick & bit != 0) {
                (false, true) => self.press(key),
                (true, false) => self.release(key),
                _ => {}
            }
        }
        self.stick = stick;
        if tap_fire && stick & screen::STICK_FIRE == 0 {
            self.press("JoystickFire1");
            self.release("JoystickFire1");
        }
    }

    /// A CPC key goes down (or stays down if it was being let go).
    fn press(&mut self, key: &'static str) {
        match self.held.iter_mut().find(|h| h.key == key) {
            Some(held) => held.released = false,
            None => {
                self.held.push(Held { key, age_us: 0.0, released: false });
                self.driver.press_key(key);
            }
        }
    }

    /// A CPC key is let go: at once when it was down long enough to be seen, else after its
    /// shortest hold.
    fn release(&mut self, key: &'static str) {
        let Some(i) = self.held.iter().position(|h| h.key == key) else { return };
        if self.held[i].age_us >= MIN_HOLD_US {
            self.held.remove(i);
            self.driver.release_key(key);
        } else {
            self.held[i].released = true;
        }
    }

    /// The CPC's Shift: what the newest key typing a character needs, else the PC's Shift. A
    /// character's key goes down only once the CPC's Shift is as it needs and has been for a step
    /// (Shift may still be in its shortest hold): `:` typed with the PC's Shift must not reach the
    /// CPC as Shift+: (`*`).
    fn sync_shift(&mut self) {
        let held = &self.held;
        self.typed.retain(|t| !(t.up && t.pressed) || held.iter().any(|h| h.key == t.key));
        let want = self.typed.last().map_or(self.host_shift, |t| t.shift);
        let down = self.held.iter().any(|h| h.key == "Shift" && !h.released);
        if want && !down {
            self.press("Shift");
        } else if !want && down {
            self.release("Shift");
        }
        // The firmware reads the keyboard once a frame: a Shift change must be seen in a scan of
        // its own before the key, or Shift+: still reads `*`. Keys wait for the next step then.
        if want != down {
            return;
        }
        let shift_now = self.held.iter().any(|h| h.key == "Shift");
        for i in 0..self.typed.len() {
            let t = &self.typed[i];
            if !t.pressed && t.shift == shift_now {
                let (key, up) = (t.key, t.up);
                self.typed[i].pressed = true;
                self.press(key);
                if up {
                    self.release(key);
                }
            }
        }
    }

    /// A key typed on the CPC: a line ended with Enter goes to Recent.
    fn record(&mut self, key: &'static str, shift: bool) {
        if let Some(line) = self.recorder.key(key, shift) {
            self.recent.add(&line);
        }
    }

    /// The CPC stands still: frozen (Debug > Hard Pause) or behind another screen. The Debug
    /// screens watch it run and stop it themselves (breakpoints, steps, Hard Pause).
    fn halted(&self) -> bool {
        self.tools.frozen || !(self.tools.route.is_empty() || tools::is_tool_route(&self.tools.route))
    }

    /// No sound while the CPC is frozen or the app is in the background.
    fn apply_paused(&self) {
        self.sound.set_paused(self.tools.frozen || self.hidden);
    }

    pub(crate) fn has_disk(&self) -> bool {
        self.disk.is_some()
    }

    /// Types what starts the disk in drive A (`disk_start`).
    /// Switches the joystick off; true when it was on.
    fn joystick_off(&mut self) -> bool {
        if !self.joystick.on {
            return false;
        }
        self.release_all();
        self.joystick.set_on(false);
        true
    }

    fn motor_on(&self) -> bool {
        self.driver.disk_motor_on()
    }

    fn shell(&self) -> ControlId {
        self.shell.into()
    }

    fn software_cache(&self) -> Option<PathBuf> {
        self.software.disks_folder_root()
    }

    /// `disk` into drive A with the CPC running on (a disk swap); `music`: its source lists it so.
    fn insert_only(&mut self, cx: &mut Cx, disk: Disk, music: bool) {
        self.disk = Some(disk);
        self.disk_music = music;
        self.insert_disk();
        show_disk(self, cx);
    }

    /// Power cycle: a fresh machine, the disk stays in the drive.
    /// Another CPC model: its ROMs and keyboard, from a reset.
    fn set_model(&mut self, model: typing::Model) {
        if self.keymap.model == model {
            return;
        }
        self.keymap.set_model(model);
        typing::set_model(model);
        self.release_all();
        self.reset();
    }

    /// Another CRTC chip, from a reset.
    fn set_crtc(&mut self, crtc: CrtcType) {
        if self.keymap.crtc == crtc {
            return;
        }
        self.keymap.set_crtc(crtc);
        CRTC.set(crtc);
        self.release_all();
        self.reset();
    }

    /// What the CPC wrote to the disk in drive A (SAVE, a high score, a format) becomes the disk's
    /// image, so a reset or a Recent keeps it; on the desktop it goes to the disk's file too, after a
    /// copy of the file as it was (`<name>.dsk.bak`, made once).
    fn keep_written_disk(&mut self) {
        let Some(image) = self.driver.take_written_disk(0) else { return };
        let Some(disk) = self.disk.as_mut() else { return };
        disk.image = image;
        #[cfg(not(target_os = "emscripten"))]
        if disk.path.is_file() {
            if !self.backed_up.contains(&disk.path) {
                let mut backup = disk.path.clone().into_os_string();
                backup.push(".bak");
                let backup = PathBuf::from(backup);
                if !backup.exists() {
                    let _ = std::fs::copy(&disk.path, &backup);
                }
                self.backed_up.push(disk.path.clone());
            }
            if let Err(error) = std::fs::write(&disk.path, &disk.image) {
                eprintln!("drawncpc: cannot write {}: {error}", disk.path.display());
            }
        }
    }

    /// The window was built again: the screens show everything anew.
    fn forget_shown(&mut self) {
        self.software.forget_shown();
        self.debugger.forget_shown();
        self.tools.forget_shown();
    }

    pub(crate) fn reset(&mut self) {
        self.keep_written_disk();
        self.held.clear();
        self.pending_us = 0.0;
        self.drift_us = 0.0;
        self.driver = Driver::with_config(config());
        self.insert_disk();
        self.insert_tape();
    }
}

/// One drawn frame: the keys that came in, then the emulated time that passed, then the newest
/// CPC frame onto the screen.
fn tick(app: &mut App, cx: &mut Cx, delta: f32) {
    update::first(app, cx);
    if std::mem::take(&mut app.rebuild) {
        cx.postpone_before_draw(rebuild);
        return;
    }
    #[cfg(not(target_os = "emscripten"))]
    screenshot_tick(app, cx);
    if !app.focused_once {
        app.focused_once = true;
        cx.focus(Some(app.screen));
    }
    // After the screen's first focus: What's new takes the keyboard from it.
    whatsnew::first(app, cx);
    #[cfg(not(target_os = "emscripten"))]
    disk_dialog_answer(app, cx);
    // The page's file input took the page focus: the keyboard goes back to the CPC screen.
    #[cfg(target_os = "emscripten")]
    if web_pick::closed() {
        cx.focus(Some(app.screen));
    }
    #[cfg(target_os = "emscripten")]
    if let Some((name, bytes)) = web_pick::take() {
        put_picked(app, cx, name, bytes);
    }
    let width = cx.canvas_size().width;
    let narrow = width < menu::NARROW;
    menu::set_narrow(app, cx, narrow);
    // The drawn keyboard keeps its proportions as the window's width changes.
    app.drawn_keys.compact = cpc_keyboard::compact_for(width);
    app.tools.dock_above = width < tools::DOCK_ABOVE_BELOW;
    let height = cpc_keyboard::height_for(width);
    let keys = if app.keymap.shown { height } else { 0.0 };
    tools::fit_dock_top(app, cx, cx.canvas_size().height - keys, width);
    if height != app.keyboard_height {
        app.keyboard_height = height;
        if let Some(mut view) = cx.get_mut(app.keyboard_view) {
            view.set_height_request(height);
        }
    }
    let joystick = app.joystick.on;
    let (keys, lost, stick, tap_fire) = match cx.get_mut(app.screen) {
        Some(mut screen) => {
            let screen = screen.control_mut();
            screen.joystick = joystick;
            let stick = if joystick { screen.stick } else { 0 };
            (std::mem::take(&mut screen.keys), std::mem::take(&mut screen.focus_lost), stick, std::mem::take(&mut screen.tap_fire) && joystick)
        }
        None => return,
    };
    if lost {
        app.release_all();
        app.stick = 0;
    }
    if !app.tools.frozen {
        app.steer(stick, tap_fire);
    }
    // The screenshot key, also while frozen; the CPC never gets it.
    // With Alt (Alt+S) only the press with Alt held is the screenshot's: the key alone stays the
    // CPC's, and its release reaches the CPC (nothing to release there).
    let (shot, alt) = (app.keymap.screenshot, app.keymap.screenshot_alt);
    let is_shot = |k: &KeyInput| match *k {
        KeyInput::Down(c, held) => Some(c) == shot && (held || !alt),
        KeyInput::Up(c) => Some(c) == shot && !alt,
        KeyInput::Text(_) => false,
    };
    let shot_pressed = keys.iter().any(|k| matches!(k, KeyInput::Down(..)) && is_shot(k));
    let keys: Vec<KeyInput> = keys.into_iter().filter(|k| !is_shot(k)).collect();
    if shot_pressed {
        screenshot(app, cx);
    }
    // Fullscreen: Esc leaves it, the CPC never gets that Esc (as in a browser's fullscreen).
    let keys: Vec<KeyInput> = if app.fullscreen {
        let escape = keys.iter().any(|k| matches!(k, KeyInput::Down("Escape", _)));
        if escape {
            set_fullscreen(app, cx, false);
        }
        keys.into_iter().filter(|k| !matches!(k, KeyInput::Down("Escape", _) | KeyInput::Up("Escape"))).collect()
    } else {
        keys
    };
    if app.fullscreen_exit_ms > 0.0 {
        app.fullscreen_exit_ms = (app.fullscreen_exit_ms - delta * 1000.0).max(0.0);
    }
    // Frozen: the CPC takes no keys and does not run.
    let keys = if app.tools.frozen { Vec::new() } else { keys };
    for (i, input) in keys.iter().enumerate() {
        match *input {
            // The menu key takes the keyboard to the menu bar.
            KeyInput::Down(code, _) if Some(code) == app.keymap.menu => menu::keys_to_bar(app, cx),
            KeyInput::Down(code, _) => key_down(app, code, keys.get(i + 1)),
            KeyInput::Up(code) => key_up(app, code),
            // Read with the key that typed it.
            KeyInput::Text(_) => {}
        }
    }
    app.sync_shift();

    let halted = app.halted();
    let run_us = if halted { 0.0 } else { refresh_us(delta, drawnui::display_refresh_rate(), &mut app.drift_us) };
    let mut steps = steps_due(&mut app.pending_us, run_us);
    if !halted {
        steps = app.sound.pace(steps);
    }
    let mut disk_busy = None;
    let mut breakpoint = false;
    for _ in 0..steps {
        if breakpoint {
            break;
        }
        let active;
        (breakpoint, active) = emulate_step(app);
        disk_busy = Some(disk_busy.unwrap_or(false) || active);
    }
    if !halted {
        app.sound.stepped();
    }
    // Once a second: what the CPC wrote to the disk is kept.
    app.disk_check_us += steps as f64 * STEP_US;
    if app.disk_check_us >= 1_000_000.0 {
        app.disk_check_us = 0.0;
        app.keep_written_disk();
    }
    if breakpoint {
        debugger::stopped(app, cx);
    }
    tools::tick(app, cx);
    software::tick(app, cx);
    helpers::tick(app, cx);
    music::tick(app, cx);
    // The tape's progress in the top bar while one is in the deck.
    if app.tape.is_some() {
        show_disk(app, cx);
    }

    // The LED: lit with the disk's commands, and while the tape put in last plays.
    let tape_on = app.tape_active() && app.driver.tape_motor_on();
    if let Some(busy) = disk_busy.map(|busy| busy || tape_on)
        && busy != app.led_lit
    {
        app.led_lit = busy;
        if let Some(mut led) = cx.get_mut(app.led) {
            led.set_background_color(Color::new(if busy { LED_LIT } else { LED_IDLE }));
            led.set_shadows(if busy { vec![led_glow()] } else { Vec::new() });
        }
    }

    // Tools > Curved screen, Pixel smoothing or Settings changed the look.
    if let Some(mut screen) = cx.get_mut(app.screen)
        && (screen.control_mut().smooth, screen.control_mut().curved) != (app.keymap.smooth, app.keymap.curved)
    {
        screen.control_mut().smooth = app.keymap.smooth;
        screen.control_mut().curved = app.keymap.curved;
        screen.mark(Dirty::DRAW);
    }
    if std::mem::take(&mut app.video.fresh) {
        let info = ImageInfo::new(
            (SCREEN_BUFFER_WIDTH as i32, SCREEN_BUFFER_HEIGHT as i32),
            ColorType::RGBA8888,
            AlphaType::Unpremul,
            None,
        );
        if let Some(image) = images::raster_from_data(&info, Data::new_copy(&app.video.frame), SCREEN_BUFFER_WIDTH * 4)
            && let Some(mut screen) = cx.get_mut(app.screen)
        {
            screen.control_mut().frame = Some(image);
            screen.mark(Dirty::DRAW);
        }
    }
}

/// The CPC time a frame runs, in µs: the frame's gap as whole refreshes of the screen, so the
/// CPC frames fall into the screen's rhythm (one every refresh at 50 Hz, every other at 100 Hz,
/// five in six at 60 Hz, always the same pattern) instead of following the frame clock's jitter.
/// A gap that is not near a whole number of refreshes runs as it is. `drift_us` keeps what the
/// rounding left out: past three refreshes (a rate that is not the screen's, say before the
/// browser measured it) the CPC catches up with the clock.
fn refresh_us(delta: f32, hz: f32, drift_us: &mut f64) -> f64 {
    let gap = delta as f64 * 1_000_000.0;
    let period = 1_000_000.0 / hz.max(1.0) as f64;
    let refreshes = (gap / period).round();
    if refreshes < 1.0 || (gap / period - refreshes).abs() >= 0.15 {
        return gap;
    }
    let mut run = refreshes * period;
    *drift_us += gap - run;
    if drift_us.abs() > 3.0 * period {
        run += std::mem::take(drift_us);
    }
    run
}

/// The 20 ms steps due once `run_us` more passed; the rest waits in `pending_us`.
fn steps_due(pending_us: &mut f64, run_us: f64) -> u32 {
    *pending_us = (*pending_us + run_us).min(MAX_CATCH_UP_US);
    // Half a µs of slack: a period like 60 Hz's adds up to 20 ms with a rounding error, which
    // must not move a CPC frame to the next refresh.
    let steps = ((*pending_us + 0.5) / STEP_US) as u32;
    *pending_us -= steps as f64 * STEP_US;
    steps
}

/// One 20 ms emulator step: the typed keys, the CPC, the drive, the keys held. Returns whether a
/// breakpoint stopped it and whether the drive ran a command.
fn emulate_step(app: &mut App) -> (bool, bool) {
    app.typer.step(&mut app.driver);
    let mut sink = app.sound.sink();
    let breakpoint = app.driver.step(STEP_US as usize, &mut app.video, &mut sink);
    // Lit for a frame in which the controller ran a command: it flickers with the commands as
    // the real LED does. Taken every step, so a command never lights the next frame too.
    let active = app.driver.take_disk_activity();
    report_drive(app, active);
    for held in &mut app.held {
        held.age_us += STEP_US;
    }
    let driver = &mut app.driver;
    app.held.retain(|h| {
        let up = h.released && h.age_us >= MIN_HOLD_US;
        if up {
            driver.release_key(h.key);
        }
        !up
    });
    app.sync_shift();
    (breakpoint, active)
}

/// Opens the Insert disk dialog on its own thread; one at a time.
#[cfg(not(target_os = "emscripten"))]
fn open_disk_dialog(app: &mut App) {
    if app.disk_dialog.is_some() {
        return;
    }
    let (answer, answers) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let picked = rfd::FileDialog::new()
            .set_title(tr("Insert a disk or a tape"))
            .add_filter(tr("CPC disk or tape image"), &["dsk", "cdt", "tzx"])
            .add_filter(tr("CPC disk image"), &["dsk"])
            .add_filter(tr("CPC tape image"), &["cdt", "tzx"])
            .pick_file();
        let _ = answer.send(picked);
    });
    app.disk_dialog = Some(answers);
}

/// The dialog answered: the picked disk goes into drive A.
#[cfg(not(target_os = "emscripten"))]
fn disk_dialog_answer(app: &mut App, cx: &mut Cx) {
    let Some(answers) = &app.disk_dialog else { return };
    let picked = match answers.try_recv() {
        Ok(picked) => picked,
        Err(std::sync::mpsc::TryRecvError::Empty) => return,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => None,
    };
    app.disk_dialog = None;
    let Some(path) = picked else { return };
    let tape = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cdt") || x.eq_ignore_ascii_case("tzx"));
    match std::fs::read(&path) {
        Ok(image) if tape => insert_in_deck(app, cx, Disk { image, path }),
        Ok(image) => insert_in_drive(app, cx, Disk { image, path }),
        Err(error) => eprintln!("drawncpc: cannot read {}: {error}", path.display()),
    }
}

/// File > Save disk as: the disk in drive A, with what the CPC wrote to it, saved as a .dsk file
/// (the desktop asks where; the browser downloads it).
fn save_disk(app: &mut App) {
    app.keep_written_disk();
    let Some(disk) = &app.disk else { return };
    let stem = disk.path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "disk".into());
    save_file(format!("{stem}.dsk"), disk.image.clone());
}

/// Tools > Screenshot (and its key): the CPC's picture as a PNG, the app around it left out.
/// The browser downloads it; the desktop saves it in the screenshots folder, asked for the first
/// time.
fn screenshot(app: &mut App, cx: &mut Cx) {
    let (width, height, pixels) = if app.keymap.screenshot_doubled {
        (SCREEN_BUFFER_WIDTH, SCREEN_BUFFER_HEIGHT, app.video.frame[..SCREEN_BUFFER_WIDTH * SCREEN_BUFFER_HEIGHT * 4].to_vec())
    } else {
        cpc_pixels(&app.video.frame)
    };
    let info = ImageInfo::new((width as i32, height as i32), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let Some(png) = images::raster_from_data(&info, Data::new_copy(&pixels), width * 4)
        .and_then(|image| image.encode(None, drawnui::skia::EncodedImageFormat::PNG, None))
    else {
        return;
    };
    let png = png.as_bytes().to_vec();
    #[cfg(target_os = "emscripten")]
    {
        let _ = cx;
        save_file("DrawnCPC.png".into(), png);
    }
    #[cfg(not(target_os = "emscripten"))]
    match app.screenshots.folder.clone().filter(|f| f.is_dir()) {
        Some(folder) => save_screenshot(app, cx, &folder, &png),
        None => pick_screenshot_folder(app, Some(png)),
    }
}

/// The screen's picture (every CPC line drawn twice, a mode 1 pixel two wide) at the CPC's own
/// pixels: each line once, and half the width unless a line holds mode 2's thin pixels (two
/// neighbours that differ), which only the full width keeps. Gives width, height, RGBA.
pub(crate) fn cpc_pixels(frame: &[u8]) -> (usize, usize, Vec<u8>) {
    let (width, height) = (SCREEN_BUFFER_WIDTH, SCREEN_BUFFER_HEIGHT / 2);
    let line = |y: usize| &frame[y * 2 * width * 4..(y * 2 + 1) * width * 4];
    let thin = (0..height).any(|y| line(y).chunks_exact(8).any(|pair| pair[..4] != pair[4..]));
    let step = if thin { 1 } else { 2 };
    let mut pixels = Vec::with_capacity(width / step * height * 4);
    for y in 0..height {
        for pixel in line(y).chunks_exact(4 * step) {
            pixels.extend_from_slice(&pixel[..4]);
        }
    }
    (width / step, height, pixels)
}

/// `png` saved in `folder` under the next free name (DrawnCPC 1.png, DrawnCPC 2.png, …).
#[cfg(not(target_os = "emscripten"))]
fn save_screenshot(app: &App, cx: &mut Cx, folder: &std::path::Path, png: &[u8]) {
    let path = (1..).map(|n| folder.join(format!("DrawnCPC {n}.png"))).find(|p| !p.exists()).expect("a free name");
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match std::fs::write(&path, png) {
        Ok(()) => cx.show_toast(app.shell(), &trf("Saved {name}", &[("name", &name)]), 3000.0),
        Err(error) => cx.show_toast(app.shell(), &trf("The screenshot cannot be saved: {why}.", &[("why", &error.to_string())]), 6000.0),
    }
}

/// Asks for the screenshots folder (on a thread: the dialog would stop the CPC); `png` is saved
/// there once it is picked.
#[cfg(not(target_os = "emscripten"))]
pub(crate) fn pick_screenshot_folder(app: &mut App, png: Option<Vec<u8>>) {
    {
        if app.screenshots.pick.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let title = tr("Folder for screenshots");
        let start = app.screenshots.folder.clone();
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new().set_title(title);
            if let Some(start) = start {
                dialog = dialog.set_directory(start);
            }
            let _ = tx.send(dialog.pick_folder());
        });
        app.screenshots.pick = Some((rx, png));
    }
}

/// Every frame: the folder picked for screenshots is kept, and the waiting picture saved there.
#[cfg(not(target_os = "emscripten"))]
fn screenshot_tick(app: &mut App, cx: &mut Cx) {
    let Some(picked) = app.screenshots.pick.as_ref().and_then(|(rx, _)| rx.try_recv().ok()) else { return };
    let Some((_, png)) = app.screenshots.pick.take() else { return };
    let Some(folder) = picked else { return };
    if let Some(file) = &app.screenshots.file {
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(file, folder.to_string_lossy().as_bytes());
    }
    app.screenshots.folder = Some(folder.clone());
    if let Some(png) = png {
        save_screenshot(app, cx, &folder, &png);
    }
}

/// Settings > Language: `code` ("": the system's) is kept and the window speaks it from the next
/// frame.
pub(crate) fn set_language(app: &mut App, code: &'static str) {
    if app.language == code {
        return;
    }
    app.language = code;
    if let Some(file) = &app.language_file {
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(file, code);
    }
    let before = i18n::current();
    i18n::set(code);
    // "System" may be the language shown already: the window stays as it is.
    app.rebuild = i18n::current() != before;
}

/// The window built again in the new language, on the screen that was open (Settings).
fn rebuild(app: &mut App, cx: &mut Cx) {
    menu::window_unfocused(app, cx);
    let route = app.tools.route.clone();
    cx.clear_children(app.root);
    app.forget_shown();
    let content = content(app);
    cx.add_child(app.root, content);
    // The CPC's picture comes back at once, also while it is frozen.
    app.video.fresh = true;
    // The shell puts up its root page at its first layout: a route pushed before that is dropped.
    if !route.is_empty() {
        cx.after(app.root, 1.0, move |app: &mut App, cx| cx.go_to(app.shell, &route, false));
    }
}

/// `bytes` saved as a file named `name`: the desktop asks where; the browser downloads it.
pub(crate) fn save_file(name: String, bytes: Vec<u8>) {
    #[cfg(target_os = "emscripten")]
    web_pick::save(&name, &bytes);
    #[cfg(not(target_os = "emscripten"))]
    std::thread::spawn(move || {
        if let Some(path) = rfd::FileDialog::new().set_title("Save as").set_file_name(&name).save_file()
            && let Err(error) = std::fs::write(&path, &bytes)
        {
            eprintln!("drawncpc: cannot write {}: {error}", path.display());
        }
    });
}

/// A file picked in the browser: a disk or tape image, or a ZIP holding one.
#[cfg(target_os = "emscripten")]
fn put_picked(app: &mut App, cx: &mut Cx, name: String, bytes: Vec<u8>) {
    let path = PathBuf::from(&name);
    let tape = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cdt") || x.eq_ignore_ascii_case("tzx"));
    if tape {
        insert_in_deck(app, cx, Disk { image: bytes, path });
        return;
    }
    match software::disks_from(&bytes, None) {
        Ok(mut disks) if !disks.is_empty() => {
            let image = disks.remove(0).1;
            insert_in_drive(app, cx, Disk { image, path });
        }
        _ => match software::tape_from(&bytes) {
            Ok(image) => insert_in_deck(app, cx, Disk { image, path }),
            Err(_) => cx.show_toast(app.shell(), &trf("{name} is no disk or tape image DrawnCPC can read.", &[("name", &name)]), 6000.0),
        },
    }
}

/// A disk put in by hand (Insert, Recent): into drive A of the running CPC, as on the real
/// machine; the user types CAT or RUN, or presses the green Play.
pub(crate) fn insert_in_drive(app: &mut App, cx: &mut Cx, disk: Disk) {
    // The disk taken out keeps what the CPC wrote to it.
    app.keep_written_disk();
    remember(app, &disk);
    if std::mem::take(&mut app.next_disk_music) {
        app.music_disks.add(&disk.path);
    }
    app.disk_music = app.music_disks.has(&disk.path);
    app.disk = Some(disk);
    app.tape_active = false;
    app.helper_swap = None;
    app.insert_disk();
    show_disk(app, cx);
}

/// A tape put in by hand (Insert, Recent): into the deck of the running CPC; the user types
/// RUN" (after |TAPE), or presses the green Play.
pub(crate) fn insert_in_deck(app: &mut App, cx: &mut Cx, tape: Disk) {
    if let Err(why) = drawncpc_core::system::bus::tape::read_cdt(&tape.image) {
        app.next_link = None;
        cx.show_toast(app.shell(), &trf("This tape cannot be read: {why}.", &[("why", &why)]), 6000.0);
        return;
    }
    remember(app, &tape);
    app.tape = Some(tape);
    app.tape_active = true;
    app.insert_tape();
    show_disk(app, cx);
}

/// A disk the catalog's Play starts: reset, then what starts it typed once BASIC is ready.
pub(crate) fn put_in_drive(app: &mut App, cx: &mut Cx, disk: Disk) {
    // The disk taken out keeps what the CPC wrote to it.
    app.keep_written_disk();
    remember(app, &disk);
    let music = std::mem::take(&mut app.next_disk_music);
    if music {
        app.music_disks.add(&disk.path);
    }
    app.disk_music = app.music_disks.has(&disk.path);
    app.disk = Some(disk);
    app.tape_active = false;
    app.helper_swap = None;
    app.reset();
    show_disk(app, cx);
    start_disk(app, cx, true);
}

/// A tape the catalog's Play starts, as on a freshly switched on 6128: reset, then |TAPE and RUN"
/// typed once BASIC is ready, and a key for its "Press PLAY then any key".
pub(crate) fn put_in_deck(app: &mut App, cx: &mut Cx, tape: Disk) {
    if let Err(why) = drawncpc_core::system::bus::tape::read_cdt(&tape.image) {
        app.next_link = None;
        cx.show_toast(app.shell(), &trf("This tape cannot be read: {why}.", &[("why", &why)]), 6000.0);
        return;
    }
    remember(app, &tape);
    app.tape = Some(tape);
    app.tape_active = true;
    app.reset();
    show_disk(app, cx);
    app.typer.pause(BOOT_STEPS);
    start_tape(app);
}

/// Types what loads the tape's first program; the deck plays it when the CPC runs the motor.
pub(crate) fn start_tape(app: &mut App) {
    app.typer.type_line("|tape");
    app.typer.type_line("run\"");
    // "Press PLAY then any key:" is on the screen by then.
    app.typer.pause(25);
    app.typer.type_line("");
}

/// File > Recent keeps a disk or tape put in, under the name From Internet gave it, else its
/// file's.
fn remember(app: &mut App, media: &Disk) {
    let path = &media.path;
    let name = app.next_name.take().unwrap_or_else(|| path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
    app.media_link = app.next_link.take();
    app.recent_media.set_link(path, app.media_link.clone());
    app.recent_media.add(path, &name);
    app.recent_media.keep(path, &media.image);
}

/// File > Recent: a disk or tape put back in, as Insert does (green Play starts it). Its file, else
/// the copy kept this session (the browser has no disk folder).
fn open_recent(app: &mut App, cx: &mut Cx, path: PathBuf) {
    let image = std::fs::read(&path).ok().or_else(|| app.recent_media.kept(&path));
    let Some(image) = image else {
        app.recent_media.remove(&path);
        cx.show_toast(app.shell(), tr("That file is gone: it is off the Recent list."), 5000.0);
        return;
    };
    // It keeps its name on the list.
    app.next_name = app.recent_media.items.iter().find(|(p, _)| *p == path).map(|(_, n)| n.clone());
    app.next_link = app.recent_media.link(&path);
    let tape = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cdt") || x.eq_ignore_ascii_case("tzx"));
    if tape {
        insert_in_deck(app, cx, Disk { image, path });
    } else {
        insert_in_drive(app, cx, Disk { image, path });
    }
}

/// The disks and tapes put in last, newest first, with the names File > Recent shows; kept in a
/// file ("path<TAB>name" lines). In the browser their images are kept as files too (`store`): its
/// disks have no file to read again.
#[derive(Default)]
pub struct RecentMedia {
    pub items: Vec<(PathBuf, String)>,
    /// The address that starts each one taken from From Internet ("path<TAB>name<TAB>link").
    links: Vec<(PathBuf, String)>,
    file: Option<PathBuf>,
    /// The images of the ones put in this session, for where their file cannot be read again.
    images: Vec<(PathBuf, Vec<u8>)>,
    /// Where the images of the list are kept across sessions (the browser), one file each.
    store: Option<PathBuf>,
}

const RECENT_MEDIA_MAX: usize = 5;

impl RecentMedia {
    fn load(file: Option<PathBuf>, store: Option<PathBuf>) -> Self {
        let text = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let (mut items, mut links) = (Vec::new(), Vec::new());
        for line in text.lines().take(RECENT_MEDIA_MAX) {
            let mut parts = line.split('\t');
            let (Some(path), Some(name)) = (parts.next(), parts.next()) else { continue };
            items.push((PathBuf::from(path), name.to_owned()));
            if let Some(link) = parts.next().filter(|l| !l.is_empty()) {
                links.push((PathBuf::from(path), link.to_owned()));
            }
        }
        RecentMedia { items, links, file, images: Vec::new(), store }
    }

    /// The address that starts `path`, when it came from From Internet.
    pub fn link(&self, path: &std::path::Path) -> Option<String> {
        self.links.iter().find(|(p, _)| p == path).map(|(_, l)| l.clone())
    }

    /// Kept with `path` at its next `add`.
    fn set_link(&mut self, path: &std::path::Path, link: Option<String>) {
        self.links.retain(|(p, _)| p != path);
        if let Some(link) = link {
            self.links.push((path.to_owned(), link));
        }
    }

    /// The file `path`'s image is kept in, in the store.
    fn stored(&self, path: &std::path::Path) -> Option<PathBuf> {
        let name: String = path.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
        self.store.as_ref().map(|store| store.join(name))
    }

    /// Keeps the image of one on the list: for this session, and in the store.
    fn keep(&mut self, path: &std::path::Path, image: &[u8]) {
        self.images.retain(|(p, _)| p != path);
        self.images.insert(0, (path.to_owned(), image.to_vec()));
        let items = &self.items;
        self.images.retain(|(p, _)| items.iter().any(|(q, _)| q == p));
        if let Some(file) = self.stored(path) {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(file, image);
        }
    }

    fn kept(&self, path: &std::path::Path) -> Option<Vec<u8>> {
        self.images.iter().find(|(p, _)| p == path).map(|(_, image)| image.clone()).or_else(|| std::fs::read(self.stored(path)?).ok())
    }

    fn add(&mut self, path: &std::path::Path, name: &str) {
        self.items.retain(|(p, _)| p != path);
        self.items.insert(0, (path.to_owned(), name.to_owned()));
        self.items.truncate(RECENT_MEDIA_MAX);
        self.save();
    }

    fn remove(&mut self, path: &std::path::Path) {
        self.items.retain(|(p, _)| p != path);
        self.save();
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        if let Some(folder) = file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let text: String = self.items.iter().map(|(p, n)| format!("{}\t{n}\t{}\n", p.display(), self.link(p).unwrap_or_default())).collect();
        let _ = std::fs::write(file, text);
        // The images of ones off the list go.
        if let Some(store) = &self.store
            && let Ok(files) = std::fs::read_dir(store)
        {
            let keep: Vec<PathBuf> = self.items.iter().filter_map(|(p, _)| self.stored(p)).collect();
            for f in files.flatten() {
                if !keep.contains(&f.path()) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        }
    }
}

fn show_disk(app: &mut App, cx: &mut Cx) {
    let text = app.disk_text();
    if text == app.status_shown {
        return;
    }
    if let Some(mut label) = cx.get_mut(app.menu.status) {
        label.set_text(text.clone());
    }
    app.status_shown = text;
}

/// Start disk (the Tools menu, the toolbar's Play, From Internet's Play): the command that starts the disk in
/// drive A, typed once the CPC has booted (`after_boot`) or now; a disk of music with no program
/// starts the program that plays it (`helpers`).
pub(crate) fn start_disk(app: &mut App, cx: &mut Cx, after_boot: bool) {
    let Some(disk) = app.disk.clone() else { return };
    if let Some(helper) = helpers::helper_for(&disk.image, app.disk_music) {
        helpers::run(app, cx, helper, disk);
        return;
    }
    if let Some(line) = disk_start::start_line(&disk.image) {
        if after_boot {
            app.typer.type_line_after(&line, BOOT_STEPS);
        } else {
            app.typer.type_line(&line);
        }
    }
}

/// A PC key went down. The joystick's keys move the joystick. A key that types a character
/// (`next` is its text) presses the CPC key typing the same character, with the CPC's Shift as
/// that character needs: what the PC keyboard shows is what the CPC gets. Keys that type nothing
/// (Enter, the arrows, Ctrl, Escape, the numeric pad: the CPC's f0-f9) go by position.
fn key_down(app: &mut App, code: InputKey, next: Option<&KeyInput>) {
    if let Some(key) = app.joystick.map(code) {
        app.press(key);
        return;
    }
    // A PC key chosen for a CPC key (Settings > Keyboard) presses that key, whatever it types.
    if let Some(key) = app.keymap.chosen(code) {
        app.press(key);
        let shift = app.host_shift;
        app.record(key, shift);
        return;
    }
    // The CPC's Shift follows once every key of this frame is known (`sync_shift`).
    if matches!(code, "ShiftLeft" | "ShiftRight") {
        app.host_shift = true;
        return;
    }
    let typed = match next {
        // Keys by place (Settings > Keyboard): the CPC key in the same place, not the character.
        _ if app.keymap.by_place => None,
        Some(KeyInput::Text(text)) if !code.starts_with("Numpad") => {
            let mut chars = text.chars();
            chars.next().filter(|_| chars.next().is_none()).and_then(typing::key_of)
        }
        _ => None,
    };
    if let Some((key, shift)) = typed {
        app.typed.retain(|t| t.code != code);
        app.typed.push(Typed { code, key, shift, pressed: false, up: false });
        app.record(key, shift);
    } else if let Some(key) = keys::cpc_key(code) {
        app.press(key);
        let shift = app.host_shift;
        app.record(key, shift);
    }
}

fn key_up(app: &mut App, code: InputKey) {
    if let Some(key) = app.joystick.map(code) {
        app.release(key);
        return;
    }
    if let Some(key) = app.keymap.chosen(code) {
        app.release(key);
        return;
    }
    if matches!(code, "ShiftLeft" | "ShiftRight") {
        app.host_shift = false;
        return;
    }
    if let Some(t) = app.typed.iter_mut().find(|t| t.code == code && !t.up) {
        t.up = true;
        let (key, pressed) = (t.key, t.pressed);
        if pressed {
            app.release(key);
        }
    } else if let Some(key) = keys::cpc_key(code) {
        app.release(key);
    }
}

/// What the drive does goes to its sound; the tuning panel's test stands in, round after round
/// while the panel is open.
fn report_drive(app: &mut App, active: bool) {
    let motor = app.driver.disk_motor_on();
    let steps = app.driver.take_head_steps();
    match app.drive_test {
        Some(ms) => {
            let ms = ms + STEP_US as f32 / 1000.0;
            // A seek out over 40 tracks, reading, a seek back.
            let steps = if ms == 300.0 || ms == 1600.0 { 40 } else { 0 };
            app.sound.drive.report(true, (700.0..1500.0).contains(&ms), steps);
            app.drive_test = if ms < 3000.0 {
                Some(ms)
            } else {
                app.tune.popup.is_some().then_some(0.0)
            };
        }
        None => app.sound.drive.report(motor, active, steps),
    }
}

/// Runs what a menu line or its shortcut asks for; the keyboard is back on the CPC screen.
pub(crate) fn run_action(app: &mut App, cx: &mut Cx, action: Action) {
    match action {
        #[cfg(not(target_os = "emscripten"))]
        Action::InsertDisk => open_disk_dialog(app),
        Action::SaveDisk => save_disk(app),
        Action::CopyLink => {
            if let Some(link) = app.media_link.clone() {
                cx.set_clipboard(link);
                cx.show_toast(app.shell(), tr("Link copied: it opens DrawnCPC in the browser and starts this title."), 5000.0);
            }
        }
        #[cfg(target_os = "emscripten")]
        Action::InsertDisk => web_pick::open(),
        Action::Reset => app.reset(),
        Action::Screenshot => screenshot(app, cx),
        #[cfg(not(target_os = "emscripten"))]
        Action::Exit => {
            app.keep_written_disk();
            cx.close_app();
        }
        Action::Type(line) => {
            // A recent line used again moves to the top; the fixed commands stay out of the list.
            if app.recent.items.iter().any(|item| *item == line) {
                app.recent.add(&line);
            }
            app.typer.type_line(&line);
        }
        Action::Start(text) => app.typer.type_text(text),
        Action::OpenRecent(path) => open_recent(app, cx, path),
        // Start disk resets the CPC first: the program starts as on a machine just switched on,
        // shown on the Home screen.
        Action::StartDisk if app.tape_active() => {
            cx.pop_to_root(app.shell);
            app.reset();
            app.typer.pause(BOOT_STEPS);
            start_tape(app);
        }
        Action::StartDisk => {
            cx.pop_to_root(app.shell);
            app.reset();
            start_disk(app, cx, true);
        }
        Action::RewindTape => app.driver.rewind_tape(),
        Action::EjectTape => {
            app.tape = None;
            app.tape_active = false;
            app.driver.eject_tape();
            show_disk(app, cx);
        }
        Action::ClearRecent => app.recent.clear(),
        Action::Settings => settings::open(app, cx),
        Action::Help => settings::open_page(app, cx, "help"),
        Action::About => settings::open_page(app, cx, "about"),
        Action::ToggleKeyboard => {
            let shown = !app.keymap.shown;
            app.keymap.set_shown(shown);
        }
        Action::ToggleFullscreen => set_fullscreen(app, cx, !app.fullscreen),
        Action::ToggleSmooth => {
            let smooth = !app.keymap.smooth;
            app.keymap.set_smooth(smooth);
        }
        Action::ToggleCurved => {
            let curved = !app.keymap.curved;
            app.keymap.set_curved(curved);
        }
        Action::ToggleJoystick => {
            // Keys held now were pressed under the other places.
            app.release_all();
            let on = !app.joystick.on;
            app.joystick.set_on(on);
        }
        Action::ToggleFreeze => {
            let frozen = !app.tools.frozen;
            tools::set_frozen(app, cx, frozen);
        }
        Action::HexEditor => tools::open(app, cx, tools::View::Memory),
        Action::MemoryMap => tools::open(app, cx, tools::View::Map),
        Action::Software => software::open(app, cx),
        Action::Debugger => tools::open(app, cx, tools::View::Cpu),
        Action::Crtc => tools::open(app, cx, tools::View::Crtc),
        Action::GateArray => tools::open(app, cx, tools::View::GateArray),
        Action::Fdc => tools::open(app, cx, tools::View::Fdc),
        Action::StepInto => debugger::step(app, cx, debugger::Step::Into),
        Action::StepOver => debugger::step(app, cx, debugger::Step::Over),
        Action::StepOut => debugger::step(app, cx, debugger::Step::Out),
        Action::Disassemble => tools::open(app, cx, tools::View::Code),
        Action::Listing => tools::open(app, cx, tools::View::Listing),
    }
}

/// What screen readers call the CPC screen: where the keys go, and how the menus are reached.
fn screen_label(app: &App) -> String {
    match app.keymap.menu {
        Some(key) => trf("Amstrad CPC screen. Keys go to the CPC; {key} opens the menu", &[("key", &joystick::key_label(key))]),
        None => tr("Amstrad CPC screen. Keys go to the CPC").to_owned(),
    }
}

// While the keyboard shows: the same keyboard as an outline.
const KEYBOARD_OPEN_ICON: &str = "<svg viewBox='0 0 24 24'><g fill='none' stroke='#fff' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'><rect x='2.5' y='5.5' width='19' height='13' rx='2.5'/><path d='M6.5 9.5h.01M10 9.5h.01M14 9.5h.01M17.5 9.5h.01M8 14.5h8'/></g></svg>";

// Material Design "keyboard" (Apache 2.0), filled like the catalog's cloud: the keyboard is hidden.
const KEYBOARD_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M20 5H4c-1.1 0-1.99.9-1.99 2L2 17c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V7c0-1.1-.9-2-2-2zm-9 3h2v2h-2V8zm0 3h2v2h-2v-2zM8 8h2v2H8V8zm0 3h2v2H8v-2zm-1 2H5v-2h2v2zm0-3H5V8h2v2zm9 7H8v-2h8v2zm0-4h-2v-2h2v2zm0-3h-2V8h2v2zm3 3h-2v-2h2v2zm0-3h-2V8h2v2z'/></svg>";

/// First in the bar's right group: shows or hides the CPC's keyboard under its screen.
fn keyboard_button(app: &mut App) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(6)
        .padding((7, 5))
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("CPC keyboard"))
        .tooltip(tr("CPC keyboard"))
        .observe(|me, app: &App| me.set_accessibility_is_pressed(Some(app.keymap.shown)))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(|_me, app: &mut App, cx| {
            menu::leave_bar(app, cx);
            run_action(app, cx, Action::ToggleKeyboard);
            cx.focus(Some(app.screen));
        })
        .assign(&mut app.keyboard_button)
        .children(SkiaSvg::from_string(KEYBOARD_ICON).width_request(18).height_request(18).tint_color(Color::new(TEXT_DIM)).observe({
            // The icon changes only when the keyboard shows or hides.
            let last = std::cell::Cell::new(false);
            move |me, app: &App| {
                if last.replace(app.keymap.shown) != app.keymap.shown {
                    me.set_svg_string(if app.keymap.shown { KEYBOARD_OPEN_ICON } else { KEYBOARD_ICON });
                }
            }
        }))
}

// Material Design "fullscreen" and "fullscreen exit" (Apache 2.0).
const FULLSCREEN_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M7 14H5v5h5v-2H7v-3zm-2-4h2V7h3V5H5v5zm12 7h-3v2h5v-5h-2v3zM14 5v2h3v3h2V5h-5z'/></svg>";
const FULLSCREEN_EXIT_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M5 16h3v3h2v-5H5v2zm3-8H5v2h5V5H8v3zm6 11h2v-3h3v-2h-5v5zm2-11V5h-2v5h5V8h-3z'/></svg>";

/// In the bar, left of the catalog: the CPC alone on the screen.
fn fullscreen_button() -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(6)
        .padding((7, 5))
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("Fullscreen"))
        .accessibility_hint(tr("Hides the menus and the keyboard; Esc leaves it"))
        .tooltip(tr("Fullscreen"))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(|_me, app: &mut App, cx| {
            menu::leave_bar(app, cx);
            run_action(app, cx, Action::ToggleFullscreen);
        })
        .children(SkiaSvg::from_string(FULLSCREEN_ICON).width_request(18).height_request(18).tint_color(Color::new(TEXT_DIM)))
}

/// In fullscreen, over the CPC's top right corner for a moment after a mouse move or a touch:
/// leaves fullscreen (a phone or tablet has no Esc).
fn fullscreen_exit_button() -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(8)
        .padding(8)
        .margin((0.0, 12.0, 12.0, 0.0))
        .horizontal_options(LayoutOptions::End)
        .vertical_options(LayoutOptions::Start)
        .background_color(Color::from_argb(0xB0, 0x1E, 0x22, 0x30))
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("Leave fullscreen"))
        .tooltip(tr("Leave fullscreen"))
        .observe(|me, app: &App| me.set_is_visible(app.fullscreen && app.fullscreen_exit_ms > 0.0))
        .on_hovered(|me, app: &mut App, _cx, on| {
            // Stays while the mouse is on it.
            if on {
                app.fullscreen_exit_ms = FULLSCREEN_EXIT_SHOWS_MS;
            }
            me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::from_argb(0xB0, 0x1E, 0x22, 0x30) });
        })
        .on_tapped(|_me, app: &mut App, cx| set_fullscreen(app, cx, false))
        .children(SkiaSvg::from_string(FULLSCREEN_EXIT_ICON).width_request(22).height_request(22).tint_color(Color::WHITE))
}

/// How long the button that leaves fullscreen shows after a mouse move or a touch.
const FULLSCREEN_EXIT_SHOWS_MS: f32 = 2500.0;

/// The CPC alone on the screen, or back with the menus and the keyboard. The screens over the CPC
/// close first: fullscreen shows the CPC.
fn set_fullscreen(app: &mut App, cx: &mut Cx, on: bool) {
    if app.fullscreen == on {
        return;
    }
    show_fullscreen(app, cx, on);
    // The window (desktop) or the page (browser): its change comes back through
    // `on_fullscreen_changed`, already shown.
    cx.set_fullscreen(on);
}

/// The app's parts for fullscreen: the top bar and the keyboard hide (their `observe`), the
/// screens over the CPC close.
fn show_fullscreen(app: &mut App, cx: &mut Cx, on: bool) {
    app.fullscreen = on;
    app.fullscreen_exit_ms = 0.0;
    if on {
        menu::leave_bar(app, cx);
        cx.pop_to_root(app.shell);
    }
    // Keys held now were pressed in the other layout.
    app.release_all();
    cx.focus(Some(app.screen));
}

// Material Design "cloud download" (Apache 2.0), the icon Help shows for Find software.
const CATALOG_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M19.35 10.04A7.49 7.49 0 0 0 12 4C9.11 4 6.6 5.64 5.35 8.04A5.994 5.994 0 0 0 0 14c0 3.31 2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96zM17 13l-5 5-5-5h3V9h4v4h3z'/></svg>";

/// In the bar, between the keyboard and Play: opens the software catalog, as File > From Internet does.
fn catalog_button() -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(6)
        .padding((7, 5))
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("Find software"))
        .accessibility_hint(tr("Opens the catalog of games, demos and music"))
        .tooltip(tr("Find software"))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(|_me, app: &mut App, cx| {
            menu::leave_bar(app, cx);
            run_action(app, cx, Action::Software);
        })
        .children(SkiaSvg::from_string(CATALOG_ICON).width_request(18).height_request(18).tint_color(Color::new(TEXT_DIM)))
}

/// Nick Kovalsky's page, where the app's Hire Me buttons lead.
pub(crate) const HIRE_URL: &str = "https://taublast.github.io/about/";

/// A file name for the top bar, at most `SHORT_NAME` characters: a longer one keeps its start and
/// its extension around an ellipsis ("Arkanoid (UK) (1987) (Tr….dsk").
fn short_name(name: &str) -> String {
    const SHORT_NAME: usize = 28;
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= SHORT_NAME {
        return name.to_owned();
    }
    let ext: Vec<char> = match name.rfind('.') {
        Some(dot) if name.len() - dot <= 5 => name[dot..].chars().collect(),
        _ => Vec::new(),
    };
    let keep = SHORT_NAME - 1 - ext.len();
    chars[..keep].iter().chain(['…'].iter()).chain(ext.iter()).collect()
}

#[test]
fn a_long_name_keeps_its_start_and_extension() {
    assert_eq!(short_name("ikari.dsk"), "ikari.dsk");
    let long = short_name("Arkanoid - Revenge of Doh (UK) (1987) (Trainer).dsk");
    assert_eq!(long.chars().count(), 28);
    assert!(long.starts_with("Arkanoid - Revenge") && long.ends_with("….dsk"), "{long}");
    assert_eq!(short_name(&"x".repeat(40)).chars().count(), 28);
}

/// The top bar: the menus at the left (titles on a wide window, a hamburger on a narrow one), the
/// disk in drive A at the right.
fn toolbar(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new()
        .fill_x()
        .height_request(BAR_HEIGHT)
        .padding((10, 0, 6, 0))
        .background_color(Color::new(BAR))
        .observe(|me, app: &App| me.set_is_visible(!app.fullscreen))
        .children((
            SkiaRow::new().spacing(10).vertical_options(LayoutOptions::Center).children((
                menu::hamburger(app),
                menu::titles(app),
            )),
            SkiaRow::new().spacing(4).horizontal_options(LayoutOptions::End).vertical_options(LayoutOptions::Center).children((
            fullscreen_button(),
            catalog_button(),
            keyboard_button(app),
            reset_button(app),
            play_button(),
            drive_button(SkiaRow::new().spacing(10).vertical_options(LayoutOptions::Center).children((
                SkiaLabel::new(app.disk_text())
                    .font_size(13)
                    .text_color(Color::new(TEXT_DIM))
                    .vertical_options(LayoutOptions::Center)
                    .assign(&mut app.menu.status),
                SkiaShape::new()
                    .shape_type(ShapeType::Circle)
                    .width_request(9)
                    .height_request(9)
                    .background_color(Color::new(LED_IDLE))
                    .stroke_color(Color::new(0xFF000000))
                    .stroke_width(1)
                    .vertical_options(LayoutOptions::Center)
                    .tooltip(tr("Disk drive activity"))
                    .assign(&mut app.led),
            ))),
            )),
        ))
}

const PLAY_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M7 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L8.5 3.64A1 1 0 0 0 7 4.5z'/></svg>";
const PLAY_GREEN: u32 = 0xFF3D_C46A;

/// Start in the bar, left of the drive: a green Play for the disk or the tape put in last,
/// dimmed while there is neither.
// Material Design "restart alt" (Apache 2.0).
const RESET_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M12 5V2L8 6l4 4V7c3.31 0 6 2.69 6 6 0 2.97-2.17 5.43-5 5.91v2.02c3.95-.49 7-3.85 7-7.93 0-4.42-3.58-8-8-8zm-6 8c0-1.65.67-3.15 1.76-4.24L6.34 7.34A7.95 7.95 0 0 0 4 13c0 4.08 3.05 7.44 7 7.93v-2.02c-2.83-.48-5-2.94-5-5.91z'/></svg>";

/// In the bar, left of Autostart: resets the CPC, as Tools > Reset does.
fn reset_button(app: &mut App) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(6)
        .padding((7, 5))
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("Reset"))
        .tooltip(tr("Reset"))
        .assign(&mut app.reset_button)
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(|_me, app: &mut App, cx| {
            menu::leave_bar(app, cx);
            run_action(app, cx, Action::Reset);
            cx.focus(Some(app.screen));
        })
        .children(SkiaSvg::from_string(RESET_ICON).width_request(18).height_request(18).tint_color(Color::new(TEXT_DIM)))
}

fn play_button() -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(6)
        .padding((7, 5))
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("Autostart"))
        .tooltip(tr("Autostart"))
        .observe(|me, app: &App| {
            let can_start = app.disk.is_some() || app.tape_active();
            me.set_opacity(if can_start { 1.0 } else { 0.35 });
            me.set_accessibility_can_interact(Some(can_start));
        })
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(|_me, app: &mut App, cx| {
            menu::leave_bar(app, cx);
            run_action(app, cx, Action::StartDisk);
            cx.focus(Some(app.screen));
        })
        .children(SkiaSvg::from_string(PLAY_ICON).width_request(16).height_request(16).tint_color(Color::new(PLAY_GREEN)))
}

/// The drive's status and LED at the top right: a click puts a disk or tape in, as File > Insert
/// disk or tape does; lighter under the mouse.
fn drive_button(content: Build<SkiaLayout>) -> Build<SkiaShape> {
    let shape = SkiaShape::new()
        .corner_radius(6)
        .padding((8, 5))
        .horizontal_options(LayoutOptions::End)
        .vertical_options(LayoutOptions::Center)
        .children(content);
    let shape = shape
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(tr("Insert a disk or a tape"))
        .tooltip(tr("Insert disk or tape"))
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(|_me, app: &mut App, cx| {
            menu::leave_bar(app, cx);
            run_action(app, cx, Action::InsertDisk);
        });
    shape
}

// Material Design "chevron left" and "home" (Apache 2.0).
const BACK_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M15.41 7.41 14 6l-6 6 6 6 1.41-1.41L10.83 12z'/></svg>";
const HOME_ICON: &str = "<svg viewBox='0 0 24 24'><path fill='#fff' d='M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z'/></svg>";

/// The bar over a screen: Back at the left, its title in the middle, Home at the right, in the
/// look of the top bar's buttons.
fn nav_bar(_app: &mut App, info: &ShellNavBarInfo) -> Build<SkiaLayout> {
    let shell = info.shell;
    SkiaLayer::new().fill().background_color(Color::new(tools::NAV)).children((
        nav_button(BACK_ICON, tr("Back"), move |cx| cx.go_back(shell, true)).horizontal_options(LayoutOptions::Start).margin((10, 0, 0, 0)),
        SkiaLabel::new(info.title.clone())
            .font_size(16)
            .text_color(Color::WHITE)
            .fill_x()
            .horizontal_text_alignment(TextAlignment::Center)
            .vertical_options(LayoutOptions::Center)
            .max_lines(1)
            .margin((110, 0))
            .accessibility_role(Aria::HEADING),
        nav_button(HOME_ICON, tr("Home"), move |cx| cx.pop_to_root(shell)).horizontal_options(LayoutOptions::End).margin((0, 0, 10, 0)),
        SkiaLayer::new().fill_x().height_request(1).vertical_options(LayoutOptions::End).background_color(Color::new(NAV_LINE)),
    ))
}

/// The line under the bar over a screen.
const NAV_LINE: u32 = 0xFF2A2F3D;

/// A button of the bar over a screen: its icon and word; lit under the mouse as the top bar's.
fn nav_button(icon: &str, text: &str, go: impl Fn(&mut Cx) + 'static) -> Build<SkiaShape> {
    SkiaShape::new()
        .corner_radius(6)
        .padding((8, 6, 12, 6))
        .vertical_options(LayoutOptions::Center)
        .accessibility_role(Aria::BUTTON)
        .accessibility_can_interact(Some(true))
        .accessibility_label(text)
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(if on { Color::new(menu::BUTTON_HOVER) } else { Color::TRANSPARENT }))
        .on_tapped(move |_me, _app: &mut App, cx| go(cx))
        .children(SkiaRow::new().spacing(4).input_transparent(true).children((
            SkiaSvg::from_string(icon).width_request(20).height_request(20).tint_color(Color::new(TEXT_DIM)).vertical_options(LayoutOptions::Center),
            SkiaLabel::new(text).font_size(14).text_color(Color::new(TEXT_DIM)).vertical_options(LayoutOptions::Center).accessibility_role(Aria::PRESENTATION),
        )))
}

/// The lit LED's red glow.
fn led_glow() -> SkiaShadow {
    SkiaShadow::new(Color::new(LED_LIT)).x(0).y(0).blur(6).opacity(0.9)
}

fn build(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new().fill().assign(&mut app.root).children(content(app))
}

/// What the web build's pre-rendered pages tell search engines (DRAWNUI_PRERENDER). Pages that
/// need an item to show, and the Debug tools (panels beside the screen, not pages), get none.
fn page_meta() -> Vec<(&'static str, PageMeta)> {
    let none = || PageMeta::default().export(false);
    let mut pages = vec![
        ("software", PageMeta::new("software").title("Amstrad CPC Games Online: Search and Play 20,000+ Titles").description("Search thousands of Amstrad CPC games, demos and programs from CPC-Power, Pouët and the Internet Archive, then play them in your browser.")),
        ("software-sources", PageMeta::new("sources").title("Amstrad CPC Software Sources").description("Where DrawnCPC finds Amstrad CPC games, demos and programs: CPC-Power, Pouët, Genesis8bit and the Internet Archive.")),
        ("music", PageMeta::new("music").title("Amstrad CPC Music Player").description("Play Amstrad CPC chiptunes in your browser, with the CPC's own sound chip emulated.")),
        ("help", PageMeta::new("help").title("How to Use").description("Load disks, type on CPC keyboard, play with joystick and find software: quick guide to DrawnCPC.")),
        ("settings", PageMeta::new("settings").title("Settings").description("Choose CPC model, screen look, keyboard layout, sound and language.")),
        ("about", PageMeta::new("about").title("About").description("Amstrad CPC 6128 emulator for desktop and browser, built with DrawnUI for Rust.")),
        ("whats-new", none()),
        ("software-item", none()),
        ("play", none()),
    ];
    pages.extend(tools::route_names().map(|r| (r, none())));
    pages
}

/// The window's content: built at the start, and again on a new language.
fn content(app: &mut App) -> Build<SkiaLayout> {
    // The Copy button over a touch selection, in the window's language.
    SkiaLabel::set_copy_button_text(tr("Copy"));
    // The screens slide over the CPC under the top bar; it runs on beneath the Debug ones only.
    let shell = settings::routes(software::routes(tools::routes(SkiaShell::new())))
        .titles([("music", tr("Music"))])
        .route("music", |app: &mut App, _| music::page(app))
        .page_meta(page_meta())
        .margin((0.0, BAR_HEIGHT, 0.0, 0.0))
        .observe(|me, app: &App| me.set_margin((0.0, if app.fullscreen { 0.0 } else { BAR_HEIGHT }, 0.0, 0.0)))
        .nav_bar_template(nav_bar)
        .nav_bar_color(Color::new(tools::NAV))
        .page_background_color(Color::new(tools::PAGE))
        .on_route_changed(|_me, app: &mut App, cx, route| tools::route_changed(app, cx, route))
        .on_navigated(|_me, app: &mut App, cx, _e| {
            if app.software.sliding {
                software::slide_done(app, cx);
            }
        })
        .assign(&mut app.shell);
    // Drawn anew every CPC frame: no cache.
    // The CPC's keyboard, when shown, sits under its screen and pushes it up; an open Debug tool
    // docks beside the screen (above it on a phone) and takes its room the same way.
    let cpc = SkiaGrid::new().fill().row_definitions("Auto, *, Auto").row_spacing(0).background_color(Color::BLACK).children((
        tools::dock_top(app).row(0),
        SkiaGrid::new().fill().column_definitions("*, Auto").column_spacing(0).row(1).children((
            SkiaLayer::new().fill().column(0).children((
                Screen::new()
                    .fill()
                    .observe(|me, app: &App| me.set_accessibility_label(screen_label(app)))
                    .assign(&mut app.screen),
                tools::badge(app).margin((0.0, 12.0, 0.0, 0.0)),
                fullscreen_exit_button(),
            )),
            tools::dock_side(app).column(1),
        )),
        cpc_keyboard::view(app).row(2),
    ));
    // The app's clock: around everything, so the screens over the CPC keep their ticks (a hidden
    // control's frame loop pauses). The CPC itself runs on the home screen only (`App::halted`).
    SkiaLayer::new().fill().children(
        DrawnGame::new()
            .fill()
            .start_loop(0.0)
            // Minimized or in a hidden tab the CPC runs on in real time (its music plays); nothing is drawn.
            .allow_in_background(InBackground::Loop)
            .on_game_loop(|_me, app: &mut App, cx, delta| tick(app, cx, delta))
            .children((shell.root(cpc), toolbar(app), menu::drawer_layer(app), update::card(app))),
    )
    // Real mouse moves: the mouse takes the menus back from the keyboard.
    .consume_gestures(|_me, app: &mut App, cx, g| {
        if app.fullscreen {
            app.fullscreen_exit_ms = FULLSCREEN_EXIT_SHOWS_MS;
        }
        menu::note_pointer(app, g) || menu::note_press(app, cx, g)
    })
}

/// The app, with `disk` in drive A; the recent lines and sound settings kept in `data`; sound
/// through `audio` (`None`: silent).
pub fn ui(disk: Option<Disk>, data: Option<PathBuf>, audio: Option<Audio>) -> Ui<App> {
    Ui::new(App::new(disk, data, audio), build)
        .font("Default", &asset("OpenSans-Regular.ttf"))
        .font(tools::MONO, &asset("JetBrainsMono-Regular.ttf"))
        .background(Color::BLACK)
        // Full screen: in the browser the canvas owns every touch (no selection, long-press menu,
        // page bounce or pull-down starting on it).
        .gestures(GesturesMode::Lock)
        .default_accessibility_role::<SkiaButton>(Aria::BUTTON)
        .default_accessibility_role::<SkiaLabel>(Aria::TEXT)
        .on_key_down(|app: &mut App, event, cx| update::escape(app, event, cx) || menu::key(app, event, cx) || tools::escape(app, event, cx))
        .on_popup_window_closed(|app: &mut App, id, cx| {
            menu::popup_closed(app, id, cx);
            tune::popup_closed(app, id, cx);
        })
        // Phones: no sound while the app is in the background. Desktop and browser play on.
        .on_visibility_changed(|app: &mut App, visible, _cx| {
            app.hidden = cfg!(any(target_os = "android", target_os = "ios")) && !visible;
            app.apply_paused();
        })
        // The browser leaves fullscreen on Esc itself (the page never sees that key), and the
        // window can leave it from outside the app: the app's parts follow.
        .on_fullscreen_changed(|app: &mut App, on: bool, cx| {
            if app.fullscreen != on {
                show_fullscreen(app, cx, on);
            }
        })
        .on_window_focus(|app: &mut App, focused, cx| {
            if focused {
                update::check(app, cx);
            }
            if !focused {
                app.release_all();
                menu::window_unfocused(app, cx);
            }
        })
}

/// A screen opened from the menus goes over the one showing, so Back returns to it. False: it
/// shows already, on top. Open lower in the stack: the stack goes back to the CPC first, so a
/// screen is never there twice.
pub(crate) fn screen_over(app: &App, cx: &mut Cx, route: &str) -> bool {
    let base = |r: &str| r.split(['?', '/']).next().unwrap_or(r).to_owned();
    let stack: Vec<String> = cx.find::<SkiaShell>(app.shell).map(|s| s.navigation_stack().map(base).collect()).unwrap_or_default();
    if stack.last().is_some_and(|top| top == route) {
        return false;
    }
    if stack.iter().any(|r| r == route) {
        cx.pop_to_root(app.shell);
    }
    true
}

/// A disk image given on the command line, for drive A.
fn disk_from_args() -> Option<Disk> {
    #[cfg(target_os = "emscripten")]
    return None;
    #[cfg(not(target_os = "emscripten"))]
    std::env::args().nth(1).map(PathBuf::from).and_then(|path| match std::fs::read(&path) {
        Ok(image) => Some(Disk { image, path }),
        Err(error) => {
            eprintln!("drawncpc: cannot read {}: {error}", path.display());
            None
        }
    })
}

pub fn run() {
    // The release app has no console: a crash leaves its message and stack in crash.log.
    #[cfg(not(target_os = "emscripten"))]
    if let Some(folder) = typing::data_folder() {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = std::fs::create_dir_all(&folder);
            let _ = std::fs::write(folder.join("crash.log"), format!("{info}

{}", std::backtrace::Backtrace::force_capture()));
            default(info);
        }));
    }
    #[cfg(not(any(target_os = "emscripten", target_os = "android")))]
    unpack_assets();
    drawnui::run_sized("DrawnCPC", 1000.0, 760.0, || Box::new(ui(disk_from_args(), typing::data_folder(), Audio::open().ok())));
}

/// Where the built-in files were unpacked, when the app has no assets folder of its own.
static ASSETS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The path of one of the app's own files (`assets/<name>`).
pub(crate) fn asset(name: &str) -> String {
    match ASSETS.get() {
        Some(folder) => folder.join(name).to_string_lossy().into_owned(),
        None => format!("assets/{name}"),
    }
}

/// The released desktop app is a single file: its fonts and pictures are built in. With no assets
/// folder beside the exe or in the working folder, they are written to the app data folder (again
/// only when they changed) and read from there.
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
fn unpack_assets() {
    const FILES: [(&str, &[u8]); 4] = [
        ("OpenSans-Regular.ttf", include_bytes!("../assets/OpenSans-Regular.ttf")),
        ("JetBrainsMono-Regular.ttf", include_bytes!("../assets/JetBrainsMono-Regular.ttf")),
        ("JetBrainsMono-LICENSE.txt", include_bytes!("../assets/JetBrainsMono-LICENSE.txt")),
        ("app-icon.png", include_bytes!("../assets/app-icon.png")),
    ];
    let beside_exe = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("assets")));
    if beside_exe.is_some_and(|folder| folder.is_dir()) || std::path::Path::new("assets").is_dir() {
        return;
    }
    let Some(folder) = typing::data_folder().map(|data| data.join("assets")) else { return };
    if std::fs::create_dir_all(&folder).is_err() {
        return;
    }
    for (name, bytes) in FILES {
        let file = folder.join(name);
        if std::fs::read(&file).ok().as_deref() != Some(bytes) && std::fs::write(&file, bytes).is_err() {
            eprintln!("drawncpc: cannot write {}", file.display());
            return;
        }
    }
    let _ = ASSETS.set(folder);
}

/// Android: the activity starts the app here (build the library as a cdylib).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: drawnui::AndroidApp) {
    drawnui::set_android_app(app);
    run();
}
