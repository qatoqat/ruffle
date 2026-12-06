//! flash.filters.DisplacementMapFilter object

use crate::avm1::clamp::Clamp;
use crate::avm1::object::NativeObject;
use crate::avm1::property_decl::{DeclContext, PropertyOrder, StaticDeclarations, SystemClass};
use crate::avm1::{Activation, Error, Object, Value};
use crate::bitmap::bitmap_data::BitmapData;
use crate::context::UpdateContext;
use gc_arena::barrier::unlock;
use gc_arena::lock::Lock;
use gc_arena::{Collect, Gc, Mutation};
use num_traits::FromPrimitive;
use ruffle_macros::istr;
use ruffle_render::filters::DisplacementMapFilterMode;
use std::cell::Cell;
use std::fmt::Debug;
use swf::{Color, Point};

#[derive(Clone, Collect, Debug, Default)]
#[collect(no_drop)]
struct DisplacementMapFilterData<'gc> {
    map_bitmap: Lock<Option<BitmapData<'gc>>>,
    map_point: Cell<Point<i32>>,
    component_x: Cell<i32>,
    component_y: Cell<i32>,
    scale_x: Cell<f32>,
    scale_y: Cell<f32>,
    mode: Cell<DisplacementMapFilterMode>,
    color: Cell<Color>,
}

impl<'gc> From<ruffle_render::filters::DisplacementMapFilter> for DisplacementMapFilterData<'gc> {
    fn from(
        filter: ruffle_render::filters::DisplacementMapFilter,
    ) -> DisplacementMapFilterData<'gc> {
        Self {
            map_bitmap: Lock::new(None), // TODO: We can't store this object yet
            map_point: Cell::new(Point::new(filter.map_point.0, filter.map_point.1)),
            component_x: Cell::new(filter.component_x as i32),
            component_y: Cell::new(filter.component_y as i32),
            scale_x: Cell::new(filter.scale_x),
            scale_y: Cell::new(filter.scale_y),
            mode: Cell::new(filter.mode),
            color: Cell::new(filter.color),
        }
    }
}

#[derive(Copy, Clone, Debug, Collect)]
#[collect(no_drop)]
#[repr(transparent)]
pub struct DisplacementMapFilter<'gc>(Gc<'gc, DisplacementMapFilterData<'gc>>);

