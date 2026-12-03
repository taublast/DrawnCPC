//! Start disk for disks that hold music and no program: the music program that plays them is
//! fetched (once, then kept with the other disks), started from drive A, and once it has loaded
//! the music disk goes back into drive A, where the program reads it.

use crate::i18n::{n_, tr, trf};
use std::path::PathBuf;

use drawnui::prelude::*;

use crate::{App, Disk};

/// The disks that came from titles their source lists as music: Start disk knows them again after
/// a restart, from Recent or from Insert disk.
#[derive(Default)]
pub struct MusicDisks {
    paths: Vec<String>,
    file: Option<PathBuf>,
}

impl MusicDisks {
    pub fn load(file: Option<PathBuf>) -> Self {
        let paths = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| t.lines().map(str::to_owned).collect()).unwrap_or_default();
        MusicDisks { paths, file }
    }

    pub fn has(&self, path: &std::path::Path) -> bool {
        self.paths.iter().any(|p| std::path::Path::new(p) == path)
    }

    pub fn add(&mut self, path: &std::path::Path) {
        if self.has(path) {
            return;
        }
        self.paths.push(path.to_string_lossy().into_owned());
        if let Some(file) = &self.file {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(file, self.paths.join("\n"));
        }
    }
}

/// A program that plays what a disk holds, and where it comes from.
pub struct Helper {
    pub name: &'static str,
    /// The ZIP it comes in, and the disk in it.
    zip: &'static str,
    disk: &'static str,
    /// What to do in it once the music disk is in drive A.
    how: &'static str,
}

/// BSC's Soundtrakker 128 (freeware since): its song files end in .128.
pub const SOUNDTRAKKER: Helper = Helper {
    name: "CPC-Soundtrakker 128",
    zip: "https://www.genesis8bit.fr/frontend/music/st-128.zip",
    disk: "ST128.DSK",
    how: n_("Space opens DISKOP and Space reads the disk (GET DIR). Right to LOAD SONG, Space, pick a song with the arrows, Space. Then Esc, Right four times to SONG, and Space plays it."),
};

/// Tom & Jerry's player of compiled music (Soundtrakker, AMC, AY and game tunes).
pub const PLAYER: Helper = Helper {
    name: "The Soundtrakker Player",
    zip: "https://www.genesis8bit.fr/frontend/music/tsp14.zip",
    disk: "TSP14.DSK",
    how: n_("Press a key, then L lists the tunes: pick one with the arrows, Enter loads it, P plays it."),
};

/// The program a disk needs to be used: none when it has a program of its own. `music`: its
/// source lists it as music.
pub fn helper_for(image: &[u8], music: bool) -> Option<&'static Helper> {
    let files = crate::disk_start::files(image)?;
    let runs = |ext: &str| matches!(ext, "" | "BAS" | "BIN");
    if files.is_empty() || files.iter().any(|(_, ext)| runs(ext)) {
        return None;
    }
    if files.iter().any(|(_, ext)| ext == "128") {
        return Some(&SOUNDTRAKKER);
    }
    music.then_some(&PLAYER)
}

/// The music disk waiting for its program to load.
pub struct Swap {
    disk: Disk,
    music: bool,
    helper: &'static Helper,
    motor_seen: bool,
    frames: u32,
}

/// Frames after which the music disk goes in even if the drive never stopped (about 40 s).
const SWAP_AFTER: u32 = 2400;

/// Starts `helper` for the music disk `disk` (in drive A now).
pub fn run(app: &mut App, cx: &mut Cx, helper: &'static Helper, disk: Disk) {
    let kept = app.software_cache().map(|c| c.join(format!("helper-{}", helper.disk.to_lowercase())));
    if let Some(image) = kept.as_ref().and_then(|p| std::fs::read(p).ok()) {
        launch(app, cx, helper, Disk { image, path: kept.unwrap() }, disk);
        return;
    }
    toast(app, cx, &trf("Downloading **{name}** to play this disk…", &[("name", helper.name)]), 4000.0);
    // In the browser through the CORS helper, as every title's download.
    cx.fetch_bytes(&crate::remote::via_file(helper.zip), move |cx, bytes| {
        cx.postpone_before_draw(move |app: &mut App, cx| {
            let image = crate::software::disks_from(&bytes, None).ok().and_then(|disks| disks.into_iter().find(|(n, _)| n.eq_ignore_ascii_case(helper.disk)).map(|(_, i)| i));
            let Some(image) = image else {
                let why = if cfg!(target_os = "emscripten") { tr("its site does not let a browser page download it") } else { tr("its site did not answer") };
                toast(app, cx, &trf("**{name}** cannot be downloaded: {why}.", &[("name", helper.name), ("why", why)]), 6000.0);
                return;
            };
            let path = match kept {
                Some(path) => {
                    if let Some(folder) = path.parent() {
                        let _ = std::fs::create_dir_all(folder);
                    }
                    let _ = std::fs::write(&path, &image);
                    path
                }
                None => PathBuf::from(helper.disk),
            };
            launch(app, cx, helper, Disk { image, path }, disk);
        });
    });
}

