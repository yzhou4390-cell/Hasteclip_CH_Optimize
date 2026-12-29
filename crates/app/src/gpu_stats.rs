//! Real, optional GPU encoder utilisation for the Video performance card.
//!
//! Windows exposes per-process GPU engine counters through PDH. We read the
//! English "GPU Engine" counter set for HasteClip's own process and sum only
//! its `VideoEncode` engines. Other platforms, older drivers, disabled
//! counter sets or any API failure return `None`; the UI then shows settings
//! advice without inventing a numeric percentage.

#[cfg(not(target_os = "windows"))]
pub fn sample() -> Option<f32> {
    None
}

#[cfg(not(target_os = "windows"))]
pub fn last() -> Option<f32> {
    None
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use std::mem::size_of;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock};
    use windows::core::PCWSTR;
    use windows::Win32::System::Performance::{
        PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
        PdhAddEnglishCounterW, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
    };

    struct Sampler {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
    }

    // PDH handles are thread-safe for the calls made here (all are serialised
    // by the Mutex). windows' raw handle structs are not auto-Send.
    unsafe impl Send for Sampler {}

    static SAMPLER: OnceLock<Option<Mutex<Sampler>>> = OnceLock::new();
    const UNAVAILABLE: u32 = u32::MAX;
    static LAST: AtomicU32 = AtomicU32::new(UNAVAILABLE);

    fn open() -> Option<Sampler> {
        let path: Vec<u16> = "\\GPU Engine(*)\\Utilization Percentage".encode_utf16().chain(std::iter::once(0)).collect();
        let mut query = PDH_HQUERY::default();
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: valid NUL-terminated UTF-16 path, both out-pointers live.
        unsafe {
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            if PdhAddEnglishCounterW(query, PCWSTR(path.as_ptr()), 0, &mut counter) != 0 {
                let _ = windows::Win32::System::Performance::PdhCloseQuery(query);
                return None;
            }
            // First collect establishes the rate sample; the next read is meaningful.
            if PdhCollectQueryData(query) != 0 {
                let _ = windows::Win32::System::Performance::PdhCloseQuery(query);
                return None;
            }
        }
        Some(Sampler { query, counter })
    }

    fn read(s: &Sampler) -> Option<f32> {
        let pid = format!("pid_{}_", std::process::id());
        // SAFETY: `s` owns live PDH handles. The buffer is only read as the
        // item type when PDH reports enough bytes for it.
        unsafe {
            if PdhCollectQueryData(s.query) != 0 {
                return None;
            }
            let mut bytes = 0u32;
            let mut items = 0u32;
            let first = PdhGetFormattedCounterArrayW(s.counter, PDH_FMT_DOUBLE, &mut bytes, &mut items, None);
            if first != PDH_MORE_DATA || bytes == 0 {
                return None;
            }
            let capacity = (bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()) + 4;
            let mut buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = vec![Default::default(); capacity];
            bytes = (buffer.len() * size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>()) as u32;
            let status = PdhGetFormattedCounterArrayW(s.counter, PDH_FMT_DOUBLE, &mut bytes, &mut items, Some(buffer.as_mut_ptr()));
            if status != 0 {
                return None;
            }
            let mut total = 0.0f64;
            let mut seen = false;
            for item in buffer.iter().take(items as usize) {
                let Ok(name) = item.szName.to_string() else { continue };
                // English PDH instances look like
                // `pid_4764_luid_0x…_phys_0_eng_15_engtype_video codec 1`.
                // Match the video codec engine family on both the English
                // name and any display spelling; 3D/copy engines are excluded.
                let lower = name.to_lowercase();
                if !name.contains(&pid) || !lower.contains("engtype_video") {
                    continue;
                }
                // Status 0 is a valid formatted sample; zero/invalid items are ignored.
                if item.FmtValue.CStatus != 0 {
                    continue;
                }
                let v = item.FmtValue.Anonymous.doubleValue;
                if v.is_finite() && v >= 0.0 {
                    total += v;
                    seen = true;
                }
            }
            seen.then(|| (total.clamp(0.0, 100.0) as f32 * 10.0).round() / 10.0)
        }
    }

    pub fn sample() -> Option<f32> {
        let samplers = SAMPLER.get_or_init(|| open().map(|s| Mutex::new(s)));
        let value = samplers.as_ref().and_then(|m| m.lock().ok().and_then(|s| read(&s)));
        LAST.store(value.map_or(UNAVAILABLE, |v| (v * 10.0).round() as u32), Ordering::Relaxed);
        value
    }

    pub fn last() -> Option<f32> {
        let v = LAST.load(Ordering::Relaxed);
        (v != UNAVAILABLE).then_some(v as f32 / 10.0)
    }
}

#[cfg(target_os = "windows")]
pub use windows_impl::{last, sample};
