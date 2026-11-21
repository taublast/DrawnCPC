# ronald-drawnui TODO

How this repo is kept (private; mdm/ronald is the `upstream` remote):
- `ronald-core` changes: upstream style (`cargo fmt`, his tests), one feature per `core/<name>`
  branch, additive to his `Driver` API, never mixed with frontend commits: each can become a
  pull request to mdm/ronald if we ever decide to.
- `ronald-drawnui` is our own app: menus, settings and system UI are designed by us.
- `ronald-egui` stays untouched. Merge upstream master regularly.

Found while building the first version; none of it blocks the main path.

- Sound: an AudioSink for DrawnUI hosts (planned next phase). DrawnUI for Rust has no audio output
  yet: needed first, for the CPC sound chip and the drive sound alike.
- Drive sound (Nick chose 2026-11-20): GENERATED in code, no recordings (none free exists for the
  3-inch drive): motor hum and whine, head load clunk, head step clicks timed to the real FDC
  seeks, read texture while sectors stream. Built with tuning knobs: Nick knows the real sound by
  ear and tunes it. Needs core events (motor on/off, head steps) on a `core/` branch.
- Tape: `.cdt` loading is empty in ronald-core (`cdt_file.rs`).
- Snapshots: `.sna` is empty in ronald-core; `Driver::save_snapshot` / `load_snapshot` are `todo!()`.
- Browser: no way to insert a disk yet (no file dialog on emscripten). DrawnUI for Rust has no
  file drop on any host: an engine feature, needs a decision first.
- Joystick: arrows + a fire key as CPC joystick 0, switchable (games that read only the joystick).
- Models: 464 / 664 choice (needs their ROMs; 6128 only now).
- Phones: an on-screen CPC keyboard for Android / iOS.
- Desktop hover on the toolbar buttons is coded but not seen by me (I do not move the mouse).
- Recent lines are kept on the desktop only (the browser forgets them on reload).
- Eject disk: ronald-core has no eject yet (Driver::load_disk only).
- Sound: the CPC's sound chip is created at the device's rate once; after a device change with another rate the pitch is off until restart (ronald-core builds its PSG once).
- Tuning panel: no scroll; on a window under ~720 pt tall its bottom is cut.
- Core panic traps: ronald-core still has ~30 `todo!()` / `unimplemented!()` a program can reach (FDC
  NOT READY paths and data register reads, gate array and PSG port modes, some Z80 operand forms,
  instruction decoding). Interrupt modes 0/2 were one (Boulder Dash crash, fixed on
  core/interrupt-modes). Fix each the moment a program hits it (crash.log names it), or audit them.
- drawnui-audio is pinned to a DrawnUi.Rust commit (git file:// dependency, now f55a26c, no file decoders): move the pin when the add-on changes.
- A disk image the core refuses (damaged file) still shows its name in the top bar: the core reports no load result yet.
- Tools: the disassembly has no bytes column (the core reads code as the CPU sees it, ROM
  included; Driver::peek reads RAM only). Wheel up steps back 2 bytes a notch (Z80 instructions
  have no fixed length), so the first line can land mid-instruction until the next notch.
- Tools: Escape in a field of a tool screen first leaves the field (DrawnUI editor rule), a second
  Escape goes back to the CPC.
- Tools: Listing is checked against the 6128 BASIC ROM; a 464 ROM needs its own keyword table
  check when the 464 comes.
- Debugger: while any breakpoint exists the core records its debug events, about twice the
  emulation work (1.5 to 2.9 ms per 20 ms frame, measured release, 2026-11-21); none without one.
- Debugger: the debugger, chip and hex editor (non-RAM views) screens read the core's full debug
  snapshot once a frame while they show (memory copies of about 300 KB).
- Emulation bugs found with the Software catalogue (2026-11-21), all free usebox.net games, left out
  of the built-in source until fixed: Dawn of Kernel and Magica reset to BASIC (Magica after about
  40 s of its title), Brick Rick and Kitsune's Curse stay black, The Heart of Salamanderland shows
  stripes instead of its screens. Repro: RONALD_START_DISK=<their DSK> with the start_disk test;
  compare with the author's screenshots in each ZIP (emulator-repro skill). Their ZIPs:
  usebox.net/jjm/<name>/<name>.zip.
- Software sources not built in yet: itch.io answers 429 to anything but a browser (its API needs
  a key of an itch account), Demozoo sits behind a Cloudflare browser check and its API now needs an
  account. Both would need such an account or key.
- Software: CPC-Power's download check (letters to type) is shown in the app; its descriptions are
  in French (the site's own text). Its pages answer no browser page (CORS): desktop only.
- Software: in the browser, downloads work only from sites that allow it (CORS; GitHub does,
  usebox.net and sean.co.uk do not): those titles say so and offer the author's page.
- Software: the desktop build now carries the http feature (ureq with rustls), about 1-2 MB more.
- drawnui is pinned to DrawnUi.Rust 8c51c26 (git file://, instant popup windows, web pictures in SkiaImage): back to `version = "1.0"` from crates.io once the next release carries them.
