//! Under Wine, windows of title memory outside buffers in place
//! (`VICTORY_INPLACE_WINE=1` or `2`, off by default; issue #86).
//!
//! What it takes from lobomfz/VIctory-xmem (GPL-3.0-or-later, as this
//! project): there the card reads the title's memory where the title has
//! it, through an alias extension of a patched RADV, and nothing of it is
//! copied. Without a patched driver the nearest thing is what Direct3D
//! offers: `OpenExistingHeapFromAddress1`, which vkd3d-proton turns into a
//! `VK_EXT_external_memory_host` import and RADV into an amdgpu userptr.
//! That works for private memory only (a view of a section is given memory
//! of the host's own without a word, `docs/linux-wine.md`, renderer patch
//! 1), so it is for the title's private blocks: the ones `xmem` commits
//! whole when asked (`XMemVirtualAlloc`), not its physical pages.
//!
//! Why windows: their copies are most of what the layer holds (run 471 in
//! town: 2,193 windows, 9,760 MB of copies over 5,676 MB of title memory,
//! memory in more than one window being copied once for each; about 4 GB
//! of them in the card's memory the CPU maps, `VICTORY_WINDOWS_BAR_MB`, the
//! rest in the PC's memory shared with the card, 8.4 GB of which was in
//! use), and no shader is declared to write them (`crate::shadow`'s
//! `window_mapped_most`). In place, a window is no copy: no refresh,
//! nothing asked of the write watch for it, nothing sent; the card reads
//! the title's pages over the bus, as it read a copy in the PC's memory.
//!
//! How it differs from [`super::place_for`]'s stage 1 (written for
//! Windows, `VICTORY_INPLACE=1`): one heap per title allocation, opened on
//! the first window in it and shared by every window after (stage 1 opens
//! a heap per window: some two thousand userptr objects in town, each one
//! more for the kernel to look at in every submission); not counted
//! against `VICTORY_INPLACE_MB`'s 4 GiB; and the first heap is read back by
//! the card ([`super::heap_shows`]): if the card reads zeros there the
//! host gave the heap memory of its own, and the switch turns itself off
//! for the run, windows copied as before.
//!
//! What it assumes: the title does not decommit, free or protect these
//! blocks while the heap stands (the kernel would refuse every submission
//! naming it). It allocates them once and keeps them (no such call in runs
//! 471 and 473); a `VirtualFree` of the title's lets the heap go first
//! (`super::title_memory_freeing`, from `crate::watch::title_memory_freed`).
//! The guards never make private memory read-only (they guard views); the
//! write watch keeps working on these pages (the unit test
//! `card_title_memory_opened_where_it_is_reads_writes_and_costs`).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Heap};
use windows_sys::Win32::System::Memory as mem;

use super::{K64, Placed};

/// A heap is opened on the 4 MiB cell of the title's private run that holds
/// the window (windows are cut on that grid), not on the whole run: amdgpu
/// looks at every userptr page at every submission, whether the submission
/// names it or not (the unit test on the card, RX 7900 GRE: +0.22 ms a
/// submission with 256 MiB opened, +0.99 with 1 GiB, +1.85 with 2 GiB), so
/// only what windows ask for is opened.
const CELL: u64 = 4 << 20;

/// The most bytes opened at once (`VICTORY_INPLACE_WINE_MB`, 256 by
/// default): at about 0.9 ms a submission per GiB and some 18 submissions a
/// frame in town, more than a few hundred MB costs the frame more than the
/// copies did. Past it, windows are copied as before.
fn most() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        std::env::var("VICTORY_INPLACE_WINE_MB")
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(256)
            << 20
    })
}

