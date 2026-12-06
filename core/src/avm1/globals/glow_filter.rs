//! flash.filters.GlowFilter object

use crate::avm1::object::NativeObject;
use crate::avm1::property_decl::{DeclContext, PropertyOrder, StaticDeclarations, SystemClass};
use crate::avm1::{Activation, Error, Object, Value};
use gc_arena::{Collect, Gc, Mutation};
use num_traits::FromPrimitive;
use std::cell::Cell;
use swf::{Color, Fixed8, Fixed16, GlowFilterFlags};

#[derive(Clone, Debug, Collect)]
#[collect(require_static)]
struct GlowFilterData {
    color: Cell<Color>,
    quality: Cell<i32>,
    inner: Cell<bool>,
    knockout: Cell<bool>,
    blur_x: Cell<f64>,
    blur_y: Cell<f64>,
    // TODO: Introduce unsigned `Fixed8`?
    strength: Cell<u16>,
}

impl Default for GlowFilterData {
    fn default() -> Self {
        Self {
            color: Cell::new(Color::RED),
            quality: Cell::new(1),
            inner: Cell::new(false),
            knockout: Cell::new(false),
            blur_x: Cell::new(6.0),
            blur_y: Cell::new(6.0),
            strength: Cell::new(2 << 8),
        }
    }
}

impl GlowFilterData {
    pub fn strength(&self) -> f64 {
        f64::from(self.strength.get()) / 256.0
    }

    pub fn set_strength(&self, strength: f64) {
        let strength = ((strength * 256.0) as u16).clamp(0, 0xFF00);
        self.strength.set(strength);
    }
}

impl From<&GlowFilterData> for swf::GlowFilter {
    fn from(filter: &GlowFilterData) -> swf::GlowFilter {
        let mut flags = GlowFilterFlags::COMPOSITE_SOURCE;
        flags |= GlowFilterFlags::from_passes(filter.quality.get() as u8);
        flags.set(GlowFilterFlags::KNOCKOUT, filter.knockout.get());
        flags.set(GlowFilterFlags::INNER_GLOW, filter.inner.get());
        swf::GlowFilter {
            color: filter.color.get(),
            blur_x: Fixed16::from_f64(filter.blur_x.get()),
            blur_y: Fixed16::from_f64(filter.blur_y.get()),
            strength: Fixed8::from_f64(filter.strength()),
            flags,
        }
    }
}

impl From<swf::GlowFilter> for GlowFilterData {
    fn from(filter: swf::GlowFilter) -> GlowFilterData {
        let inner = filter.is_inner();
        let knockout = filter.is_knockout();
        Self {
            color: Cell::new(filter.color),
            quality: Cell::new(filter.num_passes().into()),
            strength: Cell::new((filter.strength.to_f64() * 256.0) as u16),
            knockout: Cell::new(knockout),
            blur_x: Cell::new(filter.blur_x.into()),
            blur_y: Cell::new(filter.blur_y.into()),
            inner: Cell::new(inner),
        }
    }
}

#[derive(Copy, Clone, Debug, Collect)]
#[collect(no_drop)]
#[repr(transparent)]
pub struct GlowFilter<'gc>(Gc<'gc, GlowFilterData>);

impl<'gc> GlowFilter<'gc> {
    fn new(activation: &mut Activation<'_, 'gc>, args: &[Value<'gc>]) -> Result<Self, Error<'gc>> {
        let glow_filter = Self(Gc::new(activation.gc(), Default::default()));
        glow_filter.set_color(activation, args.get(0))?;
        glow_filter.set_alpha(activation, args.get(1))?;
        glow_filter.set_blur_x(activation, args.get(2))?;
        glow_filter.set_blur_y(activation, args.get(3))?;
        glow_filter.set_strength(activation, args.get(4))?;
        glow_filter.set_quality(activation, args.get(5))?;
        glow_filter.set_inner(activation, args.get(6))?;
        glow_filter.set_knockout(activation, args.get(7))?;
        Ok(glow_filter)
    }

    pub fn from_filter(gc_context: &Mutation<'gc>, filter: swf::GlowFilter) -> Self {
        Self(Gc::new(gc_context, filter.into()))
    }

    pub(crate) fn duplicate(self, gc_context: &Mutation<'gc>) -> Self {
        Self(Gc::new(gc_context, self.0.as_ref().clone()))
    }

    fn color(self) -> i32 {
        self.0.color.get().to_rgb() as i32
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

    fn alpha(self) -> f64 {
        f64::from(self.0.color.get().a) / 255.0
    }

    fn set_alpha(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let alpha = (value.coerce_to_f64(activation)? * 255.0) as u8;
            let mut color = self.0.color.get();
            color.a = alpha;
            self.0.color.set(color);
        }
        Ok(())
    }

    fn quality(self) -> i32 {
        self.0.quality.get()
    }

    fn set_quality(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let quality = value.coerce_to_i32(activation)?.clamp(0, 15);
            self.0.quality.set(quality);
        }
        Ok(())
    }

    fn inner(self) -> bool {
        self.0.inner.get()
    }

    fn set_inner(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let inner = value.as_bool(activation.swf_version());
            self.0.inner.set(inner);
        }
        Ok(())
    }

