//! The Z80 test suites, run on the CPU alone over 64 KB of RAM: ZEXDOC / ZEXALL (CP/M programs,
//! their `CALL 5` print calls caught here) and Patrik Rak's z80test (ZX Spectrum programs, their
//! `RST 10h` print calls caught here). They measure, they assert nothing: each run prints what the
//! suite printed and writes it to `<Z80_SUITES>/results/<name>.txt`.
//!
//! `Z80_SUITES=<folder> cargo test --release z80_suites -- --ignored --nocapture`, the folder
//! holding `zexdoc.com`, `zexall.com` and z80test's `.tap` files (any subfolder).

use std::path::{Path, PathBuf};

use super::*;
use crate::{
    AudioSink, VideoSink,
    system::{
        bus::Bus,
        clock::MasterClock,
        instruction::AlgorithmicDecoder,
        memory::{MemManage, MemRead, MemWrite, Ram},
    },
};

#[derive(Default)]
struct NoBus {}

impl Bus for NoBus {
    /// Even ports answer as a Spectrum's ULA with no key down and the MIC bit at 0 (z80test reads
    /// them), odd ones float.
    fn read_byte(&mut self, port: u16) -> u8 {
        if port & 1 == 0 { 0xbf } else { 0xff }
    }

    fn write_byte(&mut self, _memory: &mut impl MemManage, _port: u16, _value: u8) {}

    fn step(
        &mut self,
        _memory: &mut impl MemManage,
        _video: &mut impl VideoSink,
        _audio: &mut impl AudioSink,
        _master_clock: crate::system::MasterClockTick,
    ) -> bool {
        false
    }

    fn acknowledge_interrupt(&mut self) {}

    fn set_key(&mut self, _line: usize, _bit: u8) {}

    fn unset_key(&mut self, _line: usize, _bit: u8) {}

    fn load_disk(&mut self, _drive: usize, _rom: Vec<u8>, _path: PathBuf) {}
}

/// Runs from `pc` until the program jumps to 0; `trap` sees every instruction address first and
/// prints what the program asks to print.
fn run(
    memory: &mut Ram,
    pc: u16,
    sp: u16,
    mut trap: impl FnMut(u16, &ZilogZ80<AlgorithmicDecoder>, &Ram, &mut String),
) -> String {
    let mut cpu = ZilogZ80::<AlgorithmicDecoder>::new(pc);
    cpu.registers.write_word(&Register16::SP, sp);
    let mut bus = NoBus::default();
    let mut clock = MasterClock::default();
    let mut out = String::new();
    loop {
        let pc = cpu.registers.read_word(&Register16::PC);
        if pc == 0 {
            return out;
        }
        trap(pc, &cpu, memory, &mut out);
        let (cycles, _, _) = cpu.fetch_and_execute(memory, &mut bus, clock.current());
        clock.step(cycles as u64 * 16);
    }
}

fn folder() -> Option<PathBuf> {
    std::env::var("Z80_SUITES").ok().map(PathBuf::from)
}

fn keep(folder: &Path, name: &str, text: &str) {
    let results = folder.join("results");
    let _ = std::fs::create_dir_all(&results);
    let _ = std::fs::write(results.join(format!("{name}.txt")), text);
}

/// A CP/M program at &100, its BDOS calls 2 (a character) and 9 (a string up to '$') printed.
fn zex(program: &[u8]) -> String {
    let mut memory = Ram::from_bytes(0x10000, program, 0x100);
    memory.write_byte(0x0005, 0xc9); // BDOS: RET once the call is printed
    memory.write_word(0x0006, 0xf000); // the top of the program's memory
    memory.write_word(0xeffe, 0x0000); // return to 0: the end
    run(&mut memory, 0x100, 0xeffe, |pc, cpu, memory, out| {
        if pc != 5 {
            return;
        }
        match cpu.registers.read_byte(&Register8::C) {
            2 => {
                let c = cpu.registers.read_byte(&Register8::E) as char;
                print!("{c}");
                out.push(c);
            }
            9 => {
                let mut address = cpu.registers.read_word(&Register16::DE) as usize;
                loop {
                    let c = memory.read_byte(address & 0xffff) as char;
                    if c == '$' {
                        break;
                    }
                    print!("{c}");
                    out.push(c);
                    address += 1;
                }
            }
            _ => {}
        }
    })
}

