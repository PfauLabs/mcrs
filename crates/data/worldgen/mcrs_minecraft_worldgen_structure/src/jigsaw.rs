use mcrs_minecraft_resource::ResourceLocationBuf;
use std::collections::{BTreeMap, VecDeque};
use std::sync::LazyLock;

use crate::JigsawConfig;
use crate::PoolAlias;
use crate::piece_box::PieceBox;
use glam::IVec3;
use mcrs_minecraft_block_entity::{EMPTY_LABEL, Joint};
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_core::HeightmapName;
use mcrs_minecraft_core::{Mirror, Rotation};
use mcrs_minecraft_random::legacy::LegacyRandom;
use mcrs_minecraft_random::{Random, block_pos_seed, shuffle, shuffled};
use mcrs_minecraft_value_provider::pick_weighted_by;
use mcrs_minecraft_worldgen_feature::template::{
    FinalState, JigsawBlock, Projection, bounding_box, transform,
};
use mcrs_voxel::{BlockPos, BoundingBox};

use super::frozen::{ElementId, FrozenElement, FrozenPool, FrozenStructures, PoolId};
use super::orient::random_rotation;
use super::piece::JigsawPiece;
use super::site::{CentrePiece, Context, Site, SiteWorld, Stub};
use mcrs_minecraft_structure_piece::piece::Junction;

const EXPANSION_HACK_MAX_HEIGHT: i32 = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
struct FreeSpace {
    bounds: BoundingBox,
    holes: Vec<BoundingBox>,
}

impl FreeSpace {
    fn fits(&self, candidate: &PieceBox) -> bool {
        let candidate = candidate.block_box();
        self.bounds.contains(candidate) && !self.holes.iter().any(|hole| hole.intersects(candidate))
    }
}

struct Pending {
    piece: usize,
    space: usize,
    depth: i32,
}

#[derive(Default)]
struct PriorityQueue(BTreeMap<i32, VecDeque<Pending>>);

impl PriorityQueue {
    fn push(&mut self, priority: i32, pending: Pending) {
        self.0.entry(priority).or_default().push_back(pending);
    }

    fn pop(&mut self) -> Option<Pending> {
        let mut highest = self.0.last_entry()?;
        let next = highest.get_mut().pop_front();
        if highest.get().is_empty() {
            highest.remove();
        }
        next
    }
}

struct Assembly<'a, W> {
    frozen: &'a FrozenStructures,
    config: &'a JigsawConfig,
    aliases: &'a BTreeMap<ResourceLocationBuf, PoolId>,
    world: &'a mut W,
    rng: LegacyRandom,
    pieces: Vec<JigsawPiece>,
    spaces: Vec<FreeSpace>,
    queue: PriorityQueue,
}

pub(crate) fn layout(
    ctx: &mut Context<'_, impl SiteWorld>,
    config: &JigsawConfig,
    site: Site,
) -> Vec<JigsawPiece> {
    let frozen = ctx.frozen;
    let (accessor_min_y, accessor_height) = (ctx.accessor_min_y, ctx.accessor_height);
    let Stub::Jigsaw { centre, aliases } = site.stub else {
        return Vec::new();
    };
    let Some(projection) = frozen
        .element(centre.element)
        .and_then(FrozenElement::projection)
    else {
        return Vec::new();
    };
    let centre_piece = JigsawPiece {
        element: centre.element,
        position: centre.position,
        rotation: centre.rotation,
        bounds: centre.bounds,
        projection,
        ground_level_delta: centre.ground_level_delta,
        junctions: Vec::new(),
    };

    let reach = &config.max_distance_from_center;
    let padding = &config.dimension_padding;
    let c = site.position;
    let bounds = BoundingBox {
        min: BlockPos::new(
            c.x - reach.horizontal(),
            (c.y - reach.vertical()).max(accessor_min_y + padding.bottom()),
            c.z - reach.horizontal(),
        ),
        max: BlockPos::new(
            c.x + reach.horizontal(),
            (c.y + reach.vertical()).min(accessor_min_y + accessor_height - 1 - padding.top()),
            c.z + reach.horizontal(),
        ),
    };
    let mut assembly = Assembly {
        frozen,
        config,
        aliases: &aliases,
        world: &mut *ctx.world,
        rng: site.rng,
        pieces: vec![centre_piece],
        spaces: vec![FreeSpace {
            bounds,
            holes: vec![centre.bounds.block_box()],
        }],
        queue: PriorityQueue::default(),
    };
    if config.size.0 > 0 {
        assembly.attach_children(0, 0, 0);
        while let Some(pending) = assembly.queue.pop() {
            assembly.attach_children(pending.piece, pending.space, pending.depth);
        }
    }
    assembly.pieces
}

