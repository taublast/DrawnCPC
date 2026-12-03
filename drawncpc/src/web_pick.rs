//! The browser's file picker (Insert disk or tape): the page shows its own `<input type="file">`
//! and hands the picked file to the app through `drawncpc_file_picked`. The desktop has rfd.

use std::ffi::{CString, c_char};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

unsafe extern "C" {
    fn emscripten_run_script(script: *const c_char);
}

/// A file the page handed over, until the next frame takes it: its name and its bytes.
static PICKED: Mutex<Option<(String, Vec<u8>)>> = Mutex::new(None);

/// The picker closed, with a file or without: the keyboard goes back to the CPC screen.
static CLOSED: AtomicBool = AtomicBool::new(false);

/// What the picker offers: disks, tapes, and the ZIPs they come in.
const ACCEPT: &str = ".dsk,.cdt,.tzx,.zip";

/// Opens the browser's file picker. Called from a menu line or a button: the click is the user
/// gesture the browser asks for.
pub fn open() {
    // Runs inside the module's scope: `_drawncpc_alloc`, `_drawncpc_file_picked` and `HEAPU8` are
    // its exports and memory view (read again after the allocation, which may grow the memory).
    // iOS greys out files whose type it does not know (.dsk, .cdt, .tzx), so an iPhone or iPad
    // gets no filter; the file's content says what it is. iOS also never reports the pick of an
    // input that is not in the page: the input sits in the page until it has the file.
    let script = format!(
        "(() => {{ const input = document.createElement('input'); input.type = 'file';
          const ios = /iPad|iPhone|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
          if (!ios) input.accept = '{ACCEPT}';
          input.style.cssText = 'position:fixed;left:-1000px;top:0;width:1px;height:1px;opacity:0';
          document.querySelectorAll('input[data-drawncpc-pick]').forEach((old) => old.remove());
          input.dataset.drawncpcPick = '1'; document.body.appendChild(input);
          const closed = () => {{ input.remove(); window.focus(); _drawncpc_picker_closed(); }};
          input.oncancel = closed;
          input.onchange = async () => {{
            const file = input.files && input.files[0]; closed(); if (!file) return;
            const bytes = new Uint8Array(await file.arrayBuffer());
            const name = new TextEncoder().encode(file.name);
            const at = _drawncpc_alloc(bytes.length); HEAPU8.set(bytes, at);
            const nameAt = _drawncpc_alloc(name.length); HEAPU8.set(name, nameAt);
            _drawncpc_file_picked(at, bytes.length, nameAt, name.length);
          }};
          input.click(); }})()"
    );
    let script = CString::new(script).expect("no NUL in the script");
    unsafe { emscripten_run_script(script.as_ptr()) };
}

/// Hands `bytes` to the visitor as a download named `name`. Called from a menu line: the click is
/// the user gesture the browser asks for.
pub fn save(name: &str, bytes: &[u8]) {
    let name: String = name.chars().filter(|c| !matches!(c, '\'' | '\\' | '\n' | '\r')).collect();
    let script = format!(
        "(() => {{ const data = HEAPU8.slice({at}, {end});
          const url = URL.createObjectURL(new Blob([data], {{ type: 'application/octet-stream' }}));
          const a = document.createElement('a'); a.href = url; a.download = '{name}';
          document.body.appendChild(a); a.click(); a.remove();
          setTimeout(() => URL.revokeObjectURL(url), 30000); }})()",
        at = bytes.as_ptr() as usize,
        end = bytes.as_ptr() as usize + bytes.len(),
    );
    let script = CString::new(script).expect("no NUL in the script");
    unsafe { emscripten_run_script(script.as_ptr()) };
}

/// The file picked since the last call.
/// Whether the picker closed since the last call.
pub fn closed() -> bool {
    CLOSED.swap(false, Relaxed)
}

/// For the page: the picker closed (a file was picked or the picker was cancelled).
#[unsafe(no_mangle)]
pub extern "C" fn drawncpc_picker_closed() {
    CLOSED.store(true, Relaxed);
}

pub fn take() -> Option<(String, Vec<u8>)> {
    PICKED.lock().ok()?.take()
}

/// For the page: `len` bytes of wasm memory to copy a picked file into. `drawncpc_file_picked`
/// takes them back.
#[unsafe(no_mangle)]
pub extern "C" fn drawncpc_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// For the page: the picked file's bytes and name, each from `drawncpc_alloc`.
#[unsafe(no_mangle)]
pub extern "C" fn drawncpc_file_picked(bytes: *mut u8, len: usize, name: *mut u8, name_len: usize) {
    let take = |at: *mut u8, len: usize| unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(at, len)) }.into_vec();
    let bytes = take(bytes, len);
    let name = String::from_utf8_lossy(&take(name, name_len)).into_owned();
    if let Ok(mut picked) = PICKED.lock() {
        *picked = Some((name, bytes));
    }
}
