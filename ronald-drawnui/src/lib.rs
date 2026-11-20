//! DrawnCPC: the Amstrad CPC 6128 emulator ronald on DrawnUI for Rust: ronald-core runs the machine, this
//! crate shows its screen and feeds it the keyboard. Sound comes later (the audio sink is silent).

mod keys;
mod menu;
mod screen;
mod typing;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use drawnui::prelude::*;
use drawnui::skia::{AlphaType, ColorType, Data, ImageInfo, images};
use ronald_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};
use ronald_core::system::SystemConfig;
use ronald_core::system::memory::RomSlot;
use ronald_core::{AudioSink, Driver, VideoSink};
use menu::{Action, MenuState};
use screen::Screen;
use typing::{LineRecorder, Recent, Typer};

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
/// The drive LED, as on the 6128: a dim red glow while idle, bright red while the disk is read.
const LED_IDLE: u32 = 0xFF3A0B0B;
const LED_LIT: u32 = 0xFFFF3B2E;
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
    menu: MenuState,
    /// Command lines typed into the CPC from the menus.
    typer: Typer,
    /// The line the user is typing, and the lines typed before.
    recorder: LineRecorder,
    recent: Recent,
    led: Handle<SkiaShape>,
    led_lit: bool,
}

impl App {
    fn new(disk: Option<Disk>, recent_file: Option<PathBuf>) -> Self {
        let mut app = App {
            driver: Driver::with_config(config()),
            video: Video::default(),
            pending_us: 0.0,
            held: Vec::new(),
            disk,
            focused_once: false,
            screen: Handle::default(),
            menu: MenuState::default(),
            typer: Typer::default(),
            recorder: LineRecorder::default(),
            recent: Recent::load(recent_file),
            led: Handle::default(),
            led_lit: false,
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
    let narrow = cx.canvas_size().width < menu::NARROW;
    menu::set_narrow(app, cx, narrow);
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
                let shift = app.held.iter().any(|h| h.key == "Shift");
                if let Some(line) = app.recorder.key(key, shift) {
                    app.recent.add(&line);
                }
            }
            None => {}
        }
    }

    app.pending_us = (app.pending_us + delta as f64 * 1_000_000.0).min(MAX_CATCH_UP_US);
    let mut disk_busy = None;
    while app.pending_us >= STEP_US {
        app.typer.step(&mut app.driver);
        app.driver.step(STEP_US as usize, &mut app.video, &mut Silence);
        app.pending_us -= STEP_US;
        // Lit for a frame in which the controller ran a command: it flickers with the commands as
        // the real LED does. Taken every step, so a command never lights the next frame too.
        let active = app.driver.take_disk_activity();
        disk_busy = Some(disk_busy.unwrap_or(false) || active);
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

    if let Some(busy) = disk_busy
        && busy != app.led_lit
    {
        app.led_lit = busy;
        if let Some(mut led) = cx.get_mut(app.led) {
            led.set_background_color(Color::new(if busy { LED_LIT } else { LED_IDLE }));
            led.set_shadows(if busy { vec![led_glow()] } else { Vec::new() });
        }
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
                if let Some(mut label) = cx.get_mut(app.menu.status) {
                    label.set_text(text);
                }
            }
            Err(error) => eprintln!("ronald: cannot read {}: {error}", path.display()),
        }
    }
    // The emulator stood still while the dialog was open: no catch-up burst.
    app.pending_us = 0.0;
}

/// Runs what a menu line or its shortcut asks for; the keyboard is back on the CPC screen.
pub(crate) fn run_action(app: &mut App, cx: &mut Cx, action: Action) {
    // The browser has no file dialog and no exit: cx is used on the desktop only.
    #[cfg(target_os = "emscripten")]
    let _ = &cx;
    match action {
        #[cfg(not(target_os = "emscripten"))]
        Action::InsertDisk => pick_disk(app, cx),
        Action::Reset => app.reset(),
        #[cfg(not(target_os = "emscripten"))]
        Action::Exit => cx.close_app(),
        Action::Type(line) => {
            // A recent line used again moves to the top; the fixed commands stay out of the list.
            if app.recent.items.iter().any(|item| *item == line) {
                app.recent.add(&line);
            }
            app.typer.type_line(&line);
        }
        Action::ClearRecent => app.recent.clear(),
    }
}

/// The three Amstrad stripes, red, green and blue, before the name.
fn stripes() -> Build<SkiaLayout> {
    let stripe = |color: u32| SkiaShape::new().width_request(4).height_request(18).corner_radius(1).background_color(Color::new(color));
    SkiaRow::new().spacing(3).vertical_options(LayoutOptions::Center).children((stripe(0xFFE5383B), stripe(0xFF2DBE60), stripe(0xFF3A7BEA)))
}

/// The top bar: the menus at the left (titles on a wide window, a hamburger on a narrow one), the
/// disk in drive A at the right.
fn toolbar(app: &mut App) -> Build<SkiaLayout> {
    SkiaLayer::new()
        .fill_x()
        .height_request(BAR_HEIGHT)
        .padding((10, 0, 14, 0))
        .background_color(Color::new(BAR))
        .children((
            SkiaRow::new().spacing(10).vertical_options(LayoutOptions::Center).children((
                menu::hamburger(app),
                stripes().margin((4, 0, 6, 0)),
                menu::titles(app),
            )),
            SkiaRow::new().spacing(10).horizontal_options(LayoutOptions::End).vertical_options(LayoutOptions::Center).children((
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
                    .tooltip("Disk drive activity")
                    .assign(&mut app.led),
            )),
        ))
}

/// The lit LED's red glow.
fn led_glow() -> SkiaShadow {
    SkiaShadow::new(Color::new(LED_LIT)).x(0).y(0).blur(6).opacity(0.9)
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
                    .accessibility_label("Amstrad CPC screen. Keys go to the CPC; Alt or F10 opens the menu")
                    .assign(&mut app.screen),
            ),
        toolbar(app),
    ))
    // Real mouse moves: the mouse takes the menus back from the keyboard.
    .consume_gestures(|_me, app: &mut App, _cx, g| menu::note_pointer(app, g))
}

/// The app, with `disk` in drive A; the recent command lines kept in `recent_file`.
pub fn ui(disk: Option<Disk>, recent_file: Option<PathBuf>) -> Ui<App> {
    Ui::new(App::new(disk, recent_file), build)
        .font("Default", "assets/OpenSans-Regular.ttf")
        .background(Color::BLACK)
        .default_accessibility_role::<SkiaButton>(Aria::BUTTON)
        .default_accessibility_role::<SkiaLabel>(Aria::TEXT)
        .on_key_down(|app: &mut App, event, cx| menu::key(app, event, cx))
        .on_key_up(|app: &mut App, event, cx| menu::key(app, event, cx))
        .on_popup_window_closed(|app: &mut App, id, cx| menu::popup_closed(app, id, cx))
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
    drawnui::run_sized("DrawnCPC", 1000.0, 760.0, || Box::new(ui(disk_from_args(), typing::recent_file())));
}

/// Android: the activity starts the app here (build the library as a cdylib).
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: drawnui::AndroidApp) {
    drawnui::set_android_app(app);
    run();
}
