//! flash.filters.BevelFilter object

use crate::avm1::object::NativeObject;
use crate::avm1::property_decl::{DeclContext, PropertyOrder, StaticDeclarations, SystemClass};
use crate::avm1::{Activation, Avm1StrRepresentable, Error, Object, Value};
use gc_arena::{Collect, Gc, Mutation};
use num_traits::FromPrimitive;
use ruffle_macros::Avm1Enum;
use std::cell::Cell;
use swf::{BevelFilterFlags, Color, Fixed8, Fixed16, GradientFilterFlags};

#[derive(Copy, Clone, Debug, Collect, Avm1Enum)]
#[collect(no_drop)]
pub enum BevelFilterType {
    #[avm1_variant("inner")]
    Inner,
    #[avm1_variant("outer")]
    Outer,
    #[avm1_variant("full")]
    Full,
}

impl BevelFilterType {
    pub fn as_bevel_flags(self) -> BevelFilterFlags {
        match self {
            BevelFilterType::Inner => BevelFilterFlags::INNER_SHADOW,
            BevelFilterType::Outer => BevelFilterFlags::empty(),
            BevelFilterType::Full => BevelFilterFlags::ON_TOP,
        }
    }

    pub fn as_gradient_flags(self) -> GradientFilterFlags {
        match self {
            BevelFilterType::Inner => GradientFilterFlags::INNER_SHADOW,
            BevelFilterType::Outer => GradientFilterFlags::empty(),
            BevelFilterType::Full => GradientFilterFlags::ON_TOP,
        }
    }
}

impl From<BevelFilterFlags> for BevelFilterType {
    fn from(value: BevelFilterFlags) -> Self {
        if value.contains(BevelFilterFlags::ON_TOP) {
            BevelFilterType::Full
        } else if value.contains(BevelFilterFlags::INNER_SHADOW) {
            BevelFilterType::Inner
        } else {
            BevelFilterType::Outer
        }
    }
}

impl From<GradientFilterFlags> for BevelFilterType {
    fn from(value: GradientFilterFlags) -> Self {
        if value.contains(GradientFilterFlags::ON_TOP) {
            BevelFilterType::Full
        } else if value.contains(GradientFilterFlags::INNER_SHADOW) {
            BevelFilterType::Inner
        } else {
            BevelFilterType::Outer
        }
    }
}

#[derive(Clone, Debug, Collect)]
#[collect(require_static)]
struct BevelFilterData {
    distance: Cell<f64>,
    // TODO: Introduce `Angle<Radians>` struct.
    angle: Cell<f64>,
    highlight: Cell<Color>,
    shadow: Cell<Color>,
    quality: Cell<i32>,
    // TODO: Introduce unsigned `Fixed8`?
    strength: Cell<u16>,
    knockout: Cell<bool>,
    blur_x: Cell<f64>,
    blur_y: Cell<f64>,
    type_: Cell<BevelFilterType>,
}

impl From<&BevelFilterData> for swf::BevelFilter {
    fn from(filter: &BevelFilterData) -> swf::BevelFilter {
        let mut flags = BevelFilterFlags::COMPOSITE_SOURCE;
        flags |= BevelFilterFlags::from_passes(filter.quality.get() as u8);
        flags |= filter.type_.get().as_bevel_flags();
        flags.set(BevelFilterFlags::KNOCKOUT, filter.knockout.get());
        swf::BevelFilter {
            shadow_color: filter.shadow.get(),
            highlight_color: filter.highlight.get(),
            blur_x: Fixed16::from_f64(filter.blur_x.get()),
            blur_y: Fixed16::from_f64(filter.blur_y.get()),
            angle: Fixed16::from_f64(filter.angle.get()),
            distance: Fixed16::from_f64(filter.distance.get()),
            strength: Fixed8::from_f64(filter.strength()),
            flags,
        }
    }
}

impl From<swf::BevelFilter> for BevelFilterData {
    fn from(filter: swf::BevelFilter) -> BevelFilterData {
        Self {
            distance: Cell::new(filter.distance.into()),
            angle: Cell::new(filter.angle.into()),
            highlight: Cell::new(filter.highlight_color),
            shadow: Cell::new(filter.shadow_color),
            quality: Cell::new(filter.num_passes().into()),
            strength: Cell::new((filter.strength.to_f64() * 256.0) as u16),
            knockout: Cell::new(filter.is_knockout()),
            blur_x: Cell::new(filter.blur_x.into()),
            blur_y: Cell::new(filter.blur_y.into()),
            type_: Cell::new(filter.flags.into()),
        }
    }
}

