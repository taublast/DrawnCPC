//! .YM tunes (Atari ST and Amstrad chip music recorded register by register, the files STSound
//! plays) through Arnaud Carré's ST-Sound library, built in from third_party/StSound.

use std::ffi::{CStr, c_char, c_int, c_void};

#[repr(C)]
struct Info {
    name: *const c_char,
    author: *const c_char,
    comment: *const c_char,
    kind: *const c_char,
    player: *const c_char,
    seconds: i32,
    ms: i32,
}

unsafe extern "C" {
    fn ymMusicCreateWithRate(rate: c_int) -> *mut c_void;
    fn ymMusicDestroy(music: *mut c_void);
    fn ymMusicLoadMemory(music: *mut c_void, block: *mut c_void, size: u32) -> c_int;
    fn ymMusicCompute(music: *mut c_void, buffer: *mut i16, samples: c_int) -> c_int;
    fn ymMusicSetLoopMode(music: *mut c_void, on: c_int);
    fn ymMusicGetInfo(music: *mut c_void, info: *mut Info);
    fn ymMusicPlay(music: *mut c_void);
    fn ymMusicPause(music: *mut c_void);
    fn ymMusicIsOver(music: *mut c_void) -> c_int;
    fn ymMusicGetPos(music: *mut c_void) -> u32;
}

/// One loaded tune.
pub struct Tune {
    music: *mut c_void,
    pub name: String,
    pub author: String,
    pub comment: String,
    /// Its length; 0 when the file does not say.
    pub length_ms: u32,
    samples: Vec<i16>,
}

// The library's object is used by one thread at a time (behind the player's lock).
unsafe impl Send for Tune {}

impl Tune {
    /// The tune in `file` (a .YM, LHA-packed or not), rendered at `rate` samples a second.
    pub fn load(file: &[u8], rate: u32) -> Option<Tune> {
        unsafe {
            let music = ymMusicCreateWithRate(rate as c_int);
            if music.is_null() {
                return None;
            }
            // The library may unpack in place: it gets a copy.
            let mut copy = file.to_vec();
            if ymMusicLoadMemory(music, copy.as_mut_ptr().cast(), copy.len() as u32) == 0 {
                ymMusicDestroy(music);
                return None;
            }
            ymMusicSetLoopMode(music, 0);
            let mut info = std::mem::zeroed::<Info>();
            ymMusicGetInfo(music, &mut info);
            let text = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().trim().to_owned() };
            Some(Tune {
                music,
                name: text(info.name),
                author: text(info.author),
                comment: text(info.comment),
                length_ms: info.ms.max(0) as u32,
                samples: Vec::new(),
            })
        }
    }

    pub fn play(&mut self) {
        unsafe { ymMusicPlay(self.music) }
    }

    pub fn pause(&mut self) {
        unsafe { ymMusicPause(self.music) }
    }

    pub fn is_over(&self) -> bool {
        unsafe { ymMusicIsOver(self.music) != 0 }
    }

    pub fn position_ms(&self) -> u32 {
        unsafe { ymMusicGetPos(self.music) }
    }

    /// The next samples of the tune into `out`, from -1 to 1 (silence when paused or over).
    pub fn fill(&mut self, out: &mut [f32]) {
        self.samples.resize(out.len(), 0);
        unsafe { ymMusicCompute(self.music, self.samples.as_mut_ptr(), out.len() as c_int) };
        for (o, s) in out.iter_mut().zip(&self.samples) {
            *o = *s as f32 / 32768.0;
        }
    }
}

impl Drop for Tune {
    fn drop(&mut self) {
        unsafe { ymMusicDestroy(self.music) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ym_tune_loads_and_sounds() {
        let mut tune = Tune::load(include_bytes!("../tests/fixtures/ancool1.ym"), 44100).expect("the tune did not load");
        tune.play();
        let mut out = vec![0.0f32; 44100];
        tune.fill(&mut out);
        let loud = out.iter().filter(|s| s.abs() > 0.01).count();
        assert!(loud > 1000, "a second of the tune is silent: {loud} loud samples");
        assert!(tune.position_ms() >= 900, "{}", tune.position_ms());
        assert!(Tune::load(b"not a tune", 44100).is_none());
        eprintln!("YM {:?} by {:?}, {} ms", tune.name, tune.author, tune.length_ms);
    }

    /// YM_ZIP=<a ZIP of .YM tunes>: every tune loads and sounds.
    #[test]
    fn real_tunes() {
        let Ok(path) = std::env::var("YM_ZIP") else { return };
        let zip = std::fs::read(path).unwrap();
        for name in crate::zip::names(&zip).unwrap().into_iter().filter(|n| n.to_lowercase().ends_with(".ym")) {
            let bytes = crate::zip::read(&zip, &name).unwrap();
            let mut tune = Tune::load(&bytes, 44100).unwrap_or_else(|| panic!("{name} did not load"));
            tune.play();
            let mut out = vec![0.0f32; 88200];
            tune.fill(&mut out);
            let loud = out.iter().filter(|s| s.abs() > 0.01).count();
            eprintln!("YM {name}: {:?} by {:?}, {} s, {loud} loud samples in 2 s", tune.name, tune.author, tune.length_ms / 1000);
            assert!(loud > 0, "{name} is silent");
        }
    }
}
