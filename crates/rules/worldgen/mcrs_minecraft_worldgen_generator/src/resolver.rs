use fixedbitset::FixedBitSet;
use mcrs_minecraft_biome::biome_climate::BiomeClimate;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{
    BlockDefinitions, BlockEntry, BlockStateData, BlockStateFlags,
};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_block_predicate::block_state::{BlockState, try_resolve_state};
use mcrs_minecraft_block_predicate::fluid_state::FluidState;
use mcrs_minecraft_block_predicate::provider::DirectBlockStateProvider;
use mcrs_minecraft_block_predicate::state_properties::StatePropertiesPredicate;
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_registries::{IdSet, KeySet, Named, Registries, Resolve, Tags};
use mcrs_minecraft_resource::{ResourceKeyBuf, ResourceLocationBuf, TagKey, TagKeyBuf};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_voxel_shape::{
    FACE_MASK_EMPTY, FACE_MASK_FULL, FACE_RESOLUTION, FaceMask, VoxelShape,
};
use mcrs_minecraft_worldgen_feature::compile::{
    BlockResolver, FeatureCompileError, StateQuery, state_named, state_of as resolve_state,
    states_of,
};
use mcrs_minecraft_worldgen_feature::placer::{
    BiomeMask, BlockLayout, PropertyLayout, StateCount, StateMask, WorldStates,
};
use mcrs_minecraft_worldgen_key::registry_keys::Biome;
use mcrs_minecraft_worldgen_template_place::block_mask;
use mcrs_minecraft_worldgen_tree_place::mossy_carpet::{
    CarpetShape, MossyCarpetStates, SHAPE_COUNT, WallSide,
};
use mcrs_minecraft_worldgen_tree_place::tables::{
    BlockTables, DoublePlant, MushroomFaces, Waterlogging,
};
use mcrs_minecraft_worldgen_tree_place::tree_tables::TreeTables;
use mcrs_minecraft_worldgen_vegetation_place::multiface_growth::MultifaceStates;
use mcrs_voxel::BlockStateId;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) type Compiled<T> = Result<T, FeatureCompileError>;

fn fluid_state_number(fluid: Option<mcrs_minecraft_block::definition::FluidState>) -> u16 {
    fluid.map_or(0, |fluid| {
        let level = usize::from(fluid.level.saturating_sub(1));
        let index = 1 + fluid.fluid.index() * 16 + level * 2 + usize::from(!fluid.source);
        u16::try_from(index).unwrap_or(u16::MAX)
    })
}

pub(crate) fn missing<T>(value: Option<T>, what: impl std::fmt::Display) -> Compiled<T> {
    value.ok_or_else(|| FeatureCompileError::UnknownBlockState(what.to_string()))
}

pub(crate) fn set(
    entry: &BlockEntry,
    id: BlockStateId,
    property: &str,
    value: &str,
) -> Compiled<BlockStateId> {
    missing(
        entry.with_text(id, property, value),
        format_args!("{}[{property}={value}]", entry.identifier),
    )
}

pub(crate) fn with_bits(entry: &BlockEntry, properties: &[&str], bits: usize) -> Option<VoxelId> {
    with_bits_from(entry, entry.default_state_id, properties, bits)
}

fn with_bits_from(
    entry: &BlockEntry,
    base: BlockStateId,
    properties: &[&str],
    bits: usize,
) -> Option<VoxelId> {
    let id = properties
        .iter()
        .enumerate()
        .try_fold(base, |id, (index, property)| {
            let on = bits >> (properties.len() - 1 - index) & 1 == 1;
            entry.with_text(id, property, if on { "true" } else { "false" })
        })?;
    Some(VoxelId::from(id.number()))
}

pub(crate) fn union_masks(masks: &[&StateMask]) -> StateMask {
    let mut out = FixedBitSet::new();
    for mask in masks {
        out.union_with(mask);
    }
    Arc::new(out)
}