    fn knockout(self) -> bool {
        self.0.knockout.get()
    }

    fn set_knockout(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let knockout = value.as_bool(activation.swf_version());
            self.0.knockout.set(knockout);
        }
        Ok(())
    }

    fn blur_x(self) -> f64 {
        self.0.blur_x.get()
    }

    fn set_blur_x(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let blur_x = value.coerce_to_f64(activation)?.clamp(0.0, 255.0);
            self.0.blur_x.set(blur_x);
        }
        Ok(())
    }

    fn blur_y(self) -> f64 {
        self.0.blur_y.get()
    }

    fn set_blur_y(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let blur_y = value.coerce_to_f64(activation)?.clamp(0.0, 255.0);
            self.0.blur_y.set(blur_y);
        }
        Ok(())
    }

    fn strength(self) -> f64 {
        self.0.strength()
    }

    fn set_strength(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            self.0.set_strength(value.coerce_to_f64(activation)?);
        }
        Ok(())
    }

    pub fn filter(self) -> swf::GlowFilter {
        self.0.as_ref().into()
    }
}

const PROTO_DECLS: StaticDeclarations = declare_static_properties! {
    use fn method;
    "color" => property(GetColor, SetColor; VERSION_8);
    "alpha" => property(GetAlpha, SetAlpha; VERSION_8);
    "quality" => property(GetQuality, SetQuality; VERSION_8);
    "inner" => property(GetInner, SetInner; VERSION_8);
    "knockout" => property(GetKnockout, SetKnockout; VERSION_8);
    "blurX" => property(GetBlurX, SetBlurX; VERSION_8);
    "blurY" => property(GetBlurY, SetBlurY; VERSION_8);
    "strength" => property(GetStrength, SetStrength; VERSION_8);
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

/// The ids of the GlowFilter natives, `ASnative(1103, id)`. Flash fixes the values.
#[derive(Clone, Copy, PartialEq, Eq, FromPrimitive)]
#[repr(u16)]
pub enum Method {
    Constructor = 0,
    GetColor = 1,
    SetColor = 2,
    GetAlpha = 3,
    SetAlpha = 4,
    GetQuality = 5,
    SetQuality = 6,
    GetInner = 7,
    SetInner = 8,
    GetKnockout = 9,
    SetKnockout = 10,
    GetBlurX = 11,
    SetBlurX = 12,
    GetBlurY = 13,
    SetBlurY = 14,
    GetStrength = 15,
    SetStrength = 16,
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
        let glow_filter = GlowFilter::new(activation, args)?;
        this.set_native(activation.gc(), NativeObject::GlowFilter(glow_filter));
        return Ok(this.into());
    }

    let NativeObject::GlowFilter(this) = this.native() else {
        return Ok(Value::Undefined);
    };

    Ok(match method {
        Method::GetColor => this.color().into(),
        Method::SetColor => {
            this.set_color(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetAlpha => this.alpha().into(),
        Method::SetAlpha => {
            this.set_alpha(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetQuality => this.quality().into(),
        Method::SetQuality => {
            this.set_quality(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetInner => this.inner().into(),
        Method::SetInner => {
            this.set_inner(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetKnockout => this.knockout().into(),
        Method::SetKnockout => {
            this.set_knockout(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetBlurX => this.blur_x().into(),
        Method::SetBlurX => {
            this.set_blur_x(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetBlurY => this.blur_y().into(),
        Method::SetBlurY => {
            this.set_blur_y(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetStrength => this.strength().into(),
        Method::SetStrength => {
            this.set_strength(activation, args.get(0))?;
            Value::Undefined
        }
        Method::Constructor => unreachable!("handled above"),
    })
}
