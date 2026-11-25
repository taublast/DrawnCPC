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
- Tape (2026-11-21, built: `.cdt` / `.tzx` playback in ronald-core `tape.rs`, File > Insert disk
  or tape, CPC-Power tapes, |TAPE + RUN" auto-start, Commands > Start / Rewind / Eject tape):
  - Tapes play in real time (minutes, as on a CPC); fast loading was tried and dropped (Nick).
  - Bug: NinjaGrannies.cdt (archive.org ninjagrannies_202002) stops at 37%: after its 16 KB
    block the CPU runs garbage. Compare RAM with the tape's bytes to find whether the data or an
    instruction is wrong.
  - Blocks not played: CSW (0x18) and generalized data (0x19); a pause of 0 ("stop the tape") plays
    on instead of stopping.
  - No recording (SAVE to tape).
  - Multi-side tapes: each side is its own CPC-Power line; the next side is inserted by hand.
- Browser: what the CPC saves to a disk is kept for the visit only (a download of the written disk
  is not there yet).
- Snapshots: `.sna` is empty in ronald-core; `Driver::save_snapshot` / `load_snapshot` are `todo!()`.
- Browser: File > Insert disk or tape opens the browser's file picker (.dsk, .cdt, .tzx, .zip). Dropping a
  file on the page is not there: DrawnUI for Rust has no file drop on any host (an engine feature).
- Joystick: arrows + a fire key as CPC joystick 0, switchable (games that read only the joystick).
- Models: 464 / 664 choice (needs their ROMs; 6128 only now).
- On-screen CPC keyboard on a phone (2026-11-24): the 6128's layout fits the width, so on a 390 pt wide
  screen a key is about 19 pt wide, too small for fingers. Wants a phone layout (the function keys and
  the cursor keys on rows of their own, taller keys), and the Android / iOS hosts.
- Browser settings are written to IndexedDB every 2 s and when the page goes: a change made less than
  2 s before a reload can be lost.
- Desktop hover on the toolbar buttons is coded but not seen by me (I do not move the mouse).
- Browser: File > Recent (disks and tapes) is kept for the session only (its disks have no paths to
  come back to); the typed lines and the settings are kept.
- Eject disk: ronald-core has no eject yet (Driver::load_disk only).
- Sound: the CPC's sound chip is created at the device's rate once; after a device change with another rate the pitch is off until restart (ronald-core builds its PSG once).
- Tuning panel: no scroll; on a window under ~720 pt tall its bottom is cut.
- Core panic traps: ronald-core still has ~30 `todo!()` / `unimplemented!()` a program can reach (FDC
  NOT READY paths and data register reads, gate array and PSG port modes, some Z80 operand forms,
  instruction decoding). Interrupt modes 0/2 were one (Boulder Dash crash, fixed on
  core/interrupt-modes). Fix each the moment a program hits it (crash.log names it), or audit them.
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
- Software sources not built in yet: itch.io answers 429 to anything but a browser (its API needs
  a key of an itch account), Demozoo sits behind a Cloudflare browser check and its API now needs an
  account. Both would need such an account or key.
- Software: CPC-Power's download check (letters to type) is shown in the app; its descriptions are
  in French (the site's own text). In the browser: through the optional CORS helper (cors-worker/, README), else left out.
- Software: in the browser, downloads work only from sites that allow it (CORS; GitHub does,
  usebox.net and sean.co.uk do not): those titles say so and offer the author's page. CPC-Power,
  Genesis8bit, pouet.net and scene.org go through the optional CORS helper (cors-worker/).
- CORS helper: the right-letters path of CPC-Power's check in the browser (helper waits 5 s, then
  returns the file) is untested end to end: it needs letters typed by a person. Wrong letters tested.
- CORS helper: not deployed yet; the published site needs it deployed and the web build made with
  DRAWNCPC_PROXY. A CPC-Power cover the site answers empty for is fetched again on every card bind in
  the browser (no pictures folder there to remember it as missing).
- Software: the desktop build now carries the http feature (ureq with rustls), about 1-2 MB more.
- Selectable text: two fast clicks on a disassembly line are a double click (selects a word), so the second click does not toggle the breakpoint; single clicks a moment apart do. Check whether drawnui should still deliver the tap there.
- Genesis8bit (2026-11-21): about 1,500 titles from 8 pages (free and ex-commercial games, demos, disk zines, music, graphics, utilities, programming; the "conversions" page is PC remakes, left out). No screenshots there: those cards show the title in the CPC's yellow on blue. Open:
  - 8 LZH archives are left out (no LZH reader).
  - In the browser only through the optional CORS helper (no CORS of its own).
- Other sites from Genesis8bit's links, checked 2026-11-21, none a disk source to list as is: CPCRulez (reviews and articles), Memory Full (its productions link to pouet.net), Amstrad Power / AUA / Octoate (news posts), CPC Game Reviews (reviews and screenshots; downloads link to CPC-Power), acpc.me (books and magazines; about 95 DSKs among user contributions), Amstrad ESP and CPCWiki (Cloudflare check), CPCMANIA (refuses scripts). Ideas: pouet.net (demos, has a JSON API) as a demo source; CPC Game Reviews as screenshots and reviews for titles of other sources.
- .YM tune player (ST-Sound built in): desktop tested; browser tested 2026-11-24 with Genesis8bit's tunes through the CORS helper (plays, clock runs; sound not listened to by the agent). Not run on a Mac yet.
- Pouet (2026-11-21): 704 CPC prods from the weekly dump (data.pouet.net, 15 MB, read off the frame thread, kept as lists/pouet.json). scene.org downloads try mirrors de, nl, us, then its own pick (its default Polish mirror did not answer). RAR / 7-Zip downloads (about 40) say they cannot be unpacked yet. "What A Cool Week-End!" (Benediction): its lower half looked garbled in a headless run, maybe a CRTC trick the core lacks.