fn mossy_carpet_states(resolver: &Resolver<'_>) -> Compiled<Option<MossyCarpetStates>> {
    const BLOCK: Block = Block::PaleMossCarpet;
    const FACES: [&str; 4] = ["north", "east", "south", "west"];

    let text = |side: WallSide| match side {
        WallSide::None => "none",
        WallSide::Low => "low",
        WallSide::Tall => "tall",
    };

    let mut by_shape = [VoxelId::default(); SHAPE_COUNT];
    let mut by_state = FxHashMap::default();
    for index in 0..SHAPE_COUNT {
        let side = |place: u32| match index / 3usize.pow(place) % 3 {
            0 => WallSide::None,
            1 => WallSide::Low,
            _ => WallSide::Tall,
        };
        let base = index >= SHAPE_COUNT / 2;
        let shape = CarpetShape {
            base,
            sides: [side(3), side(2), side(1), side(0)],
        };
        let mut properties = vec![("bottom", if base { "true" } else { "false" })];
        properties.extend(
            FACES
                .iter()
                .zip(shape.sides)
                .map(|(face, side)| (*face, text(side))),
        );
        let state = missing(
            state_of(resolver.blocks, BLOCK.id(), &properties),
            BLOCK.as_static_str(),
        )?;
        by_shape[shape.index()] = state;
        by_state.insert(state.0, shape);
    }

    let [north, east, south, west] = Direction::HORIZONTAL;
    let attaches = [
        resolver.mask(StateQuery::SturdyFace(north.opposite()))?,
        resolver.mask(StateQuery::SturdyFace(east.opposite()))?,
        resolver.mask(StateQuery::SturdyFace(south.opposite()))?,
        resolver.mask(StateQuery::SturdyFace(west.opposite()))?,
    ];

    Ok(Some(MossyCarpetStates {
        by_shape,
        by_state,
        attaches,
        air: resolver.default_state_of(Block::Air.id()),
        world_seed: resolver.world_seed,
    }))
}

fn double_plant_table(blocks: &BlockDefinitions) -> FxHashMap<u16, DoublePlant> {
    let mut table = FxHashMap::default();
    for (state, value) in with_property(blocks, "half") {
        if !value.renders_to("lower") {
            continue;
        }
        let Some(id) = voxel_state(blocks, state) else {
            continue;
        };
        let Some(entry) = blocks.owner(id) else {
            continue;
        };
        let Some(upper) = entry.with_text(id, "half", "upper") else {
            continue;
        };
        let waterlogged = entry
            .with_text(id, "waterlogged", "true")
            .zip(entry.with_text(upper, "waterlogged", "true"))
            .map(|(lower, upper)| (VoxelId::from(lower.number()), VoxelId::from(upper.number())));
        table.insert(
            id.number(),
            DoublePlant {
                lower: VoxelId::from(id.number()),
                upper: VoxelId::from(upper.number()),
                waterlogged,
            },
        );
    }
    table
}

fn snowy_table(blocks: &BlockDefinitions) -> FxHashMap<VoxelId, VoxelId> {
    with_property(blocks, "snowy")
        .filter_map(|(state, _)| {
            let id = voxel_state(blocks, state)?;
            let snowy = blocks.owner(id)?.with_text(id, "snowy", "true")?;
            Some((state, VoxelId::from(snowy.number())))
        })
        .collect()
}

fn waterlogging(blocks: &BlockDefinitions, water: VoxelId) -> Waterlogging {
    let flooded = with_property(blocks, "waterlogged")
        .filter(|(_, value)| !value.renders_to("true"))
        .filter_map(|(state, _)| {
            let id = voxel_state(blocks, state)?;
            let flooded = blocks.owner(id)?.with_text(id, "waterlogged", "true")?;
            Some((state.0, VoxelId::from(flooded.number())))
        })
        .collect();
    Waterlogging { water, flooded }
}

pub(crate) fn horizontal_facings(
    blocks: &BlockDefinitions,
    block: Id<Block>,
) -> Option<[VoxelId; 4]> {
    let entry = blocks.entry(block)?;
    let mut states = [VoxelId(0); 4];
    for (index, direction) in Direction::HORIZONTAL.into_iter().enumerate() {
        let id = entry.with_text(entry.default_state_id, "facing", direction.name())?;
        states[index] = VoxelId::from(id.number());
    }
    Some(states)
}

