use glam::{DVec3, IVec3, Vec2, Vec3, Vec4};

use crate::{Decode, Encode, Result, Sink};

macro_rules! vectors {
    ($($vector:ident($($axis:ident: $component:ty),+))+) => {$(
        impl Encode for $vector {
            #[inline]
            fn encode(&self, out: &mut impl Sink) -> Result<()> {
                $(self.$axis.encode(out)?;)+
                Ok(())
            }
        }

        impl Decode<'_> for $vector {
            #[inline]
            fn decode(input: &mut &[u8]) -> Result<Self> {
                Ok(Self::new($(<$component>::decode(input)?),+))
            }
        }
    )+};
}

vectors! {
    Vec2(x: f32, y: f32)
    Vec3(x: f32, y: f32, z: f32)
    Vec4(x: f32, y: f32, z: f32, w: f32)
    IVec3(x: i32, y: i32, z: i32)
    DVec3(x: f64, y: f64, z: f64)
}
