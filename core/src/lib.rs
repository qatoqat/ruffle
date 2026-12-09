pub use ruffle_common::alloc_hint;
pub mod background_tessellation;
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "too many instances to fix at once"
)]
mod display_object;
pub use display_object::motion::Ease;
pub use display_object::{StageAlign, StageDisplayState, StageScaleMode};

#[macro_use]
extern crate num_derive;

#[macro_use]
mod avm1;
#[expect(
    clippy::needless_pass_by_ref_mut,
    clippy::get_first,
    reason = "too many instances; natives read arguments as `args.get(0)`, `args.get(1)`, ..."
)]
mod avm2;
mod avm_rng;
mod binary_data;
pub mod bitmap;
mod character;
pub mod context;
pub mod context_menu;
mod drawing;
mod ecma_conversions;
pub mod events;
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "too many instances to fix at once"
)]
pub mod focus_tracker;
pub mod font;
mod frame_lifecycle;
pub mod fte;
#[expect(
    clippy::needless_pass_by_ref_mut,
    clippy::get_first,
    reason = "too many instances to fix at once"
)]
mod html;
mod input;
mod library;
pub mod limits;
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "too many instances to fix at once"
)]
pub mod loader;
mod local_connection;
mod net_connection;
mod orphan_manager;
pub mod pixel_bender;
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "too many instances to fix at once"
)]
mod player;
mod shared_object;
pub mod socket;
#[expect(
    clippy::needless_pass_by_ref_mut,
    reason = "too many instances to fix at once"
)]
mod streams;
pub mod string;
mod system_properties;
pub mod inexact;
pub mod tag_utils;
mod tessellation_cache;
pub mod timer;
mod types;
mod vminterface;

pub mod backend;
pub mod compatibility_rules;
pub mod config;
#[cfg(feature = "egui")]
pub mod debug_ui;
pub mod external;
pub mod i18n;
#[cfg(feature = "inspect")]
pub mod inspect;
pub mod avm1_bridge;
pub mod stub;

pub use context_menu::ContextMenuItem;
pub use events::PlayerEvent;
pub use indexmap;
pub use loader::LoadBehavior;
pub use player::{Player, PlayerBuilder, PlayerMode, PlayerRuntime, StaticCallstack};
pub use ruffle_common::duration::FloatDuration;
pub use ruffle_render::backend::ViewportDimensions;
pub use swf;
pub use swf::Color;
pub use ttf_parser;

/// The newest Flash Player version known to Ruffle.
pub const NEWEST_PLAYER_VERSION: u8 = 51;

/// The default Flash Player version that Ruffle will emulate.
pub const DEFAULT_PLAYER_VERSION: u8 = 32;

/// Path to the raw playerglobal ABC, for use as an `asc.jar` import library.
pub const PLAYERGLOBAL_ABC_PATH: &str = env!("RUFFLE_PLAYERGLOBAL_ABC_PATH");