fn vine_states(blocks: &BlockDefinitions) -> Option<[VoxelId; 6]> {
    let default = state_of(blocks, Block::Vine.id(), &[])?;
    let mut states = [default; 6];
    for (index, direction) in Direction::ALL.into_iter().enumerate() {
        if direction != Direction::Down {
            states[index] = state_of(blocks, Block::Vine.id(), &[(direction.name(), "true")])?;
        }
    }
    Some(states)
}

pub(crate) fn multiface_states(blocks: &BlockDefinitions, block: &str) -> Option<MultifaceStates> {
    let entry = blocks.block(block)?;
    let mut by_faces = [[VoxelId(0); 64]; 2];
    let mut faces_high_first = Direction::ALL.map(|direction| direction.name());
    faces_high_first.reverse();
    for (waterlogged, row) in by_faces.iter_mut().enumerate() {
        for (faces, slot) in row.iter_mut().enumerate() {
            let id = with_bits(entry, &faces_high_first, faces)?;
            let id = entry
                .with_text(
                    voxel_state(blocks, id)?,
                    "waterlogged",
                    if waterlogged == 1 { "true" } else { "false" },
                )
                .map_or(id, |flooded| VoxelId::from(flooded.number()));
            *slot = id;
        }
    }
    let mut of_state = FxHashMap::default();
    for id in (0..entry.state_count).filter_map(|offset| entry.state_at(offset)) {
        let mut faces = 0u8;
        for (bit, direction) in Direction::ALL.into_iter().enumerate() {
            if entry
                .value_of(id, direction.name())
                .is_some_and(|value| value.renders_to("true"))
            {
                faces |= 1 << bit;
            }
        }
        let waterlogged = entry
            .value_of(id, "waterlogged")
            .is_some_and(|value| value.renders_to("true"));
        of_state.insert(id.number(), (faces, waterlogged));
    }
    Some(MultifaceStates { by_faces, of_state })
}

fn mushroom_faces(blocks: &BlockDefinitions) -> MushroomFaces {
    const FACES: [&str; 5] = ["up", "west", "east", "north", "south"];
    let mut table = MushroomFaces::default();
    for entry in blocks.blocks() {
        if FACES
            .iter()
            .any(|face| entry.properties.index_of(face).is_none())
        {
            continue;
        }
        for id in (0..entry.state_count).filter_map(|offset| entry.state_at(offset)) {
            let up = entry
                .value_of(id, "up")
                .is_some_and(|value| value.renders_to("true"));
            let mut by_faces = [VoxelId(0); 32];
            for (index, slot) in by_faces.iter_mut().enumerate() {
                *slot =
                    with_bits_from(entry, id, &FACES, index).unwrap_or(VoxelId::from(id.number()));
            }
            table.insert(VoxelId::from(id.number()), up, by_faces);
        }
    }
    table
}

fn block_layout(entry: &BlockEntry) -> BlockLayout {
    let properties = &entry.properties.0;
    BlockLayout {
        base: entry.base_state_id.number(),
        properties: properties
            .iter()
            .enumerate()
            .map(|(index, property)| {
                let values: Arc<[Arc<str>]> = property
                    .values
                    .iter()
                    .map(|value| match value {
                        PropertyValue::Str(text) => Arc::from(&**text),
                        PropertyValue::Int(int) => Arc::from(int.to_string()),
                        PropertyValue::Bool(flag) => {
                            Arc::from(if *flag { "true" } else { "false" })
                        }
                    })
                    .collect();
                let stride = properties[index + 1..]
                    .iter()
                    .map(|p| p.values.len() as u16)
                    .product();
                PropertyLayout {
                    name: Arc::from(&*property.name),
                    values,
                    stride,
                }
            })
            .collect(),
    }
}

pub fn world_states(blocks: &BlockDefinitions, registries: &Registries) -> Compiled<WorldStates> {
    let providers = BTreeMap::new();
    let resolver = Resolver::without_tables(blocks, registries, 0, &[], &providers)?;
    Ok(resolver.world_states())
}

pub struct Resolver<'a> {
    blocks: &'a BlockDefinitions,
    pub tables: Arc<BlockTables>,
    registries: &'a Registries,
    tags: Tags<Block>,
    fluid_tags: Tags<Fluid>,
    biome_tags: Tags<Biome>,
    pub world_seed: i64,
    climate: &'a [BiomeClimate],
    block_state_providers: &'a BTreeMap<ResourceLocationBuf, DirectBlockStateProvider<Named>>,
    shape_masks: ShapeMasks,
}