impl Default for BevelFilterData {
    #[expect(
        clippy::approx_constant,
        reason = "Flash's default angle is the literal 0.785398163, not FRAC_PI_4"
    )]
    fn default() -> Self {
        Self {
            distance: Cell::new(4.0),
            angle: Cell::new(0.785398163), // ~45 degrees
            highlight: Cell::new(Color::WHITE),
            shadow: Cell::new(Color::BLACK),
            quality: Cell::new(1),
            strength: Cell::new(1 << 8),
            knockout: Cell::new(false),
            blur_x: Cell::new(4.0),
            blur_y: Cell::new(4.0),
            type_: Cell::new(BevelFilterType::Inner),
        }
    }
}

impl BevelFilterData {
    pub fn strength(&self) -> f64 {
        f64::from(self.strength.get()) / 256.0
    }

    pub fn set_strength(&self, strength: f64) {
        let strength = ((strength * 256.0) as u16).clamp(0, 0xFF00);
        self.strength.set(strength);
    }
}

#[derive(Copy, Clone, Debug, Collect)]
#[collect(no_drop)]
#[repr(transparent)]
pub struct BevelFilter<'gc>(Gc<'gc, BevelFilterData>);

impl<'gc> BevelFilter<'gc> {
    fn new(activation: &mut Activation<'_, 'gc>, args: &[Value<'gc>]) -> Result<Self, Error<'gc>> {
        let bevel_filter = Self(Gc::new(activation.gc(), Default::default()));
        bevel_filter.set_distance(activation, args.get(0))?;
        bevel_filter.set_angle(activation, args.get(1))?;
        bevel_filter.set_highlight_color(activation, args.get(2))?;
        bevel_filter.set_highlight_alpha(activation, args.get(3))?;
        bevel_filter.set_shadow_color(activation, args.get(4))?;
        bevel_filter.set_shadow_alpha(activation, args.get(5))?;
        bevel_filter.set_blur_x(activation, args.get(6))?;
        bevel_filter.set_blur_y(activation, args.get(7))?;
        bevel_filter.set_strength(activation, args.get(8))?;
        bevel_filter.set_quality(activation, args.get(9))?;
        bevel_filter.set_type(activation, args.get(10))?;
        bevel_filter.set_knockout(activation, args.get(11))?;
        Ok(bevel_filter)
    }

    pub fn from_filter(gc_context: &Mutation<'gc>, filter: swf::BevelFilter) -> Self {
        Self(Gc::new(gc_context, filter.into()))
    }

    pub(crate) fn duplicate(self, gc_context: &Mutation<'gc>) -> Self {
        Self(Gc::new(gc_context, self.0.as_ref().clone()))
    }

    fn distance(self) -> f64 {
        self.0.distance.get()
    }

    fn set_distance(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let distance = value.coerce_to_f64(activation)?;
            self.0.distance.set(distance);
        }
        Ok(())
    }

    fn angle(self) -> f64 {
        self.0.angle.get().to_degrees()
    }

    fn set_angle(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let angle = (value.coerce_to_f64(activation)? % 360.0).to_radians();
            self.0.angle.set(angle);
        }
        Ok(())
    }

    fn highlight_color(self) -> i32 {
        self.0.highlight.get().to_rgb() as i32
    }

    fn set_highlight_color(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let value = value.coerce_to_u32(activation)?;
            let highlight = self.0.highlight.get();
            self.0.highlight.set(Color::from_rgb(value, highlight.a));
        }
        Ok(())
    }

    fn highlight_alpha(self) -> f64 {
        f64::from(self.0.highlight.get().a) / 255.0
    }

    fn set_highlight_alpha(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let alpha = (value.coerce_to_f64(activation)? * 255.0) as u8;
            let mut highlight = self.0.highlight.get();
            highlight.a = alpha;
            self.0.highlight.set(highlight);
        }
        Ok(())
    }

    fn shadow_color(self) -> i32 {
        self.0.shadow.get().to_rgb() as i32
    }

    fn set_shadow_color(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let value = value.coerce_to_u32(activation)?;
            let shadow = self.0.shadow.get();
            self.0.shadow.set(Color::from_rgb(value, shadow.a));
        }
        Ok(())
    }

    fn shadow_alpha(self) -> f64 {
        f64::from(self.0.shadow.get().a) / 255.0
    }

    fn set_shadow_alpha(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let alpha = (value.coerce_to_f64(activation)? * 255.0) as u8;
            let mut shadow = self.0.shadow.get();
            shadow.a = alpha;
            self.0.shadow.set(shadow);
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

    fn type_(self) -> BevelFilterType {
        self.0.type_.get()
    }

    fn set_type(
        self,
        activation: &mut Activation<'_, 'gc>,
        value: Option<&Value<'gc>>,
    ) -> Result<(), Error<'gc>> {
        if let Some(value) = value {
            let type_ = value.coerce_to_string(activation)?;

            let type_ = BevelFilterType::from_avm1_str(&type_).unwrap_or(BevelFilterType::Full);

            self.0.type_.set(type_);
        }
        Ok(())
    }

    pub fn filter(self) -> swf::BevelFilter {
        self.0.as_ref().into()
    }
}

