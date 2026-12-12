//! Which RAM a program uses: every 256-byte block of the 128 KB (the base 64 KB, then the 6128's
//! extra 64 KB) remembers whether the CPU ran code there, wrote to it or read it. Off unless a
//! debugger turns it on: off, a RAM access costs one more relaxed load. The map belongs to the
//! thread that runs the CPC (as the debug events do): read it from that thread.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};

/// 128 KB in blocks of 256 bytes.
pub const BLOCKS: usize = 512;
pub const CODE: u8 = 1;
pub const WRITTEN: u8 = 2;
pub const READ: u8 = 4;

/// Where the extra 64 KB starts in the map's addresses.
pub const EXTENDED: usize = 0x10000;

static ON: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// What a read counts as now: `CODE` while the CPU fetches an instruction, else `READ`.
    static READ_KIND: Cell<u8> = const { Cell::new(READ) };
    static MAP: [Cell<u8>; BLOCKS] = const { [const { Cell::new(0) }; BLOCKS] };
}

#[inline]
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Starts or stops recording; what was recorded stays until `clear`.
pub fn record(on: bool) {
    ON.store(on, Ordering::Relaxed);
    READ_KIND.set(READ);
}

pub fn clear() {
    MAP.with(|map| map.iter().for_each(|b| b.set(0)));
}

/// The blocks, each a mix of `CODE`, `WRITTEN` and `READ`.
pub fn blocks() -> [u8; BLOCKS] {
    MAP.with(|map| std::array::from_fn(|i| map[i].get()))
}

#[inline]
fn mark(address: usize, kind: u8) {
    MAP.with(|map| {
        let block = &map[(address >> 8) % BLOCKS];
        block.set(block.get() | kind);
    });
}

/// The CPU read RAM at `address` (base RAM below `EXTENDED`, the extra 64 KB from it).
#[inline]
pub(crate) fn read(address: usize) {
    if on() {
        mark(address, READ_KIND.get());
    }
}

#[inline]
pub(crate) fn written(address: usize) {
    if on() {
        mark(address, WRITTEN);
    }
}

/// The CPU fetches an instruction (`true`) or is done with it: its bytes count as code.
#[inline]
pub(crate) fn fetching(fetching: bool) {
    if on() {
        READ_KIND.set(if fetching { CODE } else { READ });
    }
}