fn state_mask(blocks: &BlockDefinitions, keep: impl Fn(&BlockStateData) -> bool) -> StateMask {
    let mut mask: FixedBitSet = blocks
        .states()
        .filter(|&id| keep(blocks.state(id)))
        .map(BlockStateId::index)
        .collect();
    mask.grow(blocks.state_count());
    Arc::new(mask)
}

fn flag_mask(blocks: &BlockDefinitions, flag: BlockStateFlags) -> StateMask {
    state_mask(blocks, |state| state.flags.contains(flag))
}

struct ShapeMasks {
    full_outline: StateMask,
    solid: StateMask,
    replaceable: StateMask,
    sturdy_face: [StateMask; 6],
    full_collision_face: [StateMask; 6],
}

impl ShapeMasks {
    fn new(blocks: &BlockDefinitions) -> Self {
        let mut facts: FxHashMap<u32, (bool, [bool; 6])> = FxHashMap::default();
        let mut fact = |shape: mcrs_minecraft_block::definition::ShapeId| {
            *facts.entry(shape.0).or_insert_with(|| {
                let voxels = VoxelShape::from_boxes(blocks.shape(shape));
                (
                    voxels.occludes_full_block(),
                    mcrs_minecraft_core::Direction::ALL
                        .map(|face| *voxels.face_mask(face) == FACE_MASK_FULL),
                )
            })
        };
        let count = blocks.state_count();
        let empty = || FixedBitSet::with_capacity(count);
        let mut full_outline = empty();
        let mut sturdy_face: [FixedBitSet; 6] = std::array::from_fn(|_| empty());
        let mut full_collision_face: [FixedBitSet; 6] = std::array::from_fn(|_| empty());
        for state_id in blocks.states() {
            let id = state_id.index();
            let state = blocks.state(state_id);
            let (selection_full, selection_faces) = fact(state.selection_shape);
            let (_, collision_faces) = fact(state.collision_shape);
            full_outline.set(id, selection_full);
            for face in 0..6 {
                sturdy_face[face].set(id, selection_faces[face] || collision_faces[face]);
                full_collision_face[face].set(id, collision_faces[face]);
            }
        }
        ShapeMasks {
            full_outline: Arc::new(full_outline),
            solid: flag_mask(blocks, BlockStateFlags::LEGACY_SOLID),
            replaceable: flag_mask(blocks, BlockStateFlags::REPLACEABLE),
            sturdy_face: sturdy_face.map(Arc::new),
            full_collision_face: full_collision_face.map(Arc::new),
        }
    }
}

