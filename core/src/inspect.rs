//! Text views of a running movie for test tools (the `inspect` feature): the display tree under
//! a path, and the ActionScript properties of a display object. Paths are child names joined by
//! dots from the stage (`#N` for the Nth child); the empty path is the stage.

use crate::avm1::{
    Activation as Avm1Activation, ActivationIdentifier, Object as Avm1Object, Value as Avm1Value,
};
use crate::avm2::object::TObject;
use crate::avm2::{Activation as Avm2Activation, Value as Avm2Value};
use crate::context::UpdateContext;
use crate::display_object::{
    DisplayObject, TDisplayObject, TDisplayObjectContainer, TInteractiveObject,
};
use crate::player::Player;
use crate::string::AvmString;
use std::cell::RefCell;
use std::fmt::Write;
use web_time::Instant;

thread_local! {
    /// While tracing: the name prefix traced, when it started, and one line per draw.
    static TRACE: RefCell<Option<(String, Instant, Vec<String>)>> = const { RefCell::new(None) };
}

/// Starts recording every draw of objects whose name starts with `prefix` (see `trace_take`).
pub fn trace_start(prefix: &str) {
    TRACE.with(|t| *t.borrow_mut() = Some((prefix.to_owned(), Instant::now(), Vec::new())));
}

/// Stops tracing; the draws recorded, one per line: milliseconds since the start, name, the
/// position drawn at and the object's own (stage pixels, as drawn on the device).
pub fn trace_take() -> Vec<String> {
    TRACE
        .with(|t| t.borrow_mut().take())
        .map(|(_, _, lines)| lines)
        .unwrap_or_default()
}

thread_local! {
    /// While marking (see `marks`): the path text marked and where marked objects were drawn
    /// (device twips; drawn or as the game has it) and when.
    static MARKS: RefCell<Option<(String, std::collections::VecDeque<(f32, f32, bool, Instant)>)>> =
        const { RefCell::new(None) };
}

/// Marks where objects whose path contains `text` are drawn, on top of the movie: green where
/// drawn, red where the game has them (smooth motion draws them in between), for the last two
/// seconds. None stops.
pub fn marks(text: Option<&str>) {
    MARKS.with(|m| *m.borrow_mut() = text.map(|t| (t.to_owned(), Default::default())));
}

pub fn marking() -> bool {
    MARKS.with(|m| m.borrow().is_some())
}

/// Called for each object drawn, with its drawn matrix on the device: records it if marked.
pub(crate) fn mark_draw(
    object: DisplayObject,
    drawn: &ruffle_render::matrix::Matrix,
    view: ruffle_render::matrix::Matrix,
) {
    MARKS.with(|m| {
        let mut marks = m.borrow_mut();
        let Some((text, points)) = marks.as_mut() else {
            return;
        };
        if !object.path().to_string().contains(text.as_str()) {
            return;
        }
        let actual = view * object.local_to_global_matrix();
        let now = Instant::now();
        for (matrix, is_drawn) in [(drawn, true), (&actual, false)] {
            points.push_back((
                matrix.tx.get() as f32,
                matrix.ty.get() as f32,
                is_drawn,
                now,
            ));
        }
        while points.len() > 20_000 {
            points.pop_front();
        }
    });
}

/// Draws the marks (see `marks`) over the frame.
pub(crate) fn draw_marks(context: &mut crate::context::RenderContext<'_, '_>) {
    use ruffle_render::commands::CommandHandler;
    use swf::{Color, Twips};
    MARKS.with(|m| {
        let mut marks = m.borrow_mut();
        let Some((_, points)) = marks.as_mut() else {
            return;
        };
        let now = Instant::now();
        while points
            .front()
            .is_some_and(|p| now.duration_since(p.3).as_secs_f32() > 2.0)
        {
            points.pop_front();
        }
        for &(x, y, drawn, _) in points.iter() {
            let (color, size) = if drawn {
                (Color::from_rgb(0x30FF30, 255), 4.0)
            } else {
                (Color::from_rgb(0xFF3030, 255), 3.0)
            };
            let half = Twips::from_pixels(f64::from(size) / 2.0);
            context.commands.draw_rect(
                color,
                ruffle_render::matrix::Matrix::create_box(
                    size,
                    size,
                    Twips::new(x as i32) - half,
                    Twips::new(y as i32) - half,
                ),
            );
        }
    });
}

