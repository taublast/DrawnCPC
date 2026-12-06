//! Shaker (Longshot / Logon System), the test suite of the CPC's video chips, run headless from its
//! own CSL scripts (CPC Scripting Language, Shakerland). Each SSM code the tests send (ScreenShot
//! Management: one per screen, the moment the real-CPC photo on the Shakerland portal shows) saves
//! the CPC's frame as `<out>/crtc<n>/<code>.png` (the portal's `/api/tests` names each code's test
//! and screen); `log-<script>.csv` lists them in order with the test the menu key picked (the module
//! letter and the key: A1, AE, ACOPY...) and the screen's letter.
//!
//! `SHAKER_CSL=<folder of SHAKER-*.CSL and shaker27.dsk> SHAKER_OUT=<folder> SHAKER_SCRIPTS=A-1,B-1
//! cargo test --release --lib shaker -- --ignored --nocapture`

use std::path::{Path, PathBuf};

use drawncpc_core::constants::{SCREEN_BUFFER_HEIGHT, SCREEN_BUFFER_WIDTH};
use drawncpc_core::system::CrtcType;
use drawncpc_core::{AudioSink, Driver};

use crate::{Video, config};

struct NoAudio;

impl AudioSink for NoAudio {
    fn get_sample_rate(&self) -> Option<f32> {
        None
    }
    fn play_audio(&self) {}
    fn pause_audio(&self) {}
    fn add_sample(&self, _sample: f32) {}
}

/// How long the emulation runs between two looks at the SSM codes, in µs.
const SLICE_US: usize = 64;

struct Run {
    driver: Driver,
    video: Video,
    folder: PathBuf,
    out: PathBuf,
    /// Key press, gap between keys, gap after RETURN (µs).
    keys: (f64, f64, f64),
    module: char,
    test: Option<String>,
    screen: u8,
    log: Vec<String>,
    /// The name the next `screenshot` saves under (`screenshot_name`).
    shot_name: String,
    /// Sync codes (0000, FFxx) the program sent since the last `wait_ssm`: one sent while a key was
    /// held still ends the wait that follows.
    sync_codes: Vec<u16>,
    /// Module B's R9 base was set for its scripts.
    base_set: bool,
    /// Microseconds waited past the script for a first screen: the next long waits give them
    /// back, so the later keys stay where the script put them.
    waited_extra: f64,
    /// Screens taken so far, and when the last key was typed.
    shots: usize,
    shots_at_key: usize,
    /// The CRTC type `crtc_select` chose.
    crtc: CrtcType,
}

impl Run {
    /// Runs the CPC for `us` µs of its time; with `until`, stops early at that SSM code.
    fn emulate(&mut self, us: f64, until: Option<u16>) -> bool {
        if let Some(code) = until
            && let Some(at) = self.sync_codes.iter().position(|c| *c == code)
        {
            self.sync_codes.drain(..=at);
            return true;
        }
        let mut left = us;
        while left > 0.0 {
            self.driver.step(SLICE_US, &mut self.video, &mut NoAudio);
            left -= SLICE_US as f64;
            for code in self.driver.take_ssm_codes() {
                if Some(code) == until {
                    return true;
                }
                if code != 0 && code >> 8 != 0xff {
                    self.screenshot(code);
                } else {
                    self.sync_codes.push(code);
                }
            }
        }
        false
    }

    fn screenshot(&mut self, code: u16) {
        let test = self.test.clone().unwrap_or_else(|| format!("{}?", self.module));
        let name = format!("{test}_{}", (b'A' + self.screen) as char);
        self.screen = self.screen.saturating_add(1);
        self.shots += 1;
        self.log.push(format!("{name},{code:04X}"));
        if !self.video.frame.is_empty() {
            save_png(&self.out.join(format!("{code:04X}.png")), &self.video.frame);
        }
    }

