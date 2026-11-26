# DrawnCPC accuracy

Measured on 2026-11-26. Z80 and Plustest: DrawnCPC `drawnui` at commit 9922e61. Shaker: commit 4360c37,
with the CRTC counted as the chip counts (`core/crtc0-counters`) and the Gate Array's sync to the
monitor (`core/ga-monitor-sync`); the first Shaker run, before that work, matched 96 of 472 screens.

## Summary

| Suite | What it checks | Result |
|---|---|---|
| ZEXDOC | Z80 instructions, documented flags | 67 of 67 match the real Z80 |
| ZEXALL | Z80 instructions, all flags | 36 of 67 match |
| z80test 1.2a, z80doc | documented flags | 153 of 160 match |
| z80test, z80docflags | documented flags only | 153 of 160 match |
| z80test, z80flags / z80full | all flags | 66 of 160 match |
| z80test, z80memptr | MEMPTR (WZ) register | 0 of 160 match |
| z80test, z80ccf | Q latch after SCF / CCF | 1 of 160 match |
| Z80 Full Test, CPC build | z80test on the CPC itself | 62 of 138 match |
| Plustest (Richard Wilson), instruction timing | every opcode's length in NOPs | all match except ED 77, ED 7F |
| Plustest, interrupt wait states | the interrupt's timing after each opcode | all match except ED 46, 4E, 5E, 66, 6E, 7E, 77, 7F |
| Shaker 2.7, CRTC 0 | video chips (CRTC, Gate Array), against real-CPC photos | 18 of 51 tests match on every screen, 7 more with small differences; 138 of 472 screens match, 111 more are close |

Shaker identifies the CRTC of DrawnCPC as type 0 (its own detection), so the CRTC 0 photos are the
reference. The core has a single CRTC model; the CRTC type setting does not change it yet.

## Z80

