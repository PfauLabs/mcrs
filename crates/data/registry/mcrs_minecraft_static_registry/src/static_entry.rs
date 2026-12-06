use mcrs_minecraft_resource::{Registered, ResourceLocation};
use mcrs_minecraft_resource_id::Id;

pub trait StaticEntry: Registered + Copy {
    fn id(self) -> Id<Self>;

    fn location(self) -> ResourceLocation<'static>;
}