fn launch(app: &mut App, cx: &mut Cx, helper: &'static Helper, program: Disk, disk: Disk) {
    let music = app.disk_music;
    // These programs read the arrows as cursor keys.
    let joystick_was_on = app.joystick_off();
    crate::put_in_drive(app, cx, program);
    app.helper_swap = Some(Swap { disk, music, helper, motor_seen: false, frames: 0 });
    let joystick = if joystick_was_on { tr(" The joystick is off so the arrows reach it (Settings > Joystick switches it back).") } else { "" };
    toast(app, cx, &trf("Starting **{name}**; the music disk goes back in drive A once it has loaded.{joystick}", &[("name", helper.name), ("joystick", joystick)]), 6000.0);
}

/// Every frame: once the program has loaded (the drive ran, then stopped), the music disk goes in.
pub fn tick(app: &mut App, cx: &mut Cx) {
    let motor = app.motor_on();
    let Some(swap) = app.helper_swap.as_mut() else { return };
    swap.frames += 1;
    swap.motor_seen |= motor;
    if !(swap.motor_seen && !motor) && swap.frames < SWAP_AFTER {
        return;
    }
    let swap = app.helper_swap.take().unwrap();
    app.insert_only(cx, swap.disk, swap.music);
    toast(app, cx, &trf("The music disk is in drive A. In **{name}**: {how}", &[("name", swap.helper.name), ("how", tr(swap.helper.how))]), 15000.0);
}

fn toast(app: &App, cx: &mut Cx, text: &str, ms: f32) {
    cx.show_toast(app.shell(), text, ms);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk_start::data_disk;

    fn with_header(name: &[u8; 11], kind: u8) -> Vec<u8> {
        let mut file = vec![0u8; 128];
        file[1..12].copy_from_slice(name);
        file[18] = kind;
        file.extend([0x2A; 300]);
        file
    }

    #[test]
    fn songs_and_tunes_get_their_program_and_programs_start_by_themselves() {
        let songs = data_disk(&[("-TOL.TXT".into(), b"Times of Lore".to_vec()), ("TOL1.128".into(), with_header(b"TOL1    128", 2))]).unwrap();
        assert_eq!(helper_for(&songs, false).map(|h| h.name), Some(SOUNDTRAKKER.name));
        let tunes = data_disk(&[("TUNE1.MUS".into(), with_header(b"TUNE1   MUS", 2))]).unwrap();
        assert_eq!(helper_for(&tunes, true).map(|h| h.name), Some(PLAYER.name), "a music disk with no program");
        assert!(helper_for(&tunes, false).is_none(), "not listed as music: CAT shows what it holds");
        let program = data_disk(&[("SONG.128".into(), with_header(b"SONG    128", 2)), ("PLAY.BAS".into(), with_header(b"PLAY    BAS", 0))]).unwrap();
        assert!(helper_for(&program, true).is_none(), "a disk with its own program starts it");
    }

    /// Start disk on a disk of songs: the music program is downloaded and started, the songs go
    /// back in drive A once it has loaded, and the joystick is off for its arrow keys.
    #[test]
    fn start_disk_starts_the_music_program_then_gives_it_the_songs() {
        use crate::tests::run_ms;
        use drawnui::App as _;
        let songs = data_disk(&[("-TOL.TXT".into(), b"Times of Lore".to_vec()), ("TOL1.128".into(), with_header(b"TOL1    128", 2))]).unwrap();
        let disk = crate::Disk { image: songs, path: "tol.dsk".into() };
        let mut h = drawnui::testing::Headless::new(crate::ui(Some(disk), None, None), 1280, 800, 1.0);
        h.frame();
        h.ui.asset(0, std::fs::read("assets/OpenSans-Regular.ttf").unwrap());
        h.ui.asset(1, std::fs::read("assets/JetBrainsMono-Regular.ttf").unwrap());
        run_ms(&mut h, 2000.0);
        assert!(h.ui.state.joystick.on);
        crate::tests::menu_line(&mut h, crate::menu::FILE_MENU, "Autostart");
        run_ms(&mut h, 100.0);
        // The program's ZIP: a disk with its BIN.
        let program = data_disk(&[("ST-128.BIN".into(), with_header(b"ST-128  BIN", 2))]).unwrap();
        h.ui.asset(1 << 20, crate::zip::stored(&[("ST128.DSK", &program), ("FILE_ID.DIZ", b"ST")]));
        run_ms(&mut h, 200.0);
        let in_drive = |h: &drawnui::testing::Headless<App>| h.ui.state.disk.as_ref().map(|d| d.path.to_string_lossy().into_owned());
        assert_eq!(in_drive(&h).as_deref(), Some("ST128.DSK"), "the program goes in first");
        assert!(!h.ui.state.joystick.on, "the joystick is off for the program's arrow keys");
        assert!(h.ui.state.helper_swap.is_some());
        run_ms(&mut h, 45000.0);
        assert!(h.ui.state.helper_swap.is_none(), "the songs never went in");
        assert_eq!(in_drive(&h).as_deref(), Some("tol.dsk"), "the songs are back in drive A");
    }

    #[test]
    fn a_disk_from_a_music_title_stays_music_after_a_restart() {
        let data = std::env::temp_dir().join(format!("drawncpc-music-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        let path = std::path::PathBuf::from("tunes.dsk");
        let mut disks = MusicDisks::load(Some(data.join("music-disks.txt")));
        assert!(!disks.has(&path));
        disks.add(&path);
        let again = MusicDisks::load(Some(data.join("music-disks.txt")));
        assert!(again.has(&path), "forgotten after a restart");
        let _ = std::fs::remove_dir_all(&data);
    }
}
