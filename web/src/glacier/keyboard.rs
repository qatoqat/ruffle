//! The on-screen keyboard of phones and tablets. It types into an invisible field, and what
//! changes there becomes key presses for the game.

use super::player_element;
use ruffle_web_common::JsResult;
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use web_sys::{CompositionEvent, Event, HtmlInputElement, KeyboardEvent, KeyboardEventInit, PointerEvent, Window};

/// What the field holds before anything is typed: Backspace takes of it what the game's own text
/// field had.
const BEFORE: &str = "                                ";
/// Emptied once it holds this much.
const MOST: usize = 200;
/// A tap this near (pixels, up or down) to the one that opened the keyboard is on the same field.
const SAME_FIELD: f64 = 30.0;
/// After a tap (ms), when the browser is done moving the focus for it.
const AFTER_TAP: i32 = 60;

thread_local! {
    static FIELD: RefCell<Option<HtmlInputElement>> = const { RefCell::new(None) };
    /// What the field held last.
    static TYPED: RefCell<String> = RefCell::new(BEFORE.to_owned());
    static COMPOSING: Cell<bool> = const { Cell::new(false) };
    /// The game has a text field selected.
    static WANTED: Cell<bool> = const { Cell::new(false) };
    /// The game asked for the keyboard in this tap.
    static ASKED: Cell<bool> = const { Cell::new(false) };
    /// Where the last tap was, and the one that opened the keyboard.
    static TAP: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
    static OPENED_AT: Cell<f64> = const { Cell::new(f64::INFINITY) };
}

pub fn open() {
    WANTED.set(true);
    ASKED.set(true);
}

pub fn close() {
    WANTED.set(false);
    ASKED.set(false);
    if is_focused() {
        // Not at once: the game is at work, and would be told of the focus.
        later(|| {
            if !WANTED.get() {
                put_away();
            }
        }, 0);
    }
}

pub fn is_focused() -> bool {
    let active = web_sys::window().and_then(|w| w.document()).and_then(|d| d.active_element());
    FIELD.with_borrow(|field| field.as_ref().is_some_and(|field| active.as_deref() == Some(field.unchecked_ref())))
}

fn later(run: impl FnOnce() + 'static, ms: i32) {
    if let Some(window) = web_sys::window() {
        let run = Closure::once_into_js(run);
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(run.unchecked_ref(), ms);
    }
}

fn empty(field: &HtmlInputElement) {
    field.set_value(BEFORE);
    TYPED.set(BEFORE.to_owned());
}

/// The player keeps the focus, or the game would lose its selected text field.
fn put_away() {
    if let Some(player) = player_element().filter(|_| is_focused()) {
        let _ = player.focus();
    }
}

/// Puts the field where the tap was, so that the browser keeps that in sight, and selects it.
fn show() {
    let Some(field) = FIELD.with_borrow(Clone::clone) else { return };
    let (x, y) = TAP.get();
    let _ = field.set_attribute("style", &format!(
        "position:fixed;left:{x}px;top:{}px;width:1px;height:24px;padding:0;border:0;opacity:0;font-size:16px;pointer-events:none",
        (y - 12.0).max(0.0)
    ));
    empty(&field);
    // Selected already, but perhaps put away by the user: it comes back only for a new focus.
    put_away();
    let _ = field.focus();
}

fn press(key: &str) {
    let Some(player) = player_element() else { return };
    for kind in ["keydown", "keyup"] {
        let init = KeyboardEventInit::new();
        init.set_key(key);
        init.set_bubbles(true);
        init.set_cancelable(true);
        if key == "Backspace" {
            init.set_code(key);
        }
        if let Ok(event) = KeyboardEvent::new_with_keyboard_event_init_dict(kind, &init) {
            let _ = player.dispatch_event(&event);
        }
    }
}

/// How many characters to take back from `old`, and what to type then, to get `new`.
fn difference<'a>(old: &str, new: &'a str) -> (usize, &'a str) {
    let same: usize = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    (old[same..].chars().count(), &new[same..])
}

fn typed(field: &HtmlInputElement) {
    let new = field.value();
    let old = TYPED.replace(new.clone());
    let (back, add) = difference(&old, &new);
    (0..back).for_each(|_| press("Backspace"));
    add.chars().for_each(|c| press(c.encode_utf8(&mut [0; 4])));
    // Not amid a word the keyboard may still change.
    if !COMPOSING.get() && (new.len() > MOST || new.len() < BEFORE.len() / 2) {
        empty(field);
    }
}

pub fn set_up(window: &Window) -> Result<(), Box<dyn std::error::Error>> {
    let player = player_element().ok_or("no player")?;
    let field: HtmlInputElement = window
        .document()
        .ok_or("no document")?
        .create_element("input")
        .into_js_result()?
        .unchecked_into();
    for (name, value) in [
        ("id", "keyboard"),
        ("type", "text"),
        ("tabindex", "-1"),
        ("aria-hidden", "true"),
        ("autocomplete", "off"),
        ("autocapitalize", "off"),
        ("autocorrect", "off"),
        ("spellcheck", "false"),
        ("style", "position:fixed;left:0;top:0;width:1px;height:1px;opacity:0;pointer-events:none"),
    ] {
        field.set_attribute(name, value).into_js_result()?;
    }
    player.append_child(&field).into_js_result()?;

    let input = {
        let field = field.clone();
        Closure::<dyn FnMut(Event)>::new(move |_| typed(&field))
    };
    field.add_event_listener_with_callback("input", input.as_ref().unchecked_ref()).into_js_result()?;
    input.forget();
    let compose = Closure::<dyn FnMut(CompositionEvent)>::new(|event: CompositionEvent| {
        COMPOSING.set(event.type_() == "compositionstart");
    });
    for event in ["compositionstart", "compositionend"] {
        field.add_event_listener_with_callback(event, compose.as_ref().unchecked_ref()).into_js_result()?;
    }
    compose.forget();

    // Only fingers and pens need it: with a mouse there are keys.
    let tap = Closure::<dyn FnMut(PointerEvent)>::new(|event: PointerEvent| {
        if event.pointer_type() == "mouse" {
            return;
        }
        if event.type_() == "pointerdown" {
            ASKED.set(false);
            TAP.set((event.client_x().into(), event.client_y().into()));
            return;
        }
        later(|| {
            let (_, y) = TAP.get();
            if WANTED.get() && (ASKED.take() || (y - OPENED_AT.get()).abs() < SAME_FIELD) {
                OPENED_AT.set(y);
                show();
            } else {
                put_away();
            }
        }, AFTER_TAP);
    });
    for event in ["pointerdown", "pointerup"] {
        window
            .add_event_listener_with_callback_and_bool(event, tap.as_ref().unchecked_ref(), true)
            .into_js_result()?;
    }
    tap.forget();
    FIELD.set(Some(field));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::difference;

    #[test]
    fn changes_become_keys() {
        assert_eq!(difference("  ", "  h"), (0, "h"));
        assert_eq!(difference("  helo", "  hello"), (1, "lo"));
        assert_eq!(difference("  hi", "  h"), (1, ""));
        assert_eq!(difference("  ", " "), (1, ""));
        assert_eq!(difference("é", "è"), (1, "è"));
    }
}
