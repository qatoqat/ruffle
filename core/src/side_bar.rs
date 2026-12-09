//! A frontend's own place for the client's bar: Club Penguin's dock buttons moved beside the movie,
//! one column each side, and its chat box only while chatting. Glacier on phones held sideways.

use crate::avm1::{Activation as Avm1Activation, ActivationIdentifier, ExecutionReason};
use crate::display_object::{DisplayObject, TDisplayObject, TDisplayObjectContainer, TInteractiveObject};
use crate::string::AvmString;
use crate::context::UpdateContext;
use crate::player::Player;
use std::cell::RefCell;
use std::collections::HashMap;
use swf::Twips;
use crate::types::Percent;
use swf::{Point, Rectangle};
use ruffle_render::matrix::Matrix;
use crate::display_object::BoundsMode;

/// Where the columns go, in stage pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideBar {
    /// The centres of the left and right columns.
    pub left: f64,
    pub right: f64,
    /// How much larger than in the bar the buttons are.
    pub scale: f64,
    /// The chat box shows, at its place in the bar.
    pub chat: bool,
    /// How much larger the chat log's drawer at the top is.
    pub drawer: f64,
    /// How much larger the panel behind each column, and its buttons, are than in the bar.
    pub panel: f64,
    /// Stage pixels between a button and the next, the panel's ends and its rim; `None`: as far
    /// as a button was from the bar's rim.
    pub gap: Option<f64>,
    /// How many of each column's buttons go at the top; the rest go at the bottom.
    pub top: usize,
}

const LEFT: [&str; 5] = ["puffle_btn", "emote_btn", "action_btn", "throw_btn", "safe_btn"];
/// The buttons that open a menu, the menu, and the interface's function that closes it.
const MENUS: [(&str, &str, &str); 3] = [
    ("emote_btn", "emote_menu_mc", "closeEmoteMenu"),
    ("action_btn", "action_menu_mc", "closeActionMenu"),
    ("safe_btn", "safe_menu_mc", "closeSafeMenu"),
];

/// The chat box's send arrow first, alone at the top; the box shows at its place in the bar.
const RIGHT: [&str; 5] = ["chat_mc", "player_btn", "buddy_btn", "home_btn", "help_btn"];

thread_local! {
    /// Where the moved parts were, by name: (x, y, scale x, scale y), and which dock that was.
    static PLACED: RefCell<(usize, HashMap<String, (f64, f64, f64, f64)>)> = RefCell::default();
}

fn child<'gc>(parent: DisplayObject<'gc>, name: &str) -> Option<DisplayObject<'gc>> {
    parent.as_container()?.iter_render_list().find(|c| c.name().is_some_and(|n| n.to_string() == name))
}

/// The client's dock (`interface_mc.dock_mc`), searched for breadth first.
fn dock<'gc>(stage: DisplayObject<'gc>) -> Option<DisplayObject<'gc>> {
    let mut level = vec![stage];
    for _ in 0..16 {
        let mut next = Vec::new();
        for object in level {
            let Some(container) = object.as_container() else { continue };
            for c in container.iter_render_list() {
                if c.name().is_some_and(|n| n.to_string() == "dock_mc")
                    && object.name().is_some_and(|n| n.to_string() == "interface_mc")
                {
                    return Some(c);
                }
                next.push(c);
            }
        }
        level = next;
    }
    None
}

/// Which of the dock's menus are open (see `MENUS`).
pub fn open_menus(player: &mut Player) -> [bool; 3] {
    player.mutate_with_update_context(|context| {
        let interface = dock(context.stage.into()).and_then(|d| d.parent());
        MENUS.map(|(_, menu, _)| {
            interface.and_then(|i| child(i, menu)).is_some_and(|m| m.visible() && m.world_bounds(crate::display_object::BoundsMode::Engine).width() > Twips::ZERO)
        })
    })
}

/// After a tap on button `tapped` beside the movie (`open`: the menus open before it): the menu it
/// opened before closes, as does another one when it opens its own.
pub fn tapped(player: &mut Player, tapped: &str, open: [bool; 3]) {
    let opens_menu = MENUS.iter().any(|(button, ..)| *button == tapped);
    player.mutate_with_update_context(|context| {
        let Some(interface) = dock(context.stage.into()).and_then(|d| d.parent()).and_then(|i| i.parent()) else { return };
        let Some(object) = interface.object1() else { return };
        for (i, (button, _, close)) in MENUS.iter().enumerate() {
            if open[i] && (*button == tapped || opens_menu) {
                let mut activation = Avm1Activation::from_nothing(context, ActivationIdentifier::root("side bar"), interface);
                let name = AvmString::new_utf8(activation.gc(), *close);
                if let Err(e) = object.call_method(name, &[], &mut activation, ExecutionReason::Special) {
                    tracing::warn!("{close}: {e:?}");
                }
            }
        }
    })
}

