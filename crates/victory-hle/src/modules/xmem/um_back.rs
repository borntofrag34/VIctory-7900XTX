//! With `VICTORY_UM=1` and the patched RADV (`victory_gpu::um`, issue #86): the
//! title's committed private memory is the card driver's own, shown at the
//! address the title has it. From lobomfz/VIctory-xmem 37bb30f9
//! (`XMemVirtualAlloc`'s `backed`, `back`, `unback`; GPL-3.0-or-later).
//!
//! Off (the default, or a driver without the extension), nothing here is
//! called: [`on`] is false and `XMemVirtualAlloc` is as before.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE_PLACEHOLDER, PAGE_READWRITE, ResetWriteWatch};

use super::PAGE;

/// Whether the title's memory goes through the driver's pools.
pub(super) fn on() -> bool {
    victory_gpu::um::on()
}

/// The unit the driver's stretches of title addresses are cut on.
pub(super) const CELL: usize = victory_gpu::um::CELL;

/// Committed memory the title asks for at an address of our choice, read-write,
/// of whole 4 KiB pages and 64 KiB at least: what [`back`] takes.
/// Not 32-bit memory: it lies below the driver's title space
/// (`victory_gpu::um::SPACE` starts at 4 GiB).
pub(super) fn backs(base: *mut c_void, size: usize, kind: u32, flags: u64, protect: u32, placeholder: bool) -> bool {
    on() && !placeholder
        && flags & super::ADDRESS_32BIT == 0
        && base.is_null()
        && kind & MEM_COMMIT != 0
        && kind & MEM_RESERVE_PLACEHOLDER == 0
        && protect == PAGE_READWRITE
        && size >= PAGE
        && size.is_multiple_of(4096)
}

/// What [`back`] made: base, bytes and the driver's pool.
static BACKED: Mutex<BTreeMap<usize, (usize, u32)>> = Mutex::new(BTreeMap::new());

/// `[at, at + size)`, just reserved and committed by the title, becomes a pool
/// of the driver's shown there; `combined`: asked for write-combined, on the
/// card if it has room. If the driver says no, the memory stays the host's
/// and the layer copies it as before (`um::refuse`).
pub(super) fn back(at: usize, size: usize, combined: bool) {
    let Some((id, _)) = victory_gpu::um::pool(size as u64, combined, combined) else {
        tracing::warn!(at = format_args!("{at:#x}"), size, "unified memory: no pool for committed graphics memory; copies there as before");
        victory_gpu::um::refuse();
        return;
    };
    if !victory_gpu::um::alias(id, 0, size, at) {
        tracing::warn!(at = format_args!("{at:#x}"), size, "unified memory: committed graphics memory not shown by the driver; copies there as before");
        victory_gpu::um::pool_gone(id);
        victory_gpu::um::refuse();
        return;
    }
    // SAFETY: memory of the title's just committed.
    unsafe { ResetWriteWatch(at as *const c_void, size) };
    BACKED.lock().unwrap_or_else(|e| e.into_inner()).insert(at, (size, id));
}

/// The title frees `[at, ..)`, a whole allocation: its pool goes.
pub(super) fn unback(at: usize) {
    let Some((size, id)) = BACKED.lock().unwrap_or_else(|e| e.into_inner()).remove(&at) else {
        return;
    };
    victory_gpu::um::unalias(at, size);
    victory_gpu::um::pool_gone(id);
}
