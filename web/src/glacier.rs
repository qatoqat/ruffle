//! The `glacier` feature: the page around the player, in Rust (upstream's is TypeScript,
//! `web/packages/core`). A crate of its own brings what is particular to it (`Page`) and calls
//! `set_up` once, then `play` for each movie, which takes the place of the one before in the page's
//! `#player` element. In the page's address, `renderer=webgpu` (or another of
//! `RuffleInstanceBuilder::create_renderer`'s names) picks a renderer.

mod keyboard;

use crate::builder::RuffleInstanceBuilder;
use crate::{RUFFLE_GLOBAL_PANIC, RuffleHandle};
use futures::future::LocalBoxFuture;
use js_sys::{Error as JsError, RegExp, Uint8Array};
use ruffle_core::backend::storage::StorageBackend;
use ruffle_core::backend::ui::FontDefinition;
use ruffle_core::context::UpdateContext;
use ruffle_core::external::Value;
use ruffle_core::font::{FontFileData, FontQuery};
use ruffle_core::tag_utils::{SwfBytes, SwfMovieData, SwfSlice};
use ruffle_core::{Color, Player, PlayerEvent, swf};
use ruffle_render::backend::RenderBackend;
use ruffle_web_common::JsResult;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use tracing_subscriber::{Layer, Registry};
use url::Url;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{AudioBuffer, Document, Element, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Response};

pub type LogLayer = Box<dyn Layer<Registry> + Send + Sync>;

/// What to play.
#[derive(Default)]
pub struct Movie {
    /// Where `data` came from.
    pub url: String,
    pub data: Vec<u8>,
    pub flashvars: Vec<(String, String)>,
    /// The page the movie believes it is on; relative URLs resolve against it.
    pub page: Option<Url>,
    /// Where requests to `media*.clubpenguin.com` go.
    pub media_root: Option<Url>,
    /// `host:port` a movie connects to, and the WebSocket to use.
    pub sockets: Vec<(String, String)>,
    /// Font libraries (SWFs) for device text.
    pub fonts: Vec<Vec<u8>>,
    /// Where its saves go; without, they are gone with the movie. Each server needs its own: one
    /// server's movie could load another's client into itself, and so read what that one saved.
    pub saves: Option<Box<dyn StorageBackend>>,
}

pub type Renderer = (Box<dyn RenderBackend>, HtmlCanvasElement);