impl<'a> Resolver<'a> {
    pub fn blocks(&self) -> &'a BlockDefinitions {
        self.blocks
    }

    pub(crate) fn spring_state(&self, state: &FluidState) -> Option<VoxelId> {
        let Some(mut fluid) = state.0 else {
            return Some(self.default_state_of(Block::Air.id()));
        };
        if fluid.source {
            fluid.level = mcrs_minecraft_block::definition::FluidState::FULL;
        }
        let name = Fluid::from_id(fluid.fluid)?.location().to_buf();
        let default = try_resolve_state(self.blocks, &BlockState::bare(name))?;
        let entry = self.blocks.owner(default)?;
        (0..entry.state_count)
            .filter_map(|offset| entry.state_at(offset))
            .find(|&id| self.blocks.state(id).fluid == Some(fluid))
            .map(|id| VoxelId::from(id.number()))
    }

    pub(crate) fn default_state_named(&self, state: &BlockState) -> Compiled<VoxelId> {
        let block = missing(self.blocks.id_of(state.name.as_str()), state_named(state))?;
        Ok(self.default_state_of(block))
    }

    pub(crate) fn waterlogged_pair(
        &self,
        block: Block,
        properties: &[(&str, &str)],
    ) -> Compiled<[VoxelId; 2]> {
        let dry = missing(
            state_of(self.blocks, block.id(), properties),
            block.as_static_str(),
        )?;
        let dry_id = missing(voxel_state(self.blocks, dry), block.as_static_str())?;
        let owner = missing(self.blocks.owner(dry_id), block.as_static_str())?;
        let wet = set(owner, dry_id, "waterlogged", "true")?;
        Ok([dry, VoxelId::from(wet.number())])
    }

    pub(crate) fn block_of_state(&self, state: VoxelId) -> Option<Id<Block>> {
        self.blocks.block_index(voxel_state(self.blocks, state)?)
    }

    pub(crate) fn block_named(&self, name: &str) -> Option<Id<Block>> {
        self.blocks.id_of(name)
    }

    pub(crate) fn climates(&self) -> Vec<BiomeClimate> {
        self.climate.to_vec()
    }

    pub(crate) fn block_state_provider(
        &self,
        name: &ResourceLocationBuf,
    ) -> Compiled<&'a DirectBlockStateProvider<Named>> {
        self.block_state_providers
            .get(name)
            .ok_or_else(|| FeatureCompileError::UnknownBlockStateProvider(name.clone()))
    }

    pub fn new(
        blocks: &'a BlockDefinitions,
        registries: &'a Registries,
        world_seed: i64,
        climate: &'a [BiomeClimate],
        block_state_providers: &'a BTreeMap<ResourceLocationBuf, DirectBlockStateProvider<Named>>,
    ) -> Compiled<Self> {
        let mut resolver = Self::without_tables(
            blocks,
            registries,
            world_seed,
            climate,
            block_state_providers,
        )?;
        resolver.tables = Arc::new(resolver.block_tables()?);
        Ok(resolver)
    }

    fn without_tables(
        blocks: &'a BlockDefinitions,
        registries: &'a Registries,
        world_seed: i64,
        climate: &'a [BiomeClimate],
        block_state_providers: &'a BTreeMap<ResourceLocationBuf, DirectBlockStateProvider<Named>>,
    ) -> Compiled<Self> {
        Ok(Resolver {
            block_state_providers,
            blocks,
            tables: Arc::new(BlockTables::default()),
            registries,
            tags: registries
                .tags::<Block>()
                .ok_or_else(|| unloaded_tags("minecraft:block"))?,
            fluid_tags: registries
                .tags::<Fluid>()
                .ok_or_else(|| unloaded_tags("minecraft:fluid"))?,
            biome_tags: registries
                .tags::<Biome>()
                .ok_or_else(|| unloaded_tags("minecraft:worldgen/biome"))?,
            world_seed,
            climate,
            shape_masks: ShapeMasks::new(blocks),
        })
    }

    fn block_tables(&self) -> Compiled<BlockTables> {
        let water = self.blocks.default_state_of(Block::Water.id());
        Ok(BlockTables {
            double_plants: double_plant_table(self.blocks),
            mossy_carpet: mossy_carpet_states(self)?,
            snowy: snowy_table(self.blocks),
            waterlogging: waterlogging(self.blocks, VoxelId::from(water.number())),
            vine: vine_states(self.blocks),
            mushroom_faces: mushroom_faces(self.blocks),
        })
    }

    fn world_states(&self) -> WorldStates {
        let water = self.states(StateQuery::Fluids(
            &named(Fluid::Water.location().into()),
            &StatePropertiesPredicate::ANY,
        ));
        let lava = self.states(StateQuery::Fluids(
            &named(Fluid::Lava.location().into()),
            &StatePropertiesPredicate::ANY,
        ));
        let block = |block: Block| block_mask(self, &[block]).unwrap_or_default();
        let water_source = self.state_mask(|state| {
            state
                .fluid
                .is_some_and(|f| f.source && f.fluid == Fluid::Water.id())
        });
        let mut freezable_water = (*block(Block::Water)).clone();
        freezable_water.intersect_with(&water_source);
        WorldStates {
            state_count: StateCount(self.blocks.state_count()),
            air: self.default_state_of(Block::Air.id()),
            cave_air: self.default_state_of(Block::CaveAir.id()),
            water: self.default_state_of(Block::Water.id()),
            lava: self.default_state_of(Block::Lava.id()),
            air_states: self.flag_mask(BlockStateFlags::IS_AIR),
            water_states: block(Block::Water),
            lava_states: block(Block::Lava),
            water_fluid: water.clone().unwrap_or_default(),
            water_source,
            freezable_water: Arc::new(freezable_water),
            lava_fluid: lava.clone().unwrap_or_default(),
            any_source_fluid: self.state_mask(|state| state.fluid.is_some_and(|f| f.source)),
            any_fluid: union_masks(&[&water.unwrap_or_default(), &lava.unwrap_or_default()]),
            replaceable: self.shape_masks.replaceable.clone(),
            solid: self.shape_masks.solid.clone(),
            solid_render: self.flag_mask(BlockStateFlags::IS_SOLID_RENDER),
            sturdy_up: self.flag_mask(BlockStateFlags::IS_COLLISION_SHAPE_FULL_BLOCK),
            center_down: Arc::new(face_support(self.blocks).center_down),
            empty_collision: self
                .state_mask(|state| self.blocks.shape(state.collision_shape).is_empty()),
            bedrock: block(Block::Bedrock),
            unrotated: union_masks(&[&block(Block::Fire), &block(Block::ChorusPlant)]),
            unmirrored: union_masks(&[
                &block(Block::Fire),
                &block(Block::ChorusPlant),
                &block(Block::Anvil),
                &block(Block::ChippedAnvil),
                &block(Block::DamagedAnvil),
            ]),
            has_block_entity: self.flag_mask(BlockStateFlags::HAS_BLOCK_ENTITY),
            block_of_state: self
                .blocks
                .states()
                .filter_map(|id| self.blocks.block_index(id))
                .collect(),
            layouts: self.blocks.blocks().iter().map(block_layout).collect(),
            fluid_states: self
                .blocks
                .states()
                .map(|id| fluid_state_number(self.blocks.state(id).fluid))
                .collect(),
        }
    }

    pub fn block_of(&self, block: Id<Block>) -> Compiled<&BlockEntry> {
        missing(self.blocks.entry(block), block.number())
    }

    pub fn resolve(&self, state: &BlockState) -> Compiled<VoxelId> {
        resolve_state(self, state)
    }

    pub fn mask(&self, query: StateQuery<'_>) -> Compiled<StateMask> {
        states_of(self, query)
    }

    pub fn tag_mask(&self, tag: TagKey<'static, Block>) -> Compiled<StateMask> {
        self.mask(StateQuery::Blocks(&block_tag(tag)))
    }

    pub fn fluid_tag_mask(
        &self,
        tag: TagKey<'static, Fluid>,
        state: &StatePropertiesPredicate,
    ) -> Compiled<StateMask> {
        let set = KeySet::Tag(tag.into());
        self.mask(StateQuery::Fluids(&set, state))
    }

    pub fn default_state_of(&self, block: Id<Block>) -> VoxelId {
        VoxelId::from(self.blocks.default_state_of(block).number())
    }

    pub fn state_mask(&self, keep: impl Fn(&BlockStateData) -> bool) -> StateMask {
        state_mask(self.blocks, keep)
    }

    pub fn freezing_biomes(&self) -> BiomeMask {
        let mut mask: FixedBitSet = (0..self.climate.len())
            .filter(|&slot| self.climate[slot].base_temperature < 0.15)
            .collect();
        mask.grow(self.climate.len());
        Arc::new(mask)
    }

    pub fn flag_mask(&self, flag: BlockStateFlags) -> StateMask {
        flag_mask(self.blocks, flag)
    }

    pub fn block_mask(&self, block: &ResourceLocationBuf) -> Compiled<StateMask> {
        self.mask(StateQuery::Block(block))
    }

    pub fn block_set_defaults(&self, set: &KeySet<Block>) -> Option<Vec<VoxelId>> {
        self.resolved(set)?
            .ids(&self.tags)
            .map(|id| {
                let entry = self.blocks.entry(id)?;
                Some(VoxelId::from(entry.default_state_id.number()))
            })
            .collect()
    }

    fn resolved<R: mcrs_minecraft_resource::Registered>(
        &self,
        set: &KeySet<R>,
    ) -> Option<IdSet<R>> {
        IdSet::resolve(set.clone(), self.registries).ok()
    }

    pub fn without_survive_rule(&self, trees: &TreeTables, state: VoxelId) -> Option<String> {
        let block = self.block_of_state(state)?;
        if trees.survive.contains_key(&block) {
            return None;
        }
        Some(self.blocks.entry(block)?.identifier.as_str().to_owned())
    }

    fn add_entry(mask: &mut FixedBitSet, entry: &BlockEntry) {
        let base = entry.base_state_id.number() as usize;
        mask.insert_range(base..base + entry.state_count as usize);
    }

    fn add_block(&self, mask: &mut FixedBitSet, id: &ResourceLocationBuf) -> Option<()> {
        let _: () = Self::add_entry(mask, self.blocks.block(id.as_str())?);
        Some(())
    }

    fn add_set(&self, mask: &mut FixedBitSet, set: &KeySet<Block>) -> Option<()> {
        for id in self.resolved(set)?.ids(&self.tags) {
            Self::add_entry(mask, self.blocks.entry(id)?);
        }
        Some(())
    }

    fn fluid_mask(
        &self,
        set: &KeySet<Fluid>,
        properties: &StatePropertiesPredicate,
    ) -> Option<StateMask> {
        let set = self.resolved(set)?;
        let empty =
            set.contains(&self.fluid_tags, Fluid::Empty.id()) && properties.matches_fluid(None);
        Some(self.state_mask(|state| match &state.fluid {
            None => empty,
            Some(fluid) => {
                set.contains(&self.fluid_tags, fluid.fluid) && properties.matches_fluid(Some(fluid))
            }
        }))
    }
}