fn pool_is_usable(pool: &FrozenPool) -> bool {
    !pool.expanded.is_empty()
        || pool.id == mcrs_minecraft_worldgen_feature::template_pool_keys::EMPTY.location()
}

fn can_attach(source: &PlacedJigsaw<'_>, target: &PlacedJigsaw<'_>) -> bool {
    source.front == target.front.opposite()
        && (source.block.joint == Joint::Rollable || source.top == target.top)
        && target
            .name()
            .is_none_or(|name| source.block.target == *name)
}

impl<W: SiteWorld> Assembly<'_, W> {
    fn pool(&self, name: &ResourceLocationBuf) -> Option<PoolId> {
        self.aliases
            .get(name)
            .copied()
            .or_else(|| self.frozen.pool_id(name))
    }

    fn expansion_of(
        &self,
        candidate: ElementId,
        rotation: Rotation,
        jigsaws: &[PlacedJigsaw<'_>],
    ) -> i32 {
        if !self.config.use_expansion_hack {
            return 0;
        }
        let Some(hack_box) = element_bounds(self.frozen, candidate, IVec3::ZERO, rotation) else {
            return 0;
        };
        if hack_box.height() > EXPANSION_HACK_MAX_HEIGHT {
            return 0;
        }
        jigsaws
            .iter()
            .map(|jigsaw| {
                if !hack_box
                    .block_box()
                    .is_inside((jigsaw.pos + jigsaw.front.normal()).into())
                {
                    return 0;
                }
                let Some(pool) = self
                    .pool(&jigsaw.block.pool)
                    .and_then(|pool| self.frozen.pool(pool))
                else {
                    return 0;
                };
                self.frozen
                    .pool(pool.fallback)
                    .map_or(pool.max_size, |fallback| {
                        pool.max_size.max(fallback.max_size)
                    })
            })
            .max()
            .unwrap_or(0)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "random draws keep the reference's order"
    )]
    #[expect(
        clippy::excessive_nesting,
        reason = "random draws keep the reference's order"
    )]
    fn attach_children(&mut self, source: usize, space: usize, depth: i32) {
        let frozen = self.frozen;
        let size = self.config.size.0;
        let Some(source_piece) = self.pieces.get(source) else {
            return;
        };
        let (source_element, source_position, source_rotation) = (
            source_piece.element,
            source_piece.position,
            source_piece.rotation,
        );
        let source_projection = source_piece.projection;
        let source_rigid = source_projection == Projection::Rigid;
        let source_bounds = source_piece.bounds;
        let source_box_y = source_bounds.min.y;
        let source_ground_level_delta = source_piece.ground_level_delta;
        let mut interior: Option<usize> = None;

        let source_jigsaws = shuffled_jigsaws(
            frozen,
            source_element,
            source_position,
            source_rotation,
            &mut self.rng,
        );
        for source_jigsaw in &source_jigsaws {
            let front = source_jigsaw.front;
            let source_jigsaw_pos = source_jigsaw.pos;
            let target_jigsaw_pos = source_jigsaw_pos + front.normal();
            let source_jigsaw_local_y = source_jigsaw_pos.y - source_box_y;
            let mut base_height: Option<i32> = None;
            let Some(pool) = self
                .pool(&source_jigsaw.block.pool)
                .and_then(|pool| frozen.pool(pool))
            else {
                continue;
            };
            if !pool_is_usable(pool) {
                continue;
            }
            let Some(fallback) = frozen.pool(pool.fallback) else {
                continue;
            };
            if !pool_is_usable(fallback) {
                continue;
            }
            let children_space = if source_bounds
                .block_box()
                .is_inside(target_jigsaw_pos.into())
            {
                *interior.get_or_insert_with(|| {
                    self.spaces.push(FreeSpace {
                        bounds: source_bounds.block_box(),
                        holes: Vec::new(),
                    });
                    self.spaces.len() - 1
                })
            } else {
                space
            };

            let mut candidates = Vec::new();
            if depth != size {
                candidates.extend(shuffled(&pool.expanded, &mut self.rng));
            }
            candidates.extend(shuffled(&fallback.expanded, &mut self.rng));
            let placement_priority = source_jigsaw.block.placement_priority;

            'candidates: for candidate in candidates {
                let Some(target_projection) = frozen
                    .element(candidate)
                    .and_then(FrozenElement::projection)
                else {
                    break;
                };
                let target_rigid = target_projection == Projection::Rigid;
                let mut rotations = Rotation::ALL;
                shuffle(&mut rotations, &mut self.rng);
                for target_rotation in rotations {
                    let target_jigsaws = shuffled_jigsaws(
                        frozen,
                        candidate,
                        IVec3::ZERO,
                        target_rotation,
                        &mut self.rng,
                    );
                    let expand_to = self.expansion_of(candidate, target_rotation, &target_jigsaws);
                    for target_jigsaw in &target_jigsaws {
                        if !can_attach(source_jigsaw, target_jigsaw) {
                            continue;
                        }
                        let target_jigsaw_local = target_jigsaw.pos;
                        let raw_target_box_pos = target_jigsaw_pos - target_jigsaw_local;
                        let Some(raw_target_bounds) =
                            element_bounds(frozen, candidate, raw_target_box_pos, target_rotation)
                        else {
                            continue;
                        };
                        let target_jigsaw_local_y = target_jigsaw_local.y;
                        let delta_y =
                            source_jigsaw_local_y - target_jigsaw_local_y + front.normal().y;
                        let target_box_y = if source_rigid && target_rigid {
                            source_box_y + delta_y
                        } else {
                            self.surface_at(&mut base_height, source_jigsaw_pos)
                                - target_jigsaw_local_y
                        };
                        let lift = IVec3::new(0, target_box_y - raw_target_bounds.min.y, 0);
                        let mut target_bounds = raw_target_bounds.moved(lift);
                        let target_box_pos = raw_target_box_pos + lift;
                        if expand_to > 0 {
                            let new_size =
                                (expand_to + 1).max(target_bounds.max.y - target_bounds.min.y);
                            target_bounds = target_bounds.with_height(new_size + 1);
                        }
                        let Some(free) = self.spaces.get_mut(children_space) else {
                            continue;
                        };
                        if !free.fits(&target_bounds) {
                            continue;
                        }
                        free.holes.push(target_bounds.block_box());

                        let target_ground_level_delta = if target_rigid {
                            source_ground_level_delta - delta_y
                        } else {
                            1
                        };
                        let junction_y = if source_rigid {
                            source_box_y + source_jigsaw_local_y
                        } else if target_rigid {
                            target_box_y + target_jigsaw_local_y
                        } else {
                            self.surface_at(&mut base_height, source_jigsaw_pos) + delta_y / 2
                        };
                        if let Some(source_piece) = self.pieces.get_mut(source) {
                            source_piece.junctions.push(Junction {
                                source_x: target_jigsaw_pos.x,
                                source_ground_y: junction_y - source_jigsaw_local_y
                                    + source_ground_level_delta,
                                source_z: target_jigsaw_pos.z,
                                delta_y,
                                dest_projection: target_projection,
                            });
                        }
                        self.pieces.push(JigsawPiece {
                            element: candidate,
                            position: target_box_pos,
                            rotation: target_rotation,
                            bounds: target_bounds,
                            projection: target_projection,
                            ground_level_delta: target_ground_level_delta,
                            junctions: vec![Junction {
                                source_x: source_jigsaw_pos.x,
                                source_ground_y: junction_y - target_jigsaw_local_y
                                    + target_ground_level_delta,
                                source_z: source_jigsaw_pos.z,
                                delta_y: -delta_y,
                                dest_projection: source_projection,
                            }],
                        });
                        if depth < size {
                            self.queue.push(
                                placement_priority,
                                Pending {
                                    piece: self.pieces.len() - 1,
                                    space: children_space,
                                    depth: depth + 1,
                                },
                            );
                        }
                        break 'candidates;
                    }
                }
            }
        }
    }

    fn surface_at(&mut self, cached: &mut Option<i32>, jigsaw: IVec3) -> i32 {
        *cached.get_or_insert_with(|| {
            self.world
                .free_height(jigsaw.x, jigsaw.z, HeightmapName::WorldSurfaceWg)
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
struct PlacedJigsaw<'a> {
    pub block: &'a JigsawBlock,
    pub pos: IVec3,
    pub front: Direction,
    pub top: Direction,
}

impl PlacedJigsaw<'_> {
    pub fn name(&self) -> Option<&ResourceLocationBuf> {
        (!std::ptr::eq(self.block, &*FEATURE_JIGSAW)).then_some(&self.block.name)
    }
}

static FEATURE_JIGSAW: LazyLock<JigsawBlock> = LazyLock::new(|| {
    let label = EMPTY_LABEL.to_buf();
    JigsawBlock {
        pos: [0; 3],
        front: Direction::Down,
        top: Direction::South,
        joint: Joint::Rollable,
        name: label.clone(),
        pool: mcrs_minecraft_worldgen_feature::template_pool_keys::EMPTY
            .location()
            .to_buf(),
        target: label,
        placement_priority: 0,
        selection_priority: 0,
        final_state: FinalState::NoState,
    }
});

pub(crate) fn jigsaw_site(
    ctx: &mut Context<'_, impl SiteWorld>,
    start_pool: PoolId,
    config: &JigsawConfig,
    rng: &mut LegacyRandom,
) -> Option<(IVec3, Stub)> {
    let frozen = ctx.frozen;
    let structure = ctx.structure;
    let chunk = ctx.chunk;
    let start_y = config.start_height.sample(rng, ctx.height);
    let start_pos = chunk.min_block(start_y).as_ivec3();

    let mut aliases = BTreeMap::new();
    if !config.pool_aliases.is_empty() {
        let mut alias_rng = LegacyRandom::new(ctx.seed as u64).fork_at(start_pos);
        resolve_aliases(frozen, &config.pool_aliases, &mut alias_rng, &mut aliases);
    }

    let rotation = random_rotation(rng);
    let pool = aliases
        .get(&config.start_pool)
        .copied()
        .unwrap_or(start_pool);
    let expanded = &frozen.pool(pool)?.expanded;
    if expanded.is_empty() {
        return None;
    }
    let element = *expanded.get(rng.next_i32_bound(expanded.len() as i32) as usize)?;
    if matches!(frozen.element(element)?, FrozenElement::Empty) {
        return None;
    }

    let anchored = match &config.start_jigsaw_name {
        Some(name) => {
            shuffled_jigsaws(frozen, element, start_pos, rotation, rng)
                .into_iter()
                .find(|jigsaw| jigsaw.name() == Some(name))?
                .pos
        }
        None => start_pos,
    };
    let local_anchor = anchored - start_pos;
    let adjusted = start_pos - local_anchor;
    let bounds = element_bounds(frozen, element, adjusted, rotation)?;
    let centre_x = (bounds.max.x + bounds.min.x) / 2;
    let centre_z = (bounds.max.z + bounds.min.z) / 2;
    let bottom_y = match config.project_start_to_heightmap {
        None => adjusted.y,
        Some(heightmap) => {
            let max_y = ctx.accessor_min_y + ctx.accessor_height - 1;
            if !ctx.world.column_admits(
                centre_x,
                centre_z,
                ctx.accessor_min_y,
                max_y,
                &structure.biomes,
            ) {
                return None;
            }
            start_pos.y + ctx.world.free_height(centre_x, centre_z, heightmap)
        }
    };
    let ground_level_delta = 1;
    let lift = IVec3::new(0, bottom_y - (bounds.min.y + ground_level_delta), 0);
    let centre = CentrePiece {
        element,
        position: adjusted + lift,
        rotation,
        bounds: bounds.moved(lift),
        ground_level_delta,
    };

    let padding = &config.dimension_padding;
    if padding.bottom() != 0 || padding.top() != 0 {
        let floor = ctx.accessor_min_y + padding.bottom();
        let ceiling = ctx.accessor_min_y + ctx.accessor_height - 1 - padding.top();
        if centre.bounds.min.y < floor || centre.bounds.max.y > ceiling {
            return None;
        }
    }

    let position = IVec3::new(centre_x, bottom_y + local_anchor.y, centre_z);
    Some((position, Stub::Jigsaw { centre, aliases }))
}

fn resolve_aliases(
    frozen: &FrozenStructures,
    bindings: &[PoolAlias],
    rng: &mut LegacyRandom,
    out: &mut BTreeMap<ResourceLocationBuf, PoolId>,
) {
    for binding in bindings {
        match binding {
            PoolAlias::Direct { alias, target } => {
                if let Some(pool) = frozen.pool_id(target) {
                    out.insert(alias.clone(), pool);
                }
            }
            PoolAlias::Random { alias, targets } => {
                if let Some(target) = pick_weighted_by(&targets.0, |w| w.weight.0, rng)
                    && let Some(pool) = frozen.pool_id(&target.data)
                {
                    out.insert(alias.clone(), pool);
                }
            }
            PoolAlias::RandomGroup { groups } => {
                if let Some(group) = pick_weighted_by(&groups.0, |w| w.weight.0, rng) {
                    resolve_aliases(frozen, &group.data, rng, out);
                }
            }
        }
    }
}

fn shuffled_jigsaws<'a>(
    frozen: &'a FrozenStructures,
    element: ElementId,
    position: IVec3,
    rotation: Rotation,
    rng: &mut LegacyRandom,
) -> Vec<PlacedJigsaw<'a>> {
    let mut jigsaws: Vec<PlacedJigsaw<'a>> = match frozen.element(element) {
        Some(FrozenElement::Single { template, .. }) => {
            let Some(manifest) = frozen.manifest(*template) else {
                return Vec::new();
            };
            let palettes = &manifest.jigsaws;
            if palettes.is_empty() {
                return Vec::new();
            }
            let palette = LegacyRandom::new(block_pos_seed(position))
                .next_i32_bound(palettes.len() as i32) as usize;
            let Some(palette) = palettes.get(palette) else {
                return Vec::new();
            };
            palette
                .iter()
                .map(|block| PlacedJigsaw {
                    block,
                    pos: transform(
                        IVec3::from(block.pos.map(i32::from)),
                        Mirror::None,
                        rotation,
                        IVec3::ZERO,
                    ) + position,
                    front: rotation.rotate(block.front),
                    top: rotation.rotate(block.top),
                })
                .collect()
        }
        Some(FrozenElement::List { elements, .. }) => {
            return match elements.first() {
                Some(&first) => shuffled_jigsaws(frozen, first, position, rotation, rng),
                None => Vec::new(),
            };
        }
        Some(FrozenElement::Feature { .. }) => {
            return vec![PlacedJigsaw {
                block: &FEATURE_JIGSAW,
                pos: position,
                front: Direction::Down,
                top: Direction::South,
            }];
        }
        Some(FrozenElement::Empty) | None => return Vec::new(),
    };
    shuffle(&mut jigsaws, rng);
    jigsaws.sort_by_key(|jigsaw| std::cmp::Reverse(jigsaw.block.selection_priority));
    jigsaws
}