/// What the page's own crate decides. Called with the player locked where it takes part in a
/// call, so anything that needs the player waits for the next `frame`.
pub trait Page {
    /// Where log lines go besides the browser's console.
    fn log(&self) -> Option<LogLayer>;
    /// The renderer (`webgpu`, or WebGL) with its canvas.
    fn renderer(&self, webgpu: bool) -> LocalBoxFuture<'static, Result<Renderer, Box<dyn std::error::Error>>>;
    /// Every animation frame, once the movie has advanced: whether to draw now.
    fn frame(&self, player: &mut Player, now: f64) -> bool;
    /// How long the last animation frame's work took (ms).
    fn busy(&self, ms: f64);
    /// Answers an `ExternalInterface.call`, or leaves it to `call`.
    fn call(&self, context: &mut UpdateContext<'_>, name: &str, args: &[Value]) -> Option<Value>;
    /// The movie can now be called by this name.
    fn callback_available(&self, name: &str);
    /// A key pressed while the player has the focus: true if it was the page's.
    fn key(&self, event: &KeyboardEvent) -> bool;
    /// Whether a file is not to be loaded.
    fn skips(&self, url: &Url) -> bool;
    /// The movie connects there.
    fn socket(&self, host: &str, port: u16);
    /// The movie opens a URL, in a window of that name.
    fn navigate(&self, url: Url, target: &str);
    /// The least time between two pointer moves the movie gets (ms).
    fn move_interval(&self, held: bool) -> f64;
    /// How much larger than the canvas the movie is drawn.
    fn supersample(&self) -> f64;
}

thread_local! {
    static PAGE: RefCell<Option<Rc<dyn Page>>> = const { RefCell::new(None) };
    /// `Movie::saves` of the movie being started.
    static SAVES: RefCell<Option<Box<dyn StorageBackend>>> = const { RefCell::new(None) };
    static PLAYING: Cell<Option<RuffleHandle>> = const { Cell::new(None) };
    /// The page the movie believes it is on.
    static MOVIE_PAGE: RefCell<Option<Url>> = const { RefCell::new(None) };
    /// The latest pointer move the movie hasn't got yet, and whether a button is held.
    static MOVE: RefCell<Option<(PlayerEvent, bool)>> = const { RefCell::new(None) };
    /// When the movie last got one.
    static MOVED: Cell<f64> = const { Cell::new(0.0) };
    static SUPERSAMPLE: Cell<f64> = const { Cell::new(1.0) };
    static INPUT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the player is handling the user's input now (not a frame, timer or loaded file).
pub fn in_input() -> bool {
    INPUT.get()
}

/// Input is being handled for as long as this lives.
pub(crate) struct Input(bool);

impl Input {
    pub fn start() -> Self {
        Self(INPUT.replace(true))
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        INPUT.set(self.0);
    }
}

pub(crate) fn page() -> Option<Rc<dyn Page>> {
    PAGE.with(|page| page.borrow().clone())
}

pub(crate) fn log_layer() -> Option<LogLayer> {
    page()?.log()
}

pub(crate) async fn renderer(preferred: &Option<String>) -> Option<Renderer> {
    let webgpu = match preferred.as_deref() {
        None | Some("wgpu-webgl") => false,
        Some("webgpu") => true,
        Some(_) => return None,
    };
    let made = page()?.renderer(webgpu).await;
    made.inspect_err(|e| tracing::error!("The page's renderer: {e}")).ok()
}

/// Keeps a pointer move for `flush_move` or `flush_due_move`: each one runs the movie's mouse
/// handling through every clip, and a fast mouse reports hundreds a second.
pub(crate) fn hold_move(event: PlayerEvent, held: bool) {
    MOVE.with(|m| *m.borrow_mut() = Some((event, held)));
}

pub(crate) fn flush_move(core: &mut Player) {
    if let Some((event, _)) = MOVE.with(|m| m.borrow_mut().take()) {
        let _input = Input::start();
        core.handle_event(event);
    }
}

/// The move held back, once its interval has passed (`now`: the animation frame's time).
pub(crate) fn flush_due_move(core: &mut Player, now: f64) {
    let Some(held) = MOVE.with(|m| m.borrow().as_ref().map(|(_, held)| *held)) else { return };
    // An animation frame may come a little early.
    let due = page().is_none_or(|page| now - MOVED.get() >= page.move_interval(held) - 1.0);
    if due {
        MOVED.set(now);
        flush_move(core);
    }
}

/// How much larger than the canvas the movie is drawn now.
pub(crate) fn supersample() -> f64 {
    SUPERSAMPLE.get()
}

/// Takes over the page's `supersample`; true if it changed.
pub(crate) fn supersample_changed() -> bool {
    let wanted = page().map_or(1.0, |page| page.supersample());
    SUPERSAMPLE.replace(wanted) != wanted
}

pub(crate) fn supersampled(width: u32, height: u32, scale_factor: f64) -> (u32, u32, f64) {
    let by = supersample();
    let up = |n: u32| (f64::from(n) * by).round() as u32;
    (up(width), up(height), scale_factor * by)
}

/// Times an animation frame's work, for `Page::busy`.
pub(crate) struct Busy(f64);

impl Busy {
    pub fn start() -> Self {
        Self(milliseconds())
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        if let Some(page) = page() {
            page.busy(milliseconds() - self.0);
        }
    }
}

fn milliseconds() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map_or(0.0, |p| p.now())
}

fn document() -> Option<Document> {
    web_sys::window()?.document()
}

fn player_element() -> Option<HtmlElement> {
    document()?.get_element_by_id("player")?.dyn_into().ok()
}

pub(crate) fn take_saves() -> Option<Box<dyn StorageBackend>> {
    SAVES.take()
}

/// Opens a website in a new tab that can't reach this page.
pub fn open_tab(url: &Url) {
    if !matches!(url.scheme(), "http" | "https") {
        return tracing::warn!("Not opened: {url}");
    }
    let opened = web_sys::window().map(|w| w.open_with_url_and_target_and_features(url.as_str(), "_blank", "noopener"));
    if let Some(Err(e)) = opened {
        tracing::warn!("Couldn't open {url}: {e:?}");
    }
}

/// Shows `text` in the page's `#message`.
pub fn show(text: &str) {
    if let Some(message) = document().and_then(|d| d.get_element_by_id("message")) {
        message.set_text_content(Some(text));
    }
}

pub fn is_fullscreen() -> bool {
    document().is_some_and(|d| d.fullscreen_element().is_some())
}

/// The whole page, so that what it shows over the game stays.
pub fn set_fullscreen(full: bool) -> Result<(), JsValue> {
    let Some(document) = document().filter(|_| full != is_fullscreen()) else { return Ok(()) };
    match document.document_element() {
        Some(page) if full => page.request_fullscreen()?,
        _ => document.exit_fullscreen(),
    }
    Ok(())
}

/// Stands in for upstream's JavaScript player object, with the methods the backends call.
/// (`wasm_bindgen` only because an exported function takes one.)
#[wasm_bindgen]
#[derive(Clone)]
pub struct JavascriptPlayer;

impl JavascriptPlayer {
    pub fn on_callback_available(&self, name: &str) {
        if let Some(page) = page() {
            page.callback_available(name);
        }
    }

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
        is_fullscreen()
    }