/// The code block of a ZX Spectrum tape (.tap): its load address and bytes.
fn tap_code(tap: &[u8]) -> Option<(u16, Vec<u8>)> {
    let mut at = 0;
    let mut start = None;
    while at + 2 <= tap.len() {
        let len = u16::from_le_bytes([tap[at], tap[at + 1]]) as usize;
        let block = tap.get(at + 2..at + 2 + len)?;
        at += 2 + len;
        match block.first() {
            // A header: type 3 is code, its first parameter the load address.
            Some(0) if block.len() >= 19 && block[1] == 3 => {
                start = Some(u16::from_le_bytes([block[14], block[15]]))
            }
            Some(0xff) if start.is_some() => {
                return Some((start?, block[1..block.len() - 1].to_vec()));
            }
            _ => {}
        }
    }
    None
}

/// A z80test program: the Spectrum ROM's CHAN-OPEN (&1601) returns at once, RST 10h prints A.
fn z80test(tap: &[u8]) -> String {
    let (start, code) = tap_code(tap).expect("no code block in the tape");
    let mut memory = Ram::from_bytes(0x10000, &code, start as usize);
    memory.write_byte(0x0010, 0xc9);
    memory.write_byte(0x1601, 0xc9);
    memory.write_word(0xfffe, 0x0000);
    let mut skip = 0;
    run(&mut memory, start, 0xfffe, |pc, cpu, _memory, out| {
        if pc != 0x10 {
            return;
        }
        let code = cpu.registers.read_byte(&Register8::A);
        if skip > 0 {
            skip -= 1;
            return;
        }
        let c = match code {
            13 => '\n',
            // TAB n, m: its two bytes are not text.
            23 => {
                skip = 2;
                ' '
            }
            127 => '©',
            c => c as char,
        };
        print!("{c}");
        out.push(c);
    })
}

fn files(folder: &Path, extension: &str, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "results") {
                files(&path, extension, found);
            }
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        {
            found.push(path);
        }
    }
    found.sort();
}

#[test]
#[ignore = "runs the Z80 test suites, minutes each (Z80_SUITES=<folder>)"]
fn z80_suites_zex() {
    let Some(folder) = folder() else { return };
    for name in ["zexdoc", "zexall"] {
        let Ok(program) = std::fs::read(folder.join(format!("{name}.com"))) else {
            continue;
        };
        let start = std::time::Instant::now();
        let text = zex(&program);
        println!("\n{name}: {:.0} s", start.elapsed().as_secs_f64());
        keep(&folder, name, &text);
    }
}

#[test]
#[ignore = "runs the Z80 test suites, minutes each (Z80_SUITES=<folder>)"]
fn z80_suites_z80test() {
    let Some(folder) = folder() else { return };
    let mut taps = Vec::new();
    files(&folder, "tap", &mut taps);
    for tap in taps {
        let name = tap.file_stem().unwrap().to_string_lossy().into_owned();
        // z80ccfscr draws CCF's flags on the screen forever: a picture for the eye, no result.
        if name == "z80ccfscr" {
            continue;
        }
        let start = std::time::Instant::now();
        let text = z80test(&std::fs::read(&tap).unwrap());
        println!("\n{name}: {:.0} s", start.elapsed().as_secs_f64());
        keep(&folder, &name, &text);
    }
}

/// The harness itself: a tiny CP/M program prints through both BDOS calls, a tiny tape through
/// RST 10h.
#[test]
fn z80_suites_harness_prints() {
    // LD C,2 / LD E,'A' / CALL 5 / LD C,9 / LD DE,&110 / CALL 5 / RET, then "BC$" at &110.
    let mut program = vec![
        0x0e, 0x02, 0x1e, b'A', 0xcd, 0x05, 0x00, 0x0e, 0x09, 0x11, 0x10, 0x01, 0xcd, 0x05, 0x00,
        0xc9,
    ];
    program.extend_from_slice(b"BC$");
    assert_eq!(zex(&program), "ABC");
    // A header block (code at &8000) and the code: LD A,'Z' / RST 10h / RET.
    let mut header = vec![0u8, 3];
    header.extend_from_slice(b"test      ");
    header.extend_from_slice(&[4, 0, 0x00, 0x80, 0, 0x80]);
    header.push(0);
    let code = [0xffu8, 0x3e, b'Z', 0xd7, 0xc9, 0];
    let mut tap = Vec::new();
    for block in [&header[..], &code[..]] {
        tap.extend_from_slice(&(block.len() as u16).to_le_bytes());
        tap.extend_from_slice(block);
    }
    assert_eq!(z80test(&tap), "Z");
}
