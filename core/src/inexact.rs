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

/// Removed AS2 clips that hold a loaded movie get an empty one (see
/// `display_object::container::detach_removed_movie`).
pub const FREE_REMOVED_CLIPS: u32 = 1 << 0;

/// Shapes are parsed and tessellated on worker threads (see `background_tessellation`).
pub const BACKGROUND_TESSELLATION: u32 = 1 << 1;

/// Bitmap-cached objects (name tags, glowing avatars) work out their bounds once a movie frame.
pub const BOUNDS_PER_FRAME: u32 = 1 << 2;

/// The frontend drops memory-mapped SWF files' pages from memory once loaded and every so often
/// (`ruffle_core` itself only defines the flag).
pub const RELEASE_MAPPED: u32 = 1 << 3;

/// The frontend drops its program code's and libraries' unmodified pages from memory every so
/// often (`ruffle_core` itself only defines the flag).
pub const RELEASE_CODE: u32 = 1 << 4;

/// Loaded AS3 code's scripts make their global objects, and classes are built, when first needed.
pub const LAZY_SCRIPTS: u32 = 1 << 5;

/// The frontend lets the renderer redraw only the part of the frame that changed
/// (`ruffle_render_wgpu::damage`; `ruffle_core` itself only defines the flag).
pub const PARTIAL_REDRAW: u32 = 1 << 6;

/// The frontend turns multisampling off while it supersamples (`ruffle_core` only defines the
/// flag; see `RenderBackend::set_max_sample_count`).
pub const NO_MSAA_SUPERSAMPLED: u32 = 1 << 7;

/// Masks whose masked content drew nothing are dropped from the frame's commands.
pub const EMPTY_MASKS: u32 = 1 << 8;

/// Skip the per-frame mouse pick when the mouse is idle and the hover can't change.
pub const LAZY_HOVER_PICK: u32 = 1 << 9;

/// Text fields whose text fits inside them are drawn without a clipping mask.
pub const TEXT_NO_MASK: u32 = 1 << 10;
/// Lay out autosized, unwrapped, left-aligned text once instead of twice.
pub const TEXT_ONE_LAYOUT: u32 = 1 << 11;
/// Resolve each distinct font style once per text layout instead of once per span.
pub const FONT_SET_MEMO: u32 = 1 << 12;
/// Queued place/remove tags during a goto read their depth straight from the tag bytes.
pub const FAST_TAG_DEPTH: u32 = 1 << 13;
/// The renderer builds rarely used drawing pipelines on first use (`ruffle_core` only defines the
/// flag; see `ruffle_render_wgpu::LAZY_PIPELINES`).
pub const LAZY_PIPELINES: u32 = 1 << 14;
/// Library bitmaps draw from one GPU texture per character until a script changes their pixels.
pub const DROP_BITMAP_PIXELS: u32 = 1 << 15;
/// as3corelib's `JSONDecoder` parses natively (see `avm2::corelib_json`).
pub const NATIVE_JSON: u32 = 1 << 17;
/// Cached bitmaps are kept while their object is scaled or turned by less than can be seen.
pub const NEAR_BITMAP_CACHE: u32 = 1 << 18;

/// What is drawn entirely behind something solid is left out (`ruffle_core` only defines the flag;
/// see `ruffle_render_wgpu::damage::SKIP_HIDDEN`).
pub const SKIP_HIDDEN: u32 = 1 << 19;
/// What moved too little to see is drawn where it was (see `ruffle_render_wgpu::damage::Settled`).
pub const SKIP_TINY_MOVES: u32 = 1 << 20;

/// Small bitmap-cached objects that are one shape are drawn without the cache.
pub const SMALL_CACHES: u32 = 1 << 21;

