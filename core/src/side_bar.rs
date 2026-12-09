//! A frontend's own place for the client's bar: Club Penguin's dock buttons moved beside the movie,
//! one column each side, and its chat box only while chatting. Glacier on phones held sideways.

use crate::display_object::{DisplayObject, TDisplayObject, TDisplayObjectContainer, TInteractiveObject};
use crate::player::Player;
use std::cell::RefCell;
use std::collections::HashMap;
use swf::Twips;
use crate::types::Percent;
use swf::Point;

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
}

const LEFT: [&str; 5] = ["puffle_btn", "emote_btn", "action_btn", "throw_btn", "safe_btn"];
/// The chat box's send arrow first: alone at the top while the box is hidden.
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

/// Moves the dock's buttons beside the movie (`Some`), or back (`None`). Returns where the send
/// arrow is (stage pixels: x, y, width, height) while the chat box is hidden.
pub fn arrange(player: &mut Player, bar: Option<SideBar>) -> Option<[f64; 4]> {
    player.mutate_with_update_context(|context| {
        let stage = context.stage;
        let Some(dock) = dock(stage.into()) else {
            stage.set_lifted(context.gc(), Vec::new());
            return None;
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
        // The chat box's own background and field, hidden while it is.
        let chat_box: Vec<DisplayObject> = chat
            .and_then(|c| c.as_container())
            .map(|c| c.iter_render_list().filter(|o| o.name().is_none_or(|n| n.to_string() == "chat_input") && o.as_movie_clip().is_none() && o.as_avm1_button().is_none()).collect())
            .unwrap_or_default();
        let background = dock.as_container().and_then(|c| c.iter_render_list().next());
        PLACED.with(|placed| {
            let mut placed = placed.borrow_mut();
            if placed.0 != id {
                *placed = (id, HashMap::new());
            }
            let all = parts.iter().map(|(n, o)| (n.to_string(), *o)).chain(icons.iter().cloned());
            for (name, object) in all {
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
            for o in chat_box.iter().chain(background.iter()) {
                o.set_visible(context, true);
            }
            stage.set_lifted(context.gc(), Vec::new());
            return None;
        };
        let to_local = dock.global_to_local_matrix().unwrap_or_default();
        let (_, height) = stage.movie_size();
        let row = f64::from(height) / 5.0;
        let mut lifted = Vec::new();
        let mut send = None;
        for (name, object) in &parts {
            let column = LEFT.iter().position(|n| n == name).map(|i| (bar.left, i)).or_else(|| RIGHT.iter().position(|n| n == name).map(|i| (bar.right, i)));
            let Some((x, i)) = column else { continue };
            if *name == "chat_mc" && bar.chat {
                restore(context, name, *object);
                continue;
            }
            let y = row * (i as f64 + 0.5);
            let at = to_local * Point::new(Twips::from_pixels(x), Twips::from_pixels(y));
            let (_, _, sx, sy) = PLACED.with(|p| p.borrow().1.get(*name).copied()).unwrap_or((0.0, 0.0, 100.0, 100.0));
            object.set_x(at.x);
            object.set_y(at.y);
            object.set_scale_x(Percent::from(sx * bar.scale));
            object.set_scale_y(Percent::from(sy * bar.scale));
            lifted.push(*object);
            if *name == "chat_mc" {
                let half = 14.0 * bar.scale;
                send = Some([x - half, y - half, 2.0 * half, 2.0 * half]);
            }
        }
        // Icons go with the button they were over, as much larger.
        let original = |name: &str| PLACED.with(|p| p.borrow().1.get(name).copied());
        for (name, icon) in &icons {
            let Some((ix, iy, isx, isy)) = original(name) else { continue };
            let over = parts.iter().filter(|(n, _)| *n != "chat_mc").filter_map(|(n, b)| Some((original(n)?, *b))).min_by(|((ax, ..), _), ((bx, ..), _)| (ax - ix).abs().total_cmp(&(bx - ix).abs()));
            let Some(((bx, by, ..), button)) = over.filter(|((bx, ..), _)| (bx - ix).abs() < 20.0) else { continue };
            icon.set_x(button.x() + Twips::from_pixels((ix - bx) * bar.scale));
            icon.set_y(button.y() + Twips::from_pixels((iy - by) * bar.scale));
            icon.set_scale_x(Percent::from(isx * bar.scale));
            icon.set_scale_y(Percent::from(isy * bar.scale));
            lifted.push(*icon);
        }
        for o in &chat_box {
            o.set_visible(context, bar.chat);
        }
        if let Some(background) = background {
            background.set_visible(context, false);
        }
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
        send
    })
}
