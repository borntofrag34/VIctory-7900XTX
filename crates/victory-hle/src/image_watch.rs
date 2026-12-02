//! Diagnostics (`VICTORY_IMAGE_WATCH`; off by default): words of the title's
//! image, logged once a second, for what a launch's own counters say (how
//! much of its streaming memory it uses, whether an allocation failed) where
//! two launches end up with different pictures.
//!
//! `VICTORY_IMAGE_WATCH=used=98d26d8:8,failed=98d26d0:1`: a name, the offset
//! in the image (hexadecimal) and the bytes (1, 2, 4 or 8).

use std::time::Duration;

struct Word {
    name: String,
    offset: usize,
    bytes: usize,
}

/// The words `text` names; what cannot be read of it is left out.
fn words(text: &str) -> Vec<Word> {
    text.split(',')
        .filter_map(|part| {
            let (name, rest) = part.trim().split_once('=')?;
            let (offset, bytes) = rest.split_once(':').unwrap_or((rest, "8"));
            let offset = usize::from_str_radix(offset.trim().trim_start_matches("0x"), 16).ok()?;
            let bytes = bytes.trim().parse().ok().filter(|n| matches!(n, 1 | 2 | 4 | 8))?;
            Some(Word { name: name.trim().to_owned(), offset, bytes })
        })
        .collect()
}

/// `word` of the image at `base`; `None` if it cannot be read.
fn read(base: usize, word: &Word) -> Option<u64> {
    use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut value = [0u8; 8];
    // SAFETY: the kernel copies at most eight bytes into `value`, and fails
    // where there is nothing to read.
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            (base + word.offset) as *const _,
            value.as_mut_ptr().cast(),
            word.bytes,
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then(|| u64::from_le_bytes(value))
}

/// The title's thread watchdog (Grand Theft Auto VI, image
/// `b99f876b74d4a77f`): 64 slots of 0x48 bytes at image + 0x6844a20, each a
/// count at +4 and up to eight `QueryPerformanceCounter` stamps from +8 that
/// the watched threads renew; a thread at +0x2215c40 ends the title on
/// purpose (`int3`) when one of them is 300 s old by its own measure. Run 557
/// (`VICTORY_UM=1`, issue #86) ended there 42 s after the start.
const WATCHDOG: usize = 0x684_4a20;
const SLOTS: usize = 64;
const SLOT: usize = 0x48;

/// `VICTORY_IMAGE_WATCH=watchdog`: once a second, every stamp of the
/// watchdog's table older than five seconds, by slot, in seconds of
/// `QueryPerformanceCounter`; said when the set of them changes, and always
/// every tenth second while there are any.
fn watchdog(base: usize) {
    use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let mut frequency = 0i64;
    // SAFETY: writes the frequency.
    unsafe { QueryPerformanceFrequency(&mut frequency) };
    let frequency = frequency.max(1) as f64;
    let mut last = String::new();
    let mut ticks = 0u64;
    loop {
        std::thread::sleep(Duration::from_millis(500));
        ticks += 1;
        let mut now = 0i64;
        // SAFETY: writes the counter.
        unsafe { QueryPerformanceCounter(&mut now) };
        let mut old = Vec::new();
        let mut watched = 0;
        for slot in 0..SLOTS {
            let at = WATCHDOG + slot * SLOT;
            let Some(count) = read(base, &Word { name: String::new(), offset: at + 4, bytes: 4 }) else {
                continue;
            };
            for k in 0..(count as usize).min((SLOT - 8) / 8) {
                let Some(stamp) = read(base, &Word { name: String::new(), offset: at + 8 + 8 * k, bytes: 8 }) else {
                    continue;
                };
                if stamp == 0 {
                    continue;
                }
                watched += 1;
                let age = (now - stamp as i64) as f64 / frequency;
                if age > 5.0 {
                    old.push(format!("{slot}.{k}={age:.1}s"));
                }
            }
        }
        let text = old.join(" ");
        if text != last || (!old.is_empty() && ticks.is_multiple_of(10)) {
            tracing::info!(watched, "the title's thread watchdog: stamps older than 5 s: {}", if text.is_empty() { "none" } else { &text });
            last = text;
        }
        // Its own state (image + 0x71b6330..0x71b6348: two flags, a count, the
        // last reset's stamp, a hook), against the counter now.
        let word = |offset: usize, bytes: usize| read(base, &Word { name: String::new(), offset, bytes });
        let reset = word(0x71b_6338, 8).unwrap_or(0);
        tracing::info!(
            flags = format_args!("{:#x}/{:#x}", word(0x71b_6330, 1).unwrap_or(0), word(0x71b_6331, 1).unwrap_or(0)),
            armed = word(0x71b_6334, 4).unwrap_or(0),
            since_reset_s = format_args!("{:.1}", (now - reset as i64) as f64 / frequency),
            hook = format_args!("{:#x}", word(0x71b_6348, 8).unwrap_or(0)),
            "the title's thread watchdog: its state"
        );
    }
}

/// Starts watching the image at `base`, if asked for.
pub(crate) fn start(base: usize) {
    let Ok(text) = std::env::var("VICTORY_IMAGE_WATCH") else {
        return;
    };
    if text.trim() == "watchdog" {
        if base != 0 {
            static STARTED: std::sync::Once = std::sync::Once::new();
            STARTED.call_once(|| {
                let _ = std::thread::Builder::new().name("victory-watchdog-watch".into()).spawn(move || watchdog(base));
            });
        }
        return;
    }
    let words = words(&text);
    if base == 0 || words.is_empty() {
        return;
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new().name("victory-image-watch".into()).spawn(move || {
            let mut last = Vec::new();
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let now: Vec<Option<u64>> = words.iter().map(|word| read(base, word)).collect();
                if now == last {
                    continue;
                }
                let values: Vec<String> = words
                    .iter()
                    .zip(&now)
                    .map(|(word, value)| match value {
                        Some(value) => format!("{}={value:#x}", word.name),
                        None => format!("{}=?", word.name),
                    })
                    .collect();
                tracing::info!("the title's image: {}", values.join(" "));
                last = now;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_read_where_they_are_named() {
        let all = words("used=98d26d8:8, failed = 0x10:1,odd=3:3,none");
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].name.as_str(), all[0].offset, all[0].bytes), ("used", 0x98d_26d8, 8));
        assert_eq!((all[1].name.as_str(), all[1].offset, all[1].bytes), ("failed", 0x10, 1));
        let memory = [0x11u8, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let word = |offset, bytes| Word { name: String::new(), offset, bytes };
        let base = memory.as_ptr() as usize;
        assert_eq!(read(base, &word(0, 4)), Some(0x4433_2211));
        assert_eq!(read(base, &word(2, 1)), Some(0x33));
        assert_eq!(read(8, &word(0, 8)), None);
    }
}
