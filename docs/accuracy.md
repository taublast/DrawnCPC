# DrawnCPC accuracy

Measured on 2026-11-26 on DrawnCPC `drawnui` at commit dfad988. Ronald's original core, measured
the same way, matched 97 of 472 Shaker screens.

## Summary

| Suite | What it checks | Result |
|---|---|---|
| ZEXDOC | Z80 instructions, documented flags | 67 of 67 match real Z80 |
| ZEXALL | Z80 instructions, all flags | 67 of 67 match |
| z80test 1.2a: z80full, z80flags, z80doc, z80docflags, z80ccf, z80memptr | all flags, MEMPTR (WZ), Q latch after SCF / CCF | 960 of 960 match |
| Z80 Full Test, CPC build | z80test on CPC itself | all tests pass |
| Plustest (Richard Wilson), instruction timing | every opcode's length in NOPs | all match |
| Plustest, interrupt wait states | interrupt's timing after each opcode | all match except IM 0 (ED 46, 4E, 66, 6E) |
| Shaker 2.7, CRTC 0 | video chips (CRTC, Gate Array, monitor sync), against AMSpiriT-lite | 216 of 472 screens match, 182 more close; 19 of 51 tests match on every screen, 12 more with small differences |
| Shaker 2.7, CRTC 1 | same, CRTC type 1 (UM6845R) | 98 of 465 screens match, 129 more close (92 and 102 when it runs as type 0) |

## Z80