Run on the CPU alone over 64 KB of RAM (`ronald-core/src/system/cpu/z80_suites.rs`): ZEXDOC and
ZEXALL as CP/M programs (the BDOS print calls caught), z80test as ZX Spectrum programs (RST 10h and
CHAN-OPEN caught, port &FE answering as a Spectrum's). The harness was checked against an
independent emulator (the iz80 crate): z80doc there fails only the 6 cases iz80 is known to lack.

* Documented behaviour, 7 cases differ: BIT n,r / BIT n,(HL) / BIT n,(IX+d) (five z80test cases) and
  LD A,I / LD A,R (P/V should copy IFF2).
* Undocumented flag bits 5 and 3 (copies of the result's bits): not produced. This is all of ZEXALL's
  31 differences and z80flags' 94.
* MEMPTR (the internal WZ register that shows in BIT n,(HL)'s flags) and Q (the latch that makes SCF
  and CCF depend on the previous instruction): not modelled.
* CPC build of Z80 Full Test (CPC-Power #12883), run on the whole emulated CPC: 76 of 138 differ,
  the same cases as on the CPU alone.

## Instruction and interrupt timing (Plustest)

Richard Wilson's CPC and CPC+ test suite, run headless from `dev/accuracy/PLUSPAGES.CSL`:

* Instruction timing: every opcode of the main, CB, ED, DD, FD, DD CB and FD CB pages has the CPC's
  length, except ED 77 and ED 7F (unused opcodes, 1 NOP instead of 2).
* Interrupt wait states: every opcode matches except the IM instructions (ED 46, 4E, 5E, 66, 6E, 7E)
  and ED 77 / ED 7F.
* The other pages (HSYNC, split and soft scroll, VSYNC / R52, registers 0, 4 and 9) draw pictures with
  no verdict of their own; their screens are kept with the run for a later comparison.

## Video chips (Shaker 2.7, CRTC 0)

Shaker run headless from its own CSL scripts (`ronald-drawnui/src/shaker.rs`): each SSM code a test
sends saves the CPC frame at that moment. Each screen is compared with AMSpiriT-lite 1.15's capture
of the same code (the portal's emulator closest to the real machine; both are mapped to the CPC's
27 colours and aligned): match = 99 % of pixels or more, close = 93 % or more. Screens that are not a
match also go on side-by-side sheets with the real-CPC photo for a human eye. Screens not captured:
module E's tests do not reach the SSM code its script waits for, and AI's screens are missed because
its key arrives while the test before it (AE, the Gate Array's mode change, still differing) runs;
run alone, AI's first screen matches.

| Test | Name | Match | Close | Differ | Not captured | Verdict |
|---|---|---|---|---|---|---|
| A1 | UPDATE VRAM VS CRTC/GA | 5/5 | 0 | 0 | 0 | pass |
| A2 | SKEWDISP ON R0 RUPTURE | 0/5 | 4 | 1 | 0 | differs |
| A3 | CRTC RVMB | 0/44 | 28 | 16 | 0 | differs |
| A4 | UPDATE CRTC R0 TIMING | 1/1 | 0 | 0 | 0 | pass |
| A5 | R13 UPDATE IN 4 USEC SCREENS | 0/5 | 5 | 0 | 0 | pass, small differences |
| A6 | R13 UPDATE IN 2 USEC SCREENS | 0/5 | 4 | 0 | 1 | differs |
| A7 | R13 UPDATE IN 1 USEC SCREENS | 0/5 | 0 | 5 | 0 | fails |
| A8 | GATE ARRAY PIXELISATION | 1/1 | 0 | 0 | 0 | pass |
| A9 | GATE ARRAY INKERISATION | 0/3 | 3 | 0 | 0 | pass, small differences |
| AE | GATE ARRAY MODERISATION | 0/1 | 0 | 1 | 0 | fails |
| AI | VSYNC CONDITIONS | 0/5 | 0 | 0 | 5 | fails |
| AO | R1 STORIES | 6/9 | 1 | 2 | 0 | differs |
| AP | R6 STORIES | 12/12 | 0 | 0 | 0 | pass |
| AR | MODE UPD > HSYNC DELAY | 0/6 | 0 | 6 | 0 | fails |
| AT | R2 UPD DURING & AFTER HSYNC | 0/6 | 0 | 6 | 0 | fails |
| AU | R4 & R9 CHECKINGS | 1/1 | 0 | 0 | 0 | pass |
| AY | R3 UPD DURING HSYNC | 0/8 | 0 | 8 | 0 | fails |
| B0 | VERTICAL SCROLLING SUB-PIXEL 8,16,32,64,128 | 5/5 | 0 | 0 | 0 | pass |
| B1 | INTERLACE C4/C9 COUNTERS | 24/92 | 7 | 15 | 46 | differs |
| B4 | FIND C0 MIN (CRTC 2 NOT EXCLUSIVE) | 0/9 | 8 | 1 | 0 | differs |
| B5 | CRTC 2 : RLAL | 0/2 | 0 | 2 | 0 | fails |
| B6 | CRTC 1 : BUG OUTI R0 | 1/1 | 0 | 0 | 0 | pass |
| B7 | CRTC 0 : BUG OVF C4 | 0/25 | 7 | 18 | 0 | differs |
| B9 | INTERLACE IVM DELAYS | 4/4 | 0 | 0 | 0 | pass |
| BCAPS | RVNI LTD (NON INVISIBLE VERTICAL RUPTURE) | 0/5 | 4 | 1 | 0 | differs |
| BCOPY | CRTC 1 : RFD R5 OTHER TESTS | 4/5 | 1 | 0 | 0 | pass, small differences |
| BF0 | BOUNGA! | 0/1 | 0 | 1 | 0 | fails |
| BI | R3 JIT | 1/8 | 4 | 3 | 0 | differs |
| BP | ANALYZER : FIRST TRY TO STAB ON R0=0 | 0/8 | 8 | 0 | 0 | pass, small differences |
| BR | INTERRUPT DELAY FROM R2 (SHAKER KILLER) | 5/6 | 0 | 1 | 0 | differs |
| BRETURN | R5 STORIES | 0/30 | 9 | 21 | 0 | differs |
| BU | CRTC 0 : R0 = 0 | 12/19 | 0 | 7 | 0 | differs |
| C5 | CRTC 0/2 : PARITY CHECK SELECT | 1/1 | 0 | 0 | 0 | pass |
| CE | ADD LINE R5 ON LAST LINE | 1/1 | 0 | 0 | 0 | pass |
| CP | ADD LINE R8 | 1/1 | 0 | 0 | 0 | pass |
| CR | CRTC 0 : LAST LINE LIMITS | 1/1 | 0 | 0 | 0 | pass |
| CRETURN | GHOST VSYNC VERSUS LAST LINE (OPEN TO OTHER CRTC'S) | 2/2 | 0 | 0 | 0 | pass |
| CT | CRTC 2 : VMA' ON R1=0 (OPEN TO OTHER CRTC'S) | 4/4 | 0 | 0 | 0 | pass |
| CS | R5 & INTERLACE MANAGEMENT | 1/1 | 0 | 0 | 0 | pass |
| CO | INTERLACE VSYNC NIGHTMARE | 0/8 | 8 | 0 | 0 | pass, small differences |
| DI | SHAKER KILLER 2 | 6/7 | 1 | 0 | 0 | pass, small differences |
| DR | VSYNC TORTURE (LOCK MECHANISM) | 1/1 | 0 | 0 | 0 | pass |
| DT | VSYNC GATE ARRAY | 24/25 | 0 | 1 | 0 | differs |
| DH | HSYNC GATE ARRAY | 4/10 | 5 | 1 | 0 | differs |
| D1 | CSYNC4 VS 2 X CSYNC2 | 1/2 | 0 | 1 | 0 | differs |
| D2 | CSYNC NOT RELATED TO R2.JIT | 2/2 | 0 | 0 | 0 | pass |
| D3 | 2XCSYNC RELATIVE | 0/44 | 2 | 42 | 0 | differs |
| D4 | CSYNC MULTIPLES | 0/2 | 0 | 1 | 1 | fails |
| D6 | HARDWARE SCROLL 1 PIXEL MODE 1/0 (NO BUFFERING) | 1/2 | 1 | 0 | 0 | pass, small differences |
| D7 | R2 OSCILLATION STORY | 0/10 | 1 | 9 | 0 | differs |
| D8 | NO HSYNC FOR XX LINES | 6/6 | 0 | 0 | 0 | pass |

## Fix list, worst first

1. **CRTC: what is left after the rework.** Interlace (B1, CO); C4 stepping at C0 = 2 when R0 = 1
   (B7); 1 µs frames with R13 changes (A7); the C9 order when R9 changes during the vertical adjust
   (BRETURN); R0 = 1 lines (A3, close). Done: the pointer, DISPEN with R1, R6 and skew, HSYNC and VSYNC
   counted with R3, the VSYNC protection, the C0 = 0, 1, 2 states, R0 = 0 and 1, R2 / R3 written in
   time, the half character of border.
2. **Gate Array and monitor sync: what is left.** A monitor that follows the sync gradually, as its
   oscillator does, rather than locking each line at once (the picture's bend when R2 moves from line
   to line: D3, D7, AT, AY); C-HSYNC finer than half a character (R3.JIT's quarter µs, the 1-pixel
   scroll of D6); the exact pixel where an ink or a mode change lands (A9, AE, AR). Done: the Gate
   Array's own 26-line VSYNC (DT 24 of 25); the monitor locked to the middle of C-HSYNC, so an HSYNC
   under 6 µs moves the picture half a character a step; a mode written taking effect on HSYNC's 3rd
   µs after an HSYNC of 2 µs or more.
3. **Z80, documented flags.** BIT n flags; P/V of LD A,I and LD A,R.
4. **Z80 timing.** Interrupt response after IM n; ED 77 and ED 7F take 2 NOPs.
5. **Z80, undocumented flag bits 5 and 3.**
6. **Z80 internals.** MEMPTR and Q.
7. **CRTC types.** The CRTC type setting picks no model; types 1, 2, 3 and 4 behave as type 0 (now
   a faithful type 0).
8. **Shaker module E** stops sending its sync code on DrawnCPC (48 screens): to look at.

## Run it again

The test programs and photos are not in the repository (their terms are below); keep them in a
folder of their own.

* Z80: `Z80_SUITES=<folder with zexdoc.com, zexall.com and z80test's .tap files> cargo test
  --release z80_suites -- --ignored --nocapture` in `ronald-core`; results in `<folder>/results`.
* Shaker: `SHAKER_CSL=<Shaker_CSL folder> SHAKER_OUT=<out> SHAKER_SCRIPTS=A-0,B-0,C-0,D-0,E-0
  cargo test --release --lib shaker -- --ignored --nocapture` in `ronald-drawnui`; then
  `dev/accuracy/fetch_photos.py`, `compare.py` and `grade.py` on the same folder.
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
