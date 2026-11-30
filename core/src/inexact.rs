//! Optimizations that give up some Flash Player behaviour for speed. They're compiled only with
//! the `inexact` feature, so a release can leave them out entirely, and then run only once
//! switched on with `Player::set_inexact`. Each one documents what it gives up.

#[cfg(feature = "inexact")]
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the inexact optimizations run (always false without the `inexact` feature).
#[inline]
pub fn on() -> bool {
    #[cfg(feature = "inexact")]
    return ON.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "inexact"))]
    false
}

/// Switches the inexact optimizations on or off (no effect without the `inexact` feature).
pub fn set(on: bool) {
    #[cfg(feature = "inexact")]
    ON.store(on, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "inexact"))]
    let _ = on;
}
