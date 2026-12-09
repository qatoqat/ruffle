//! What a frontend's AS3 module (a SWF it loads over the movie, see `Player::load_module`) can
//! do with the movie's AVM1 objects, which AS3 can't reach: find them, read and change where and
//! how large they are, call their methods, copy them, and have them drawn beside the movie.
//!
//! Objects go by paths from the stage: names (or `#index` on the render list for unnamed ones)
//! joined by `/`; `copy:N` for the copies `copy` made. Each call is `(op, args…)`; see `call`.

use crate::avm1::{Activation as Avm1Activation, ActivationIdentifier, ExecutionReason, Value as Avm1Value};
use crate::context::UpdateContext;
use crate::display_object::{BoundsMode, DisplayObject, TDisplayObject, TDisplayObjectContainer, TInteractiveObject};
use crate::external::Value;
use crate::string::AvmString;
use crate::types::Percent;
use ruffle_render::matrix::Matrix;
use std::collections::BTreeMap;
use swf::{Rectangle, Twips};

/// Answers a module's call `op(args…)`:
/// - `find(parent, name)`: the path of the first object (breadth first) named `name` whose
///   parent is named `parent` (`""`: any), or null.
/// - `children(path)`: its render list, each as `info` gives it.
/// - `info(path)`: `{path, name, kind, id, x, y, sx, sy, visible, frame (a clip's, else 0), bounds: [x, y, w, h] (own
///   space, children too), world: [x, y, w, h] (stage), matrix: [a, b, c, d, tx, ty] (to the stage)}`.
/// - `set(path, {x, y, sx, sy, visible, matrix, scroll, stage})`: any of them; `matrix` is
///   `[a, b, c, d, tx, ty]`, `scroll` a scroll rect `[x, y, w, h]` (or null for none). With
///   `stage: true`, `x`/`y` and `matrix` are in stage space.
/// - `call(path, method, args…)`: the AVM1 method's result (numbers, strings, booleans).
/// - `copy(path)`: a new copy of the object's character, a child of its parent but on no
///   render list (drawn only when lifted); its path.
/// - `clear_copies()`.
/// - `lift([paths])`: these are drawn over the letterbox, where they are, and picked first.
/// - `focus(path)` (null: none); `focused()`: the focused object's path, or null.
/// - `view()`: `{width, height, left, top, right, bottom}`: the movie's size and what of the
///   stage shows in the window (stage space; beyond the movie where it's letterboxed).
pub fn call<'gc>(context: &mut UpdateContext<'gc>, op: &str, args: &[Value]) -> Value {
    let text = |i: usize| match args.get(i) {
        Some(Value::String(s)) => s.as_str(),
        _ => "",
    };
    let object = |context: &UpdateContext<'gc>, i: usize| resolve(context, text(i));
    match op {
        "find" => find(context, text(0), text(1)).map_or(Value::Null, |o| Value::String(path(context, o))),
        "children" => match object(context, 0).and_then(|o| o.as_container()) {
            Some(c) => Value::List(c.iter_render_list().map(|o| info(context, o)).collect()),
            None => Value::Null,
        },
        "info" => object(context, 0).map_or(Value::Null, |o| info(context, o)),
        "set" => match (object(context, 0), args.get(1)) {
            (Some(o), Some(Value::Object(changes))) => {
                set(context, o, changes);
                Value::Bool(true)
            }
            _ => Value::Bool(false),
        },
        "call" => object(context, 0).map_or(Value::Null, |o| call_method(context, o, text(1), &args[2.min(args.len())..])),
        "copy" => {
            let Some(o) = object(context, 0) else { return Value::Null };
            let mc = context.gc();
            let Some(copy) = context.library.library_for_movie_mut(o.movie()).instantiate_by_id(o.id(), mc) else {
                return Value::Null;
            };
            copy.set_parent(context, o.parent());
            let index = context.stage.add_copy(context.gc(), copy);
            Value::String(format!("copy:{index}"))
        }
        "clear_copies" => {
            context.stage.clear_copies(context.gc());
            Value::Undefined
        }
        "lift" => {
            let objects = match args.first() {
                Some(Value::List(paths)) => paths
                    .iter()
                    .filter_map(|p| match p {
                        Value::String(p) => resolve(context, p),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            context.stage.set_lifted(context.gc(), objects);
            *context.needs_render = true;
            Value::Bool(true)
        }
        "focus" => {
            let target = object(context, 0).and_then(|o| o.as_interactive());
            let tracker = context.stage.focus_tracker();
            tracker.set(target, context);
            Value::Bool(true)
        }
        "focused" => match context.stage.focus_tracker().get() {
            Some(f) => Value::String(path(context, f.as_displayobject())),
            None => Value::Null,
        },
        "view" => {
            let (width, height) = context.stage.movie_size();
            // The viewport's corner in stage space; the movie is centred in it.
            let inverse = context.stage.view_matrix().inverse().unwrap_or_default();
            let corner = inverse * swf::Point::from_pixels(0.0, 0.0);
            let (w, h) = (Twips::from_pixels(width.into()), Twips::from_pixels(height.into()));
            let view = Rectangle { x_min: corner.x, y_min: corner.y, x_max: w - corner.x, y_max: h - corner.y };
            Value::Object(BTreeMap::from([
                ("width".to_owned(), Value::Number(width.into())),
                ("height".to_owned(), Value::Number(height.into())),
                ("left".to_owned(), Value::Number(view.x_min.to_pixels())),
                ("top".to_owned(), Value::Number(view.y_min.to_pixels())),
                ("right".to_owned(), Value::Number(view.x_max.to_pixels())),
                ("bottom".to_owned(), Value::Number(view.y_max.to_pixels())),
            ]))
        }
        _ => {
            tracing::warn!("avm1 bridge: no {op:?}");
            Value::Undefined
        }
    }
}

fn name(object: DisplayObject<'_>) -> Option<String> {
    object.name().map(|n| n.to_string())
}

/// The object at `path` (see the module's docs).
fn resolve<'gc>(context: &UpdateContext<'gc>, path: &str) -> Option<DisplayObject<'gc>> {
    if let Some(index) = path.strip_prefix("copy:") {
        return context.stage.copies().get(index.parse::<usize>().ok()?).copied();
    }
    let mut object: DisplayObject = context.stage.into();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        let container = object.as_container()?;
        object = match part.strip_prefix('#') {
            Some(index) => container.iter_render_list().nth(index.parse().ok()?)?,
            None => container.iter_render_list().find(|c| name(*c).as_deref() == Some(part))?,
        };
    }
    Some(object)
}