/// Called for each object drawn with its transform: records it if traced.
pub(crate) fn trace_draw(
    object: DisplayObject,
    drawn: &ruffle_render::matrix::Matrix,
    own: &ruffle_render::matrix::Matrix,
) {
    TRACE.with(|t| {
        let mut trace = t.borrow_mut();
        let Some((prefix, start, lines)) = trace.as_mut() else {
            return;
        };
        // A prefix with a dot matches anywhere in the object's path (".p103." traces all of it).
        let name = if prefix.contains('.') {
            let path = object.path().to_string();
            if !path.contains(prefix.as_str()) {
                return;
            }
            path
        } else {
            match object
                .name()
                .map(|n| n.to_string())
                .filter(|n| n.starts_with(prefix.as_str()))
            {
                Some(name) => name,
                None => return,
            }
        };
        if lines.len() < 100_000 {
            lines.push(format!(
                "{:.1} {name} drawn={:.1},{:.1} own={:.1},{:.1} scale={:.3} m={:.2},{:.2},{:.2},{:.2} om={:.2},{:.2},{:.2},{:.2}",
                start.elapsed().as_secs_f64() * 1000.0,
                drawn.tx.to_pixels(),
                drawn.ty.to_pixels(),
                own.tx.to_pixels(),
                own.ty.to_pixels(),
                drawn.a,
                drawn.a, drawn.b, drawn.c, drawn.d,
                own.a, own.b, own.c, own.d
            ));
        }
    });
}

/// The display tree under `path`, `depth` levels deep: one line per object, indented by level.
pub fn tree(player: &mut Player, path: &str, depth: usize) -> Result<String, String> {
    player.mutate_with_update_context(|context| {
        let root = find(context, path)?;
        let mut out = String::new();
        dump(context, root, None, 0, depth, &mut out);
        Ok(out)
    })
}

/// The ActionScript properties of the object at `path`: all of an AS2 object's, or the named
/// ones (comma-separated) of an AS3 one, one `name = value` per line.
pub fn props(player: &mut Player, path: &str, names: &str) -> Result<String, String> {
    player.mutate_with_update_context(|context| {
        let object = find(context, path)?;
        let wanted: Vec<&str> = names.split(',').filter(|n| !n.is_empty()).collect();
        let mut out = String::new();
        if let Some(object1) = object.object1() {
            let mut activation = Avm1Activation::from_nothing(
                context,
                ActivationIdentifier::root("inspect"),
                object,
            );
            let mut keys: Vec<String> = if wanted.is_empty() {
                let keys = object1.get_keys(&mut activation, true);
                keys.iter().map(|k| k.to_string()).collect()
            } else {
                wanted.iter().map(|n| n.to_string()).collect()
            };
            keys.sort();
            for key in keys {
                let name = AvmString::new_utf8(activation.gc(), &key);
                let value = object1.get(name, &mut activation);
                let text = value.map_or_else(|e| format!("error {e:?}"), avm1_text);
                let _ = writeln!(out, "{key} = {text}");
            }
        } else if let Some(object2) = object.object2() {
            if wanted.is_empty() {
                return Err("AS3 objects need property names".into());
            }
            let mut activation = Avm2Activation::from_nothing(context);
            let this = Avm2Value::from(object2);
            for key in wanted {
                let name = AvmString::new_utf8(activation.gc(), key);
                let text = match this.get_public_property(name, &mut activation) {
                    Ok(value) => avm2_text(value),
                    Err(e) => format!("error {e:?}"),
                };
                let _ = writeln!(out, "{key} = {text}");
            }
        } else {
            return Err("no script object".into());
        }
        Ok(out)
    })
}

/// The path of the object the mouse is over, the one a click goes to.
pub fn hovered(player: &mut Player) -> Option<String> {
    player.mutate_with_update_context(|context| {
        let mut object = context.mouse_data.hovered?.as_displayobject();
        let mut path = Vec::new();
        while let Some(parent) = object.parent() {
            let name = object.name().filter(|n| !n.is_empty());
            path.push(name.map(|n| n.to_string()).unwrap_or_else(|| {
                let index = parent.as_container().and_then(|c| {
                    c.iter_render_list()
                        .position(|o| DisplayObject::ptr_eq(o, object))
                });
                format!("#{}", index.unwrap_or(0))
            }));
            object = parent;
        }
        path.reverse();
        Some(path.join("."))
    })
}