/// `VICTORY_INPLACE_WINE` (under Wine only; unset or 0: off, nothing
/// changes):
///
/// - `1`: a window that would be a copy in the PC's memory (no room left in
///   the card's memory the CPU maps, `VICTORY_WINDOWS_BAR_MB`) is read in
///   place instead. The card read such a copy over the bus already, so it
///   reads as much over the bus as before; the copy, its refreshes and the
///   write watch's askings for it go. Windows in the card's memory stay
///   there (in town they made the frame 3 ms shorter, runs 237-240).
/// - `2`: every window that can be is in place, before the card's memory is
///   tried: less of the card's memory taken too, but what it read in its
///   own memory it reads over the bus (xmem's issue #14: shaders waiting on
///   title memory read from the PC's memory).
///
/// Also a `VICTORY_AB` switch (`VICTORY_AB=<s>,VICTORY_INPLACE_WINE`: level
/// 1 in the phases it is on): it decides where a window goes when the
/// window is made, and a window in place stays so, so A/B phases tell
/// little; measure with runs by turns. Off for the run if the card reads
/// zeros in the first heap.
pub(crate) fn level() -> u8 {
    static ASKED: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    if OFF.load(Ordering::Relaxed) {
        return 0;
    }
    #[cfg(feature = "diagnostics")]
    if let Some(on) = crate::ab::pick("VICTORY_INPLACE_WINE") {
        return u8::from(on && crate::pipeline::on_wine());
    }
    *ASKED.get_or_init(|| {
        if !crate::pipeline::on_wine() {
            return 0;
        }
        std::env::var("VICTORY_INPLACE_WINE")
            .ok()
            .and_then(|v| v.trim().parse::<u8>().ok())
            .unwrap_or(0)
            .min(2)
    })
}

/// [`place_for`] at level 1, for a window that found no room in the card's
/// memory the CPU maps and would be a copy in the PC's memory.
pub(crate) fn place_after_card(start: u64, len: u64) -> Option<Placed> {
    if level() != 1 {
        return None;
    }
    place_for(start, len)
}

/// Set when the card read zeros in a heap: off for the run.
static OFF: AtomicBool = AtomicBool::new(false);

/// A stretch of a title allocation opened as a heap.
struct Region {
    start: u64,
    end: u64,
    heap: ID3D12Heap,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Region {}

static REGIONS: Mutex<Vec<Region>> = Mutex::new(Vec::new());

/// Regions opened, their bytes; windows placed, their bytes; turned down:
/// view memory or pages at home, not private memory committed whole,
/// refused by the host, no buffer placed; regions let go because the title
/// freed their memory; over `VICTORY_INPLACE_WINE_MB`.
static STATS: [AtomicU64; 10] = [const { AtomicU64::new(0) }; 10];

/// The window `[start, start + len)` in place, or `None` for a copy as
/// before.
pub(crate) fn place_for(start: u64, len: u64) -> Option<Placed> {
    let (at, end) = (
        start & !(K64 as u64 - 1),
        (start + len.max(1)).next_multiple_of(K64 as u64),
    );
    // View memory (the title's physical pages, under `wine_map` an `mmap` of
    // a section's file: memory amdgpu cannot take by address as one piece),
    // and pages at home (renderer port 1 has its own heap there).
    if crate::watch::in_view_space(at as usize)
        || super::cover(at as usize, (end - at) as usize) != super::Cover::None
        || super::home_touches(at as usize, (end - at) as usize)
    {
        STATS[4].fetch_add(1, Ordering::Relaxed);
        return None;
    }
    let host = crate::host::host()?;
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    let i = match regions.iter().position(|r| r.start <= at && end <= r.end) {
        Some(i) => i,
        None => {
            let region = open_region(&host.device, at, end)
                .map_err(|why| STATS[why].fetch_add(1, Ordering::Relaxed))
                .ok()?;
            STATS[0].fetch_add(1, Ordering::Relaxed);
            STATS[1].fetch_add(region.end - region.start, Ordering::Relaxed);
            regions.push(region);
            regions.len() - 1
        }
    };
    let region = &regions[i];
    let buffer = match super::place(&host.device, &region.heap, at - region.start, end - at) {
        Ok(buffer) => buffer,
        Err(e) => {
            if STATS[7].fetch_add(1, Ordering::Relaxed) < 8 {
                tracing::warn!(start = format_args!("{start:#x}"), len, error = %e, "VICTORY_INPLACE_WINE: no buffer placed in the heap; a copy as before");
            }
            return None;
        }
    };
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() } + (start - at);
    STATS[2].fetch_add(1, Ordering::Relaxed);
    STATS[3].fetch_add(len, Ordering::Relaxed);
    super::counted(true, len);
    Some(Placed {
        buffer,
        heap: region.heap.clone(),
        gpu,
        bias: start - at,
    })
}