    pub fn set_fullscreen(&self, full: bool) -> Result<(), JsValue> {
        set_fullscreen(full)
    }

    pub fn set_metadata(&self, _metadata: JsValue) {}

    pub fn open_virtual_keyboard(&self) {
        keyboard::open();
    }

    pub fn close_virtual_keyboard(&self) {
        keyboard::close();
    }

    pub fn is_virtual_keyboard_focused(&self) -> bool {
        keyboard::is_focused()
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
pub(crate) fn call(context: &mut UpdateContext<'_>, name: &str, args: &[Value]) -> Value {
    if let Some(answer) = page().and_then(|page| page.call(context, name, args)) {
        return answer;
    }
    let code = match (name, args.first()) {
        ("eval", Some(Value::String(code))) => code,
        _ => name,
    };
    match code.strip_suffix(".toString").unwrap_or(code) {
        "window.location.href" | "document.location.href" | "top.location.href" => MOVIE_PAGE
            .with(|page| page.borrow().as_ref().map_or(Value::Undefined, |page| Value::String(page.to_string()))),
        code if code.ends_with("location.search.substring") => Value::String(String::new()),
        "isRuffle" => Value::Bool(true),
        // The server's own page would run its captcha here. This one can't, and has no token.
        "triggerCaptcha" | "grecaptchaSubmit" => {
            show("This server wants a sign-in check, which the web version of Glacier can't do yet.\nUse the desktop version or the server's own page. (Click to close)");
            Value::Undefined
        }
        "getCaptchaToken" => Value::Null,
        _ => {
            tracing::debug!("ExternalInterface.call({name})");
            Value::Undefined
        }
    }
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

pub async fn download(url: &str) -> Result<Vec<u8>, JsValue> {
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

/// Takes over the page; call once, before `play`.
pub fn set_up(page: Rc<dyn Page>) -> Result<(), Box<dyn std::error::Error>> {
    PAGE.with(|p| *p.borrow_mut() = Some(page));
    let window = web_sys::window().ok_or("no window")?;
    let element = player_element().ok_or("no #player element")?;
    set_up_page(&window, &element)
}

/// Plays `movie` in place of the one playing, which stays up until then; `ready` runs in between.
pub async fn play(movie: Movie, ready: impl FnOnce()) -> Result<(), Box<dyn std::error::Error>> {
    let window = web_sys::window().ok_or("no window")?;
    let element = player_element().ok_or("no #player element")?;
    let mut data = SwfMovieData::from_data(&movie.data, movie.url, None, None)?;
    data.append_parameters(movie.flashvars);

    SAVES.replace(movie.saves);
    let mut config = RuffleInstanceBuilder::new();
    config.set_allow_script_access(true);
    config.set_allow_fullscreen(true);
    // As Ruffle does on the movie's own page.
    config.set_upgrade_to_https(movie.page.as_ref().is_some_and(|page| page.scheme() == "https"));
    config.set_letterbox("on");
    config.set_log_level("warn");
    config.set_base_url(movie.page.as_ref().map(Url::to_string));
    if let Some(media) = movie.media_root {
        let hosts = RegExp::new(r"^https?://media\d*\.clubpenguin\.com/", "i");
        config.add_url_rewrite_rules(hosts, media.into());
    }
    for (address, proxy) in movie.sockets {
        let (host, port) = address.rsplit_once(':').ok_or("a socket address without a port")?;
        config.add_socket_proxy(host.to_owned(), port.parse()?, proxy);
    }
    let search = window.location().search().into_js_result()?;
    let mut options = search.trim_start_matches('?').split('&').filter_map(|o| o.split_once('='));
    if let Some((_, renderer)) = options.find(|(name, _)| *name == "renderer") {
        config.set_preferred_renderer(Some(renderer.to_owned()));
    }

    let ruffle = RuffleHandle::new_internal(element.clone(), JavascriptPlayer, config).await?;
    if let Some(before) = PLAYING.replace(Some(ruffle)) {
        before.destroy();
    }
    ruffle_core::font::forget_shared();
    MOVE.take();
    MOVIE_PAGE.replace(movie.page);
    FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        *fonts = FontLibraries::default();
        movie.fonts.into_iter().for_each(|library| fonts.add(library));
    });
    ready();
    ruffle.with_core_mut(|core| {
        // As on the desktop: the client's own border color around the stage, and its loader's
        // blue behind it, not a white flash.
        core.set_letterbox_color(Color::from_rgb(0x22A4F3, 255));
        core.set_background_color(Some(Color::from_rgb(0x00529B, 255)));
        tracing::warn!("Renderer: {}", core.renderer().debug_info());
        core.mutate_with_update_context(|context| context.set_root_movie(data));
        core.set_is_playing(!document_hidden());
    })?;
    // Keys go to the game before the first click too. (The new player only hears of a focus it gains.)
    element.blur().into_js_result()?;
    element.focus().into_js_result()?;
    Ok(())
}

/// Sound from the first click or key (browsers keep a page silent until then), no browser
/// menu over the game, and a pause while the tab is hidden (browsers stop drawing it).
fn set_up_page(window: &web_sys::Window, element: &Element) -> Result<(), Box<dyn std::error::Error>> {
    let unmute = Closure::<dyn FnMut()>::new(move || {
        if !RUFFLE_GLOBAL_PANIC.is_completed()
            && let Some(audio) = PLAYING.get().and_then(|ruffle| ruffle.audio_context())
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

    // The page's own keys work wherever on it the focus is (the browser has others on them), and
    // give it back to the game. With Ctrl and such they stay the browser's.
    let key = Closure::<dyn FnMut(KeyboardEvent)>::new(move |event: KeyboardEvent| {
        let plain = !(event.ctrl_key() || event.alt_key() || event.meta_key() || event.shift_key());
        let Some(ruffle) = PLAYING.get().filter(|_| plain) else { return };
        if page().is_some_and(|page| page.key(&event)) {
            event.prevent_default();
            event.stop_immediate_propagation();
            if let Some(game) = player_element().filter(|_| !ruffle.has_focus()) {
                let _ = game.focus();
            }
        }
    });
    window
        .add_event_listener_with_callback_and_bool("keydown", key.as_ref().unchecked_ref(), true)
        .into_js_result()?;
    key.forget();

    keyboard::set_up(window)?;
    let document = window.document().ok_or("no document")?;
    let visibility = Closure::<dyn FnMut()>::new(move || {
        let Some(ruffle) = PLAYING.get() else { return };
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
