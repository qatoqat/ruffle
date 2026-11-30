//! Optimizations that give up some Flash Player behaviour for speed. They're compiled only with
//! the `inexact` feature, so a release can leave them out entirely, and each runs only once
//! switched on (`Player::set_inexact`), so one that turns out wrong can be switched off alone.

/// One optional optimization: its bit, the key a frontend stores it under, a short label and
/// what it gives up.
pub struct Optimization {
    pub bit: u32,
    pub key: &'static str,
    pub label: &'static str,
    pub gives_up: &'static str,
}

/// Every optional optimization (empty without the `inexact` feature).
#[cfg(feature = "inexact")]
pub const ALL: &[Optimization] = &[];
#[cfg(not(feature = "inexact"))]
pub const ALL: &[Optimization] = &[];

#[cfg(feature = "inexact")]
static ON: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Whether the optimization with this bit runs (always false without the `inexact` feature).
#[inline]
pub fn on(bit: u32) -> bool {
    #[cfg(feature = "inexact")]
    return ON.load(std::sync::atomic::Ordering::Relaxed) & bit != 0;
    #[cfg(not(feature = "inexact"))]
    {
        let _ = bit;
        false
    }
}

/// Sets which optimizations run, as a mask of their bits.
pub fn set(mask: u32) {
    #[cfg(feature = "inexact")]
    ON.store(mask, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "inexact"))]
    let _ = mask;
}