impl BlockResolver for Resolver<'_> {
    fn state(&self, state: &BlockState) -> Option<VoxelId> {
        try_resolve_state(self.blocks, state).map(|id| VoxelId::from(id.number()))
    }

    fn states(&self, query: StateQuery<'_>) -> Option<StateMask> {
        let mut mask = FixedBitSet::with_capacity(self.blocks.state_count());
        match query {
            StateQuery::Blocks(set) => self.add_set(&mut mask, set)?,
            StateQuery::Names(names) => names
                .iter()
                .try_for_each(|name| self.add_block(&mut mask, name))?,
            StateQuery::Block(id) => self.add_block(&mut mask, id)?,
            StateQuery::BlockTag(tag) => self.add_set(
                &mut mask,
                &KeySet::Tag(TagKeyBuf::from_location(tag.clone())),
            )?,
            StateQuery::Fluids(set, properties) => return self.fluid_mask(set, properties),
            StateQuery::Solid => return Some(self.shape_masks.solid.clone()),
            StateQuery::Replaceable => return Some(self.shape_masks.replaceable.clone()),
            StateQuery::FullOutline => return Some(self.shape_masks.full_outline.clone()),
            StateQuery::SturdyFace(direction) => {
                return Some(self.shape_masks.sturdy_face[direction as usize].clone());
            }
            StateQuery::FullCollisionFace(direction) => {
                return Some(self.shape_masks.full_collision_face[direction as usize].clone());
            }
        }
        Some(Arc::new(mask))
    }

    fn biomes(&self, set: &KeySet<Biome>) -> Option<BiomeMask> {
        let set = self.resolved(set)?;
        let mut mask = FixedBitSet::with_capacity(self.climate.len());
        mask.extend(set.ids(&self.biome_tags).map(Id::index));
        Some(Arc::new(mask))
    }
}