/// Every optional optimization (empty without the `inexact` feature).
#[cfg(feature = "inexact")]
pub const ALL: &[Optimization] = &[Optimization {
    bit: FREE_REMOVED_CLIPS,
    key: "free_removed_clips",
    label: "Free removed clips",
    gives_up: "Rooms and other loaded parts are freed once taken off screen (Club Penguin otherwise \
        keeps every room visited). A script still holding one finds it empty.",
}, Optimization {
    bit: BACKGROUND_TESSELLATION,
    key: "background_tessellation",
    label: "Prepare shapes in the background",
    gives_up: "Shapes are prepared on other cores as soon as they're placed; one not ready when \
        drawn is prepared then, as without this, so nothing shows late. Costs some extra work on \
        the other cores.",
}, Optimization {
    bit: BOUNDS_PER_FRAME,
    key: "bounds_per_frame",
    label: "Measure glows once a frame",
    gives_up: "Objects drawn with a glow or other filter are measured once per game frame rather \
        than every screen refresh, so a part gliding between frames can be clipped by a pixel.",
}, Optimization {
    bit: RELEASE_MAPPED,
    key: "release_mapped",
    label: "Release game files from memory",
    gives_up: "Game files read from the disk cache are let go of every few seconds; a part used \
        again is read back from disk (usually from the system's file cache), which can cost a \
        moment the first time.",
}, Optimization {
    bit: RELEASE_CODE,
    key: "release_code",
    label: "Release unused program code",
    gives_up: "Program and library code is let go of every 20 seconds and read back when next \
        run (graphics drivers load much they never use again); the first frames after can be a \
        touch slower.",
}, Optimization {
    bit: LAZY_SCRIPTS,
    key: "lazy_scripts",
    label: "Prepare game code when used",
    gives_up: "The game's code is set up the first time each part is needed rather than all at \
        once on loading (much is never used); a broken part shows up only then.",
}, Optimization {
    bit: PARTIAL_REDRAW,
    key: "partial_redraw",
    label: "Redraw only what changed",
    gives_up: "Each frame redraws only the part of the screen that changed since the last one. \
        Should look the same; a missed change would leave a stale \
        patch until the next full redraw, at most a few seconds later.",
}, Optimization {
        bit: NO_MSAA_SUPERSAMPLED,
        key: "no_msaa_supersampled",
        label: "No MSAA while supersampled",
        gives_up: "With supersampling on, edges are smoothed by supersampling alone instead of \
            both: a little rougher on thin diagonal lines, much less work for the graphics card.",
    },
    Optimization {
        bit: SMALL_CACHES,
        key: "small_caches",
        label: "Draw small shapes directly",
        gives_up: "Small single shapes the game asks to keep as pictures (raindrops) are drawn as \
            shapes: much less work when many come at once. They move by less than whole pixels, and \
            a see-through one's outline may show a little more.",
    },
    Optimization {
        bit: EMPTY_MASKS,
        key: "empty_masks",
        label: "Skip masks over nothing",
        gives_up: "A mask whose masked content draws nothing is left out instead of being drawn \
            and cleared. Should look the same; costs less graphics work.",
    },
    Optimization {
        bit: LAZY_HOVER_PICK,
        key: "lazy_hover_pick",
        label: "Check the pointer only on moves",
        gives_up: "While the mouse is still and nothing hovered vanished, the objects under it are \
            not searched each frame. The result was unused then, so it should behave the same.",
    },
    Optimization {
        bit: TEXT_NO_MASK,
        key: "text_no_mask",
        label: "Don't clip text that fits",
        gives_up: "Unscrolled text fields whose lines fit inside them skip the clipping mask. Letters \
            that stick out of their line (big italics, accents) may show past the field's edge.",
    },
    Optimization {
        bit: TEXT_ONE_LAYOUT,
        key: "text_one_layout",
        label: "Lay out text once",
        gives_up: "Auto-sized, unwrapped, left-aligned text fields skip a second layout pass that \
            should give the same result. Text could land slightly differently if it doesn't.",
    },
    Optimization {
        bit: FONT_SET_MEMO,
        key: "font_set_memo",
        label: "Look up text fonts once",
        gives_up: "Spans with the same font, bold and italic share one font lookup within a text \
            layout. Should look the same; a missing-font warning is logged once, not per span.",
    },
    Optimization {
        bit: FAST_TAG_DEPTH,
        key: "fast_tag_depth",
        label: "Read timeline layers faster",
        gives_up: "When jumping between frames, place and remove tags are sorted by depth without \
            checking the rest of the tag. A broken tag that Flash would skip there may be kept.",
    },
    Optimization {
        bit: LAZY_PIPELINES,
        key: "lazy_pipelines",
        label: "Prepare drawing modes when used",
        gives_up: "Only the common drawing modes are prepared at start; a rarer one (masks, blend \
            modes) is prepared the first time it's drawn, which can hitch that frame slightly.",
    },
    Optimization {
        bit: DROP_BITMAP_PIXELS,
        key: "drop_bitmap_pixels",
        label: "Share copies of game pictures",
        gives_up: "Every copy of a picture from the game files is drawn from one graphics card \
            copy until a script changes it. Should look the same; uses less graphics memory.",
    },
    Optimization {
        bit: NATIVE_JSON,
        key: "native_json",
        label: "Read game data natively",
        gives_up: "The game's JSON data (item lists and other configs) is read by built-in code \
            instead of the game's own script decoder, with the same result; much less garbage \
            is left between the loaded items. Unusual input goes to the game's decoder as before.",
    },
    Optimization {
        bit: NEAR_BITMAP_CACHE,
        key: "near_bitmap_cache",
        label: "Keep pictures through tiny changes",
        gives_up: "Objects drawn from a kept picture (raindrops on the map, glows) redraw it only \
            once they grow or turn by a quarter of a pixel, not for rounding errors in their \
            movement. Should look the same; much less graphics work.",
    },
    Optimization {
        bit: SKIP_HIDDEN,
        key: "skip_hidden",
        label: "Skip what is hidden",
        gives_up: "Things entirely behind something solid (the room behind the map or a catalogue) \
            aren't drawn. Should look the same; less graphics work.",
    },
    Optimization {
        bit: SKIP_TINY_MOVES,
        key: "skip_tiny_moves",
        label: "Skip movement too small to see",
        gives_up: "Slowly moving things are redrawn once they are an eighth of a pixel from where \
            they were drawn, not for less. Should look the same; much less graphics work.",
    },
];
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
    // No threads in a browser page: shapes are tessellated when drawn.
    #[cfg(target_family = "wasm")]
    let mask = mask & !BACKGROUND_TESSELLATION;
    #[cfg(feature = "inexact")]
    ON.store(mask, std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "inexact"))]
    let _ = mask;
}