Run on CPU alone over 64 KB of RAM (`ronald-core/src/system/cpu/z80_suites.rs`): ZEXDOC and ZEXALL
as CP/M programs (BDOS print calls caught), z80test as ZX Spectrum programs (RST 10h and CHAN-OPEN
caught, even ports answering as a Spectrum's ULA). Harness checked against an independent emulator
(the iz80 crate).

* Every instruction gives Zilog NMOS Z80's flags, undocumented bits 5 and 3 included; MEMPTR (WZ)
  and Q latch are modelled, so BIT n,(HL), SCF and CCF read them as the chip does.
* CPC build of Z80 Full Test (CPC-Power #12883), run on whole emulated CPC: all tests pass.

## Instruction and interrupt timing (Plustest)

Richard Wilson's CPC and CPC+ test suite, run headless from `dev/accuracy/PLUSPAGES.CSL`:

* Instruction timing: every opcode of main, CB, ED, DD, FD, DD CB and FD CB pages has CPC's length.
* Interrupt wait states: every opcode matches; IM 1 interrupts take 5 µs, IM 2 interrupts 7 µs. IM 0
  is taken as IM 1 (CPC's firmware never uses it), so ED 46, 4E, 66 and 6E differ.
* Other pages (HSYNC, split and soft scroll, VSYNC / R52, registers 0, 4 and 9) draw pictures with
  no verdict of their own; their screens are kept with the run for a later comparison.

## Video chips (Shaker 2.7)

Shaker run headless from its own CSL scripts (`ronald-drawnui/src/shaker.rs`): each SSM code a test
sends saves CPC frame at that moment; each CRTC type's screens go to their own folder. Each screen is
compared with AMSpiriT-lite 1.15's capture of the same code (portal's emulator closest to real
machine). AMSpiriT-lite's captures are lossy WebP, so DrawnCPC's screen goes through the same
compression first; both are mapped to CPC's 27 colours and aligned: match = 99 % of pixels or more,
close = 93 % or more. Screens that are not a match also go on side-by-side sheets with real-CPC photo
for a human eye.

What the emulation follows (Amstrad CPC CRTC Compendium by Longshot): CRTC 0 counted as chip counts
(pointer, DISPEN with R1, R6 and skew, HSYNC and VSYNC from R3, VSYNC protection, C0 = 0, 1, 2
states, R0 = 0 and 1, R2 / R3 written in time, half character of border, interlace sync and video
mode with frame parity, extra line and mid-line VSYNC); Gate Array's own 26-line VSYNC and its mode
change after an HSYNC of 2 µs or more, at 6th pixel; a monitor whose line oscillator follows C-HSYNC
over a few lines (so split-mode, two-HSYNC lines and R2 / R3 tricks bend the picture as on a CTM),
with R3.JIT's quarter µs. CRTC types 1, 2 and 4 have their own counting (last line decided at line's
end, adjust lines counted apart), VSYNC rules and length, R6 border, register reads and CRTC 1's status
register.

### CRTC 0

| Test | Name | Match | Close | Differ | Not captured | Verdict |
|---|---|---|---|---|---|---|
| A1 | UPDATE VRAM VS CRTC/GA | 5/5 | 0 | 0 | 0 | pass |
| A2 | SKEWDISP ON R0 RUPTURE | 0/5 | 4 | 1 | 0 | differs |
| A3 | CRTC RVMB | 0/44 | 36 | 8 | 0 | differs |
| A4 | UPDATE CRTC R0 TIMING | 0/1 | 0 | 0 | 1 | fails |
| A5 | R13 UPDATE IN 4 USEC SCREENS | 0/5 | 5 | 0 | 0 | pass, small differences |
| A6 | R13 UPDATE IN 2 USEC SCREENS | 0/5 | 5 | 0 | 0 | pass, small differences |
| A7 | R13 UPDATE IN 1 USEC SCREENS | 0/5 | 0 | 5 | 0 | fails |
| A8 | GATE ARRAY PIXELISATION | 1/1 | 0 | 0 | 0 | pass |
| A9 | GATE ARRAY INKERISATION | 0/3 | 3 | 0 | 0 | pass, small differences |
| AE | GATE ARRAY MODERISATION | 0/1 | 0 | 1 | 0 | fails |
| AI | VSYNC CONDITIONS | 0/5 | 0 | 0 | 5 | fails |
| AO | R1 STORIES | 6/9 | 1 | 2 | 0 | differs |
| AP | R6 STORIES | 12/12 | 0 | 0 | 0 | pass |
| AR | MODE UPD > HSYNC DELAY | 0/6 | 4 | 2 | 0 | differs |
| AT | R2 UPD DURING & AFTER HSYNC | 0/6 | 5 | 1 | 0 | differs |
| AU | R4 & R9 CHECKINGS | 1/1 | 0 | 0 | 0 | pass |
| AY | R3 UPD DURING HSYNC | 0/8 | 8 | 0 | 0 | pass, small differences |
| B0 | VERTICAL SCROLLING SUB-PIXEL 8,16,32,64,128 | 5/5 | 0 | 0 | 0 | pass |
| B1 | INTERLACE C4/C9 COUNTERS | 84/92 | 3 | 5 | 0 | differs |
| B4 | FIND C0 MIN (CRTC 2 NOT EXCLUSIVE) | 0/9 | 8 | 1 | 0 | differs |
| B5 | CRTC 2 : RLAL | 0/2 | 0 | 2 | 0 | fails |
| B6 | CRTC 1 : BUG OUTI R0 | 1/1 | 0 | 0 | 0 | pass |
| B7 | CRTC 0 : BUG OVF C4 | 6/25 | 19 | 0 | 0 | pass, small differences |
| B9 | INTERLACE IVM DELAYS | 4/4 | 0 | 0 | 0 | pass |
| BCAPS | RVNI LTD (NON INVISIBLE VERTICAL RUPTURE) | 0/5 | 4 | 1 | 0 | differs |
| BCOPY | CRTC 1 : RFD R5 OTHER TESTS | 4/5 | 1 | 0 | 0 | pass, small differences |
| BF0 | BOUNGA! | 0/1 | 1 | 0 | 0 | pass, small differences |
| BI | R3 JIT | 1/8 | 7 | 0 | 0 | pass, small differences |
| BP | ANALYZER : FIRST TRY TO STAB ON R0=0 | 0/8 | 8 | 0 | 0 | pass, small differences |
| BR | INTERRUPT DELAY FROM R2 (SHAKER KILLER) | 5/6 | 0 | 1 | 0 | differs |
| BRETURN | R5 STORIES | 0/30 | 30 | 0 | 0 | pass, small differences |
| BU | CRTC 0 : R0 = 0 | 12/19 | 0 | 7 | 0 | differs |
| C5 | CRTC 0/2 : PARITY CHECK SELECT | 1/1 | 0 | 0 | 0 | pass |
| CE | ADD LINE R5 ON LAST LINE | 1/1 | 0 | 0 | 0 | pass |
| CP | ADD LINE R8 | 1/1 | 0 | 0 | 0 | pass |
| CR | CRTC 0 : LAST LINE LIMITS | 1/1 | 0 | 0 | 0 | pass |
| CRETURN | GHOST VSYNC VERSUS LAST LINE (OPEN TO OTHER CRTC\'S) | 2/2 | 0 | 0 | 0 | pass |
| CT | CRTC 2 : VMA\' ON R1=0 (OPEN TO OTHER CRTC\'S) | 4/4 | 0 | 0 | 0 | pass |
| CS | R5 & INTERLACE MANAGEMENT | 1/1 | 0 | 0 | 0 | pass |
| CO | INTERLACE VSYNC NIGHTMARE | 8/8 | 0 | 0 | 0 | pass |
| DI | SHAKER KILLER 2 | 6/7 | 1 | 0 | 0 | pass, small differences |
| DR | VSYNC TORTURE (LOCK MECHANISM) | 1/1 | 0 | 0 | 0 | pass |
| DT | VSYNC GATE ARRAY | 24/25 | 0 | 1 | 0 | differs |
| DH | HSYNC GATE ARRAY | 8/10 | 2 | 0 | 0 | pass, small differences |
| D1 | CSYNC4 VS 2 X CSYNC2 | 2/2 | 0 | 0 | 0 | pass |
| D2 | CSYNC NOT RELATED TO R2.JIT | 2/2 | 0 | 0 | 0 | pass |
| D3 | 2XCSYNC RELATIVE | 0/44 | 24 | 20 | 0 | differs |
| D4 | CSYNC MULTIPLES | 0/2 | 0 | 2 | 0 | fails |
| D6 | HARDWARE SCROLL 1 PIXEL MODE 1/0 (NO BUFFERING) | 1/2 | 0 | 1 | 0 | differs |
| D7 | R2 OSCILLATION STORY | 0/10 | 3 | 7 | 0 | differs |
| D8 | NO HSYNC FOR XX LINES | 6/6 | 0 | 0 | 0 | pass |

### CRTC 1

CRTC 1 scripts run with CRTC type set to 1: 98 of 465 screens match and 129 more are close, against
92 and 102 when the same scripts run on type 0. 163 screens are not captured: those tests wait for
behaviour type 1 does not model yet (interlace on type 1 among them). Per-test results are in
`per-test-crtc1.csv` of the run folder. The CRTC type is picked in Settings > Keyboard > CRTC type.

## Limitations

What the emulation does not cover yet, most Shaker screens first. Games and demos run without them;
each can be added later if a program needs it.

1. **CRTC types 1, 2 and 4.** Interlace (19.4 to 19.8 of the Compendium), the
   R1 > R0 pointer freeze, CRTC 2's ghost VSYNC and last-line evaluation on R4 / R9 writes, CRTC 3 and
   4's status registers R10 / R11. Types 2 and 4 are not compared with Shaker yet.
2. **Monitor sync, last screens.** Two C-HSYNCs a line (D3: 24 of 44 close), R2 moving from line to
   line (D7), the 1-pixel scroll of D6.
3. **Gate Array pixel timing.** Exact pixel where an ink or a mode change lands (A9, AE, AR).
4. **CRTC 0, rare cases.** 1 µs frames with R13 changes (A7), RVMB lines (A3, 36 of 44 close), the
   last interlace screens (B1, 84 of 92 match).
5. **AU's result screen** takes two keys where real CPC takes one, so AI's screens (VSYNC conditions)
   arrive late in a full run; run alone, its first screen matches.
6. **IM 0 interrupts** (Plustest's ED 46, 4E, 66, 6E).

## Run it again

The test programs and photos are not in the repository (their terms are below); keep them in a
folder of their own.

* Z80: `Z80_SUITES=<folder with zexdoc.com, zexall.com and z80test's .tap files> cargo test
  --release z80_suites -- --ignored --nocapture` in `ronald-core`; results in `<folder>/results`.
* Shaker: `SHAKER_CSL=<Shaker_CSL folder> SHAKER_OUT=<folder>/out SHAKER_SCRIPTS=A-0,B-0,C-0,D-0,E-0
  cargo test --release --lib shaker -- --ignored --nocapture` in `ronald-drawnui` (each module's
  script goes on through every CRTC type: screens land in `out/crtc0` to `out/crtc4`); then
  `dev/accuracy/fetch_photos.py <folder> <type>`, `compare.py <folder> <folder>/out <type>` and
  `grade.py <folder> sheet.py <folder>/out <type>`.
* Any CSL script (Plustest, Z80 Full Test): `CSL_FILE=<script> CSL_OUT=<out> cargo test --release
  --lib -- --ignored --exact shaker::csl` in `ronald-drawnui`.

## Sources and terms

* ZEXDOC / ZEXALL: Frank D. Cringle, GNU GPL; the binaries in `ronald-core/tests/roms`.
* z80test 1.2a: Patrik Rak (Raxoft), MIT license, github.com/raxoft/z80test releases.
* Z80 Full Test, CPC build, and ZEX for CP/M: CPC-Power #12883 and #6346.
* Plustest: Richard Wilson, public domain (CPC-Power #15242).
* Shaker 2.7, its CSL scripts and the SSM / CSL standards: Longshot / Logon System,
  shaker.logonsystem.eu. The real-CPC photos and AMSpiriT captures come from the Shakerland portal
  and are used for comparison only, not copied here. This page is a measurement, not a SHAKER
  compliance claim (the portal grants its seals itself).
* CRTC and Gate Array behaviour: Amstrad CPC CRTC Compendium by Longshot (CC BY-NC-ND).
