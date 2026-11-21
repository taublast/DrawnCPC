DrawnCPC
========

DrawnCPC is an Amstrad CPC 6128 emulator for the desktop and the browser. It runs on the
emulation core of [Ronald](https://github.com/mdm/ronald) and draws its whole interface with
[DrawnUI for Rust](https://crates.io/crates/drawnui).

![Ikari Warriors running in DrawnCPC](docs/game.png)

## What it does

* **Runs CPC software from disk images (DSK).** Start disk (the Commands menu, or the green Play in the bar) types the
  command that starts a disk, as WinAPE's autorun does. A disk of music with no program of its own
  starts the program that plays it (Soundtrakker 128 for its songs, The Soundtrakker Player for
  compiled tunes), then goes back in the drive for it to read.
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
* **Plays chip music.** A title of .YM tunes (such as Genesis8bit's collections of CPC game music)
  opens a tune player: play and pause, previous and next, the tune's name, author and length.
  The tunes are played by Arnaud Carré's ST-Sound, built in.
* **Joystick on the keyboard.** The arrows move, Left Ctrl and Right Ctrl fire. Joystick → Assign keys…
  maps any key; Joystick → Use joystick switches it on and off.
* **Commands from the menu.** Run, Cat, List and Cls are typed for you, and the commands you typed are
  kept in Recent.
* **Every key is the CPC's.** The app has no keyboard shortcut of its own; its menus open with the
  mouse. F1 to F9 are the CPC's f1 to f9 and F10 its f0 (its function keys, also on the numeric pad);
  Alt+F4 closes the window.
* **Sound.** The CPC's sound chip, and the clicks and hum of the disk drive (Sound → Tune drive sound…).

## Tools

The Tools menu gives what a Multiface or a monitor gave on the real machine, each on a screen of its own:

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
http. It needs emsdk's tools on PATH and `rustup target add wasm32-unknown-emscripten`. CPC-Power and
Genesis8bit do not let a browser page read them, so the browser build lists the Internet Archive and
added sources only.

## The repository

* `ronald-drawnui`: the DrawnCPC app.
* `ronald-core`: the emulator core, from Ronald. Each change to it is on a branch of its own,
  `core/<what it fixes>`, made from `master` as Ronald's own branches are, then merged into `drawnui`.
* `ronald-egui`: Ronald's own egui frontend, kept as it is.

## Credits

The emulation core is Ronald by Marc Dominik Migge, under the MIT license (see `LICENSE`). Sound comes
from the [psg](https://github.com/thedjinn/psg-rs) crate. The .YM tune player is
[ST-Sound](https://github.com/arnaud-carre/StSound) by Arnaud Carré, under the MIT license
(`ronald-drawnui/third_party/StSound`). Amstrad allows the CPC ROMs to be shipped with
emulators.