/// The path of the first object named `name` (depth first from the stage) and its number of
/// children.
pub fn search(player: &mut Player, name: &str) -> Option<(String, usize)> {
    player.mutate_with_update_context(|context| {
        let stage: DisplayObject = context.stage.into();
        let mut path = Vec::new();
        search_under(stage, name, &mut path)
    })
}

fn search_under(
    object: DisplayObject,
    name: &str,
    path: &mut Vec<String>,
) -> Option<(String, usize)> {
    let container = object.as_container()?;
    for (i, child) in container.iter_render_list().enumerate() {
        let own = child
            .name()
            .filter(|n| !n.is_empty())
            .map(|n| n.to_string());
        let found = own.as_deref() == Some(name);
        path.push(own.unwrap_or_else(|| format!("#{i}")));
        if found {
            let children = child.as_container().map_or(0, |c| c.num_children());
            return Some((path.join("."), children));
        }
        if let Some(hit) = search_under(child, name, path) {
            return Some(hit);
        }
        path.pop();
    }
    None
}

fn find<'gc>(context: &UpdateContext<'gc>, path: &str) -> Result<DisplayObject<'gc>, String> {
    let mut object: DisplayObject<'gc> = context.stage.into();
    for name in path.split('.').filter(|n| !n.is_empty()) {
        let container = object
            .as_container()
            .ok_or_else(|| format!("{name}: its parent has no children"))?;
        let by_index = name.strip_prefix('#').and_then(|i| i.parse::<usize>().ok());
        object = match by_index {
            Some(i) => container.iter_render_list().nth(i),
            None => container
                .iter_render_list()
                .find(|c| c.name().is_some_and(|n| n.to_string() == name)),
        }
        .ok_or_else(|| format!("no child {name:?}"))?;
    }
    Ok(object)
}

fn dump<'gc>(
    context: &UpdateContext<'gc>,
    object: DisplayObject<'gc>,
    index: Option<usize>,
    level: usize,
    depth: usize,
    out: &mut String,
) {
    let name = object
        .name()
        .filter(|n| !n.is_empty())
        .map(|n| n.to_string())
        .unwrap_or_else(|| format!("#{}", index.unwrap_or(0)));
    let _ = write!(
        out,
        "{:indent$}{name} {} x={} y={} scale={}%,{}%",
        "",
        kind(object),
        object.x().to_pixels(),
        object.y().to_pixels(),
        object.scale_x().percent(),
        object.scale_y().percent(),
        indent = level * 2,
    );
    let bounds = object.world_bounds(crate::display_object::BoundsMode::Engine);
    let _ = write!(
        out,
        " world=[{},{} {}x{}]",
        bounds.x_min.to_pixels(),
        bounds.y_min.to_pixels(),
        bounds.width().to_pixels(),
        bounds.height().to_pixels()
    );
    if !object.visible() {
        out.push_str(" hidden");
    }
    let _ = write!(out, " {}", object.base().motion_state());
    if object.alpha() < 1.0 {
        let _ = write!(out, " alpha={:.2}", object.alpha());
    }
    if let Some(clip) = object.as_movie_clip() {
        let _ = write!(
            out,
            " frame={}/{}",
            clip.current_frame(),
            clip.frames_loaded()
        );
    }
    if let Some(object2) = object.object2() {
        let class = object2.instance_class().name().local_name();
        let _ = write!(out, " class={class}");
    }
    let children = object.as_container().map_or(0, |c| c.num_children());
    if children > 0 {
        let _ = write!(out, " children={children}");
    }
    out.push('\n');
    if level < depth
        && let Some(container) = object.as_container()
    {
        for (i, child) in container.iter_render_list().enumerate() {
            dump(context, child, Some(i), level + 1, depth, out);
        }
    }
}

