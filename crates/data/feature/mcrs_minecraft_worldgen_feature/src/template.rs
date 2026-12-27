use mcrs_minecraft_data_value::data_value;
use std::collections::BTreeMap;
use std::io::Cursor;

use glam::{DVec3, IVec3};
use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_codec::text_entries;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_nbt::Nbt;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::nbt_compress::from_gzip_bytes;
use mcrs_minecraft_nbt_serde::{from_bytes_unnamed, from_tag};
use mcrs_minecraft_resource::InvalidResourceLocation;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_voxel::BoundingBox;
use serde::{Deserialize, Serialize};

use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags};
use mcrs_minecraft_block_entity::{
    JigsawFront, Joint, SavedBlockEntity, TrialSpawnerPhase, Undecodable,
};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::block_state::{
    BlockState as ProtoBlockState, try_resolve_state,
};
use mcrs_minecraft_core::{Mirror, Rotation, VERSION};
use mcrs_minecraft_entity::villager::VillagerData;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub size: [i32; 3],
    pub entities: Vec<TemplateEntity>,
    pub blocks: Vec<TemplateBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<Vec<PaletteState>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palettes: Option<Vec<Vec<PaletteState>>>,
    #[serde(rename = "DataVersion")]
    pub data_version: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateBlock {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nbt: Option<NbtCompound>,
    pub pos: [i32; 3],
    pub state: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateEntity {
    pub nbt: NbtCompound,
    #[serde(rename = "blockPos")]
    pub block_pos: [i32; 3],
    pub pos: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaletteState {
    pub id: ResourceLocationBuf,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "text_entries"
    )]
    pub properties: Option<BTreeMap<String, String>>,
}

