use mcrs_minecraft_block::StateMask;
use std::sync::Arc;

use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::{Axis, Direction, Mirror, Rotation};
use mcrs_minecraft_resource_id::Id;

#[derive(Clone, Copy, Debug)]
pub struct StateCount(pub usize);

impl Default for StateCount {
    fn default() -> Self {
        Self(usize::from(u16::MAX) + 1)
    }
}

#[derive(Clone, Debug, Default)]
pub struct WorldStates {
    pub state_count: StateCount,
    pub air: VoxelId,
    pub cave_air: VoxelId,
    pub void_air: VoxelId,
    pub structure_void: VoxelId,
    pub water: VoxelId,
    pub lava: VoxelId,
    pub air_states: StateMask,
    pub water_states: StateMask,
    pub lava_states: StateMask,
    pub water_fluid: StateMask,
    pub water_source: StateMask,
    pub freezable_water: StateMask,
    pub lava_fluid: StateMask,
    pub any_source_fluid: StateMask,
    pub any_fluid: StateMask,
    pub replaceable: StateMask,
    pub solid: StateMask,
    pub solid_render: StateMask,
    pub sturdy_up: StateMask,
    pub support_up: StateMask,
    pub center_down: StateMask,
    pub empty_collision: StateMask,
    pub bedrock: StateMask,
    pub unrotated: StateMask,
    pub unmirrored: StateMask,
    pub block_entity_of_state: Arc<[Option<BlockEntityType>]>,
    pub block_of_state: Arc<[Id<Block>]>,
    pub layouts: Arc<[BlockLayout]>,
    pub fluid_states: Arc<[u16]>,
}

#[derive(Clone, Debug)]
pub struct PropertyLayout {
    pub name: Arc<str>,
    pub values: Arc<[Arc<str>]>,
    pub stride: u16,
}

pub fn digit(state: VoxelId, base: u16, stride: u16, count: u16) -> u16 {
    (state.0 - base) / stride % count
}

pub fn with_digit(state: VoxelId, base: u16, stride: u16, count: u16, index: u16) -> VoxelId {
    let shift =
        (i32::from(index) - i32::from(digit(state, base, stride, count))) * i32::from(stride);
    VoxelId((i32::from(state.0) + shift) as u16)
}

#[derive(Clone, Debug, Default)]
pub struct BlockLayout {
    pub base: u16,
    pub properties: Vec<PropertyLayout>,
}

impl BlockLayout {
    pub fn value_of(&self, state: VoxelId, name: &str) -> Option<&str> {
        let property = self.property(name)?;
        property
            .values
            .get(usize::from(self.value_index(state, property)))
            .map(|value| &**value)
    }

    pub fn property(&self, name: &str) -> Option<&PropertyLayout> {
        self.properties.iter().find(|p| &*p.name == name)
    }

    pub fn value_index(&self, state: VoxelId, property: &PropertyLayout) -> u16 {
        digit(
            state,
            self.base,
            property.stride,
            property.values.len() as u16,
        )
    }

    pub fn with_index(&self, state: VoxelId, property: &PropertyLayout, index: u16) -> VoxelId {
        with_digit(
            state,
            self.base,
            property.stride,
            property.values.len() as u16,
            index,
        )
    }

    pub fn try_set(&self, state: VoxelId, name: &str, value: &str) -> VoxelId {
        let Some(property) = self.property(name) else {
            return state;
        };
        match property.values.iter().position(|held| &**held == value) {
            Some(index) => self.with_index(state, property, index as u16),
            None => state,
        }
    }

    pub fn with_properties_of(
        &self,
        state: VoxelId,
        from: &BlockLayout,
        source: VoxelId,
    ) -> VoxelId {
        from.properties.iter().fold(state, |state, property| {
            match property
                .values
                .get(usize::from(from.value_index(source, property)))
            {
                Some(value) => self.try_set(state, &property.name, value),
                None => state,
            }
        })
    }
}

impl WorldStates {
    pub fn rotate_state(&self, state: VoxelId, rotation: Rotation) -> VoxelId {
        if rotation == Rotation::None || self.unrotated.contains(state.0 as usize) {
            return state;
        }
        let Some(layout) = self.layout_of(state) else {
            return state;
        };
        let quarter_turns = rotation as u16;
        let mut out = state;
        for property in &layout.properties {
            let Some(value) = property
                .values
                .get(usize::from(layout.value_index(state, property)))
                .map(|value| &**value)
            else {
                continue;
            };
            match &*property.name {
                "facing" => {
                    if let Some(d) = Direction::from_name(value) {
                        out = layout.try_set(out, "facing", rotation.rotate(d).name());
                    }
                }
                "axis"
                    if matches!(
                        rotation,
                        Rotation::Clockwise90 | Rotation::Counterclockwise90
                    ) =>
                {
                    match value {
                        "x" => out = layout.try_set(out, "axis", "z"),
                        "z" => out = layout.try_set(out, "axis", "x"),
                        _ => {}
                    }
                }
                "rotation" => {
                    let count = property.values.len() as u16;
                    let index = layout.value_index(state, property);
                    out = layout.with_index(
                        out,
                        property,
                        (index + count / 4 * quarter_turns) % count,
                    );
                }
                "shape" => {
                    if let Some(rotated) = rail_shape(value, |d| rotation.rotate(d)) {
                        out = layout.try_set(out, "shape", &rotated);
                    }
                }
                "orientation" => {
                    if let Some(rotated) = orientation(value, |d| rotation.rotate(d)) {
                        out = layout.try_set(out, "orientation", &rotated);
                    }
                }
                _ => {}
            }
        }
        remap_sides(layout, state, out, |d| rotation.rotate(d))
    }