const PROTO_DECLS: StaticDeclarations = declare_static_properties! {
    use fn method;
    "distance" => property(GetDistance, SetDistance; VERSION_8);
    "angle" => property(GetAngle, SetAngle; VERSION_8);
    "highlightColor" => property(GetHighlightColor, SetHighlightColor; VERSION_8);
    "highlightAlpha" => property(GetHighlightAlpha, SetHighlightAlpha; VERSION_8);
    "shadowColor" => property(GetShadowColor, SetShadowColor; VERSION_8);
    "shadowAlpha" => property(GetShadowAlpha, SetShadowAlpha; VERSION_8);
    "quality" => property(GetQuality, SetQuality; VERSION_8);
    "strength" => property(GetStrength, SetStrength; VERSION_8);
    "knockout" => property(GetKnockout, SetKnockout; VERSION_8);
    "blurX" => property(GetBlurX, SetBlurX; VERSION_8);
    "blurY" => property(GetBlurY, SetBlurY; VERSION_8);
    "type" => property(GetType, SetType; VERSION_8);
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

/// The ids of the BevelFilter natives, `ASnative(1107, id)`. Flash fixes the values.
#[derive(Clone, Copy, PartialEq, Eq, FromPrimitive)]
#[repr(u16)]
pub enum Method {
    Constructor = 0,
    GetDistance = 1,
    SetDistance = 2,
    GetAngle = 3,
    SetAngle = 4,
    GetHighlightColor = 5,
    SetHighlightColor = 6,
    GetHighlightAlpha = 7,
    SetHighlightAlpha = 8,
    GetShadowColor = 9,
    SetShadowColor = 10,
    GetShadowAlpha = 11,
    SetShadowAlpha = 12,
    GetQuality = 13,
    SetQuality = 14,
    GetStrength = 15,
    SetStrength = 16,
    GetKnockout = 17,
    SetKnockout = 18,
    GetBlurX = 19,
    SetBlurX = 20,
    GetBlurY = 21,
    SetBlurY = 22,
    GetType = 23,
    SetType = 24,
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
        let bevel_filter = BevelFilter::new(activation, args)?;
        this.set_native(activation.gc(), NativeObject::BevelFilter(bevel_filter));
        return Ok(this.into());
    }

    let NativeObject::BevelFilter(this) = this.native() else {
        return Ok(Value::Undefined);
    };

    Ok(match method {
        Method::GetDistance => this.distance().into(),
        Method::SetDistance => {
            this.set_distance(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetAngle => this.angle().into(),
        Method::SetAngle => {
            this.set_angle(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetHighlightColor => this.highlight_color().into(),
        Method::SetHighlightColor => {
            this.set_highlight_color(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetHighlightAlpha => this.highlight_alpha().into(),
        Method::SetHighlightAlpha => {
            this.set_highlight_alpha(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetShadowColor => this.shadow_color().into(),
        Method::SetShadowColor => {
            this.set_shadow_color(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetShadowAlpha => this.shadow_alpha().into(),
        Method::SetShadowAlpha => {
            this.set_shadow_alpha(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetQuality => this.quality().into(),
        Method::SetQuality => {
            this.set_quality(activation, args.get(0))?;
            Value::Undefined
        }
        Method::GetStrength => this.strength().into(),
        Method::SetStrength => {
            this.set_strength(activation, args.get(0))?;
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
        Method::GetType => this.type_().as_avm1_str(activation).into(),
        Method::SetType => {
            this.set_type(activation, args.get(0))?;
            Value::Undefined
        }
        Method::Constructor => unreachable!("handled above"),
    })
}
