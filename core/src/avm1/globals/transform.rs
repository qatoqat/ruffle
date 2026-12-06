//! flash.geom.Transform

use crate::avm1::globals::color_transform::ColorTransformObject;
use crate::avm1::globals::matrix::{matrix_to_value, object_to_matrix};
use crate::avm1::object::NativeObject;
use crate::avm1::object_reference::MovieClipReference;
use crate::avm1::property_decl::{DeclContext, PropertyOrder, StaticDeclarations, SystemClass};
use crate::avm1::{Activation, Error, Object, Value};
use crate::display_object::{BoundsMode, DisplayObject, TDisplayObject};
use crate::string::AvmString;
use gc_arena::Collect;
use num_traits::FromPrimitive;
use ruffle_macros::istr;
use swf::{Rectangle, Twips};

#[derive(Copy, Clone, Debug, Collect)]
#[collect(no_drop)]
pub struct TransformObject<'gc> {
    clip: Option<MovieClipReference<'gc>>,
}

impl<'gc> TransformObject<'gc> {
    fn new(activation: &mut Activation<'_, 'gc>, args: &[Value<'gc>]) -> Option<Self> {
        let clip = match args {
            // `Transform` constructor accepts exactly 1 argument.
            [Value::MovieClip(clip)] => Some(*clip),
            [Value::Object(clip)] => MovieClipReference::try_from_stage_object(activation, *clip),
            _ => return None,
        };
        Some(Self { clip })
    }

    pub fn clip(self, activation: &mut Activation<'_, 'gc>) -> Option<DisplayObject<'gc>> {
        let (_, _, clip) = self.clip?.resolve_reference(activation)?;
        Some(clip)
    }
}

const PROTO_DECLS: StaticDeclarations = declare_static_properties! {
    use fn method;
    "matrix" => property(GetMatrix, SetMatrix; VERSION_8);
    "concatenatedMatrix" => property(GetConcatenatedMatrix; VERSION_8);
    "colorTransform" => property(GetColorTransform, SetColorTransform; VERSION_8);
    "concatenatedColorTransform" => property(GetConcatenatedColorTransform; VERSION_8);
    "pixelBounds" => property(GetPixelBounds; VERSION_8);
};

pub fn create_class<'gc>(
    context: &mut DeclContext<'_, 'gc>,
    super_proto: Object<'gc>,
) -> SystemClass<'gc> {
    let class = context.native_class(
        table_constructor!(method, Constructor),
        None,
        super_proto,
        PropertyOrder::PrototypeFirst,
    );
    context.define_properties_on(class.proto, PROTO_DECLS(context));
    class
}

/// The ids of the Transform natives, `ASnative(1106, id)`. Flash fixes the values.
#[derive(Clone, Copy, PartialEq, Eq, FromPrimitive)]
#[repr(u16)]
pub enum Method {
    Constructor = 0,
    GetMatrix = 101,
    SetMatrix = 102,
    GetConcatenatedMatrix = 103,
    GetColorTransform = 105,
    SetColorTransform = 106,
    GetConcatenatedColorTransform = 107,
    GetPixelBounds = 109,
}

/// `Method`'s variants, under the path `declare_static_properties!` and `table_constructor!` use.
pub mod method {
    pub use super::Method::*;
}

pub fn method<'gc>(
    activation: &mut Activation<'_, 'gc>,
    this: Object<'gc>,
    args: &[Value<'gc>],
    index: u16,
) -> Result<Value<'gc>, Error<'gc>> {
    let method = Method::from_u16(index);

    if method == Some(Method::Constructor) {
        let Some(transform) = TransformObject::new(activation, args) else {
            return Ok(Value::Undefined);
        };
        this.set_native(activation.gc(), NativeObject::Transform(transform));
        return Ok(this.into());
    }

    let NativeObject::Transform(this) = this.native() else {
        return Ok(Value::Undefined);
    };
    // Resolve the clip before rejecting an unknown id: resolving refreshes the reference's cache.
    let Some(clip) = this.clip(activation) else {
        return Ok(Value::Undefined);
    };
    let Some(method) = method else {
        return Ok(Value::Undefined);
    };

    Ok(match method {
        Method::GetMatrix => matrix_to_value(&clip.base().matrix(), activation)?,
        Method::SetMatrix => {
            let matrix_props: &[AvmString<'_>] = &[
                istr!("a"),
                istr!("b"),
                istr!("c"),
                istr!("d"),
                istr!("tx"),
                istr!("ty"),
            ];

            if let [value] = args {
                let object = value.coerce_to_object_or_bare(activation)?;
                // Assignment only occurs for an object with Matrix properties (a, b, c, d, tx, ty).
                let is_matrix = matrix_props
                    .iter()
                    .all(|p| object.has_own_property(activation, *p));
                if is_matrix {
                    let matrix = object_to_matrix(object, activation)?;
                    clip.set_matrix(matrix);
                    clip.set_transformed_by_script(true);
                    if let Some(parent) = clip.parent() {
                        // Self-transform changes are automatically handled,
                        // we only want to inform ancestors to avoid unnecessary invalidations for tx/ty
                        parent.invalidate_cached_bitmap();
                    }
                }
            }
            Value::Undefined
        }
        Method::GetConcatenatedMatrix => {
            // Testing shows that 'concatenatedMatrix' does *not* include the 'scrollRect' translation
            // for the object itself, but *does* include the 'scrollRect' translation for ancestors.
            matrix_to_value(
                &clip.local_to_global_matrix_without_own_scroll_rect(),
                activation,
            )?
        }
        Method::GetColorTransform => {
            ColorTransformObject::construct(activation, &clip.base().color_transform())?
        }
        Method::SetColorTransform => {
            if let [value] = args {
                // Set only occurs for an object with actual ColorTransform data.
                if let Some(color_transform) = ColorTransformObject::cast(*value) {
                    clip.set_color_transform((*color_transform).clone().into());
                    clip.invalidate_cached_bitmap();
                    clip.set_transformed_by_script(true);
                }
            }
            Value::Undefined
        }
        Method::GetConcatenatedColorTransform => {
            // Walk through parents to get combined color transform.
            let mut color_transform = clip.base().color_transform();
            let mut node = clip.avm1_parent();
            while let Some(display_object) = node {
                color_transform = display_object.base().color_transform() * color_transform;
                node = display_object.parent();
            }
            ColorTransformObject::construct(activation, &color_transform)?
        }
        Method::GetPixelBounds => {
            // This is equivalent to `clip.getBounds()`.
            let world_bounds = clip.world_bounds(BoundsMode::Script);

            // If the bounds are invalid, the pixelBounds rectangle consists only of zeroes.
            let bounds = if world_bounds == Rectangle::default() {
                Rectangle {
                    x_min: Twips::ZERO,
                    x_max: Twips::ZERO,
                    y_min: Twips::ZERO,
                    y_max: Twips::ZERO,
                }
            } else {
                world_bounds
            };

            // Return Rectangle object.
            activation.instantiate_class_as_script(
                [istr!("flash"), istr!("geom"), istr!("Rectangle")],
                &[
                    bounds.x_min.to_pixels().into(),
                    bounds.y_min.to_pixels().into(),
                    bounds.width().to_pixels().into(),
                    bounds.height().to_pixels().into(),
                ],
            )?
        }
        Method::Constructor => unreachable!("handled above"),
    })
}