/// Whether `object` is on the dock's render list (a copy `arrange` made isn't).
fn in_dock<'gc>(dock: DisplayObject<'gc>, object: DisplayObject<'gc>) -> bool {
    dock.as_container().is_some_and(|c| c.iter_render_list().any(|c| DisplayObject::ptr_eq(c, object)))
}

/// Each menu has a large unseen `back_btn` around it that closes it once the pointer is over it:
/// beside the movie the pointer would cross it on its way from the button, so there it is off
/// (the buttons close their menus themselves).
fn hover_closes<'gc>(context: &mut UpdateContext<'gc>, dock: DisplayObject<'gc>, on: bool) {
    let Some(interface) = dock.parent() else { return };
    for (_, menu, _) in MENUS {
        if let Some(back) = child(interface, menu).and_then(|m| child(m, "back_btn")) {
            back.set_visible(context, on);
        }
    }
}

/// Moves the dock's buttons beside the movie (`Some`), or back (`None`). Returns where each one is
/// then (stage pixels: x, y, width, height).
pub fn arrange(player: &mut Player, bar: Option<SideBar>) -> Vec<(&'static str, [f64; 4])> {
    player.mutate_with_update_context(|context| {
        let stage = context.stage;
        let Some(dock) = dock(stage.into()) else {
            stage.set_lifted(context.gc(), Vec::new());
            return Vec::new();
        };
        let id = dock.as_ptr() as usize;
        let parts: Vec<(&'static str, DisplayObject)> =
            LEFT.iter().chain(RIGHT.iter()).filter_map(|n| Some((*n, child(dock, n)?))).collect();
        // Each button's icon is a separate clip of the dock's, drawn over it: by their places in it.
        let icons: Vec<(String, DisplayObject)> = dock
            .as_container()
            .map(|c| {
                c.iter_render_list()
                    .enumerate()
                    .skip(1)
                    .filter(|(_, o)| o.name().is_none_or(|n| !LEFT.iter().chain(RIGHT.iter()).any(|p| n.to_string() == *p) && n.to_string() != "btnRemove"))
                    .map(|(i, o)| (format!("#{i}"), o))
                    .collect()
            })
            .unwrap_or_default();
        let chat = child(dock, "chat_mc");
        // The chat box's own background and field: hidden while it is, else where they were.
        let chat_box: Vec<DisplayObject> = chat
            .and_then(|c| c.as_container())
            .map(|c| c.iter_render_list().filter(|o| o.name().is_none_or(|n| n.to_string() == "chat_input") && o.as_movie_clip().is_none() && o.as_avm1_button().is_none()).collect())
            .unwrap_or_default();
        let background = dock.as_container().and_then(|c| c.iter_render_list().next());
        // Only its size: the client slides it in and out.
        let drawer = dock.parent().and_then(|i| child(i, "log_mc"));
        PLACED.with(|placed| {
            let mut placed = placed.borrow_mut();
            if placed.0 != id {
                *placed = (id, HashMap::new());
            }
            let all = parts.iter().map(|(n, o)| (n.to_string(), *o)).chain(icons.iter().cloned());
            let boxes = chat_box.iter().enumerate().map(|(i, o)| (format!("chat#{i}"), *o));
            let drawer = drawer.map(|o| ("log_mc".to_owned(), o));
            for (name, object) in all.chain(boxes).chain(drawer) {
                placed.1.entry(name).or_insert((
                    object.x().to_pixels(),
                    object.y().to_pixels(),
                    object.scale_x().percent(),
                    object.scale_y().percent(),
                ));
            }
        });
        let restore = |context: &mut crate::context::UpdateContext, name: &str, object: DisplayObject| {
            if let Some((x, y, sx, sy)) = PLACED.with(|p| p.borrow().1.get(name).copied()) {
                object.set_x(Twips::from_pixels(x));
                object.set_y(Twips::from_pixels(y));
                object.set_scale_x(Percent::from(sx));
                object.set_scale_y(Percent::from(sy));
            }
            let _ = context;
        };
        let Some(bar) = bar else {
            for (name, object) in &parts {
                restore(context, name, *object);
            }
            for (name, object) in &icons {
                restore(context, name, *object);
            }
            for (i, object) in chat_box.iter().enumerate() {
                restore(context, &format!("chat#{i}"), *object);
            }
            if let (Some(drawer), Some((_, _, sx, sy))) = (drawer, PLACED.with(|p| p.borrow().1.get("log_mc").copied())) {
                drawer.set_scale_x(Percent::from(sx));
                drawer.set_scale_y(Percent::from(sy));
            }
            for o in chat_box.iter().chain(background.iter()) {
                o.set_visible(context, true);
            }
            hover_closes(context, dock, true);
            stage.set_lifted(context.gc(), Vec::new());
            return Vec::new();
        };
        let to_local = dock.global_to_local_matrix().unwrap_or_default();
        let (_, height) = stage.movie_size();
        let mut lifted = Vec::new();
        let mut places = Vec::new();
        // The bar's own panel, stood upright behind each column, in pieces (below) so its rounded
        // ends and border keep their shape. The copies are no children of the dock's (so neither
        // drawn nor picked in place) but drawn as they would be.
        // Each column's centre and the scale of its buttons: as the bar's panel behind it, and as far
        // from its rim as they were (or else where `bar` says).
        let mut columns = [(bar.left, bar.scale, 4.0), (bar.right, bar.scale, 4.0)];
        if let Some(background) = background {
            let mut copies: Vec<DisplayObject> = stage
                .lifted()
                .into_iter()
                .filter(|o| o.parent().is_some_and(|p| DisplayObject::ptr_eq(p, dock)) && !in_dock(dock, *o))
                .collect();
            while copies.len() < 8 {
                let mc = context.gc();
                let Some(copy) = context.library.library_for_movie_mut(background.movie()).instantiate_by_id(background.id(), mc) else { break };
                copy.set_parent(context, Some(dock));
                copies.push(copy);
            }
            background.set_visible(context, false);
            let bounds = background.self_bounds(BoundsMode::Engine);
            let (left, top) = (bounds.x_min.to_pixels(), bounds.y_min.to_pixels());
            let (long, thick) = (bounds.width().to_pixels(), bounds.height().to_pixels());
            let (width, height) = (f64::from(stage.movie_size().0), f64::from(height));
            // End to end: from the top edge of the window to its bottom.
            let length = height;
            // Its top edge, which faced the room under it, faces the room beside it. Room each
            // strip has: twice the distance from its column to the movie's edge.
            // Each column: two ends (top, bottom), each in two halves across: the inner one, with
            // the rim, as large as the log drawer is drawn (its border as thick); the outer one
            // stretched only across, out to the window's edge.
            let strips = [(0.0, -2.0 * bar.left, -1.0), (width, 2.0 * (bar.right - width), 1.0)];
            for (k, copy) in copies.iter().enumerate().take(8) {
                let (inner, room, flip) = strips[k / 4];
                let (end, outer) = (k % 2, (k / 2) % 2 == 1);
                let size = bar.panel.min((room - 6.0) / thick);
                // The rim's edge, a little off the movie's.
                let rim = inner + 3.0 * flip;
                if k % 4 == 0 {
                    // From the rim to a button's edge, and so to its centre.
                    let gap = bar.gap.or_else(|| PLACED.with(|p| p.borrow().1.get(LEFT[0]).map(|o| (o.1 - top - 14.0) * size)));
                    if let Some(gap) = gap {
                        columns[k / 4] = (rim + flip * (gap + 14.0 * size), size, gap);
                    }
                }
                let half = thick / 2.0;
                // Across: the inner half at `size`; the outer from there past the window's edge.
                let (from, across, at) = if outer {
                    let reach = (room - 3.0 - half * size + 4.0).max(half * size);
                    (top + half, reach / half, rim + flip * half * size)
                } else {
                    (top, size, rim)
                };
                // Panel pixels each piece shows along the panel: half the strip's length.
                let shown = (length / 2.0 / size).min(long / 2.0);
                let start = if end == 0 { left } else { left + long - shown };
                copy.set_has_scroll_rect(true);
                copy.set_next_scroll_rect(Rectangle {
                    x_min: Twips::from_pixels(start),
                    y_min: Twips::from_pixels(from),
                    x_max: Twips::from_pixels(start + shown),
                    y_max: Twips::from_pixels(from + half),
                });
                let upright = Matrix {
                    a: 0.0,
                    b: size as f32,
                    c: (across * flip) as f32,
                    d: 0.0,
                    tx: Twips::from_pixels(at),
                    ty: Twips::from_pixels(end as f64 * (length - shown * size)),
                };
                copy.set_matrix(to_local * upright);
                copy.set_visible(context, true);
                lifted.push(*copy);
            }
        }
        for (name, object) in &parts {
            let column = LEFT.iter().position(|n| n == name).map(|i| (columns[0], i)).or_else(|| RIGHT.iter().position(|n| n == name).map(|i| (columns[1], i)));
            let Some(((x, scale, gap), i)) = column else { continue };
            // The first `bar.top` from the top down, the rest from the bottom up, `gap` apart.
            let step = 28.0 * scale + gap;
            let y = if i < bar.top {
                gap + 14.0 * scale + step * i as f64
            } else {
                f64::from(height) - gap - 14.0 * scale - step * (LEFT.len() - 1 - i) as f64
            };
            let at = to_local * Point::new(Twips::from_pixels(x), Twips::from_pixels(y));
            let (_, _, sx, sy) = PLACED.with(|p| p.borrow().1.get(*name).copied()).unwrap_or((0.0, 0.0, 100.0, 100.0));
            object.set_x(at.x);
            object.set_y(at.y);
            object.set_scale_x(Percent::from(sx * scale));
            object.set_scale_y(Percent::from(sy * scale));
            lifted.push(*object);
            let half = 14.0 * scale;
            places.push((*name, [x - half, y - half, 2.0 * half, 2.0 * half]));
        }
        // Icons go with the button they were over, as much larger.
        let original = |name: &str| PLACED.with(|p| p.borrow().1.get(name).copied());
        for (name, icon) in &icons {
            let Some((ix, iy, isx, isy)) = original(name) else { continue };
            let over = parts.iter().filter(|(n, _)| *n != "chat_mc").filter_map(|(n, b)| Some((original(n)?, *b))).min_by(|((ax, ..), _), ((bx, ..), _)| (ax - ix).abs().total_cmp(&(bx - ix).abs()));
            let Some(((bx, by, bsx, _), button)) = over.filter(|((bx, ..), _)| (bx - ix).abs() < 20.0) else { continue };
            let scale = button.scale_x().percent() / bsx;
            icon.set_x(button.x() + Twips::from_pixels((ix - bx) * scale));
            icon.set_y(button.y() + Twips::from_pixels((iy - by) * scale));
            icon.set_scale_x(Percent::from(isx * scale));
            icon.set_scale_y(Percent::from(isy * scale));
            lifted.push(*icon);
        }
        // The box shows where it was in the bar, though the arrow it was beside isn't.
        if let Some(chat) = chat {
            let world = |name: &str| original(name).map(|(x, y, sx, sy)| (x, y, sx, sy));
            let chat_matrix = PLACED.with(|p| p.borrow().1.get("chat_mc").copied());
            let inverse = chat.local_to_global_matrix().inverse();
            for (i, o) in chat_box.iter().enumerate() {
                o.set_visible(context, bar.chat);
                let (Some((x, y, sx, sy)), Some((cx, cy, csx, csy)), Some(inverse)) = (world(&format!("chat#{i}")), chat_matrix, inverse) else { continue };
                // Where it was on the stage, in the moved chat's space.
                let dock_to_stage = dock.local_to_global_matrix();
                let was = dock_to_stage * Point::new(Twips::from_pixels(cx + x * csx / 100.0), Twips::from_pixels(cy + y * csy / 100.0));
                let at = inverse * was;
                o.set_x(at.x);
                o.set_y(at.y);
                o.set_scale_x(Percent::from(sx / columns[1].1));
                o.set_scale_y(Percent::from(sy / columns[1].1));
            }
        }
        if let (Some(drawer), Some((_, _, sx, sy))) = (drawer, original("log_mc")) {
            drawer.set_scale_x(Percent::from(sx * bar.drawer));
            drawer.set_scale_y(Percent::from(sy * bar.drawer));
        }
        hover_closes(context, dock, false);
        stage.set_lifted(context.gc(), lifted);
        // The chat field has the keyboard while it shows.
        let field = chat.and_then(|c| child(c, "chat_input")).and_then(|f| f.as_interactive());
        let focus = stage.focus_tracker();
        if bar.chat {
            if focus.get().is_none() {
                focus.set(field, context);
            }
        } else if focus.get().is_some_and(|f| field.is_some_and(|field| f.as_displayobject().as_ptr() == field.as_displayobject().as_ptr())) {
            focus.set(None, context);
        }
        places
    })
}
