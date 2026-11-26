DrawnCPC
========

DrawnCPC is an Amstrad CPC 6128 emulator for the desktop and the browser. Its emulation core is
based on [Ronald](https://github.com/mdm/ronald) by Marc Dominik Migge and reworked for DrawnCPC
(see "The emulation core"); its whole interface is drawn with
[DrawnUI for Rust](https://crates.io/crates/drawnui).

![Ikari Warriors running in DrawnCPC](docs/game.png)

## What it does

* **Runs CPC software from disk images (DSK).** Start disk (the Commands menu, or the green Play in the bar) types the
  command that starts a disk, as WinAPE's autorun does. A disk of music with no program of its own
  starts the program that plays it (Soundtrakker 128 for its songs, The Soundtrakker Player for
  compiled tunes), then goes back in the drive for it to read.
* **Split-mode and modern overscan tricks.** The reworked core runs split screens (CRTC
  "rupture"), overscan and the other screen tricks of modern CPC demos.
* **Finds software for you.** File → From Internet… is a catalogue of thousands of CPC titles, with
  search, a filter per source, and the same title from several places grouped into one card:
  * the Internet Archive's CPC library,
  * CPC-Power, its database of 20,000 programs (its export, fetched once a day),
  * Genesis8bit's free and ex-commercial games, demos, disk zines, music, graphics and utilities,
  * pouet.net, the demoscene's prods for the CPC (demos, intros, diskmags, music disks), from its
    weekly data dump,
  * index files you add by address.

  Play downloads the title, keeps it, puts it in drive A and starts it. A ZIP of several disks offers
  each one. A ZIP of loose CPC files becomes a disk. On the desktop, lists and pictures are kept on disk,
  so the catalogue opens at once and updates in the background.
* **Saves to its disks.** SAVE, a game's high scores or a formatted disk go into the disk in drive A;
  on the desktop into its file, after a copy of the file as it was (`<name>.dsk.bak`). In the
  browser the disk keeps them for the visit.
* **Plays chip music.** A title of .YM tunes (such as Genesis8bit's collections of CPC game music)
  opens a tune player: play and pause, previous and next, the tune's name, author and length.
  The tunes are played by Arnaud Carré's ST-Sound, built in.
* **Joystick on the keyboard.** The arrows move, Left Ctrl and Right Ctrl fire; Settings → Joystick
  switches it on and off and puts it on any keys.
* **Commands.** Reset starts the CPC afresh; Run, Cat, List and Cls are typed for you, and the commands you typed are
  listed under Typed lately.
* **Every key is the CPC's, but one.** F10 takes the keyboard to the menus (Escape gives it back).
  COPY is on Left Alt, f1 to f9 on F1 to F9 and on the numeric pad (f0 there too). Settings →
  Keyboard puts COPY, ESC, TAB, CONTROL, the function keys and the menu key on any PC key.
* **English or French 6128.** Settings → Keyboard picks the CPC: the English 6128 (QWERTY) or the
  French one, with its own ROMs (AZERTY, é, è, à, ù, ç). PC keys go by what they type (any PC layout)
  or by where they sit, for games that read keys by place.
* **The CPC's keyboard on screen.** The keyboard button in the top bar (or Settings → Keyboard)
  shows the 6128's keyboard under its screen: click or touch its keys; SHIFT and CONTROL stay down for
  the next key. The keys the CPC holds light up, whatever pressed them. On a phone-wide window its
  keys grow taller and the function and cursor keys get a row of their own.
* **Sound.** The CPC's sound chip, and the clicks and hum of the disk drive (Settings → Sound, with
  its tuning).
* **Settings** keep the keys, the joystick and the sound, on the desktop and in the browser.
* **Help** → How to use explains it all on one page; Help → About gives the version and credits.

## Tools

The Debug menu gives what a Multiface or a monitor gave on the real machine, each on a screen of its own:

* **Freeze** stops the CPC where it stands; Resume lets it go on.
* **Debugger**: the Z80's registers (each can be set, each flag switched), step into, over
  and out, and breakpoints on an address, on a memory read or write, or on a register value.
* **Hex editor**: memory, RAM banks and ROMs, edited in hex or as text.
* **Disassemble**: the code around any address; a click on a line sets a breakpoint there.
* **Listing**: the BASIC program in memory, protected or not, as LIST would show it.
* **CRTC, Gate Array, Disk controller**: the video chip's registers, the screen mode and palette, the
  disk controller's state and its breakpoints.

Text on these screens can be selected and copied (drag, double click, right click → Copy, Ctrl+C), and is
read by screen readers; every control works from the keyboard.

![The debugger](docs/debugger.png)

## Running it

Desktop (tested on Windows), from `ronald-drawnui`:

```
cargo run --release
```

Browser: `web.ps1` (or `web.sh`) builds the page into `ronald-drawnui/dist`; serve that folder over
http. It needs emsdk's tools on PATH and `rustup target add wasm32-unknown-emscripten`. For the
CPC-Power, Genesis8bit and Pouët sources in the browser, see the next section.

## The browser build and CORS

A web page may read an answer from another site only when that site allows it, with an
`Access-Control-Allow-Origin` header (CORS). This holds for every page, whatever it is written in:
JavaScript, Blazor or, as here, Rust compiled to WebAssembly. The desktop app is not a web page and
reads any site.

* The Internet Archive allows it (its `/cors/` addresses), so its list, covers and disks work in any
  browser build.
* CPC-Power, Genesis8bit and pouet.net / scene.org send no such header. A browser page cannot read
  them directly.

For those three sources the browser build can go through a small helper: `cors-worker/`, a
Cloudflare Worker of about a hundred lines. It reads the address the page asks for, only from those
sites (an allow-list), and returns the answer with the header the browser needs. Lists and pictures
stay in Cloudflare's edge cache for a few hours to a week, so the sites are asked rarely. For
CPC-Power's download check it keeps the site's session cookie for the page and sends the typed
letters as a form, the same steps the desktop app takes. You still type the letters yourself.

The helper is optional:

* Built without it, the browser version shows the Internet Archive and your own disks and tapes
  (File > Insert disk or tape), and leaves the three other sources out.
* With it, the browser version offers what the desktop offers: the lists, covers, details,
  one-click downloads and CPC-Power's check.

To run your own:

```
cd cors-worker
npx wrangler deploy
```

This needs a Cloudflare account (the free plan is enough). Then build the browser version with the
helper's address:

```
$env:DRAWNCPC_PROXY = "https://<your worker>/fetch"   # web.sh: DRAWNCPC_PROXY=... ./web.sh
./web.ps1
```

To serve it under your own site's domain, add a route to `cors-worker/wrangler.toml` (the file shows
how). When the page and the helper share a domain, `/fetch` alone is enough. For local tests,
`npx wrangler dev` runs the helper on your machine.

## The emulation core

DrawnCPC's core started from Ronald and has been reworked to run CPC software as the machine does:

* **Z80:** interrupts in modes 0, 1 and 2, sampled and answered with the CPC's timing (the bus waits,
  the shorter response after some instructions), port reads and writes at the right moment, the
  refresh register, and instructions Ronald did not decode (JP (IX), JP (IY), LD SP,IX, LD SP,IY).