/// `object`'s path from the stage.
fn path<'gc>(context: &UpdateContext<'gc>, object: DisplayObject<'gc>) -> String {
    if let Some(index) = context.stage.copies().iter().position(|c| DisplayObject::ptr_eq(*c, object)) {
        return format!("copy:{index}");
    }
    let mut parts = Vec::new();
    let mut at = object;
    while let Some(parent) = at.parent() {
        let named = name(at).filter(|n| !n.is_empty() && !n.contains('/'));
        // The name only if it's the first of its name there (else the index).
        let siblings = parent.as_container().map(|c| c.iter_render_list().collect::<Vec<_>>()).unwrap_or_default();
        let first = named.as_ref().and_then(|n| siblings.iter().find(|s| name(**s).as_ref() == Some(n)));
        parts.push(match (named, first) {
            (Some(n), Some(first)) if DisplayObject::ptr_eq(*first, at) => n,
            _ => format!("#{}", siblings.iter().position(|s| DisplayObject::ptr_eq(*s, at)).unwrap_or(0)),
        });
        at = parent;
    }
    parts.reverse();
    parts.join("/")
}

fn find<'gc>(context: &UpdateContext<'gc>, parent: &str, wanted: &str) -> Option<DisplayObject<'gc>> {
    let mut level: Vec<DisplayObject> = vec![context.stage.into()];
    for _ in 0..24 {
        let mut next = Vec::new();
        for object in level {
            let Some(container) = object.as_container() else { continue };
            for c in container.iter_render_list() {
                if name(c).as_deref() == Some(wanted) && (parent.is_empty() || name(object).as_deref() == Some(parent)) {
                    return Some(c);
                }
                next.push(c);
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    None
}

fn rect(r: Rectangle<Twips>) -> Value {
    let n = |t: Twips| Value::Number(t.to_pixels());
    Value::List(vec![n(r.x_min), n(r.y_min), n(r.width()), n(r.height())])
}

fn info<'gc>(context: &UpdateContext<'gc>, object: DisplayObject<'gc>) -> Value {
    let kind = if object.as_movie_clip().is_some() {
        "clip"
    } else if object.as_avm1_button().is_some() {
        "button"
    } else if object.as_edit_text().is_some() {
        "text"
    } else if object.as_container().is_none() {
        "shape"
    } else {
        "other"
    };
    let m = object.local_to_global_matrix();
    let matrix = [m.a.into(), m.b.into(), m.c.into(), m.d.into(), m.tx.to_pixels(), m.ty.to_pixels()];
    Value::Object(BTreeMap::from([
        ("path".to_owned(), Value::String(path(context, object))),
        ("name".to_owned(), name(object).map_or(Value::Null, Value::String)),
        ("kind".to_owned(), Value::String(kind.to_owned())),
        ("id".to_owned(), Value::Number(object.as_ptr() as usize as f64)),
        ("x".to_owned(), Value::Number(object.x().to_pixels())),
        ("y".to_owned(), Value::Number(object.y().to_pixels())),
        ("sx".to_owned(), Value::Number(object.scale_x().percent())),
        ("sy".to_owned(), Value::Number(object.scale_y().percent())),
        ("visible".to_owned(), Value::Bool(object.visible())),
        ("frame".to_owned(), Value::Number(object.as_movie_clip().map_or(0.0, |c| c.current_frame().into()))),
        // With its children (an AVM1 button's own bounds are empty: its looks are its states).
        ("bounds".to_owned(), rect(object.bounds_with_transform(&Matrix::IDENTITY, BoundsMode::Engine))),
        ("world".to_owned(), rect(object.world_bounds(BoundsMode::Engine))),
        ("matrix".to_owned(), Value::List(matrix.into_iter().map(Value::Number).collect())),
    ]))
}

fn numbers<const N: usize>(value: Option<&Value>) -> Option<[f64; N]> {
    let Some(Value::List(list)) = value else { return None };
    let mut out = [0.0; N];
    for (slot, v) in out.iter_mut().zip(list) {
        let Value::Number(n) = v else { return None };
        *slot = *n;
    }
    (list.len() == N).then_some(out)
}

fn set<'gc>(context: &mut UpdateContext<'gc>, object: DisplayObject<'gc>, changes: &BTreeMap<String, Value>) {
    let number = |key: &str| match changes.get(key) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    };
    let on_stage = matches!(changes.get("stage"), Some(Value::Bool(true)));
    // Stage space to the object's parent's.
    let to_parent = || {
        if on_stage {
            object.parent().and_then(|p| p.global_to_local_matrix()).unwrap_or_default()
        } else {
            Matrix::IDENTITY
        }
    };
    if let Some([a, b, c, d, tx, ty]) = numbers::<6>(changes.get("matrix")) {
        let matrix = Matrix { a: a as f32, b: b as f32, c: c as f32, d: d as f32, tx: Twips::from_pixels(tx), ty: Twips::from_pixels(ty) };
        object.set_matrix(to_parent() * matrix);
    }
    if number("x").is_some() || number("y").is_some() {
        let point = swf::Point::new(
            Twips::from_pixels(number("x").unwrap_or(0.0)),
            Twips::from_pixels(number("y").unwrap_or(0.0)),
        );
        let at = to_parent() * point;
        if number("x").is_some() {
            object.set_x(at.x);
        }
        if number("y").is_some() {
            object.set_y(at.y);
        }
    }
    if let Some(sx) = number("sx") {
        object.set_scale_x(Percent::from(sx));
    }
    if let Some(sy) = number("sy") {
        object.set_scale_y(Percent::from(sy));
    }
    if let Some(Value::Bool(visible)) = changes.get("visible") {
        object.set_visible(context, *visible);
    }
    match changes.get("scroll") {
        Some(Value::Null) => object.set_has_scroll_rect(false),
        scroll => {
            if let Some([x, y, w, h]) = numbers::<4>(scroll) {
                object.set_has_scroll_rect(true);
                object.set_next_scroll_rect(Rectangle {
                    x_min: Twips::from_pixels(x),
                    y_min: Twips::from_pixels(y),
                    x_max: Twips::from_pixels(x + w),
                    y_max: Twips::from_pixels(y + h),
                });
            }
        }
    }
    *context.needs_render = true;
}

fn call_method<'gc>(context: &mut UpdateContext<'gc>, object: DisplayObject<'gc>, method: &str, args: &[Value]) -> Value {
    let Some(target) = object.object1() else { return Value::Null };
    let mut activation = Avm1Activation::from_nothing(context, ActivationIdentifier::root("module"), object);
    let args: Vec<Avm1Value> = args
        .iter()
        .map(|a| match a {
            Value::Number(n) => Avm1Value::Number(*n),
            Value::Bool(b) => Avm1Value::Bool(*b),
            Value::String(s) => AvmString::new_utf8(activation.gc(), s).into(),
            Value::Null => Avm1Value::Null,
            _ => Avm1Value::Undefined,
        })
        .collect();
    let name = AvmString::new_utf8(activation.gc(), method);
    match target.call_method(name, &args, &mut activation, ExecutionReason::Special) {
        Ok(Avm1Value::Number(n)) => Value::Number(n),
        Ok(Avm1Value::Bool(b)) => Value::Bool(b),
        Ok(Avm1Value::String(s)) => Value::String(s.to_string()),
        Ok(_) => Value::Null,
        Err(e) => {
            tracing::warn!("{method}: {e:?}");
            Value::Null
        }
    }
}
