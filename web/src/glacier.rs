//! The `glacier` feature: the page around the player, in Rust (upstream's is TypeScript,
//! `web/packages/core`). `start` plays what the page's `#player` element describes:
//!
//! ```html
//! <div id="player" data-movie="http://host/client.swf" data-page="http://host/play/"
//!      data-media="http://host/media/" data-sockets="host:6112=ws://host:8080 ..."
//!      data-fonts="http://host/FontLibrary.swf ..." data-warm="http://host/servers.xml ...">
//!   <param name="a flashvar" value="its value">
//! </div>
//! ```
//!
//! `data-page` is the page the movie believes it is on (relative URLs resolve against it),
//! `data-media` where requests to `media*.clubpenguin.com` go, `data-fonts` font libraries for
//! device text and `data-warm` files asked for before the movie starts. In the page's address,
//! `renderer=webgpu` (or another of `RuffleInstanceBuilder::create_renderer`'s names) picks a
//! renderer and `fps=24` draws movie frames only, without smooth motion between them.

use crate::builder::RuffleInstanceBuilder;
use crate::{RUFFLE_GLOBAL_PANIC, RuffleHandle};
use js_sys::{Error as JsError, RegExp, Uint8Array};
use ruffle_core::backend::ui::FontDefinition;
use ruffle_core::font::{FontFileData, FontQuery};
use ruffle_core::tag_utils::{SwfBytes, SwfSlice};
use ruffle_core::{Color, swf};
use ruffle_web_common::JsResult;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioBuffer, Document, Element, HtmlElement, PointerEvent, Response};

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
        code if code.ends_with("location.search.substring") => JsValue::from(""),
        "isRuffle" => JsValue::TRUE,
        // The server's own page would run its captcha here. This one can't, and has no token.
        "triggerCaptcha" | "grecaptchaSubmit" => {
            show("This server wants a sign-in check, which the web version of Glacier can't do yet.\nUse the desktop version or the server's own page. (Click to close)");
            JsValue::UNDEFINED
        }
        "getCaptchaToken" => JsValue::NULL,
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

async fn download(url: &str) -> Result<Vec<u8>, JsValue> {
    let window = web_sys::window().ok_or("no window")?;
    let response: Response = JsFuture::from(window.fetch_with_str(url)).await?.dyn_into()?;
    if !response.ok() {
        return Err(format!("HTTP {}", response.status()).into());
    }
    Ok(Uint8Array::new(&JsFuture::from(response.array_buffer()?).await?).to_vec())
}

thread_local! {
    static FONTS: RefCell<FontLibraries> = RefCell::default();
}

/// The fonts of the servers' font libraries (SWFs), by lowercase name: inflated here, but each is
/// parsed only when a text field first asks for it (all of them up front cost ~60 MB of glyphs).
#[derive(Default)]
struct FontLibraries(Vec<(String, u16, SwfSlice)>);

impl FontLibraries {
    fn add(&mut self, library: Vec<u8>) {
        let Ok(library) = swf::decompress_swf(&library[..]) else {
            return tracing::warn!("A font library isn't a SWF");
        };
        let version = library.header.version();
        let encoding = swf::SwfStr::encoding_for_version(version);
        let mut reader = swf::read::Reader::new(&library.data, version);
        while let Ok((code, length)) = reader.read_tag_code_and_length() {
            let rest = *reader.get_mut();
            let Some(body) = rest.get(..length) else { break };
            *reader.get_mut() = &rest[length..];
            // DefineFont2/3: id, flags, language, length-prefixed name; 4: id, flags, name, 0.
            let name = match code {
                48 | 75 => body.get(5..).zip(body.get(4)).and_then(|(b, &n)| b.get(..usize::from(n))),
                91 => body.get(3..).and_then(|b| b.split(|&c| c == 0).next()),
                _ => None,
            };
            if let Some(name) = name {
                let name = swf::SwfStr::from_bytes(name).to_str_lossy(encoding).to_lowercase();
                // Libraries name fonts `_cpBurbankSmall`; text fields ask for `cpBurbankSmall`.
                let name = name.trim_end_matches('\0').trim_start_matches('_').to_owned();
                self.0.push((name, code, SwfSlice::new(SwfBytes::from(body.to_vec()), version)));
            }
        }
    }
}

/// Registers the font `query` asks for, if a server's font library has it.
pub fn load_device_font(query: &FontQuery, register: &mut dyn FnMut(FontDefinition)) {
    FONTS.with(|fonts| {
        let fonts = fonts.borrow();
        let wanted = query.lowercase_name.trim_start_matches('_');
        for (_, code, body) in fonts.0.iter().filter(|(name, ..)| name == wanted) {
            let mut tag = swf::read::Reader::new(body.data(), body.swf_version());
            if *code == 91 {
                if let Ok(swf::Font4 { data: Some(data), is_bold, is_italic, .. }) = tag.read_define_font_4() {
                    let data = FontFileData::new(data.to_vec());
                    register(FontDefinition::FontFile { name: query.name.clone(), is_bold, is_italic, data, index: 0 });
                }
            } else if let Ok(mut font) = tag.read_define_font_2_ranges(if *code == 48 { 2 } else { 3 }) {
                font.name = swf::SwfStr::from_utf8_str(&query.name);
                let encoding = swf::SwfStr::encoding_for_version(body.swf_version());
                register(FontDefinition::SwfTag(font, encoding, Some(body.clone())));
            }
        }
    });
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
    let option = |name: &str| {
        let options = search.trim_start_matches('?').split('&');
        options.filter_map(|o| o.split_once('=')).find(|(n, _)| *n == name).map(|(_, value)| value)
    };
    if let Some(renderer) = option("renderer") {
        config.set_preferred_renderer(Some(renderer.to_owned()));
    }
    let smooth = option("fps") != Some("24");

    for url in data("fonts").unwrap_or_default().split_whitespace() {
        match download(url).await {
            Ok(library) => FONTS.with(|fonts| fonts.borrow_mut().add(library)),
            Err(e) => tracing::warn!("Font library {url}: {e:?}"),
        }
    }
    // The client reads its login address from `servers.xml` once, early on: the connection has to
    // be open by then, or it goes without.
    for url in data("warm").unwrap_or_default().split_whitespace() {
        if let Err(e) = download(url).await {
            tracing::warn!("{url}: {e:?}");
        }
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
        core.set_smooth_motion(smooth);
        core.set_still_dancers(false);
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
    let close_message = Closure::<dyn FnMut()>::new(|| show(""));
    window
        .add_event_listener_with_callback_and_bool("pointerdown", close_message.as_ref().unchecked_ref(), true)
        .into_js_result()?;
    close_message.forget();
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