    pub fn mirror_state(&self, state: VoxelId, mirror: Mirror) -> VoxelId {
        if mirror == Mirror::None || self.unmirrored.contains(state.0 as usize) {
            return state;
        }
        let Some(layout) = self.layout_of(state) else {
            return state;
        };
        let facing = layout
            .value_of(state, "facing")
            .and_then(Direction::from_name);
        let flipped = facing.is_some_and(|d| mirror.rotation(d) == Rotation::Clockwise180);
        let mut out = if flipped {
            self.rotate_state(state, Rotation::Clockwise180)
        } else {
            state
        };
        for property in &layout.properties {
            let index = layout.value_index(state, property);
            let count = property.values.len() as u16;
            let Some(value) = property.values.get(usize::from(index)) else {
                continue;
            };
            match &*property.name {
                "hinge" => out = layout.with_index(out, property, (index + 1) % count),
                "rotation" => {
                    out = layout.with_index(out, property, mirror.mirror_index(index, count));
                }
                "shape" => {
                    let mirrored = match facing {
                        Some(_) => flipped
                            .then(|| stair_mirror(value, mirror))
                            .flatten()
                            .map(str::to_owned),
                        None => rail_shape(value, |d| mirror.mirror(d)),
                    };
                    if let Some(mirrored) = mirrored {
                        out = layout.try_set(out, "shape", &mirrored);
                    }
                }
                "orientation" => {
                    if let Some(mirrored) = orientation(value, |d| mirror.mirror(d)) {
                        out = layout.try_set(out, "orientation", &mirrored);
                    }
                }
                _ => {}
            }
        }
        remap_sides(layout, state, out, |d| mirror.mirror(d))
    }

    pub fn fluid_state_of(&self, state: VoxelId) -> u16 {
        self.fluid_states
            .get(usize::from(state.0))
            .copied()
            .unwrap_or(0)
    }

    pub fn layout_of(&self, state: VoxelId) -> Option<&BlockLayout> {
        self.layouts.get(self.block_of(state)?.index())
    }

    pub fn with_properties_of(&self, target: VoxelId, source: VoxelId) -> VoxelId {
        match (self.layout_of(target), self.layout_of(source)) {
            (Some(into), Some(from)) => into.with_properties_of(target, from, source),
            _ => target,
        }
    }

    pub fn is_empty_or_water(&self, state: VoxelId) -> bool {
        self.air_states.contains(state.0 as usize) || self.water_states.contains(state.0 as usize)
    }

    pub fn is_empty_or_water_or_lava(&self, state: VoxelId) -> bool {
        self.is_empty_or_water(state) || self.lava_states.contains(state.0 as usize)
    }

    pub fn block_entity_of(&self, state: VoxelId) -> Option<BlockEntityType> {
        self.block_entity_of_state
            .get(usize::from(state.0))
            .copied()
            .flatten()
    }

    pub fn block_of(&self, state: VoxelId) -> Option<Id<Block>> {
        self.block_of_state.get(usize::from(state.0)).copied()
    }
}

fn rail_shape(shape: &str, f: impl Fn(Direction) -> Direction) -> Option<String> {
    if let Some(slope) = shape.strip_prefix("ascending_") {
        return Some(format!(
            "ascending_{}",
            f(Direction::from_name(slope)?).name()
        ));
    }
    let (a, b) = shape.split_once('_')?;
    let (a, b) = (f(Direction::from_name(a)?), f(Direction::from_name(b)?));
    Some(match (a.axis(), b.axis()) {
        (Axis::Z, Axis::Z) => "north_south".to_owned(),
        (Axis::X, Axis::X) => "east_west".to_owned(),
        (Axis::Z, _) => format!("{}_{}", a.name(), b.name()),
        _ => format!("{}_{}", b.name(), a.name()),
    })
}

fn orientation(value: &str, f: impl Fn(Direction) -> Direction) -> Option<String> {
    let (front, top) = value.split_once('_')?;
    Some(format!(
        "{}_{}",
        f(Direction::from_name(front)?).name(),
        f(Direction::from_name(top)?).name()
    ))
}

fn remap_sides(
    layout: &BlockLayout,
    state: VoxelId,
    mut out: VoxelId,
    f: impl Fn(Direction) -> Direction,
) -> VoxelId {
    if let [Some(north), Some(east), Some(south), Some(west)] =
        Direction::HORIZONTAL.map(|side| layout.value_of(state, side.name()))
    {
        for (side, value) in Direction::HORIZONTAL
            .into_iter()
            .zip([north, east, south, west])
        {
            out = layout.try_set(out, f(side).name(), value);
        }
    }
    out
}

fn stair_mirror(shape: &str, mirror: Mirror) -> Option<&'static str> {
    Some(match (mirror, shape) {
        (Mirror::LeftRight, "inner_left") => "inner_right",
        (Mirror::LeftRight, "inner_right") => "inner_left",
        (_, "outer_left") => "outer_right",
        (_, "outer_right") => "outer_left",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rail_shapes_turn_with_their_directions() {
        let turn = |shape| rail_shape(shape, |d| Rotation::Clockwise90.rotate(d));
        let flip = |shape| rail_shape(shape, |d| Mirror::LeftRight.mirror(d));
        assert_eq!(turn("north_south").as_deref(), Some("east_west"));
        assert_eq!(turn("south_east").as_deref(), Some("south_west"));
        assert_eq!(turn("ascending_north").as_deref(), Some("ascending_east"));
        assert_eq!(flip("north_west").as_deref(), Some("south_west"));
        assert_eq!(turn("inner_left"), None);
    }
}
