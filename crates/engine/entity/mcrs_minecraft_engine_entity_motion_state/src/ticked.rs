use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::world::Ref;
use mcrs_minecraft_motion_state::Age;

#[must_use]
pub fn ticked(age: &Ref<Age>) -> bool {
    age.is_changed() && age.stepped()
}