/// Opens the 4 MiB cells ([`CELL`]) of the private run around `[at, end)`
/// that hold it, kept inside the run, as a heap. `Err` with the statistic to
/// count.
fn open_region(device: &ID3D12Device, at: u64, end: u64) -> Result<Region, usize> {
    let (run_first, run_last) = private_run(at as usize).ok_or(5usize)?;
    let (run_first, run_last) = (run_first as u64, run_last as u64);
    if end > run_last {
        return Err(5);
    }
    let first = (at & !(CELL - 1)).max(run_first);
    let last = end.next_multiple_of(CELL).min(run_last);
    if STATS[1].load(Ordering::Relaxed) + (last - first) > most() {
        return Err(9);
    }
    let took = std::time::Instant::now();
    let heap = super::open(device, super::From::Part(first as usize, (last - first) as usize)).map_err(|e| {
        if STATS[6].load(Ordering::Relaxed) < 8 {
            tracing::warn!(start = format_args!("{first:#x}"), bytes = last - first, error = %e, "VICTORY_INPLACE_WINE: the host refused a heap on the title's memory; copies as before");
        }
        6usize
    })?;
    let open_ms = took.elapsed().as_secs_f64() * 1000.0;
    // The first heap is read back: vkd3d-proton gives a heap memory of its
    // own where the import fails, and says nothing.
    if STATS[0].load(Ordering::Relaxed) == 0 {
        let shows = super::heap_shows(device, &heap, first as usize, (last - first) as usize);
        tracing::info!(
            start = format_args!("{first:#x}"),
            bytes = last - first,
            open_ms,
            card_reads_it = ?shows,
            "VICTORY_INPLACE_WINE: the first stretch of the title's private memory opened as a host heap where the title has it"
        );
        if shows == Some(false) {
            OFF.store(true, Ordering::Relaxed);
            tracing::warn!(
                "VICTORY_INPLACE_WINE: the card reads zeros in the heap (the host gave it memory of its own): off for this run, windows copied as before"
            );
            return Err(6);
        }
    } else {
        tracing::debug!(
            start = format_args!("{first:#x}"),
            bytes = last - first,
            open_ms,
            "VICTORY_INPLACE_WINE: a stretch of the title's private memory opened as a host heap"
        );
    }
    Ok(Region {
        start: first,
        end: last,
        heap,
    })
}

/// The run of committed, read-write private pages that holds `at`, from the
/// start of its allocation's run to its end; `None` if `at` is not such
/// memory.
fn private_run(at: usize) -> Option<(usize, usize)> {
    let query = |at: usize| {
        // SAFETY: plain data filled in by the query.
        let mut info: mem::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        let n = unsafe { mem::VirtualQuery(at as *const _, &mut info, size_of_val(&info)) };
        (n != 0).then_some(info)
    };
    let fit = |info: &mem::MEMORY_BASIC_INFORMATION| {
        info.State == mem::MEM_COMMIT
            && info.Type == mem::MEM_PRIVATE
            && info.Protect == mem::PAGE_READWRITE
    };
    let info = query(at).filter(fit)?;
    let (allocation, mut first) = (info.AllocationBase as usize, info.BaseAddress as usize);
    let last = first + info.RegionSize;
    // Back to the allocation's start while the pages before stay the same
    // kind (the query gives the run from the page asked on).
    while first > allocation {
        match query(first - 1) {
            Some(before) if fit(&before) && before.AllocationBase as usize == allocation => {
                first = before.BaseAddress as usize
            }
            _ => break,
        }
    }
    (first % K64 == 0 && last % K64 == 0).then_some((first, last))
}