fn named(location: ResourceLocationBuf) -> KeySet<Fluid> {
    KeySet::List(Box::new([ResourceKeyBuf::from_location(location)]))
}

pub(crate) fn block_tag(tag: TagKey<'static, Block>) -> KeySet<Block> {
    KeySet::Tag(tag.into())
}

fn unloaded_tags(registry: &str) -> FeatureCompileError {
    FeatureCompileError::UnknownBlockSet(format!("the tags of {registry} are not loaded"))
}

pub(crate) fn with_property<'a>(
    blocks: &'a BlockDefinitions,
    property: &'a str,
) -> impl Iterator<Item = (VoxelId, &'a PropertyValue)> + 'a {
    blocks.blocks().iter().flat_map(move |entry| {
        (0..entry.state_count).filter_map(move |offset| {
            let id = entry.state_at(offset)?;
            let value = entry.value_of(id, property)?;
            Some((VoxelId::from(id.number()), value))
        })
    })
}

pub(crate) fn state_of(
    blocks: &BlockDefinitions,
    block: Id<Block>,
    properties: &[(&str, &str)],
) -> Option<VoxelId> {
    let entry = blocks.entry(block)?;
    let mut id = entry.default_state_id;
    for (name, value) in properties {
        id = entry.with_text(id, name, value)?;
    }
    Some(VoxelId::from(id.number()))
}

pub(crate) struct FaceSupport {
    pub(crate) sturdy_up: FixedBitSet,
    pub(crate) any_up: FixedBitSet,
    pub(crate) center_down: FixedBitSet,
    pub(crate) center_up: FixedBitSet,
}

fn covers_center(mask: &FaceMask) -> bool {
    const LO: usize = FACE_RESOLUTION * 7 / 16;
    const HI: usize = FACE_RESOLUTION * 9 / 16;
    (LO..HI).all(|v| {
        (LO..HI).all(|u| {
            let bit = v * FACE_RESOLUTION + u;
            mask[bit >> 6] >> (bit & 63) & 1 == 1
        })
    })
}

pub(crate) fn face_support(blocks: &BlockDefinitions) -> FaceSupport {
    let mut answers: FxHashMap<u32, [bool; 4]> = FxHashMap::default();
    let mut out = FaceSupport {
        sturdy_up: empty_mask(blocks),
        any_up: empty_mask(blocks),
        center_down: empty_mask(blocks),
        center_up: empty_mask(blocks),
    };
    for state in blocks.states() {
        let shape = blocks.state(state).collision_shape;
        let answer = *answers.entry(shape.0).or_insert_with(|| {
            let voxels = VoxelShape::from_boxes(blocks.shape(shape));
            let up = voxels.face_mask(mcrs_minecraft_core::Direction::Up);
            [
                *up == FACE_MASK_FULL,
                *up != FACE_MASK_EMPTY,
                covers_center(voxels.face_mask(mcrs_minecraft_core::Direction::Down)),
                covers_center(up),
            ]
        });
        for (holds, mask) in answer.iter().zip([
            &mut out.sturdy_up,
            &mut out.any_up,
            &mut out.center_down,
            &mut out.center_up,
        ]) {
            if *holds {
                mask.insert(state.index());
            }
        }
    }
    out
}

pub(crate) fn empty_mask(blocks: &BlockDefinitions) -> FixedBitSet {
    FixedBitSet::with_capacity(blocks.state_count())
}

pub(crate) fn voxel_state(blocks: &BlockDefinitions, voxel: VoxelId) -> Option<BlockStateId> {
    BlockStateId::checked(voxel.0, blocks.state_count())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_registry_fixtures::biome_registry;
    use mcrs_minecraft_registry_fixtures::blocks;
    use mcrs_minecraft_worldgen_generator_fixtures::feature_programs::block_state_of;
    #[test]
    fn a_spring_places_its_fluid_state_as_the_fluid_blocks_level() {
        use mcrs_minecraft_block_predicate::fluid_state::FluidState;

        let registries = biome_registry(&["minecraft:plains"]).unwrap();
        let providers = std::collections::BTreeMap::new();
        let resolver = Resolver::new(&blocks().0, &registries, 0, &[], &providers)
            .expect("the corpus resolves");
        let resolver = &resolver;
        for (json, block, level) in [
            (
                r#"{"id":"minecraft:water","properties":{"level":"8","source":"true"}}"#,
                "water",
                "0",
            ),
            (
                r#"{"id":"minecraft:water","properties":{"level":"3","source":"true"}}"#,
                "water",
                "0",
            ),
            (
                r#"{"id":"minecraft:lava","properties":{"level":"3","source":"false"}}"#,
                "lava",
                "5",
            ),
            (
                r#"{"id":"minecraft:water","properties":{"level":"8","source":"false"}}"#,
                "water",
                "8",
            ),
        ] {
            let state: FluidState = serde_json::from_str(json).expect("a fluid state");
            assert_eq!(
                resolver.spring_state(&state),
                Some(
                    resolver
                        .resolve(&block_state_of(block, &[("level", level)]))
                        .expect("a corpus block state")
                ),
                "{json}"
            );
        }
    }
}
