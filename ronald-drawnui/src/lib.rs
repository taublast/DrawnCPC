//! Ronald, the Amstrad CPC 6128 emulator, on DrawnUI for Rust: ronald-core runs the machine, this
//! crate shows its screen and feeds it the keyboard. Sound comes later (the audio sink is silent).

mod keys;
mod screen;

use std::path::PathBuf;

use drawnui::prelude::*;
use drawnui::skia::{AlphaType, ColorType, Data, ImageInfo, images};
use ronald_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};
use ronald_core::system::SystemConfig;
use ronald_core::system::memory::RomSlot;
use ronald_core::{AudioSink, Driver, VideoSink};
use screen::Screen;

// The CPC 6128 system ROMs. © Amstrad, who allow them to be shipped with emulators.
const OS_ROM: &[u8] = include_bytes!("../roms/cpc6128_os.bin");
const BASIC_ROM: &[u8] = include_bytes!("../roms/cpc6128_basic.bin");
const AMSDOS_ROM: &[u8] = include_bytes!("../roms/cpc6128_amsdos.bin");

/// The emulator runs in steps of one PAL frame (20 ms).
const STEP_US: f64 = 20_000.0;
/// At most this much emulated time per drawn frame: after a stall the machine slows, never races.
const MAX_CATCH_UP_US: f64 = 100_000.0;
/// A key stays down for at least this much emulated time: the CPC firmware scans the keyboard once
/// per frame (and wants it twice for a new key), so a quicker tap would never be seen.
const MIN_HOLD_US: f64 = 40_000.0;

const BAR: u32 = 0xFF1A1D27;
const BUTTON: u32 = 0xFF2B3042;
const BUTTON_HOVER: u32 = 0xFF39405A;
const TEXT: u32 = 0xFFE7EAF3;
const TEXT_DIM: u32 = 0xFF9AA1B5;
const BAR_HEIGHT: f32 = 48.0;