/// The title frees, decommits or protects `[at, at + len)`, or maps other
/// pages there: the heaps over it are forgotten (the windows placed in them
/// are let go by [`super::title_memory_freeing`]'s caller).
pub(crate) fn forget(at: usize, len: usize) {
    let (at, end) = (at as u64, (at as u64).saturating_add(len.max(1) as u64));
    if STATS[0].load(Ordering::Relaxed) == 0 {
        return;
    }
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    regions.retain(|r| {
        let keep = r.end <= at || r.start >= end;
        if !keep {
            STATS[0].fetch_sub(1, Ordering::Relaxed);
            STATS[1].fetch_sub(r.end - r.start, Ordering::Relaxed);
            STATS[8].fetch_add(1, Ordering::Relaxed);
        }
        keep
    });
}

/// The line of what is in place, every ten seconds while on.
pub(crate) fn say() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    if STATS[2].load(Ordering::Relaxed)
        + STATS[4].load(Ordering::Relaxed)
        + STATS[5].load(Ordering::Relaxed)
        + STATS[9].load(Ordering::Relaxed)
        == 0
    {
        return;
    }
    let now = crate::host::now_ms();
    let last = LAST.load(Ordering::Relaxed);
    if now < last + 10_000
        || LAST
            .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    let s: Vec<u64> = STATS.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    tracing::info!(
        "VICTORY_INPLACE_WINE: {} stretches of the title's private memory open as heaps ({} MB); windows in place now {} ({} MB, no host copy), {} placed since the start ({} MB); \
         since the start turned down: {} view memory or pages at home, {} not private memory committed whole, {} refused by the host, {} no buffer, {} over VICTORY_INPLACE_WINE_MB; \
         {} stretches let go (the title freed them); level {}, off for the run: {}",
        s[0],
        s[1] >> 20,
        super::STATS[0].load(Ordering::Relaxed),
        super::STATS[1].load(Ordering::Relaxed) >> 20,
        s[2],
        s[3] >> 20,
        s[4],
        s[5],
        s[6],
        s[7],
        s[9],
        s[8],
        level(),
        OFF.load(Ordering::Relaxed)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The run around a page is the allocation's committed read-write part
    /// that holds it, from its start; a reserved or read-only page ends it.
    #[test]
    fn a_private_run_is_the_committed_part_of_the_allocation_around_a_page() {
        // SAFETY: an allocation of the test's own.
        unsafe {
            let base = mem::VirtualAlloc(
                std::ptr::null(),
                16 * K64,
                mem::MEM_RESERVE,
                mem::PAGE_NOACCESS,
            ) as usize;
            assert_ne!(base, 0);
            assert_eq!(private_run(base), None, "reserved only");
            mem::VirtualAlloc(
                (base + 2 * K64) as *const _,
                8 * K64,
                mem::MEM_COMMIT,
                mem::PAGE_READWRITE,
            );
            assert_eq!(
                private_run(base + 5 * K64 + 0x123),
                Some((base + 2 * K64, base + 10 * K64))
            );
            let mut old = 0;
            mem::VirtualProtect(
                (base + 6 * K64) as *const _,
                K64,
                mem::PAGE_READONLY,
                &mut old,
            );
            assert_eq!(
                private_run(base + 4 * K64),
                Some((base + 2 * K64, base + 6 * K64)),
                "a read-only page ends the run"
            );
            assert_eq!(
                private_run(base + 6 * K64),
                None,
                "a read-only page is no run"
            );
            assert_eq!(
                private_run(base + 8 * K64),
                Some((base + 7 * K64, base + 10 * K64))
            );
            mem::VirtualFree(base as *mut _, 0, mem::MEM_RELEASE);
        }
    }

    /// Off unless asked for (tests do not set it), so nothing changes.
    #[test]
    fn off_by_default() {
        if std::env::var_os("VICTORY_INPLACE_WINE").is_none()
            && std::env::var_os("VICTORY_AB").is_none()
        {
            assert_eq!(level(), 0);
            assert!(place_after_card(0x1_0000_0000, 4096).is_none());
        }
    }
}
