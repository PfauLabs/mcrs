use bevy_ecs::prelude::Component;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SectionEdits {
    #[default]
    Saved,
    Unsaved,
}