fn kind(object: DisplayObject) -> &'static str {
    match object {
        DisplayObject::Stage(_) => "Stage",
        DisplayObject::Bitmap(_) => "Bitmap",
        DisplayObject::Avm1Button(_) => "Avm1Button",
        DisplayObject::Avm2Button(_) => "Avm2Button",
        DisplayObject::EditText(_) => "EditText",
        DisplayObject::Graphic(_) => "Graphic",
        DisplayObject::MorphShape(_) => "MorphShape",
        DisplayObject::MovieClip(_) => "MovieClip",
        DisplayObject::Text(_) => "Text",
        DisplayObject::TextLine(_) => "TextLine",
        DisplayObject::Video(_) => "Video",
        DisplayObject::LoaderDisplay(_) => "LoaderDisplay",
    }
}

fn avm1_text(value: Avm1Value) -> String {
    match value {
        Avm1Value::Undefined => "undefined".into(),
        Avm1Value::Null => "null".into(),
        Avm1Value::Bool(b) => b.to_string(),
        Avm1Value::Number(n) => n.to_string(),
        Avm1Value::String(s) => format!("{:?}", s.to_string()),
        Avm1Value::MovieClip(clip) => format!("clip {}", clip.path()),
        Avm1Value::Object(object) => avm1_object_text(object),
    }
}

fn avm1_object_text(object: Avm1Object) -> String {
    if let Some(clip) = object.as_display_object() {
        format!("clip {}", clip.path())
    } else if object.as_function().is_some() {
        "function".into()
    } else if object.is_native_array() {
        "array".into()
    } else {
        "object".into()
    }
}

fn avm2_text(value: Avm2Value) -> String {
    match value {
        Avm2Value::Undefined => "undefined".into(),
        Avm2Value::Null => "null".into(),
        Avm2Value::Bool(b) => b.to_string(),
        Avm2Value::Number(n) => n.to_string(),
        Avm2Value::Integer(i) => i.to_string(),
        Avm2Value::String(s) => format!("{:?}", s.to_string()),
        Avm2Value::Object(object) => format!("[{}]", object.instance_class().name().local_name()),
    }
}

/// Live movies (after a full collection), counted by URL without its query: one `count url` per
/// line, most first. For finding what loaded content stays alive.
pub fn movies(player: &mut Player) -> String {
    player.collect_all();
    player.mutate_with_update_context(|context| {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for movie in context.library.known_movies() {
            let url = movie.url().split('?').next().unwrap_or_default().to_owned();
            *counts.entry(url).or_default() += 1;
        }
        let mut lines: Vec<_> = counts.into_iter().collect();
        lines.sort_by(|a, b| b.1.cmp(&a.1));
        let total: usize = lines.iter().map(|l| l.1).sum();
        let mut out = format!("{total} movies\n");
        for (url, n) in lines {
            out.push_str(&format!("{n} {url}\n"));
        }
        out
    })
}