impl<'gc> DisplacementMapFilter<'gc> {
    fn new(activation: &mut Activation<'_, 'gc>, args: &[Value<'gc>]) -> Result<Self, Error<'gc>> {
        let displacement_map_filter = Self(Gc::new(activation.gc(), Default::default()));
        displacement_map_filter.set_map_bitmap(activation, args.get(0))?;
        displacement_map_filter.set_map_point(activation, args.get(1))?;
        displacement_map_filter.set_component_x(activation, args.get(2))?;
        displacement_map_filter.set_component_y(activation, args.get(3))?;
        displacement_map_filter.set_scale_x(activation, args.get(4))?;
        displacement_map_filter.set_scale_y(activation, args.get(5))?;
        displacement_map_filter.set_mode(activation, args.get(6))?;
        displacement_map_filter.set_color(activation, args.get(7))?;
        displacement_map_filter.set_alpha(activation, args.get(8))?;
        Ok(displacement_map_filter)
    }

    pub fn from_filter(
        gc_context: &Mutation<'gc>,
        filter: ruffle_render::filters::DisplacementMapFilter,
    ) -> Self {
        Self(Gc::new(gc_context, filter.into()))
    }

    pub(crate) fn duplicate(self, gc_context: &Mutation<'gc>) -> Self {
        Self(Gc::new(gc_context, self.0.as_ref().clone()))
    }

    fn map_bitmap(self, activation: &mut Activation<'_, 'gc>) -> Option<Object<'gc>> {
        if let Some(map_bitmap) = self.0.map_bitmap.get() {
            let class_name = [istr!("flash"), istr!("display"), istr!("BitmapData")];
            let proto = activation.resolve_prototype(class_name);
            let native = NativeObject::BitmapData(map_bitmap);
            Some(Object::new_with_native(activation.strings(), proto, native))
        } else {
            None
        }
    }

    fn set_map_bitmap(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(Value::Object(object)) = value
            && let NativeObject::BitmapData(bitmap_data) = object.native()
        {
            unlock!(
                Gc::write(activation.gc(), self.0),
                DisplacementMapFilterData,
                map_bitmap
            )
            .set(Some(bitmap_data));
        }
        Ok(())
    }

    fn map_point(self, activation: &mut Activation<'_, 'gc>) -> Result<Value<'gc>, Error<'gc>> {
        let map_point = self.0.map_point.get();
        let path = [istr!("flash"), istr!("geom"), istr!("Point")];
        let args = [map_point.x.into(), map_point.y.into()];
        activation.instantiate_class_as_script(path, &args)
    }

    fn set_map_point(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        let Some(value) = value else { return Ok(()) };

        fn result_to_i32(result: &Result<f64, Error<'_>>) -> i32 {
            match result {
                Ok(x) => x.clamp_to_i32(),
                Err(_) => i32::MIN,
            }
        }

        if let Value::Object(object) = value {
            let x = object
                .get_local_stored(istr!("x"), activation)
                .map(|x| x.coerce_to_f64(activation));
            let y = object
                .get_local_stored(istr!("y"), activation)
                .map(|y| y.coerce_to_f64(activation));

            let mut point = Point::new(0, 0);
            if let (Some(x), Some(y)) = (&x, &y) {
                point.x = result_to_i32(x);
                point.y = result_to_i32(y);
            }
            self.0.map_point.set(point);

            // Propagate possible errors. The value is set regardless of those.
            if let Some(x) = x {
                x?;
            }
            if let Some(y) = y {
                y?;
            }
        } else {
            self.0.map_point.set(Default::default());
        }

        Ok(())
    }

    fn component_x(self) -> i32 {
        self.0.component_x.get()
    }

    fn set_component_x(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let component_x = value.coerce_to_i32(activation)?;
            self.0.component_x.set(component_x);
        }
        Ok(())
    }

    fn component_y(self) -> i32 {
        self.0.component_y.get()
    }

    fn set_component_y(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let component_y = value.coerce_to_i32(activation)?;
            self.0.component_y.set(component_y);
        }
        Ok(())
    }

    fn scale_x(self) -> f32 {
        self.0.scale_x.get()
    }

    fn set_scale_x(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            const MAX: f64 = u16::MAX as f64;
            const MIN: f64 = -MAX;
            let scale_x = value.coerce_to_f64(activation)?.clamp_also_nan(MIN, MAX);
            self.0.scale_x.set(scale_x as f32);
        }
        Ok(())
    }

    fn scale_y(self) -> f32 {
        self.0.scale_y.get()
    }

    fn set_scale_y(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            const MAX: f64 = u16::MAX as f64;
            const MIN: f64 = -MAX;
            let scale_y = value.coerce_to_f64(activation)?.clamp_also_nan(MIN, MAX);
            self.0.scale_y.set(scale_y as f32);
        }
        Ok(())
    }

    fn mode(self) -> DisplacementMapFilterMode {
        self.0.mode.get()
    }

    fn set_mode(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let mode = value.coerce_to_string(activation)?;

            let mode = if &mode == b"clamp" {
                DisplacementMapFilterMode::Clamp
            } else if &mode == b"ignore" {
                DisplacementMapFilterMode::Ignore
            } else if &mode == b"color" {
                DisplacementMapFilterMode::Color
            } else {
                DisplacementMapFilterMode::Wrap
            };

            self.0.mode.set(mode);
        }
        Ok(())
    }

    fn color(self) -> Color {
        self.0.color.get()
    }

    fn set_color(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let value = value.coerce_to_u32(activation)?;
            let color = self.0.color.get();
            self.0.color.set(Color::from_rgb(value, color.a));
        }
        Ok(())
    }

    fn set_alpha(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let alpha = value.coerce_to_f64(activation)?.clamp_also_nan(0.0, 1.0);
            let mut color = self.0.color.get();
            color.a = (alpha * 255.0) as u8;
            self.0.color.set(color);
        }
        Ok(())
    }

    pub fn filter(
        self,
        context: &mut UpdateContext<'gc>,
    ) -> ruffle_render::filters::DisplacementMapFilter {
        let filter = self.0;
        let map_point = filter.map_point.get();
        ruffle_render::filters::DisplacementMapFilter {
            color: filter.color.get(),
            component_x: filter.component_x.get() as u8,
            component_y: filter.component_y.get() as u8,
            map_bitmap: filter
                .map_bitmap
                .get()
                .map(|b| b.bitmap_handle(context.gc(), context.renderer)),
            map_point: (map_point.x, map_point.y),
            mode: filter.mode.get(),
            scale_x: filter.scale_x.get(),
            scale_y: filter.scale_y.get(),
            viewscale_x: 1.0,
            viewscale_y: 1.0,
        }
    }
}