* **CRTC (6845):** frames counted as the chip does, so split-mode ("rupture") and overscan code shows
  as on the CPC; the picture locks to HSYNC as a monitor does.
* **Gate Array:** its interrupt counter and acknowledge as on the CPC.
* **Sound:** the CPC's AY-3-8912 (not a YM2149), with its register reads and port writes.
* **PPI:** the control port's bit set / reset mode.
* **Disk controller and disks:** writes and formats (SAVE, high scores); READ ID gives a track's
  sectors in turn as the disk rotates; DSK and
  extended DSK images with unformatted tracks, real sector lengths and loose headers; damaged images
  are refused instead of stopping the emulator.
* **Tape:** .cdt / .tzx images played into the cassette input.
* **No stop on any program:** every Z80 opcode runs (a test runs them all), and the chips answer
  what the CPC answers (mode 3, the disk controller's odd cases) instead of stopping the emulator.
* **For the tools:** reading and writing memory and registers while the CPC runs (the debugger and
  the hex editor).

Each of these is a branch of its own (`core/<what it does>`), made from Ronald's `master`, so each
can also go back to Ronald.

## The repository

* `ronald-drawnui`: the DrawnCPC app.
* `ronald-core`: DrawnCPC's emulation core, based on Ronald's. Each change to it is on a branch of its
  own, `core/<what it does>`, made from `master` as Ronald's own branches are, then merged into
  `drawnui`.
* `ronald-egui`: Ronald's own egui frontend, kept as it is.
* `cors-worker`: the optional helper the browser build reads CPC-Power, Genesis8bit and pouet.net
  through (see "The browser build and CORS").

## Credits

The emulation core is based on Ronald by Marc Dominik Migge, under the MIT license (see `LICENSE`),
and reworked for DrawnCPC. Sound comes
from the [psg](https://github.com/thedjinn/psg-rs) crate. The .YM tune player is
[ST-Sound](https://github.com/arnaud-carre/StSound) by Arnaud Carré, under the MIT license
(`ronald-drawnui/third_party/StSound`). The CRTC is emulated from the technical information of
the "Amstrad CPC CRTC Compendium" by Longshot (Logon System), CC BY-NC-ND. Amstrad allows the CPC
ROMs to be shipped with emulators.
