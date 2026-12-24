use bevy_ecs::entity::Entity;
use bevy_math::DVec3;
use mcrs_command_reader::StringValue;
use mcrs_minecraft_resource::ResourceLocation;

#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be the input of a command system",
    label = "not an `Input`",
    note = "add `impl Input for {Self} {{ type At<'a> = {Self}; }}`, with `<'a>` on the right when the type borrows from the line"
)]
pub trait Input {
    type At<'a>;
}

macro_rules! owned {
    ($($ty:ty)*) => {$(
        impl Input for $ty {
            type At<'a> = $ty;
        }
    )*};
}

owned!(() bool i32 i64 f32 f64 String DVec3 Entity);

impl Input for &str {
    type At<'a> = &'a str;
}

impl Input for StringValue<'_> {
    type At<'a> = StringValue<'a>;
}

impl Input for ResourceLocation<'_> {
    type At<'a> = ResourceLocation<'a>;
}

impl<T: Input> Input for Option<T> {
    type At<'a> = Option<T::At<'a>>;
}

impl<A: Input, B: Input> Input for (A, B) {
    type At<'a> = (A::At<'a>, B::At<'a>);
}
