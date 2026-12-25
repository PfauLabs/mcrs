use bevy_ecs::prelude::*;
use serde::Deserialize;
use serde::Serialize;

#[derive(Component)]
pub struct Level(pub u8);

#[derive(Component)]
pub struct Held;

#[derive(Resource)]
pub struct Counter(pub u8);

pub fn allocates(levels: Query<&Level>) {
    let copy: Vec<u8> = levels.iter().map(|level| level.0).collect();
    let _ = copy.len();
}

pub fn sleeps(_: Query<&Level>) {
    std::thread::sleep(std::time::Duration::from_millis(1));
}

pub fn inserts(mut commands: Commands) {
    commands.insert_resource(Counter(1));
}

pub fn toggles(mut commands: Commands, entities: Query<(Entity, Has<Held>)>) {
    for (entity, held) in &entities {
        if held {
            commands.entity(entity).remove::<Held>();
        } else {
            commands.entity(entity).insert(Held);
        }
    }
}

pub fn exclusive(_: &mut World) {}

pub fn quiet(_: Query<&Level>) {}

pub fn allocates_unstated(levels: Query<&Level>) {
    let copy: Vec<u8> = levels.iter().map(|level| level.0).collect();
    let _ = copy.len();
}

#[derive(Deserialize, Serialize)]
pub struct Plain {
    pub level: u8,
}

#[cfg_attr(mcrs_lint, expect(mcrs::serde_buffer, reason = "fixture"))]
#[derive(Deserialize)]
#[serde(untagged)]
pub enum Untagged {
    Number(u8),
    Text(String),
}

#[cfg_attr(mcrs_lint, expect(mcrs::serde_buffer, reason = "fixture"))]
#[derive(Deserialize)]
#[serde(tag = "type")]
pub enum Tagged {
    Plain(Plain),
}

#[cfg_attr(mcrs_lint, expect(mcrs::serde_buffer, reason = "fixture"))]
#[derive(Deserialize)]
pub struct Flattened {
    #[serde(flatten)]
    pub plain: Plain,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Written {
    Number(u8),
}