fn element_bounds(
    frozen: &FrozenStructures,
    element: ElementId,
    position: IVec3,
    rotation: Rotation,
) -> Option<PieceBox> {
    match frozen.element(element)? {
        FrozenElement::Single { template, .. } => Some(PieceBox::new(bounding_box(
            frozen.manifest(*template)?.size,
            position,
            rotation,
            Mirror::None,
            IVec3::ZERO,
        ))),
        FrozenElement::List { elements, .. } => elements
            .iter()
            .filter_map(|inner| element_bounds(frozen, *inner, position, rotation))
            .map(PieceBox::block_box)
            .reduce(BoundingBox::union)
            .map(PieceBox::new),
        FrozenElement::Feature { .. } => Some(PieceBox::new(BoundingBox::from_corners(
            position.into(),
            position.into(),
        ))),
        FrozenElement::Empty => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frozen::FrozenStructuresBuilder;
    use crate::spawn_condition::VariantTables;

    fn cube(min: [i32; 3], max: [i32; 3]) -> BoundingBox {
        BoundingBox {
            min: IVec3::from_array(min).into(),
            max: IVec3::from_array(max).into(),
        }
    }

    fn piece(min: [i32; 3], max: [i32; 3]) -> PieceBox {
        PieceBox::new(cube(min, max))
    }

    #[test]
    fn a_candidate_touching_a_hole_on_one_face_is_rejected_and_one_block_over_fits() {
        let space = FreeSpace {
            bounds: cube([-50, 0, -50], [50, 100, 50]),
            holes: vec![cube([0, 0, 0], [9, 9, 9])],
        };
        assert!(!space.fits(&piece([9, 0, 0], [18, 9, 9])));
        assert!(space.fits(&piece([10, 0, 0], [19, 9, 9])));
        assert!(!space.fits(&piece([-9, -3, -9], [0, 0, 0])));
        assert!(space.fits(&piece([-9, 1, -9], [-1, 5, -1])));
    }

    #[test]
    fn a_candidate_crossing_the_context_boundary_is_rejected() {
        let interior = FreeSpace {
            bounds: cube([0, 0, 0], [15, 15, 15]),
            holes: Vec::new(),
        };
        assert!(interior.fits(&piece([0, 0, 0], [15, 15, 15])));
        assert!(!interior.fits(&piece([1, 1, 1], [16, 3, 3])));
        assert!(!interior.fits(&piece([-1, 1, 1], [3, 3, 3])));
    }

    #[test]
    fn the_queue_serves_the_highest_priority_first_and_fifo_within_it() {
        let mut queue = PriorityQueue::default();
        for (priority, piece) in [(0, 1), (5, 2), (0, 3), (5, 4), (-2, 5)] {
            queue.push(
                priority,
                Pending {
                    piece,
                    space: 0,
                    depth: 0,
                },
            );
        }
        let mut order = Vec::new();
        while let Some(pending) = queue.pop() {
            order.push(pending.piece);
        }
        assert_eq!(order, [2, 4, 1, 3, 5]);
    }

    #[test]
    fn a_list_element_with_no_elements_has_no_jigsaws() {
        let mut frozen = FrozenStructuresBuilder::default();
        let list = frozen
            .add_element(FrozenElement::List {
                elements: Vec::new(),
                projection: Projection::Rigid,
            })
            .unwrap();
        let frozen = frozen.build(VariantTables::default());
        let mut rng = LegacyRandom::new(0);
        let jigsaws = shuffled_jigsaws(&frozen, list, IVec3::ZERO, Rotation::None, &mut rng);
        assert!(jigsaws.is_empty());
        assert_eq!(
            element_bounds(&frozen, list, IVec3::ZERO, Rotation::None),
            None
        );
    }
}
