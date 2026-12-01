//! What xmem's unified memory layer (`super`, ported from lobomfz/VIctory-xmem
//! 37bb30f9, GPL-3.0-or-later) asks of the rest of the GPU crate, in the form it
//! asks it, for what this tree has under other names or does not have.
//!
//! Kept apart so that `um.rs` and `um/*.rs` stay as xmem has them, and its
//! later commits can be taken with a plain diff.
//!
//! Stubs here are named as such: what xmem does there is bookkeeping for its
//! own diagnostics (the texture ledger, records of a captured frame, its
//! memory panel) or for its ray-tracing structures read by address (`memory::
//! whole`), which this tree does not need with ray tracing off.

use std::ffi::c_void;

use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Heap, ID3D12Resource};

/// `crate::inplace::open` as xmem calls it: a heap on `[at, at + bytes)`.
pub(crate) fn open(device: &ID3D12Device, at: usize, bytes: usize) -> windows::core::Result<ID3D12Heap> {
    crate::inplace::open(device, crate::inplace::From::Part(at, bytes))
}

/// `crate::inplace::place`, the same here.
pub(crate) fn place(device: &ID3D12Device, heap: &ID3D12Heap, offset: u64, size: u64) -> windows::core::Result<ID3D12Resource> {
    crate::inplace::place(device, heap, offset, size)
}

/// xmem's texture ledger (which title memory shows what, for its texture
/// versions): not kept here.
pub(crate) mod ledger {
    pub(crate) fn shown(_at: usize, _len: usize, _pool: u32, _offset: u64) {}
    pub(crate) fn hidden(_at: usize, _len: usize) {}
}

/// xmem's `VICTORY_TEXTURE_ACTION_MEMORY` log: off here.
pub(crate) mod action_memory {
    pub(crate) fn on() -> bool {
        false
    }
}

/// xmem's texture version counts (skipped, partial, misses, read bytes):
/// zeros here.
pub(crate) fn version_counts() -> [u64; 4] {
    [0; 4]
}

/// xmem's frame records (`crate::records`): a mirror made. Not kept here.
pub(crate) fn mirrored(_chunk: usize, _buffer: &ID3D12Resource, _bytes: u64) {}

/// xmem's port heap note, said once at load: nothing here.
pub(crate) fn said() {}

/// xmem's `memory::whole` and `memory::let_go`: title memory committed whole
/// and shown at once, for structures the card reads by address (ray tracing).
/// Not needed with ray tracing off.
pub(crate) fn whole(_at: usize, _len: usize) {}
pub(crate) fn let_go(_at: usize, _len: usize) {}

/// xmem's `watch::retire`: a page the CPU touched is made inaccessible again,
/// so that its next touch faults and it is moved off the card. Here the guards
/// do not know such pages yet: refused, so the page stays where it is.
pub(crate) fn retire(_at: usize) -> bool {
    false
}

/// For [`super`]'s raw pointers.
pub(crate) type Ptr = *mut c_void;