const PROTO_DECLS: StaticDeclarations = declare_static_properties! {
    use fn method;
    "mapBitmap" => property(GetMapBitmap, SetMapBitmap; VERSION_8);
    "mapPoint" => property(GetMapPoint, SetMapPoint; VERSION_8);
    "componentX" => property(GetComponentX, SetComponentX; VERSION_8);
    "componentY" => property(GetComponentY, SetComponentY; VERSION_8);
    "scaleX" => property(GetScaleX, SetScaleX; VERSION_8);
    "scaleY" => property(GetScaleY, SetScaleY; VERSION_8);
    "mode" => property(GetMode, SetMode; VERSION_8);
    "color" => property(GetColor, SetColor; VERSION_8);
    "alpha" => property(GetAlpha, SetAlpha; VERSION_8);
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

/// The ids of the DisplacementMapFilter natives, `ASnative(1111, id)`. Flash fixes the values.
#[derive(Clone, Copy, PartialEq, Eq, FromPrimitive)]
#[repr(u16)]
pub enum Method {
    Constructor = 0,
    GetMapBitmap = 1,
    SetMapBitmap = 2,
    GetMapPoint = 3,
    SetMapPoint = 4,
    GetComponentX = 5,
    SetComponentX = 6,
    GetComponentY = 7,
    SetComponentY = 8,
    GetScaleX = 9,
    SetScaleX = 10,
    GetScaleY = 11,
    SetScaleY = 12,
    GetMode = 13,
    SetMode = 14,
    GetColor = 15,
    SetColor = 16,
    GetAlpha = 17,
    SetAlpha = 18,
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
    let Some(method) = Method::from_u16(index) else {
        return Ok(Value::Undefined);
    };

    if method == Method::Constructor {
        let displacement_map_filter = DisplacementMapFilter::new(activation, args)?;
        this.set_native(
            activation.gc(),
            NativeObject::DisplacementMapFilter(displacement_map_filter),
        );
        return Ok(this.into());
    }

    let NativeObject::DisplacementMapFilter(this) = this.native() else {
        return Ok(Value::Undefined);
    };

    Ok(match method {
        Method::GetMapBitmap => this
            .map_bitmap(activation)
            .map_or(Value::Undefined, Value::from),
        Method::SetMapBitmap => {
            this.set_map_bitmap(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetMapPoint => this.map_point(activation)?,
        Method::SetMapPoint => {
            this.set_map_point(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetComponentX => this.component_x().into(),
        Method::SetComponentX => {
            this.set_component_x(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetComponentY => this.component_y().into(),
        Method::SetComponentY => {
            this.set_component_y(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetScaleX => this.scale_x().into(),
        Method::SetScaleX => {
            this.set_scale_x(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetScaleY => this.scale_y().into(),
        Method::SetScaleY => {
            this.set_scale_y(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetMode => {
            let mode = match this.mode() {
                DisplacementMapFilterMode::Wrap => istr!("wrap"),
                DisplacementMapFilterMode::Clamp => istr!("clamp"),
                DisplacementMapFilterMode::Ignore => istr!("ignore"),
                DisplacementMapFilterMode::Color => istr!("color"),
            };

            mode.into()
        }
        Method::SetMode => {
            this.set_mode(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetColor => this.color().to_rgb().into(),
        Method::SetColor => {
            this.set_color(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetAlpha => (this.color().a as f64 / 255.0).into(),
        Method::SetAlpha => {
            this.set_alpha(activation, args.get(0))?;
            Value::Undefined
        }
        Method::Constructor => unreachable!("handled above"),
    })
}
