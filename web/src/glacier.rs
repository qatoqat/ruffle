//! The `glacier` feature: the page around the player, in Rust (upstream's is TypeScript,
//! `web/packages/core`). `start` plays what the page's `#player` element describes:
//!
//! ```html
//! <div id="player" data-movie="http://host/client.swf" data-page="http://host/play/"
//!      data-media="http://host/media/" data-sockets="host:6112=ws://host:8080 ...">
//!   <param name="a flashvar" value="its value">
//! </div>
//! ```
//!
//! `data-page` is the page the movie believes it is on (relative URLs resolve against it),
//! `data-media` where requests to `media*.clubpenguin.com` go. `?renderer=webgpu` (or another of
//! `RuffleInstanceBuilder::create_renderer`'s names) picks a renderer.

use crate::builder::RuffleInstanceBuilder;
use crate::{RUFFLE_GLOBAL_PANIC, RuffleHandle};
use js_sys::{Error as JsError, RegExp};
use ruffle_core::Color;
use ruffle_web_common::JsResult;
use wasm_bindgen::prelude::*;
use web_sys::{AudioBuffer, Document, Element, HtmlElement, PointerEvent};

/// Scripts' garbage collection (sleep and work factor): glacier's "balanced".
const GC_PACING: (f64, f64) = (0.25, 0.25);

fn document() -> Option<Document> {
    web_sys::window()?.document()
}

fn player_element() -> Option<HtmlElement> {
    document()?.get_element_by_id("player")?.dyn_into().ok()
}

/// Shows `text` in the page's `#message`.
fn show(text: &str) {
    if let Some(message) = document().and_then(|d| d.get_element_by_id("message")) {
        message.set_text_content(Some(text));
    }
}

/// Stands in for upstream's JavaScript player object, with the methods the backends call.
/// (`wasm_bindgen` only because an exported function takes one.)
#[wasm_bindgen]
#[derive(Clone)]
pub struct JavascriptPlayer;

impl JavascriptPlayer {
    pub fn on_callback_available(&self, _name: &str) {}

    pub fn get_object_id(&self) -> Option<String> {
        Some("glacier".to_owned())
    }

    pub fn call_fs_command(&self, _command: &str, _args: &str) -> Result<bool, JsValue> {
        Ok(false)
    }

    pub fn panic(&self, error: &JsError) {
        show(&format!("The player crashed: {}", String::from(error.message())));
    }

    pub fn display_root_movie_download_failed_message(&self, _invalid: bool, error: String) {
        show(&format!("The game didn't load: {error}"));
    }

    pub fn display_restored_from_bfcache_message(&self) {
        show("Reload the page to play on.");
    }

    pub fn display_message(&self, message: &str) {
        show(message);
    }

    pub fn is_fullscreen(&self) -> bool {
        document().is_some_and(|d| d.fullscreen_element().is_some())
    }

    pub fn set_fullscreen(&self, full: bool) -> Result<(), JsValue> {
        if full != self.is_fullscreen() {
            match (full, document(), player_element()) {
                (true, _, Some(player)) => player.request_fullscreen()?,
                (false, Some(document), _) => document.exit_fullscreen(),
                _ => {}
            }
        }
        Ok(())
    }

    pub fn set_metadata(&self, _metadata: JsValue) {}

    // No on-screen keyboard: the page is for computers.
    pub fn open_virtual_keyboard(&self) {}
    pub fn close_virtual_keyboard(&self) {}
    pub fn is_virtual_keyboard_focused(&self) -> bool {
        false
    }

    pub fn display_unsupported_video(&self, url: &str) {
        tracing::warn!("Unsupported video: {url}");
    }

    pub fn display_clipboard_modal(&self, _access_denied: bool) {}

    // The page has no menu of its own (`start` keeps the browser's away).
    pub fn suppress_context_menu(&self) {}

    pub fn reload_with_canvas_renderer(&self) {
        show("The graphics card was reset. Reload the page to play on.");
    }
}

/// `ExternalInterface.call`: answers what the client asks of its page, without running any
/// script the movie names (upstream evaluates it).
pub fn call_external_interface(name: &str, args: Box<[JsValue]>) -> Result<JsValue, JsValue> {
    let code = if name == "eval" {
        args.first().and_then(|code| code.as_string()).unwrap_or_default()
    } else {
        name.to_owned()
    };
    Ok(match code.strip_suffix(".toString").unwrap_or(&code) {
        "window.location.href" | "document.location.href" | "top.location.href" => player_element()
            .and_then(|p| p.get_attribute("data-page"))
            .map_or(JsValue::UNDEFINED, JsValue::from),
        "isRuffle" => JsValue::TRUE,
        _ => {
            tracing::debug!("ExternalInterface.call({name})");
            JsValue::UNDEFINED
        }
    })
}