impl std::fmt::Display for PaletteState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.id)?;
        if let Some(properties) = &self.properties {
            f.write_str("[")?;
            for (i, (k, v)) in properties.iter().enumerate() {
                if i > 0 {
                    f.write_str(",")?;
                }
                write!(f, "{k}={v}")?;
            }
            f.write_str("]")?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedState {
    pub id: VoxelId,
    pub full_block: bool,
    pub every_property_applies: bool,
    pub orientation: Option<(Direction, Direction)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrozenBlock {
    pub pos: [u16; 3],
    pub state: VoxelId,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrozenPalette {
    blocks: Box<[FrozenBlock]>,
    entities: Box<[SavedBlockEntity]>,
}

impl FrozenPalette {
    #[must_use]
    pub fn new(
        plain: impl IntoIterator<Item = FrozenBlock>,
        with_entity: impl IntoIterator<Item = (FrozenBlock, SavedBlockEntity)>,
    ) -> Self {
        let (tail, entities): (Vec<_>, Vec<_>) = with_entity.into_iter().unzip();
        Self {
            blocks: plain.into_iter().chain(tail).collect(),
            entities: entities.into_boxed_slice(),
        }
    }

    #[must_use]
    pub fn blocks(&self) -> &[FrozenBlock] {
        &self.blocks
    }

    pub fn iter(&self) -> impl Iterator<Item = (FrozenBlock, Option<&SavedBlockEntity>)> {
        let plain = self.blocks.len().saturating_sub(self.entities.len());
        let entities = std::iter::repeat_n(None, plain).chain(self.entities.iter().map(Some));
        self.blocks.iter().copied().zip(entities)
    }
}

fn frozen_block(pos: [u16; 3], resolved: &ResolvedState) -> FrozenBlock {
    FrozenBlock {
        pos,
        state: resolved.id,
    }
}

fn placed_compound(pos: [u16; 3], nbt: &NbtCompound) -> NbtCompound {
    let mut compound = nbt.clone();
    compound
        .child_tags
        .retain(|(key, _)| !matches!(key.as_str(), "x" | "y" | "z"));
    for (axis, at) in ["x", "y", "z"].into_iter().zip(pos) {
        compound.put_int(axis, i32::from(at));
    }
    compound
}

fn jigsaw_front(state: ResolvedState) -> JigsawFront {
    match state.orientation {
        Some((Direction::Up | Direction::Down, _)) => JigsawFront::Vertical,
        _ => JigsawFront::Horizontal,
    }
}

fn template_entity(
    report_as: Option<&ResourceLocationBuf>,
    pos: [u16; 3],
    resolved: &ResolvedState,
    nbt: &NbtCompound,
) -> SavedBlockEntity {
    let compound = placed_compound(pos, nbt);
    let front = jigsaw_front(*resolved);
    let (entity, reason) = match SavedBlockEntity::read(compound, |_| front) {
        Ok(entity) => {
            let unmodelled =
                entity.is_opaque() && entity.kind() != Some(BlockEntityType::StructureBlock);
            let reason = unmodelled.then(|| "its type is not modelled".to_owned());
            (entity, reason)
        }
        Err(undecodable) => {
            let Undecodable { error, kept } = *undecodable;
            (kept, Some(error.to_string()))
        }
    };
    if let Some((id, reason)) = report_as.zip(reason) {
        tracing::warn!(
            template = %id,
            ?pos,
            %reason,
            "a block entity of a template is kept as it was saved"
        );
    }
    entity
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrozenTemplate {
    pub size: [u16; 3],
    pub palettes: Vec<FrozenPalette>,
    pub entities: Vec<FrozenEntity>,
}

impl FrozenTemplate {
    pub fn empty() -> Self {
        FrozenTemplate {
            size: [0; 3],
            palettes: Vec::new(),
            entities: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrozenEntity {
    pub pos: [f64; 3],
    pub block_pos: [i32; 3],
    pub rotation: [f32; 2],
    pub kind: EntityKind,
}

#[data_value(registry = mcrs_minecraft_entity_type_key::entity_type_keys::EntityType, key = "id", only)]
#[derive(Debug, Clone, PartialEq)]
pub enum EntityKind {
    Allay,
    ArmorStand,
    Camel,
    Cat,
    Cow,
    Cushion,
    Hoglin,
    Horse,
    IronGolem,
    Pig,
    Piglin,
    PiglinBrute,
    Sheep,
    Villager {
        #[serde(rename = "VillagerData", default)]
        data: VillagerData,
    },
    ZombieVillager {
        #[serde(rename = "VillagerData", default)]
        data: VillagerData,
    },
}

#[data_value]
#[derive(Deserialize)]
struct EntityTag {
    #[serde(rename = "Rotation", default)]
    rotation: [f32; 2],
    #[serde(flatten)]
    kind: EntityKind,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JigsawBlock {
    pub pos: [u16; 3],
    pub front: Direction,
    pub top: Direction,
    pub joint: Joint,
    pub name: ResourceLocationBuf,
    pub pool: ResourceLocationBuf,
    pub target: ResourceLocationBuf,
    pub placement_priority: i32,
    pub selection_priority: i32,
    pub final_state: Option<VoxelId>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DataMarker {
    pub pos: [u16; 3],
    pub metadata: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateManifest {
    pub size: [u16; 3],
    pub jigsaws: Vec<Vec<JigsawBlock>>,
    pub markers: Vec<Vec<DataMarker>>,
}

impl TemplateManifest {
    pub fn empty() -> Self {
        TemplateManifest {
            size: [0; 3],
            jigsaws: Vec::new(),
            markers: Vec::new(),
        }
    }
}

pub fn data_markers(
    markers: &[DataMarker],
    position: IVec3,
    mirror: Mirror,
    rotation: Rotation,
    pivot: IVec3,
    clip: Option<BoundingBox>,
) -> impl Iterator<Item = (IVec3, &str)> + '_ {
    markers
        .iter()
        .map(move |marker| {
            let pos = IVec3::from(marker.pos.map(i32::from));
            (
                transform(pos, mirror, rotation, pivot) + position,
                marker.metadata.as_str(),
            )
        })
        .filter(move |(pos, _)| clip.is_none_or(|clip| clip.is_inside((*pos).into())))
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TemplateError {
    #[error("{id}: DataVersion {found}, expected {expected}")]
    DataVersion {
        id: ResourceLocationBuf,
        found: i32,
        expected: i32,
    },
    #[error("{id}: has both `palette` and `palettes`")]
    BothPalettes { id: ResourceLocationBuf },
    #[error("{id}: has neither `palette` nor `palettes`")]
    NoPalette { id: ResourceLocationBuf },
    #[error(
        "{id}: size {size:?} must be at least 1 on every axis and at most {}",
        u16::MAX
    )]
    Size {
        id: ResourceLocationBuf,
        size: [i32; 3],
    },
    #[error("{id}: palette {palette} has {len} entries, palette 0 has {expected}")]
    PaletteLength {
        id: ResourceLocationBuf,
        palette: usize,
        len: usize,
        expected: usize,
    },
    #[error("{id}: block {index} names palette entry {state} of {len}")]
    StateIndex {
        id: ResourceLocationBuf,
        index: usize,
        state: i32,
        len: usize,
    },
    #[error("{id}: block {index} at {pos:?} lies outside size {size:?}")]
    OutOfBounds {
        id: ResourceLocationBuf,
        index: usize,
        pos: [i32; 3],
        size: [u16; 3],
    },
    #[error("{id}: unknown block state {state}")]
    UnknownState {
        id: ResourceLocationBuf,
        state: String,
    },
    #[error("{id}: entity {index}: {what}")]
    Entity {
        id: ResourceLocationBuf,
        index: usize,
        what: String,
    },
}

fn orientation(name: &str) -> Option<(Direction, Direction)> {
    use Direction::{Down, East, North, South, Up, West};
    Some(match name {
        "down_east" => (Down, East),
        "down_north" => (Down, North),
        "down_south" => (Down, South),
        "down_west" => (Down, West),
        "up_east" => (Up, East),
        "up_north" => (Up, North),
        "up_south" => (Up, South),
        "up_west" => (Up, West),
        "west_up" => (West, Up),
        "east_up" => (East, Up),
        "north_up" => (North, Up),
        "south_up" => (South, Up),
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PaletteStateError {
    #[error(transparent)]
    Id(#[from] InvalidResourceLocation),
    #[error("`{text}` has no closing `]`")]
    Unterminated { text: String },
    #[error("`{text}`: `{pair}` is not `key=value`")]
    MalformedPair { text: String, pair: String },
    #[error("`{text}`: duplicate property `{key}`")]
    DuplicateProperty { text: String, key: String },
}

impl std::str::FromStr for PaletteState {
    type Err = PaletteStateError;

    fn from_str(text: &str) -> Result<PaletteState, PaletteStateError> {
        let text = text.trim();
        let (id, rest) = match text.split_once('[') {
            Some((id, rest)) => (id, Some(rest)),
            None => (text, None),
        };
        let id = ResourceLocationBuf::read(id.trim())?;
        let Some(rest) = rest else {
            return Ok(PaletteState {
                id,
                properties: None,
            });
        };
        let Some((inner, _)) = rest.split_once(']') else {
            return Err(PaletteStateError::Unterminated { text: text.into() });
        };
        let mut properties = BTreeMap::new();
        for pair in inner.split(',').map(str::trim).filter(|p| !p.is_empty()) {
            let Some((key, value)) = pair.split_once('=') else {
                return Err(PaletteStateError::MalformedPair {
                    text: text.into(),
                    pair: pair.into(),
                });
            };
            if properties
                .insert(key.trim().to_owned(), value.trim().to_owned())
                .is_some()
            {
                return Err(PaletteStateError::DuplicateProperty {
                    text: text.into(),
                    key: key.trim().into(),
                });
            }
        }
        Ok(PaletteState {
            id,
            properties: Some(properties),
        })
    }
}

impl Template {
    pub fn freeze(
        &self,
        id: &ResourceLocationBuf,
        resolve: &(impl Fn(&PaletteState) -> Option<ResolvedState> + ?Sized),
    ) -> Result<(FrozenTemplate, TemplateManifest), TemplateError> {
        let err_id = || id.clone();
        if self.data_version != VERSION.world_version {
            return Err(TemplateError::DataVersion {
                id: err_id(),
                found: self.data_version,
                expected: VERSION.world_version,
            });
        }
        let palettes = self.palette_list(id)?;
        let size = self.frozen_size(id)?;
        let Some(expected) = palettes.first().map(|palette| palette.len()) else {
            return Err(TemplateError::NoPalette { id: err_id() });
        };
        let mut resolved = Vec::with_capacity(palettes.len());
        for (index, palette) in palettes.iter().enumerate() {
            if palette.len() != expected {
                return Err(TemplateError::PaletteLength {
                    id: err_id(),
                    palette: index,
                    len: palette.len(),
                    expected,
                });
            }
            let states = palette
                .iter()
                .map(|state| {
                    resolve(state)
                        .map(|resolved| (state, resolved))
                        .ok_or_else(|| TemplateError::UnknownState {
                            id: err_id(),
                            state: state.to_string(),
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            resolved.push(states);
        }
        let mut blocks = self.frozen_positions(id, size, expected)?;
        blocks.sort_by_key(|&(pos, ..)| (pos[1], pos[0], pos[2]));

        let entities = self.frozen_entities(id)?;

        let mut frozen = Vec::with_capacity(palettes.len());
        let mut jigsaws = Vec::with_capacity(palettes.len());
        let mut markers = Vec::with_capacity(palettes.len());
        for states in &resolved {
            let mut full = Vec::new();
            let mut other = Vec::new();
            let mut with_nbt = Vec::new();
            for &(pos, state, nbt) in &blocks {
                let Some(&(entry, resolved)) = states.get(state) else {
                    continue;
                };
                match nbt {
                    Some(nbt) => with_nbt.push((pos, entry, resolved, nbt)),
                    None if resolved.full_block => full.push((pos, entry, resolved)),
                    None => other.push((pos, entry, resolved)),
                }
            }
            let report_as = frozen.is_empty().then_some(id);
            let mut palette_jigsaws = Vec::new();
            let mut palette_markers = Vec::new();
            let plain = full.iter().chain(&other);
            let ordered = plain
                .clone()
                .map(|&(pos, entry, resolved)| (pos, entry, resolved, None))
                .chain(
                    with_nbt
                        .iter()
                        .map(|&(pos, entry, resolved, nbt)| (pos, entry, resolved, Some(nbt))),
                );
            for (pos, entry, resolved, nbt) in ordered {
                if entry.id.as_str() == Block::StructureBlock.as_static_str() {
                    palette_markers.extend(nbt.and_then(|nbt| data_marker(pos, nbt)));
                } else if entry.id.as_str() == Block::Jigsaw.as_static_str() {
                    palette_jigsaws.extend(jigsaw_block(report_as, pos, resolved, nbt, resolve));
                }
            }
            let entities = with_nbt.iter().map(|&(pos, _, ref resolved, nbt)| {
                let entity = template_entity(report_as, pos, resolved, nbt);
                (frozen_block(pos, resolved), entity)
            });
            frozen.push(FrozenPalette::new(
                plain.map(|(pos, _, resolved)| frozen_block(*pos, resolved)),
                entities,
            ));
            jigsaws.push(palette_jigsaws);
            markers.push(palette_markers);
        }
        Ok((
            FrozenTemplate {
                size,
                palettes: frozen,
                entities,
            },
            TemplateManifest {
                size,
                jigsaws,
                markers,
            },
        ))
    }

    fn palette_list(
        &self,
        id: &ResourceLocationBuf,
    ) -> Result<Vec<&[PaletteState]>, TemplateError> {
        match (&self.palette, &self.palettes) {
            (Some(p), None) => Ok(vec![p.as_slice()]),
            (None, Some(ps)) if !ps.is_empty() => Ok(ps.iter().map(Vec::as_slice).collect()),
            (None, _) => Err(TemplateError::NoPalette { id: id.clone() }),
            (Some(_), Some(_)) => Err(TemplateError::BothPalettes { id: id.clone() }),
        }
    }

    fn frozen_size(&self, id: &ResourceLocationBuf) -> Result<[u16; 3], TemplateError> {
        let fits = |v: i32| (v >= 1 && v <= i32::from(u16::MAX)).then_some(v as u16);
        match self.size.map(fits) {
            [Some(x), Some(y), Some(z)] => Ok([x, y, z]),
            _ => Err(TemplateError::Size {
                id: id.clone(),
                size: self.size,
            }),
        }
    }

    fn frozen_positions(
        &self,
        id: &ResourceLocationBuf,
        size: [u16; 3],
        expected: usize,
    ) -> Result<Vec<([u16; 3], usize, Option<&NbtCompound>)>, TemplateError> {
        let mut blocks = Vec::with_capacity(self.blocks.len());
        for (index, block) in self.blocks.iter().enumerate() {
            let inside = |p: i32, size: u16| (p >= 0 && p < i32::from(size)).then_some(p as u16);
            let ([x, y, z], [size_x, size_y, size_z]) = (block.pos, size);
            let Some(pos) = inside(x, size_x)
                .zip(inside(y, size_y))
                .zip(inside(z, size_z))
            else {
                return Err(TemplateError::OutOfBounds {
                    id: id.clone(),
                    index,
                    pos: block.pos,
                    size,
                });
            };
            let state = usize::try_from(block.state)
                .ok()
                .filter(|&s| s < expected)
                .ok_or_else(|| TemplateError::StateIndex {
                    id: id.clone(),
                    index,
                    state: block.state,
                    len: expected,
                })?;
            blocks.push(([pos.0.0, pos.0.1, pos.1], state, block.nbt.as_ref()));
        }
        Ok(blocks)
    }

    fn frozen_entities(
        &self,
        id: &ResourceLocationBuf,
    ) -> Result<Vec<FrozenEntity>, TemplateError> {
        let mut entities = Vec::with_capacity(self.entities.len());
        for (index, entity) in self.entities.iter().enumerate() {
            let tag: EntityTag = Nbt::new(String::new(), entity.nbt.clone())
                .write_unnamed()
                .and_then(|bytes| from_bytes_unnamed(Cursor::new(bytes)))
                .map_err(|error| TemplateError::Entity {
                    id: id.clone(),
                    index,
                    what: error.to_string(),
                })?;
            entities.push(FrozenEntity {
                pos: entity.pos,
                block_pos: entity.block_pos,
                rotation: tag.rotation,
                kind: tag.kind,
            });
        }
        Ok(entities)
    }
}

fn data_marker(pos: [u16; 3], nbt: &NbtCompound) -> Option<DataMarker> {
    (nbt.get_string("mode") == Some("DATA")).then(|| DataMarker {
        pos,
        metadata: nbt.get_string("metadata").unwrap_or_default().to_owned(),
    })
}

#[derive(Deserialize)]
struct JigsawKeys {
    name: ResourceLocationBuf,
    pool: ResourceLocationBuf,
    target: ResourceLocationBuf,
    joint: Joint,
    placement_priority: i32,
    selection_priority: i32,
    final_state: String,
}

fn jigsaw_block(
    report_as: Option<&ResourceLocationBuf>,
    pos: [u16; 3],
    state: ResolvedState,
    nbt: Option<&NbtCompound>,
    resolve: impl Fn(&PaletteState) -> Option<ResolvedState>,
) -> Option<JigsawBlock> {
    let warn = |error: &str| {
        if let Some(id) = report_as {
            tracing::warn!(
                template = %id,
                kind = %BlockEntityType::Jigsaw.as_static_str(),
                ?pos,
                %error,
                "a jigsaw block of a template is not valid"
            );
        }
    };
    let Some(nbt) = nbt else {
        warn("it has no compound");
        return None;
    };
    let (front, top) = state.orientation?;
    let mut compound = placed_compound(pos, nbt);
    compound.child_tags.retain(|(key, _)| key != "components");
    compound.put_string("id", BlockEntityType::Jigsaw.as_static_str().to_owned());
    let entry = SavedBlockEntity::read(compound, |_| jigsaw_front(state))
        .unwrap_or_else(|undecodable| undecodable.kept);
    let keys = NbtTag::Compound(entry.client_data(TrialSpawnerPhase::Other));
    let keys: JigsawKeys = from_tag(keys).ok()?;
    let text = keys.final_state.as_str();
    let text = text.split_once('{').map_or(text, |(state, _)| state);
    let replacement = text.parse::<PaletteState>().ok().and_then(|state| {
        let resolved = resolve(&state).filter(|resolved| resolved.every_property_applies)?;
        Some((state, resolved.id))
    });
    let final_state = match replacement {
        Some((state, _)) if state.id.as_str() == Block::StructureVoid.as_static_str() => None,
        Some((_, id)) => Some(id),
        None => {
            warn(&format!(
                "`final_state` {:?} gives no block state",
                keys.final_state
            ));
            None
        }
    };
    Some(JigsawBlock {
        pos,
        front,
        top,
        joint: keys.joint,
        name: keys.name,
        pool: keys.pool,
        target: keys.target,
        placement_priority: keys.placement_priority,
        selection_priority: keys.selection_priority,
        final_state,
    })
}

pub fn transform(pos: IVec3, mirror: Mirror, rotation: Rotation, pivot: IVec3) -> IVec3 {
    let IVec3 { x, y, z } = match mirror {
        Mirror::None => pos,
        Mirror::LeftRight => IVec3::new(pos.x, pos.y, -pos.z),
        Mirror::FrontBack => IVec3::new(-pos.x, pos.y, pos.z),
    };
    let (px, pz) = (pivot.x, pivot.z);
    match rotation {
        Rotation::None => IVec3::new(x, y, z),
        Rotation::Counterclockwise90 => IVec3::new(px - pz + z, y, px + pz - x),
        Rotation::Clockwise90 => IVec3::new(px + pz - z, y, pz - px + x),
        Rotation::Clockwise180 => IVec3::new(px + px - x, y, pz + pz - z),
    }
}

pub fn transform_continuous(pos: DVec3, mirror: Mirror, rotation: Rotation, pivot: IVec3) -> DVec3 {
    let DVec3 { x, y, z } = match mirror {
        Mirror::None => pos,
        Mirror::LeftRight => DVec3::new(pos.x, pos.y, 1.0 - pos.z),
        Mirror::FrontBack => DVec3::new(1.0 - pos.x, pos.y, pos.z),
    };
    let (px, pz) = (f64::from(pivot.x), f64::from(pivot.z));
    match rotation {
        Rotation::None => DVec3::new(x, y, z),
        Rotation::Counterclockwise90 => DVec3::new(px - pz + z, y, px + pz + 1.0 - x),
        Rotation::Clockwise90 => DVec3::new(px + pz + 1.0 - z, y, pz - px + x),
        Rotation::Clockwise180 => DVec3::new(px + px + 1.0 - x, y, pz + pz + 1.0 - z),
    }
}

pub fn bounding_box(
    size: [u16; 3],
    position: IVec3,
    rotation: Rotation,
    mirror: Mirror,
    pivot: IVec3,
) -> BoundingBox {
    let far = IVec3::new(
        i32::from(size[0]) - 1,
        i32::from(size[1]) - 1,
        i32::from(size[2]) - 1,
    );
    let a = transform(IVec3::ZERO, mirror, rotation, pivot);
    let b = transform(far, mirror, rotation, pivot);
    BoundingBox::from_corners((a + position).into(), (b + position).into())
}

pub fn zero_position_with_transform(
    zero_pos: IVec3,
    mirror: Mirror,
    rotation: Rotation,
    size_x: i32,
    size_z: i32,
) -> IVec3 {
    let (size_x, size_z) = (size_x - 1, size_z - 1);
    let mirror_dx = if mirror == Mirror::FrontBack {
        size_x
    } else {
        0
    };
    let mirror_dz = if mirror == Mirror::LeftRight {
        size_z
    } else {
        0
    };
    let (dx, dz) = match rotation {
        Rotation::Counterclockwise90 => (mirror_dz, size_x - mirror_dx),
        Rotation::Clockwise90 => (size_z - mirror_dz, mirror_dx),
        Rotation::Clockwise180 => (size_x - mirror_dx, size_z - mirror_dz),
        Rotation::None => (mirror_dx, mirror_dz),
    };
    zero_pos + IVec3::new(dx, 0, dz)
}

pub use mcrs_minecraft_structure_piece::piece::Projection;

pub(crate) const DYNAMIC_SHAPE_BLOCKS: &[&str] = &[
    Block::MovingPiston.as_static_str(),
    Block::ShulkerBox.as_static_str(),
    Block::WhiteShulkerBox.as_static_str(),
    Block::OrangeShulkerBox.as_static_str(),
    Block::MagentaShulkerBox.as_static_str(),
    Block::LightBlueShulkerBox.as_static_str(),
    Block::YellowShulkerBox.as_static_str(),
    Block::LimeShulkerBox.as_static_str(),
    Block::PinkShulkerBox.as_static_str(),
    Block::GrayShulkerBox.as_static_str(),
    Block::LightGrayShulkerBox.as_static_str(),
    Block::CyanShulkerBox.as_static_str(),
    Block::PurpleShulkerBox.as_static_str(),
    Block::BlueShulkerBox.as_static_str(),
    Block::BrownShulkerBox.as_static_str(),
    Block::GreenShulkerBox.as_static_str(),
    Block::RedShulkerBox.as_static_str(),
    Block::BlackShulkerBox.as_static_str(),
    Block::Bamboo.as_static_str(),
    Block::Scaffolding.as_static_str(),
    Block::PowderSnow.as_static_str(),
    Block::Icicle.as_static_str(),
    Block::PointedDripstone.as_static_str(),
    Block::SulfurSpike.as_static_str(),
];

pub fn resolve_palette_state(
    blocks: &BlockDefinitions,
    state: &PaletteState,
) -> Option<ResolvedState> {
    let proto = ProtoBlockState {
        name: state.id.clone(),
        properties: state.properties.clone(),
    };
    let id = try_resolve_state(blocks, &proto)?;
    let full_block = blocks
        .state(id)
        .flags
        .contains(BlockStateFlags::IS_COLLISION_SHAPE_FULL_BLOCK)
        && !DYNAMIC_SHAPE_BLOCKS.contains(&state.id.as_str());
    let orientation = blocks
        .owner(id)
        .and_then(|block| block.value_of(id, "orientation"))
        .and_then(|value| orientation(&value.to_text()));
    let every_property_applies = blocks.owner(id).is_some_and(|block| {
        let mut stated = state.properties.iter().flatten();
        stated.all(|(property, value)| block.with_text(id, property, value) == Some(id))
    });
    Some(ResolvedState {
        id: VoxelId(id.number()),
        full_block,
        every_property_applies,
        orientation,
    })
}

#[derive(Debug, thiserror::Error)]
pub enum TemplateFileError {
    #[error(transparent)]
    Nbt(#[from] mcrs_minecraft_nbt::Error),
    #[error("DataVersion {found}, expected {expected}")]
    DataVersion { found: i32, expected: i32 },
}

pub fn decode_template(bytes: &[u8]) -> Result<Template, TemplateFileError> {
    let template: Template = from_gzip_bytes(bytes)?;
    if template.data_version != VERSION.world_version {
        return Err(TemplateFileError::DataVersion {
            found: template.data_version,
            expected: VERSION.world_version,
        });
    }
    Ok(template)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_resource::rl;
    use mcrs_voxel::BlockPos;

    fn state(id: &str, properties: &[(&str, &str)]) -> PaletteState {
        PaletteState {
            id: ResourceLocationBuf::read(id).unwrap(),
            properties: (!properties.is_empty()).then(|| {
                properties
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect()
            }),
        }
    }

    fn block(pos: [i32; 3], state: i32, nbt: Option<NbtCompound>) -> TemplateBlock {
        TemplateBlock { nbt, pos, state }
    }

    fn jigsaw_nbt(entries: &[(&str, NbtTag)]) -> NbtCompound {
        let mut nbt = NbtCompound::new();
        nbt.put_string("id", "minecraft:jigsaw".to_owned());
        for (k, v) in entries {
            nbt.put(k, v.clone());
        }
        nbt
    }

    fn s(text: &str) -> NbtTag {
        NbtTag::String(text.to_owned())
    }

    fn resolve(state: &PaletteState) -> Option<ResolvedState> {
        if state.id.path().is_empty() || state.id.path().starts_with("unknown") {
            return None;
        }
        let properties = state.properties.as_ref();
        if properties.is_some_and(|p| p.values().any(|v| v == "bogus")) {
            return None;
        }
        let id = state.id.as_str().len() + properties.map_or(0, BTreeMap::len);
        Some(ResolvedState {
            id: VoxelId(id as u16),
            full_block: state.id.path().ends_with("_planks"),
            every_property_applies: !properties.is_some_and(|p| p.values().any(|v| v == "odd")),
            orientation: properties
                .and_then(|p| p.get("orientation"))
                .and_then(|name| orientation(name)),
        })
    }

    fn template(palette: Vec<PaletteState>, blocks: Vec<TemplateBlock>) -> Template {
        Template {
            size: [2, 2, 2],
            entities: vec![],
            blocks,
            palette: Some(palette),
            palettes: None,
            data_version: VERSION.world_version,
        }
    }

    fn id() -> ResourceLocationBuf {
        rl!("minecraft:test").to_buf()
    }

    fn chest_nbt() -> NbtCompound {
        let mut nbt = NbtCompound::new();
        nbt.put_string("id", "minecraft:chest".to_owned());
        nbt
    }

    #[test]
    fn blocks_are_ordered_full_then_other_then_nbt_by_y_x_z() {
        let planks = state("minecraft:oak_planks", &[]);
        let torch = state("minecraft:torch", &[]);
        let chest = state("minecraft:chest", &[("facing", "north")]);
        let t = template(
            vec![planks, torch, chest],
            vec![
                block([1, 1, 1], 0, None),
                block([1, 0, 0], 2, Some(chest_nbt())),
                block([0, 0, 1], 1, None),
                block([1, 1, 0], 0, None),
                block([1, 0, 1], 0, None),
                block([0, 1, 0], 1, None),
                block([0, 1, 1], 0, None),
                block([0, 0, 0], 0, None),
            ],
        );
        let (frozen, manifest) = t.freeze(&id(), &resolve).unwrap();
        assert_eq!(frozen.size, [2, 2, 2]);
        assert_eq!(manifest.size, [2, 2, 2]);
        assert!(manifest.jigsaws == vec![vec![]]);
        let order: Vec<[u16; 3]> = frozen.palettes[0].blocks().iter().map(|b| b.pos).collect();
        assert_eq!(
            order,
            [
                [0, 0, 0],
                [1, 0, 1],
                [0, 1, 1],
                [1, 1, 0],
                [1, 1, 1],
                [0, 0, 1],
                [0, 1, 0],
                [1, 0, 0]
            ]
        );
        let last = frozen.palettes[0].iter().nth(7).and_then(|(_, nbt)| nbt);
        let mut saved = chest_nbt();
        for (axis, at) in [("x", 1), ("y", 0), ("z", 0)] {
            saved.put_int(axis, at);
        }
        assert_eq!(last.map(SavedBlockEntity::saved), Some(&saved));
        assert_eq!(
            frozen.palettes[0].blocks()[0].state,
            resolve(&state("minecraft:oak_planks", &[])).unwrap().id
        );
    }

    #[test]
    fn palettes_are_ordered_independently() {
        let t = Template {
            palette: None,
            palettes: Some(vec![
                vec![
                    state("minecraft:oak_planks", &[]),
                    state("minecraft:torch", &[]),
                ],
                vec![
                    state("minecraft:torch", &[]),
                    state("minecraft:oak_planks", &[]),
                ],
            ]),
            ..template(
                vec![],
                vec![block([0, 0, 0], 1, None), block([1, 0, 0], 0, None)],
            )
        };
        let (frozen, _) = t.freeze(&id(), &resolve).unwrap();
        let order = |p: usize| -> Vec<[u16; 3]> {
            frozen.palettes[p].blocks().iter().map(|b| b.pos).collect()
        };
        assert_eq!(order(0), [[1, 0, 0], [0, 0, 0]]);
        assert_eq!(order(1), [[0, 0, 0], [1, 0, 0]]);
    }

    #[test]
    fn jigsaw_defaults() {
        let t = template(
            vec![
                state("minecraft:jigsaw", &[("orientation", "north_up")]),
                state("minecraft:jigsaw", &[("orientation", "up_east")]),
            ],
            vec![
                block(
                    [0, 1, 0],
                    1,
                    Some(jigsaw_nbt(&[(
                        "final_state",
                        s("minecraft:structure_void"),
                    )])),
                ),
                block([0, 0, 0], 0, Some(jigsaw_nbt(&[]))),
                block(
                    [0, 0, 1],
                    0,
                    Some(jigsaw_nbt(&[
                        ("joint", s("loose")),
                        ("name", NbtTag::Int(1)),
                        ("pool", s("Pool")),
                        ("target", s("a b")),
                        ("placement_priority", NbtTag::List(Vec::new())),
                        ("selection_priority", s("7")),
                    ])),
                ),
                block(
                    [1, 0, 0],
                    0,
                    Some(jigsaw_nbt(&[
                        ("joint", s("rollable")),
                        ("name", s("minecraft:a")),
                        ("pool", s("minecraft:b")),
                        ("target", s("minecraft:c")),
                        ("placement_priority", NbtTag::Short(2)),
                        ("selection_priority", NbtTag::Long(3)),
                        (
                            "final_state",
                            s("minecraft:acacia_fence[east=false,north=false]]"),
                        ),
                    ])),
                ),
            ],
        );
        let (_, manifest) = t.freeze(&id(), &resolve).unwrap();
        let jigsaws = &manifest.jigsaws[0];
        assert_eq!(jigsaws.len(), 4);
        assert_eq!(
            jigsaws[1],
            JigsawBlock {
                pos: [0, 0, 1],
                ..jigsaws[0].clone()
            }
        );
        let empty = rl!("minecraft:empty").to_buf();
        assert_eq!(
            jigsaws[0],
            JigsawBlock {
                pos: [0, 0, 0],
                front: Direction::North,
                top: Direction::Up,
                joint: Joint::Aligned,
                name: empty.clone(),
                pool: empty.clone(),
                target: empty.clone(),
                placement_priority: 0,
                selection_priority: 0,
                final_state: Some(resolve(&state("minecraft:air", &[])).unwrap().id),
            }
        );
        assert_eq!(
            jigsaws[2],
            JigsawBlock {
                pos: [1, 0, 0],
                front: Direction::North,
                top: Direction::Up,
                joint: Joint::Rollable,
                name: rl!("minecraft:a").to_buf(),
                pool: rl!("minecraft:b").to_buf(),
                target: rl!("minecraft:c").to_buf(),
                placement_priority: 2,
                selection_priority: 3,
                final_state: Some(
                    resolve(&state(
                        "minecraft:acacia_fence",
                        &[("east", "false"), ("north", "false")]
                    ))
                    .unwrap()
                    .id
                ),
            }
        );
        assert_eq!(jigsaws[3].pos, [0, 1, 0]);
        assert_eq!(
            (jigsaws[3].front, jigsaws[3].top),
            (Direction::Up, Direction::East)
        );
        assert_eq!(jigsaws[3].joint, Joint::Rollable);
        assert_eq!(jigsaws[3].final_state, None);
    }

    #[test]
    fn each_error_is_named() {
        let planks = state("minecraft:oak_planks", &[]);
        let ok = template(vec![planks.clone()], vec![block([0, 0, 0], 0, None)]);
        let freeze = |t: &Template| t.freeze(&id(), &resolve).unwrap_err();

        for found in [VERSION.world_version + 1, VERSION.world_version - 1] {
            let t = Template {
                data_version: found,
                ..ok.clone()
            };
            assert_eq!(
                freeze(&t),
                TemplateError::DataVersion {
                    id: id(),
                    found,
                    expected: VERSION.world_version
                }
            );
        }

        let t = Template {
            palettes: Some(vec![vec![planks.clone()]]),
            ..ok.clone()
        };
        assert_eq!(freeze(&t), TemplateError::BothPalettes { id: id() });

        let t = Template {
            palette: None,
            ..ok.clone()
        };
        assert_eq!(freeze(&t), TemplateError::NoPalette { id: id() });
        let t = Template {
            palette: None,
            palettes: Some(vec![]),
            ..ok.clone()
        };
        assert_eq!(freeze(&t), TemplateError::NoPalette { id: id() });

        let t = Template {
            size: [2, 0, 2],
            ..ok.clone()
        };
        assert_eq!(
            freeze(&t),
            TemplateError::Size {
                id: id(),
                size: [2, 0, 2]
            }
        );
        let t = Template {
            size: [2, 2, 70000],
            ..ok.clone()
        };
        assert_eq!(
            freeze(&t),
            TemplateError::Size {
                id: id(),
                size: [2, 2, 70000]
            }
        );

        let t = Template {
            palette: None,
            palettes: Some(vec![vec![planks.clone()], vec![]]),
            ..ok.clone()
        };
        assert_eq!(
            freeze(&t),
            TemplateError::PaletteLength {
                id: id(),
                palette: 1,
                len: 0,
                expected: 1
            }
        );
    }

    #[test]
    fn each_block_error_is_named() {
        let ok = template(
            vec![state("minecraft:oak_planks", &[])],
            vec![block([0, 0, 0], 0, None)],
        );
        let freeze = |t: &Template| t.freeze(&id(), &resolve).unwrap_err();
        let t = Template {
            blocks: vec![block([0, 0, 0], 1, None)],
            ..ok.clone()
        };
        assert_eq!(
            freeze(&t),
            TemplateError::StateIndex {
                id: id(),
                index: 0,
                state: 1,
                len: 1
            }
        );
        let t = Template {
            blocks: vec![block([0, 0, 0], -1, None)],
            ..ok.clone()
        };
        assert_eq!(
            freeze(&t),
            TemplateError::StateIndex {
                id: id(),
                index: 0,
                state: -1,
                len: 1
            }
        );

        let t = Template {
            blocks: vec![block([0, 2, 0], 0, None)],
            ..ok.clone()
        };
        assert_eq!(
            freeze(&t),
            TemplateError::OutOfBounds {
                id: id(),
                index: 0,
                pos: [0, 2, 0],
                size: [2, 2, 2]
            }
        );

        let t = template(
            vec![state("minecraft:unknown_block", &[("lit", "true")])],
            vec![block([0, 0, 0], 0, None)],
        );
        assert_eq!(
            freeze(&t),
            TemplateError::UnknownState {
                id: id(),
                state: "minecraft:unknown_block[lit=true]".into()
            }
        );
    }

    #[test]
    fn no_jigsaw_compound_fails_the_template() {
        let jigsaw = state("minecraft:jigsaw", &[("orientation", "north_up")]);
        let id_of = |text: &str| resolve(&state(text, &[])).unwrap().id;
        let air = Some(id_of("minecraft:air"));
        let cases = [
            ("minecraft:stone", Some(id_of("minecraft:stone"))),
            ("minecraft:stone{a:1}", Some(id_of("minecraft:stone"))),
            ("minecraft:structure_void", None),
            ("", None),
            ("Stone", None),
            ("minecraft:stone[lit", None),
            ("minecraft:unknown_block", None),
            ("minecraft:stone[lit=bogus]", None),
            ("minecraft:stone[lit=odd]", None),
        ]
        .map(|(text, want)| (Some(jigsaw_nbt(&[("final_state", s(text))])), Some(want)));
        let mut wrong_id = jigsaw_nbt(&[("final_state", NbtTag::Int(1))]);
        wrong_id.put_string("id", "minecraft:test".to_owned());
        wrong_id.put("components", NbtTag::Int(5));
        for (nbt, want) in cases
            .into_iter()
            .chain([(Some(wrong_id), Some(air)), (None, None)])
        {
            let t = template(vec![jigsaw.clone()], vec![block([0, 0, 0], 0, nbt.clone())]);
            let (_, manifest) = t.freeze(&id(), &resolve).unwrap();
            let got = manifest.jigsaws[0].first().map(|block| block.final_state);
            assert_eq!(got, want, "{nbt:?}");
        }
    }

    #[test]
    fn a_jigsaw_reads_its_keys_as_the_block_entity_loads_them() {
        let t = template(
            vec![state("minecraft:jigsaw", &[("orientation", "north_up")])],
            vec![block(
                [0, 0, 0],
                0,
                Some(jigsaw_nbt(&[
                    ("name", s("a")),
                    ("placement_priority", NbtTag::Float(-0.5)),
                    ("selection_priority", NbtTag::Double(1.5)),
                ])),
            )],
        );
        let (_, manifest) = t.freeze(&id(), &resolve).unwrap();
        let block = &manifest.jigsaws[0][0];
        assert_eq!(block.name, rl!("minecraft:a").to_buf());
        assert_eq!(
            (block.placement_priority, block.selection_priority),
            (-1, 1)
        );
    }

    fn structure_block(pos: [i32; 3], entries: &[(&str, NbtTag)]) -> TemplateBlock {
        let mut nbt = jigsaw_nbt(entries);
        nbt.put("id", NbtTag::String("minecraft:structure_block".to_owned()));
        block(pos, 0, Some(nbt))
    }

    #[test]
    fn data_markers_keep_block_order_per_palette_and_skip_other_modes() {
        let t = Template {
            palette: None,
            palettes: Some(vec![
                vec![
                    state("minecraft:structure_block", &[("mode", "data")]),
                    state("minecraft:oak_planks", &[]),
                ],
                vec![
                    state("minecraft:stone", &[]),
                    state("minecraft:oak_planks", &[]),
                ],
            ]),
            ..template(
                vec![],
                vec![
                    structure_block([1, 1, 0], &[("mode", s("DATA")), ("metadata", s("chest"))]),
                    structure_block([0, 0, 1], &[("mode", s("SAVE"))]),
                    structure_block([0, 0, 0], &[("mode", s("DATA"))]),
                    block([1, 0, 0], 1, None),
                ],
            )
        };
        let (_, manifest) = t.freeze(&id(), &resolve).unwrap();
        assert_eq!(
            manifest.markers,
            vec![
                vec![
                    DataMarker {
                        pos: [0, 0, 0],
                        metadata: String::new(),
                    },
                    DataMarker {
                        pos: [1, 1, 0],
                        metadata: "chest".into(),
                    },
                ],
                vec![],
            ]
        );

        let markers: Vec<_> = data_markers(
            &manifest.markers[0],
            IVec3::new(10, 20, 30),
            Mirror::None,
            Rotation::Clockwise90,
            IVec3::ZERO,
            None,
        )
        .collect();
        assert_eq!(
            markers,
            [
                (IVec3::new(10, 20, 30), ""),
                (IVec3::new(10, 21, 31), "chest")
            ]
        );
        let clipped: Vec<_> = data_markers(
            &manifest.markers[0],
            IVec3::new(10, 20, 30),
            Mirror::None,
            Rotation::Clockwise90,
            IVec3::ZERO,
            Some(BoundingBox::from_corners(
                BlockPos::new(10, 21, 31),
                BlockPos::new(10, 21, 31),
            )),
        )
        .collect();
        assert_eq!(clipped, [(IVec3::new(10, 21, 31), "chest")]);

        for entries in [
            &[][..],
            &[("mode", s("data"))],
            &[("mode", NbtTag::Int(2)), ("metadata", NbtTag::Int(3))],
        ] {
            let t = template(
                vec![state("minecraft:structure_block", &[])],
                vec![structure_block([0, 0, 0], entries)],
            );
            let (_, manifest) = t.freeze(&id(), &resolve).unwrap();
            assert_eq!(manifest.markers, [[]], "{entries:?}");
        }
    }

    fn entity(nbt: NbtCompound) -> TemplateEntity {
        TemplateEntity {
            nbt,
            block_pos: [1, 0, 2],
            pos: [1.5, 0.0, 2.5],
        }
    }

    #[test]
    fn entities_freeze_into_typed_kinds() {
        let villager = jigsaw_nbt(&[
            ("id", s("minecraft:villager")),
            (
                "Rotation",
                NbtTag::List(vec![NbtTag::Float(90.0), NbtTag::Float(-5.0)]),
            ),
            ("Health", NbtTag::Float(20.0)),
            (
                "VillagerData",
                NbtTag::Compound(jigsaw_nbt(&[
                    ("profession", s("minecraft:cleric")),
                    ("level", NbtTag::Int(2)),
                ])),
            ),
        ]);
        let camel = jigsaw_nbt(&[("id", s("minecraft:camel"))]);
        let t = Template {
            entities: vec![entity(villager), entity(camel)],
            ..template(
                vec![state("minecraft:oak_planks", &[])],
                vec![block([0, 0, 0], 0, None)],
            )
        };
        let (frozen, _) = t.freeze(&id(), &resolve).unwrap();
        assert_eq!(
            frozen.entities,
            [
                FrozenEntity {
                    pos: [1.5, 0.0, 2.5],
                    block_pos: [1, 0, 2],
                    rotation: [90.0, -5.0],
                    kind: EntityKind::Villager {
                        data: VillagerData::new(
                            mcrs_minecraft_entity_data_key::villager_type_keys::VillagerType::Plains,
                            mcrs_minecraft_entity_data_key::villager_profession_keys::VillagerProfession::Cleric,
                            2,
                        ),
                    },
                },
                FrozenEntity {
                    pos: [1.5, 0.0, 2.5],
                    block_pos: [1, 0, 2],
                    rotation: [0.0, 0.0],
                    kind: EntityKind::Camel,
                },
            ]
        );

        let t = Template {
            entities: vec![entity(jigsaw_nbt(&[("id", s("minecraft:witch"))]))],
            ..t
        };
        assert!(matches!(
            t.freeze(&id(), &resolve).unwrap_err(),
            TemplateError::Entity { index: 0, .. }
        ));
    }

    #[test]
    fn final_state_grammar() {
        let parsed = " minecraft:stone [ a = 1 , b = two ] ] trailing"
            .parse::<PaletteState>()
            .unwrap();
        assert_eq!(
            parsed,
            state("minecraft:stone", &[("a", "1"), ("b", "two")])
        );
        assert_eq!(
            "minecraft:stone[]".parse::<PaletteState>().unwrap(),
            PaletteState {
                id: rl!("minecraft:stone").to_buf(),
                properties: Some(BTreeMap::new())
            }
        );
        assert!("minecraft:stone[a=1,a=2]".parse::<PaletteState>().is_err());
        assert!("minecraft:stone[a]".parse::<PaletteState>().is_err());
        assert!("Stone".parse::<PaletteState>().is_err());
        assert_eq!(
            "stone".parse::<PaletteState>().unwrap().id,
            rl!("minecraft:stone")
        );
    }

    #[test]
    fn transform_mirrors_before_it_rotates() {
        let pos = IVec3::new(3, 5, 7);
        let pivot = IVec3::new(2, 0, 4);
        let at = |mirror, rotation| transform(pos, mirror, rotation, pivot);
        assert_eq!(at(Mirror::None, Rotation::None), pos);
        assert_eq!(
            at(Mirror::None, Rotation::Counterclockwise90),
            IVec3::new(2 - 4 + 7, 5, 2 + 4 - 3)
        );
        assert_eq!(
            at(Mirror::None, Rotation::Clockwise90),
            IVec3::new(2 + 4 - 7, 5, 4 - 2 + 3)
        );
        assert_eq!(
            at(Mirror::None, Rotation::Clockwise180),
            IVec3::new(4 - 3, 5, 8 - 7)
        );
        assert_eq!(at(Mirror::LeftRight, Rotation::None), IVec3::new(3, 5, -7));
        assert_eq!(at(Mirror::FrontBack, Rotation::None), IVec3::new(-3, 5, 7));
        assert_eq!(
            at(Mirror::LeftRight, Rotation::Clockwise90),
            IVec3::new(2 + 4 + 7, 5, 4 - 2 + 3)
        );
        assert_eq!(
            at(Mirror::FrontBack, Rotation::Counterclockwise90),
            IVec3::new(2 - 4 + 7, 5, 2 + 4 + 3)
        );
        assert_eq!(
            at(Mirror::FrontBack, Rotation::Clockwise180),
            IVec3::new(4 + 3, 5, 8 - 7)
        );
    }

    #[test]
    fn bounding_box_covers_the_rotated_footprint() {
        let at = IVec3::new(10, 20, 30);
        let boxed = |r| bounding_box([3, 4, 5], at, r, Mirror::None, IVec3::ZERO);
        assert_eq!(
            boxed(Rotation::None),
            BoundingBox {
                min: (at).into(),
                max: (at + IVec3::new(2, 3, 4)).into()
            }
        );
        assert_eq!(
            boxed(Rotation::Clockwise90),
            BoundingBox {
                min: (at + IVec3::new(-4, 0, 0)).into(),
                max: (at + IVec3::new(0, 3, 2)).into()
            }
        );
        assert_eq!(
            boxed(Rotation::Counterclockwise90),
            BoundingBox {
                min: (at + IVec3::new(0, 0, -2)).into(),
                max: (at + IVec3::new(4, 3, 0)).into()
            }
        );
        assert_eq!(
            boxed(Rotation::Clockwise180),
            BoundingBox {
                min: (at + IVec3::new(-2, 0, -4)).into(),
                max: (at + IVec3::new(0, 3, 0)).into()
            }
        );
        let pivot = IVec3::new(1, 0, 2);
        assert_eq!(
            bounding_box(
                [3, 4, 5],
                at,
                Rotation::Clockwise90,
                Mirror::FrontBack,
                pivot
            ),
            BoundingBox {
                min: (at + IVec3::new(-1, 0, -1)).into(),
                max: (at + IVec3::new(3, 3, 1)).into()
            }
        );
        assert_eq!(
            bounding_box(
                [3, 4, 5],
                at,
                Rotation::None,
                Mirror::LeftRight,
                IVec3::ZERO
            ),
            BoundingBox {
                min: (at + IVec3::new(0, 0, -4)).into(),
                max: (at + IVec3::new(2, 3, 0)).into()
            }
        );
    }

    #[test]
    fn the_zero_position_keeps_the_box_minimum_where_the_piece_was() {
        let zero = IVec3::new(-5, 3, 11);
        let (size_x, size_z) = (3, 5);
        let shift = |m, r| zero_position_with_transform(zero, m, r, size_x, size_z) - zero;
        assert_eq!(shift(Mirror::None, Rotation::None), IVec3::ZERO);
        assert_eq!(
            shift(Mirror::FrontBack, Rotation::None),
            IVec3::new(2, 0, 0)
        );
        assert_eq!(
            shift(Mirror::LeftRight, Rotation::None),
            IVec3::new(0, 0, 4)
        );
        assert_eq!(
            shift(Mirror::None, Rotation::Clockwise90),
            IVec3::new(4, 0, 0)
        );
        assert_eq!(shift(Mirror::LeftRight, Rotation::Clockwise90), IVec3::ZERO);
        assert_eq!(
            shift(Mirror::None, Rotation::Counterclockwise90),
            IVec3::new(0, 0, 2)
        );
        assert_eq!(
            shift(Mirror::FrontBack, Rotation::Counterclockwise90),
            IVec3::ZERO
        );
        assert_eq!(
            shift(Mirror::None, Rotation::Clockwise180),
            IVec3::new(2, 0, 4)
        );
        assert_eq!(
            shift(Mirror::LeftRight, Rotation::Clockwise180),
            IVec3::new(2, 0, 0)
        );
        for mirror in Mirror::ALL {
            for rotation in Rotation::ALL {
                let position = zero_position_with_transform(zero, mirror, rotation, size_x, size_z);
                let bounds = bounding_box([3, 4, 5], position, rotation, mirror, IVec3::ZERO);
                assert_eq!(bounds.min, BlockPos::from(zero), "{mirror:?} {rotation:?}");
            }
        }
    }
}
