//! flash.filters.BlurFilter object
use crate::avm1::object::NativeObject;
use crate::avm1::property_decl::{DeclContext, PropertyOrder, StaticDeclarations, SystemClass};
use crate::avm1::{Activation, Error, Object, Value};
use gc_arena::{Collect, Gc, Mutation};
use num_traits::FromPrimitive;
use std::cell::Cell;
use swf::{BlurFilterFlags, Fixed16};

#[derive(Clone, Debug, Collect)]
#[collect(require_static)]
struct BlurFilterData {
    blur_x: Cell<f64>,
    blur_y: Cell<f64>,
    quality: Cell<i32>,
}

impl Default for BlurFilterData {
    fn default() -> Self {
        Self {
            blur_x: Cell::new(4.0),
            blur_y: Cell::new(4.0),
            quality: Cell::new(1),
        }
    }
}

impl From<&BlurFilterData> for swf::BlurFilter {
    fn from(filter: &BlurFilterData) -> swf::BlurFilter {
        swf::BlurFilter {
            blur_x: Fixed16::from_f64(filter.blur_x.get()),
            blur_y: Fixed16::from_f64(filter.blur_y.get()),
            flags: BlurFilterFlags::from_passes(filter.quality.get() as u8),
        }
    }
}

impl From<swf::BlurFilter> for BlurFilterData {
    fn from(filter: swf::BlurFilter) -> BlurFilterData {
        Self {
            quality: Cell::new(filter.num_passes().into()),
            blur_x: Cell::new(filter.blur_x.into()),
            blur_y: Cell::new(filter.blur_y.into()),
        }
    }
}

#[derive(Copy, Clone, Debug, Collect)]
#[collect(no_drop)]
#[repr(transparent)]
pub struct BlurFilter<'gc>(Gc<'gc, BlurFilterData>);

impl<'gc> BlurFilter<'gc> {
    fn new(activation: &mut Activation<'_, 'gc>, args: &[Value<'gc>]) -> Result<Self, Error<'gc>> {
        let blur_filter = Self(Gc::new(activation.gc(), Default::default()));
        blur_filter.set_blur_x(activation, args.get(0))?;
        blur_filter.set_blur_y(activation, args.get(1))?;
        blur_filter.set_quality(activation, args.get(2))?;
        Ok(blur_filter)
    }

    pub fn from_filter(gc_context: &Mutation<'gc>, filter: swf::BlurFilter) -> Self {
        Self(Gc::new(gc_context, filter.into()))
    }

    pub(crate) fn duplicate(self, gc_context: &Mutation<'gc>) -> Self {
        Self(Gc::new(gc_context, self.0.as_ref().clone()))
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

    pub fn filter(self) -> swf::BlurFilter {
        self.0.as_ref().into()
    }
}

const PROTO_DECLS: StaticDeclarations = declare_static_properties! {
    use fn method;
    "blurX" => property(GetBlurX, SetBlurX; VERSION_8);
    "blurY" => property(GetBlurY, SetBlurY; VERSION_8);
    "quality" => property(GetQuality, SetQuality; VERSION_8);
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

/// The ids of the BlurFilter natives, `ASnative(1102, id)`. Flash fixes the values.
#[derive(Clone, Copy, PartialEq, Eq, FromPrimitive)]
#[repr(u16)]
pub enum Method {
    Constructor = 0,
    GetBlurX = 1,
    SetBlurX = 2,
    GetBlurY = 3,
    SetBlurY = 4,
    GetQuality = 5,
    SetQuality = 6,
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
        let blur_filter = BlurFilter::new(activation, args)?;
        this.set_native(activation.gc(), NativeObject::BlurFilter(blur_filter));
        return Ok(this.into());
    }

    let NativeObject::BlurFilter(this) = this.native() else {
        return Ok(Value::Undefined);
    };

    Ok(match method {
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
        Method::GetQuality => this.quality().into(),
        Method::SetQuality => {
            this.set_quality(activation, args.get(0))?;
            Value::Undefined
        }
        Method::Constructor => unreachable!("handled above"),
    })
}