fn config() -> SystemConfig {
    let mut config = SystemConfig::default();
    config.roms.insert(RomSlot::Lower, OS_ROM.to_vec());
    config.roms.insert(RomSlot::Upper(0), BASIC_ROM.to_vec());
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

/// No sound yet: no sample rate, so the PSG renders nothing.
struct Silence;

impl AudioSink for Silence {
    fn get_sample_rate(&self) -> Option<f32> {
        None
    }
    fn play_audio(&self) {}
    fn pause_audio(&self) {}
    fn add_sample(&self, _sample: f32) {}
}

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

pub struct App {
    driver: Driver,
    video: Video,
    pending_us: f64,
    /// CPC keys held now, to release them all when the screen loses the keyboard.
    held: Vec<Held>,
    disk: Option<Disk>,
    focused_once: bool,
    screen: Handle<Screen>,
    disk_label: Handle<SkiaLabel>,
    /// The first toolbar button, where F10 puts the keyboard.
    first_button: Handle<SkiaButton>,
}

impl App {
    fn new(disk: Option<Disk>) -> Self {
        let mut app = App {
            driver: Driver::with_config(config()),
            video: Video::default(),
            pending_us: 0.0,
            held: Vec::new(),
            disk,
            focused_once: false,
            screen: Handle::default(),
            disk_label: Handle::default(),
            first_button: Handle::default(),
        };
        app.insert_disk();
        app
    }

    fn insert_disk(&mut self) {
        if let Some(disk) = &self.disk {
            self.driver.load_disk(0, disk.image.clone(), disk.path.clone());
        }
    }

    fn disk_text(&self) -> String {
        match &self.disk {
            Some(disk) => format!("Drive A: {}", disk.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()),
            None => "Drive A: empty".into(),
        }
    }

    fn release_all(&mut self) {
        for held in self.held.drain(..) {
            self.driver.release_key(held.key);
        }
    }

    /// Power cycle: a fresh machine, the disk stays in the drive.
    fn reset(&mut self) {
        self.held.clear();
        self.pending_us = 0.0;
        self.driver = Driver::with_config(config());
        self.insert_disk();
    }
}

/// One drawn frame: the keys that came in, then the emulated time that passed, then the newest
/// CPC frame onto the screen.
fn tick(app: &mut App, cx: &mut Cx, delta: f32) {
    if !app.focused_once {
        app.focused_once = true;
        cx.focus(Some(app.screen));
    }
    let (keys, lost) = match cx.get_mut(app.screen) {
        Some(mut screen) => {
            let screen = screen.control_mut();
            (std::mem::take(&mut screen.keys), std::mem::take(&mut screen.focus_lost))
        }
        None => return,
    };
    if lost {
        app.release_all();
    }
    for (code, down) in keys {
        let Some(key) = keys::cpc_key(code) else { continue };
        match app.held.iter_mut().find(|h| h.key == key) {
            Some(held) if down => held.released = false,
            Some(held) => held.released = true,
            None if down => {
                app.held.push(Held { key, age_us: 0.0, released: false });
                app.driver.press_key(key);
            }
            None => {}
        }
    }

    app.pending_us = (app.pending_us + delta as f64 * 1_000_000.0).min(MAX_CATCH_UP_US);
    while app.pending_us >= STEP_US {
        app.driver.step(STEP_US as usize, &mut app.video, &mut Silence);
        app.pending_us -= STEP_US;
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

#[cfg(not(target_os = "emscripten"))]
fn pick_disk(app: &mut App, cx: &mut Cx) {
    let picked = rfd::FileDialog::new().set_title("Insert a disk into drive A").add_filter("CPC disk image", &["dsk"]).pick_file();
    if let Some(path) = picked {
        match std::fs::read(&path) {
            Ok(image) => {
                app.disk = Some(Disk { image, path });
                app.insert_disk();
                let text = app.disk_text();
                if let Some(mut label) = cx.get_mut(app.disk_label) {
                    label.set_text(text);
                }
            }
            Err(error) => eprintln!("ronald: cannot read {}: {error}", path.display()),
        }
    }
    // The emulator stood still while the dialog was open: no catch-up burst.
    app.pending_us = 0.0;
}

/// A toolbar button: lighter under the mouse; the keyboard goes back to the CPC after it ran.
fn tool_button(text: &str, hint: &str, run: impl Fn(&mut App, &mut Cx) + 'static) -> Build<SkiaButton> {
    SkiaButton::new(text)
        .font_size(13)
        .text_color(Color::new(TEXT))
        .background_color(Color::new(BUTTON))
        .corner_radius(6)
        .height_request(30)
        .accessibility_hint(hint)
        .tooltip(hint)
        .on_hovered(|me, _app: &mut App, _cx, on| me.set_background_color(Color::new(if on { BUTTON_HOVER } else { BUTTON })))
        .on_tapped(move |_me, app: &mut App, cx| {
            run(app, cx);
            cx.focus(Some(app.screen));
        })
}

/// The three Amstrad stripes, red, green and blue, before the name.
fn stripes() -> Build<SkiaLayout> {
    let stripe = |color: u32| SkiaShape::new().width_request(4).height_request(18).corner_radius(1).background_color(Color::new(color));
    SkiaRow::new().spacing(3).vertical_options(LayoutOptions::Center).children((stripe(0xFFE5383B), stripe(0xFF2DBE60), stripe(0xFF3A7BEA)))
}

fn toolbar(app: &mut App) -> Build<SkiaLayout> {
    let mut right = Vec::new();
    #[cfg(not(target_os = "emscripten"))]
    right.push(tool_button("Insert disk…", "Puts a .dsk disk image into drive A", pick_disk));
    right.push(tool_button("Reset", "Restarts the CPC; the disk stays in the drive", |app, _cx| app.reset()));
    let first = right.remove(0).assign(&mut app.first_button);
    right.insert(0, first);
    SkiaLayer::new()
        .fill_x()
        .height_request(BAR_HEIGHT)
        .padding((14, 0, 10, 0))
        .background_color(Color::new(BAR))
        .accessibility_role(Aria::TOOLBAR)
        .accessibility_label("Emulator")
        .children((
            SkiaRow::new().spacing(10).vertical_options(LayoutOptions::Center).children((
                stripes(),
                SkiaLabel::new("Amstrad CPC 6128").font_size(15).text_color(Color::new(TEXT)).vertical_options(LayoutOptions::Center),
            )),
            SkiaRow::new().spacing(8).horizontal_options(LayoutOptions::End).vertical_options(LayoutOptions::Center).children((
                SkiaLabel::new(app.disk_text())
                    .font_size(13)
                    .text_color(Color::new(TEXT_DIM))
                    .vertical_options(LayoutOptions::Center)
                    .margin((0, 0, 6, 0))
                    .assign(&mut app.disk_label),
                SkiaRow::new().spacing(8).children(right),
            )),
        ))
}

fn build(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new().fill().children((
        DrawnGame::new()
            .fill()
            .margin((0.0, BAR_HEIGHT, 0.0, 0.0))
            .background_color(Color::BLACK)
            .start_loop(0.0)
            .on_game_loop(|_me, app: &mut App, cx, delta| tick(app, cx, delta))
            // Drawn anew every CPC frame: no cache.
            .children(
                Screen::new()
                    .fill()
                    .margin(12)
                    .accessibility_label("Amstrad CPC screen. Keys go to the CPC; F10 reaches the toolbar")
                    .assign(&mut app.screen),
            ),
        toolbar(app),
    ))
}

/// The app, with `disk` in drive A.
pub fn ui(disk: Option<Disk>) -> Ui<App> {
    Ui::new(App::new(disk), build)
                .font("Default", "assets/OpenSans-Regular.ttf")
                .background(Color::BLACK)
                .default_accessibility_role::<SkiaButton>(Aria::BUTTON)
                .default_accessibility_role::<SkiaLabel>(Aria::TEXT)
                .on_key_down(|app: &mut App, event, cx| {
                    // F10: the keyboard leaves the CPC for the toolbar (Tab moves on, Enter presses).
                    if event.key == "F10" {
                        cx.focus(None::<ControlId>);
                        cx.set_accessibility_focus(app.first_button);
                        return true;
                    }
                    false
                })
                .on_window_focus(|app: &mut App, focused, _cx| {
                    if !focused {
                        app.release_all();
                    }
                })
}

/// A disk image given on the command line, for drive A.
fn disk_from_args() -> Option<Disk> {
    #[cfg(target_os = "emscripten")]
    return None;
    #[cfg(not(target_os = "emscripten"))]
    std::env::args().nth(1).map(PathBuf::from).and_then(|path| match std::fs::read(&path) {
        Ok(image) => Some(Disk { image, path }),
        Err(error) => {
            eprintln!("ronald: cannot read {}: {error}", path.display());
            None
        }
    })
}

pub fn run() {
    drawnui::run_sized("Ronald · Amstrad CPC", 1000.0, 760.0, || Box::new(ui(disk_from_args())));
}

/// Android: the activity starts the app here (build the library as a cdylib).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: drawnui::AndroidApp) {
    drawnui::set_android_app(app);
    run();
}