/// Splits `interleaved` stereo samples into the two channels of `buffer`.
pub fn copy_to_audio_buffer_interleaved(buffer: &AudioBuffer, interleaved: &[f32]) {
    for channel in 0..2 {
        let samples: Vec<f32> = interleaved.iter().skip(channel).step_by(2).copied().collect();
        buffer
            .copy_to_channel(&samples, channel as i32)
            .warn_on_error();
    }
}

/// Plays what the page describes.
pub async fn start() {
    if let Err(error) = run().await {
        show(&format!("The player didn't start: {error}"));
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let window = web_sys::window().ok_or("no window")?;
    let element = player_element().ok_or("no #player element")?;
    let data = |name: &str| element.get_attribute(&format!("data-{name}"));
    let movie = data("movie").ok_or("no data-movie")?;

    let mut config = RuffleInstanceBuilder::new();
    config.set_allow_script_access(true);
    config.set_allow_fullscreen(true);
    config.set_upgrade_to_https(false);
    config.set_letterbox("on");
    config.set_log_level("warn");
    if let Some(page) = data("page") {
        config.set_base_url(Some(page));
    }
    if let Some(media) = data("media") {
        let hosts = RegExp::new(r"^https?://media\d*\.clubpenguin\.com/", "i");
        config.add_url_rewrite_rules(hosts, media);
    }
    for socket in data("sockets").unwrap_or_default().split_whitespace() {
        let (address, proxy) = socket.split_once('=').ok_or("data-sockets: no =")?;
        let (host, port) = address.rsplit_once(':').ok_or("data-sockets: no port")?;
        config.add_socket_proxy(host.to_owned(), port.parse()?, proxy.to_owned());
    }
    let search = window.location().search().into_js_result()?;
    if let Some(renderer) = search.strip_prefix("?renderer=") {
        config.set_preferred_renderer(Some(renderer.to_owned()));
    }

    let mut flashvars = Vec::new();
    let params = std::iter::successors(element.first_element_child(), Element::next_element_sibling);
    for param in params {
        if let (Some(name), Some(value)) = (param.get_attribute("name"), param.get_attribute("value")) {
            flashvars.push((name, value));
        }
    }

    #[cfg(any(feature = "webgpu", feature = "wgpu-webgl"))]
    ruffle_render_wgpu::LAZY_PIPELINES.store(true, std::sync::atomic::Ordering::Relaxed);

    let ruffle = RuffleHandle::new_internal(element.clone(), JavascriptPlayer, config).await?;
    ruffle.with_core_mut(|core| {
        let all = ruffle_core::inexact::ALL.iter().fold(0, |mask, o| mask | o.bit);
        core.set_inexact(all);
        core.set_sharp_text(true);
        // As on the desktop: the client's own border color around the stage, and its loader's
        // blue behind it, not a white flash.
        core.set_letterbox_color(Color::from_rgb(0x22A4F3, 255));
        core.set_background_color(Some(Color::from_rgb(0x00529B, 255)));
        core.set_gc_pacing(GC_PACING.0, GC_PACING.1);
        tracing::warn!("Renderer: {}", core.renderer().debug_info());
        core.fetch_root_movie(movie, flashvars, Box::new(|_| {}));
        core.set_is_playing(true);
    })?;
    set_up_page(ruffle, &window, &element)?;
    // Keys go to the game before the first click too.
    element.focus().into_js_result()?;
    Ok(())
}

/// Sound from the first click or key (browsers keep a page silent until then), no browser
/// menu over the game, and a pause while the tab is hidden (browsers stop drawing it).
fn set_up_page(
    ruffle: RuffleHandle,
    window: &web_sys::Window,
    element: &Element,
) -> Result<(), Box<dyn std::error::Error>> {
    let unmute = Closure::<dyn FnMut()>::new(move || {
        if !RUFFLE_GLOBAL_PANIC.is_completed()
            && let Some(audio) = ruffle.audio_context()
        {
            let _ = audio.resume();
        }
    });
    let listener = unmute.as_ref().unchecked_ref();
    // Capturing, as the player stops some events from bubbling up.
    for event in ["pointerup", "keydown"] {
        window
            .add_event_listener_with_callback_and_bool(event, listener, true)
            .into_js_result()?;
    }
    unmute.forget();

    let no_menu = Closure::<dyn FnMut(PointerEvent)>::new(|event: PointerEvent| event.prevent_default());
    element
        .add_event_listener_with_callback("contextmenu", no_menu.as_ref().unchecked_ref())
        .into_js_result()?;
    no_menu.forget();

    let document = window.document().ok_or("no document")?;
    let visibility = Closure::<dyn FnMut()>::new(move || {
        if document_hidden() {
            ruffle.pause();
        } else {
            ruffle.play();
        }
    });
    document
        .add_event_listener_with_callback("visibilitychange", visibility.as_ref().unchecked_ref())
        .into_js_result()?;
    visibility.forget();
    Ok(())
}

fn document_hidden() -> bool {
    document().is_some_and(|d| d.hidden())
}