/// Frame-walk counters (inspect builds only): calls of each AVM2 frame pass per display object,
/// and of full-stage goto walks.
pub static ENTER_FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static CONSTRUCT_FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static FRAME_SCRIPTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static INNER_GOTOS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static FRAMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[inline]
pub(crate) fn count(c: &std::sync::atomic::AtomicU64) {
    c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

thread_local! {
    /// Full-stage goto walks by the clip that ran the goto (its path and class).
    static GOTO_SOURCES: RefCell<std::collections::HashMap<String, u64>> = RefCell::new(Default::default());
}

pub(crate) fn goto_source(clip: DisplayObject) {
    let class = clip
        .object2()
        .map(|o| o.instance_class().name().local_name().to_string())
        .unwrap_or_default();
    let key = format!("{} ({class}) orphan_root={}", clip.path(), {
        let mut top = clip;
        while let Some(p) = top.parent() {
            top = p;
        }
        top.as_stage().is_none()
    });
    GOTO_SOURCES.with(|g| *g.borrow_mut().entry(key).or_default() += 1);
}

/// What the live orphans are: how many, and by class (with the movie it is from) how many of them and
/// of all objects in them.
pub fn orphan_classes(player: &mut Player) -> String {
    fn size(o: DisplayObject) -> usize {
        1 + o.as_container().map_or(0, |c| c.iter_render_list().map(size).sum())
    }
    player.mutate_with_update_context(|context| {
        let (_, live) = context.orphan_manager.live_orphans(context.gc());
        let mut classes = std::collections::HashMap::<String, (usize, usize)>::new();
        for orphan in &live {
            let mut inner = *orphan;
            let mut names = Vec::new();
            for _ in 0..4 {
                let class = inner.object2().map(|o| o.instance_class().name().local_name().to_string());
                names.push(class.unwrap_or_default());
                match inner.as_container().and_then(|c| c.iter_render_list().next()) {
                    Some(child) => inner = child,
                    None => break,
                }
            }
            let movie = inner.movie();
            let file = movie.url().split('?').next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
            let entry = classes.entry(format!("{} {file}", names.join(">"))).or_default();
            entry.0 += 1;
            entry.1 += size(*orphan);
        }
        let mut classes: Vec<_> = classes.into_iter().collect();
        classes.sort_by_key(|(_, (_, nodes))| std::cmp::Reverse(*nodes));
        let total: usize = classes.iter().map(|(_, (_, nodes))| nodes).sum();
        let top: Vec<String> = classes.iter().take(12).map(|(name, (n, nodes))| format!("{n}x/{nodes} {name}")).collect();
        format!("{} orphans, {total} objects: {}", live.len(), top.join(" | "))
    })
}

/// Counters, orphans and broadcast lists: one summary line, then each live orphan's tree
/// (`depth` levels) into `out`.
pub fn walk(player: &mut Player, depth: usize) -> (String, String) {
    use std::sync::atomic::Ordering::Relaxed;
    player.mutate_with_update_context(|context| {
        let (entries, live) = context.orphan_manager.live_orphans(context.gc());
        let mut out = String::new();
        let mut nodes = 0;
        for (i, orphan) in live.iter().enumerate() {
            let before = out.lines().count();
            dump(context, *orphan, Some(i), 0, depth, &mut out);
            nodes += out.lines().count() - before;
        }
        // Weak-keyed Dictionaries: how many, and their entries.
        let dicts = &context.avm2.weak_key_dicts;
        let live_dicts = dicts.iter().filter_map(|d| d.0.upgrade(context.gc()));
        let entries: usize = live_dicts.map(|d| crate::avm2::object::DictionaryObject(d).weak_len()).sum();
        let _ = writeln!(out, "weak_dicts={} entries={entries}", dicts.len());
        // AVM1 clips the AVM2 frame passes walk into (AVM2 content is, or once was, inside).
        fn flagged<'gc>(o: DisplayObject<'gc>, out: &mut String, n: &mut usize) {
            if !o.movie().is_action_script_3() && !o.avm1_only() {
                *n += 1;
                let kids = o.as_container().map_or(0, |c| c.num_children());
                let _ = writeln!(out, "flagged {} children={kids}", o.path());
            }
            if let Some(c) = o.as_container() {
                for child in c.iter_render_list() {
                    flagged(child, out, n);
                }
            }
        }
        let mut flagged_text = String::new();
        let mut flagged_n = 0;
        flagged(context.stage.into(), &mut flagged_text, &mut flagged_n);
        out.insert_str(0, &flagged_text);
        let mut sources: Vec<(String, u64)> =
            GOTO_SOURCES.with(|g| g.borrow().iter().map(|(k, v)| (k.clone(), *v)).collect());
        sources.sort_by(|a, b| b.1.cmp(&a.1));
        out.insert_str(0, &sources.iter().map(|(k, v)| format!("goto {v} {k}\n")).collect::<String>());
        let mut bc = context.avm2.broadcast_counts();
        bc.sort();
        let line = format!(
            "flagged_avm1={flagged_n} frames={} enter={} construct={} scripts={} inner_gotos={} orphan_entries={} live_orphans={} orphan_nodes={} broadcast={:?}",
            FRAMES.load(Relaxed),
            ENTER_FRAME.load(Relaxed),
            CONSTRUCT_FRAME.load(Relaxed),
            FRAME_SCRIPTS.load(Relaxed),
            INNER_GOTOS.load(Relaxed),
            entries,
            live.len(),
            nodes,
            bc
        );
        (line, out)
    })
}