    fn hold(&mut self, keys: &[&'static str], press_us: f64) {
        for k in keys {
            self.driver.press_key(k);
        }
        self.emulate(press_us, None);
        for k in keys {
            self.driver.release_key(k);
        }
    }

    /// `key_output`: each character (or `{group}`) pressed, `\(XXX)` the CPC's named keys.
    fn type_text(&mut self, text: &str) {
        let (press, gap, after_return) = self.keys;
        let mut chars = text.chars().peekable();
        let mut groups: Vec<(Vec<&'static str>, bool)> = Vec::new();
        let mut group: Option<Vec<&'static str>> = None;
        while let Some(c) = chars.next() {
            let mut keys: Vec<&'static str> = Vec::new();
            let mut no_delay = false;
            match c {
                '{' => {
                    group = Some(Vec::new());
                    continue;
                }
                '}' => {
                    if let Some(g) = group.take() {
                        groups.push((g, false));
                    }
                    continue;
                }
                '\\' if chars.peek() == Some(&'(') => {
                    chars.next();
                    let code: String = chars.by_ref().take_while(|c| *c != ')').collect();
                    match named_key(&code) {
                        Some("") => no_delay = true,
                        Some(k) => keys.push(k),
                        None => match code.as_str() {
                            "{" | "}" | "\\" | "'" => {
                                if let Some((k, shift)) = crate::typing::key_of(code.chars().next().unwrap()) {
                                    if shift {
                                        keys.push("Shift");
                                    }
                                    keys.push(k);
                                }
                            }
                            _ => self.log.push(format!("unknown key code \\({code})")),
                        },
                    }
                }
                // A letter names its key: CSL types it without Shift (Shaker's menus ignore
                // Shift + letter).
                c => {
                    if let Some((k, shift)) = crate::typing::key_of(c.to_ascii_lowercase()) {
                        if shift {
                            keys.push("Shift");
                        }
                        keys.push(k);
                    }
                }
            }
            if no_delay {
                if let Some(last) = groups.last_mut() {
                    last.1 = true;
                }
                continue;
            }
            match group.as_mut() {
                Some(g) => g.extend(keys),
                None if !keys.is_empty() => groups.push((keys, false)),
                None => {}
            }
        }
        for (keys, no_delay) in groups {
            self.hold(&keys, press);
            let wait = if no_delay { 0.0 } else if keys.contains(&"Enter") { after_return } else { gap };
            self.emulate(wait, None);
        }
    }

    fn script(&mut self, name: &str) {
        let name = name.strip_suffix(".CSL").or_else(|| name.strip_suffix(".csl")).unwrap_or(name);
        let path = self.folder.join(format!("{name}.CSL"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            self.log.push(format!("missing script {}", path.display()));
            return;
        };
        // A script that steps the R9 base up itself (X) was written for Shaker 2.7's start at 06.
        let steps_base = text.to_ascii_lowercase().contains("key_output 'x'");
        // A key typed right after another (no wait between) belongs to the same step: it never
        // waits for a screen of its own (B7's double space).
        let mut after_key = false;
        for (n, line) in text.lines().enumerate() {
            let line = line.split(';').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let (command, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
            let follows_key = std::mem::replace(&mut after_key, command == "key_output");
            let rest = rest.trim();
            let quoted = || rest.trim_matches(|c| c == '\'' || c == '"' || c == '‘' || c == '’').to_string();
            match command {
                "csl_version" | "cpc_model" | "gate_array" | "memory_exp" => {}
                // The CRTC type for the next reset (3 runs as 4, the ASIC). A module's script
                // goes on to the next type's with csl_load: each type's screens go to its own
                // folder.
                "crtc_select" => {
                    // 1A and 1B name the two CRTC 1 revisions; both are CRTC 1 here.
                    let kind = rest.trim().trim_end_matches(['A', 'B', 'a', 'b']);
                    if let Some(parent) = self.out.parent() {
                        self.out = parent.join(format!("crtc{kind}"));
                        let _ = std::fs::create_dir_all(&self.out);
                    }
                    self.crtc = match kind {
                        "1" => CrtcType::Type1,
                        "2" => CrtcType::Type2,
                        "3" | "4" => CrtcType::Type4,
                        _ => CrtcType::Type0,
                    };
                }
                "reset" => {
                    let mut config = config();
                    config.crtc = self.crtc;
                    self.driver = Driver::with_config(config);
                    self.base_set = steps_base;
                    self.test = None;
                    self.waited_extra = 0.0;
                }
                "wait" => {
                    let mut us: f64 = rest.parse().unwrap_or(0.0);
                    // Only the long waits between tests give time back; the short ones between
                    // a test's screens stay whole.
                    if us >= 1_000_000.0 {
                        let back = self.waited_extra.min(us / 2.0);
                        us -= back;
                        self.waited_extra -= back;
                    }
                    self.emulate(us, None);
                }
                "wait_ssm0000" => {
                    if !self.emulate(60_000_000.0, Some(0)) {
                        self.log.push(format!("{name}:{}: no SSM 0000 within 60 s", n + 1));
                    }
                }
                "wait_ssm" => {
                    let code = u16::from_str_radix(rest.trim_start_matches("0x"), 16).unwrap_or(0);
                    if !self.emulate(60_000_000.0, Some(code)) {
                        self.log.push(format!("{name}:{}: no SSM {code:04X} within 60 s", n + 1));
                    }
                }
                "key_delay" => {
                    let v: Vec<f64> = rest.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                    if v.len() >= 2 {
                        self.keys = (v[0], v[1], *v.get(2).unwrap_or(&v[1]));
                    }
                }
                "key_output" => {
                    let text = quoted();
                    // A key typed at Shaker's menu picks a test; spaces go to its next screen.
                    let pick = text.trim();
                    // The scripts' waits were timed on one machine with Shaker 2.6. A test's length
                    // depends on where its sync search starts (it slides 1 us a frame), and 2.7
                    // takes longer on some tests (A4, U; Bounga's R4 search runs 46 s on CRTC 1
                    // where the script waits 30): a space typed before the screen it is meant to
                    // leave skips that screen. Give the test up to 30 s more to show it.
                    if self.test.is_some() && text == " " && !follows_key && self.shots == self.shots_at_key {
                        let mut waited = 0.0;
                        while self.shots == self.shots_at_key && waited < 30_000_000.0 {
                            self.emulate(20_000.0, None);
                            waited += 20_000.0;
                        }
                        self.waited_extra += waited;
                        self.log.push(format!("{name}:{}: waited {:.2} s more for the first screen", n + 1, waited / 1e6));
                    }
                    // Shaker 2.7's module B starts with R9 base 06 on some CRTC types (07 on CRTC 1);
                    // scripts written for 2.6 expect 07 (X steps it up) before the first test. The
                    // module keeps the base at &75AE.
                    if self.module == 'B'
                        && pick == "1"
                        && !std::mem::replace(&mut self.base_set, true)
                        && self.driver.peek(0x75ae) == 6
                    {
                        self.type_text("x");
                    }
                    if !pick.is_empty() && pick != " " && !pick.contains("RUN") {
                        let key = if pick == "\\(COP)" { "COPY".to_string() } else { pick.to_uppercase() };
                        self.test = Some(format!("{}{key}", self.module));
                        self.screen = 0;
                        // Time a test overran is given back within that test only: taken from the
                        // next test's waits it skips that test's screens (DH's 1.2 s steps).
                        self.waited_extra = 0.0;
                    }
                    self.type_text(&text.replace("SHAKE26", "SHAKE27"));
                    self.shots_at_key = self.shots;
                }
                "disk_insert" => {
                    // The disk sits next to the module folders; scripts made for Shaker 2.6 name its
                    // disk, and 2.7 is the one Shakerland offers.
                    let name = quoted().to_lowercase().replace("shaker26", "shaker27");
                    let file = [self.folder.join(&name), self.folder.join("..").join(&name)].into_iter().find(|f| f.is_file()).unwrap_or_else(|| self.folder.join(&name));
                    match std::fs::read(&file) {
                        Ok(image) => self.driver.load_disk(0, image, file),
                        Err(e) => self.log.push(format!("{name}:{}: {}: {e}", n + 1, file.display())),
                    }
                }
                "csl_load" => self.script(&quoted()),
                "screenshot_name" => self.shot_name = quoted(),
                "screenshot" => {
                    let name = if self.shot_name.is_empty() { format!("{name}-{}", n + 1) } else { self.shot_name.clone() };
                    save_png(&self.out.join(format!("{name}.png")), &self.video.frame);
                    self.log.push(format!("screenshot {name}"));
                }
                other => self.log.push(format!("{name}:{}: not run: {other}", n + 1)),
            }
        }
    }
}

/// CSL's named keys as the CPC's key names ("" for KOF, no delay before the next key).
fn named_key(code: &str) -> Option<&'static str> {
    Some(match code {
        "ESC" => "Escape",
        "TAB" => "Tab",
        "CAP" => "CapsLock",
        "SHI" => "Shift",
        "CTR" => "Control",
        "COP" => "Copy",
        "CLR" => "Clear",
        "DEL" => "Delete",
        "RET" => "Enter",
        "ENT" => "NumpadEnter",
        "ARL" => "ArrowLeft",
        "ARR" => "ArrowRight",
        "ARU" => "ArrowUp",
        "ARD" => "ArrowDown",
        "FN0" => "Numpad0",
        "FN1" => "Numpad1",
        "FN2" => "Numpad2",
        "FN3" => "Numpad3",
        "FN4" => "Numpad4",
        "FN5" => "Numpad5",
        "FN6" => "Numpad6",
        "FN7" => "Numpad7",
        "FN8" => "Numpad8",
        "FN9" => "Numpad9",
        "KOF" => "",
        _ => return None,
    })
}

pub(crate) fn save_png(path: &Path, rgba: &[u8]) {
    use drawnui::skia::{AlphaType, ColorType, Data, EncodedImageFormat, ImageInfo, images};
    let info = ImageInfo::new((SCREEN_BUFFER_WIDTH as i32, SCREEN_BUFFER_HEIGHT as i32), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let Some(image) = images::raster_from_data(&info, Data::new_copy(rgba), SCREEN_BUFFER_WIDTH * 4) else { return };
    #[allow(deprecated)]
    if let Some(png) = image.encode(None, EncodedImageFormat::PNG, 100) {
        let _ = std::fs::write(path, png.as_bytes());
    }
}

#[test]
#[ignore = "runs Shaker from its CSL scripts, minutes per module (SHAKER_CSL, SHAKER_OUT)"]
fn shaker() {
    let (Ok(csl), Ok(out)) = (std::env::var("SHAKER_CSL"), std::env::var("SHAKER_OUT")) else { return };
    let scripts = std::env::var("SHAKER_SCRIPTS").unwrap_or_else(|_| "A-1,B-1,C-1,D-1,E-1".into());
    for script in scripts.split(',') {
        let module = script.chars().next().unwrap_or('A');
        let crtc = script.rsplit('-').next().unwrap_or("1");
        let folder = PathBuf::from(&csl).join(format!("MODULE_{module}"));
        let out = PathBuf::from(&out).join(format!("crtc{crtc}"));
        let _ = std::fs::create_dir_all(&out);
        let mut run = Run {
            driver: Driver::with_config(config()),
            video: Video::default(),
            folder,
            out: out.clone(),
            keys: (19968.0, 19968.0, 19968.0),
            module,
            test: None,
            screen: 0,
            log: Vec::new(),
            shot_name: String::new(),
            sync_codes: Vec::new(),
            base_set: false,
            waited_extra: 0.0,
            shots: 0,
            shots_at_key: 0,
            crtc: CrtcType::Type0,
        };
        let start = std::time::Instant::now();
        run.script(&format!("SHAKER-{script}"));
        println!("{script}: {} lines in the log, {:.0} s", run.log.len(), start.elapsed().as_secs_f64());
        let _ = std::fs::write(out.join(format!("log-{script}.csv")), run.log.join("\n"));
    }
}

/// Any CSL script: `CSL_FILE=<script.CSL>` (disks next to it), `CSL_OUT=<folder>` for its screenshots.
#[test]
#[ignore = "plays a CSL script (CSL_FILE, CSL_OUT)"]
fn csl() {
    let (Ok(file), Ok(out)) = (std::env::var("CSL_FILE"), std::env::var("CSL_OUT")) else { return };
    let file = PathBuf::from(file);
    let out = PathBuf::from(out);
    let _ = std::fs::create_dir_all(&out);
    let mut run = Run {
        driver: Driver::with_config(config()),
        video: Video::default(),
        folder: file.parent().unwrap().to_path_buf(),
        out: out.clone(),
        keys: (19968.0, 19968.0, 19968.0),
        module: '-',
        test: None,
        screen: 0,
        log: Vec::new(),
        shot_name: String::new(),
        sync_codes: Vec::new(),
        base_set: false,
        waited_extra: 0.0,
        shots: 0,
        shots_at_key: 0,
        crtc: CrtcType::Type0,
    };
    let name = file.file_stem().unwrap().to_string_lossy().into_owned();
    let start = std::time::Instant::now();
    run.script(&name);
    println!("{name}: {:.0} s", start.elapsed().as_secs_f64());
    let _ = std::fs::write(out.join(format!("log-{name}.csv")), run.log.join("
"));
}



