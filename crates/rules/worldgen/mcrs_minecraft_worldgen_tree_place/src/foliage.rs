use glam::IVec3;
use mcrs_minecraft_block_predicate::provider::UnitFloat;
use mcrs_minecraft_core::{Direction, Rotation};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::worldgen::WorldgenRandom;
use mcrs_minecraft_value_provider::IntProvider;
use mcrs_minecraft_worldgen_feature::placer::{Site, WorldGenVolume};
use mcrs_minecraft_worldgen_feature::tree::FoliagePlacer;
use mcrs_voxel::BlockPos;

use crate::trunk::{Axis, FoliageAttachment, TreeContext, TrunkWidth};

#[derive(Clone, Debug)]
pub struct Foliage(pub FoliagePlacer);

impl Foliage {
    pub fn base(&self) -> (&IntProvider, &IntProvider) {
        use FoliagePlacer::{
            Acacia, Blob, Bush, Cherry, DarkOak, Fancy, MegaJungle, MegaPine, Pine, Poplar,
            RandomSpread, Spruce,
        };
        match &self.0 {
            Blob { radius, offset, .. }
            | Bush { radius, offset, .. }
            | Fancy { radius, offset, .. }
            | Spruce { radius, offset, .. }
            | Pine { radius, offset, .. }
            | Acacia { radius, offset }
            | DarkOak { radius, offset }
            | MegaJungle { radius, offset, .. }
            | MegaPine { radius, offset, .. }
            | RandomSpread { radius, offset, .. }
            | Cherry { radius, offset, .. }
            | Poplar { radius, offset, .. } => (radius, offset),
        }
    }

    pub fn foliage_height(&self, rng: &mut WorldgenRandom, tree_height: i32) -> i32 {
        match &self.0 {
            FoliagePlacer::Blob { height, .. }
            | FoliagePlacer::Bush { height, .. }
            | FoliagePlacer::Fancy { height, .. }
            | FoliagePlacer::MegaJungle { height, .. } => height.0,
            FoliagePlacer::Spruce { trunk_height, .. } => {
                4.max(tree_height - trunk_height.sample(rng))
            }
            FoliagePlacer::Pine { height, .. } => height.sample(rng),
            FoliagePlacer::Acacia { .. } => 0,
            FoliagePlacer::DarkOak { .. } => 4,
            FoliagePlacer::MegaPine { crown_height, .. } => crown_height.sample(rng),
            FoliagePlacer::RandomSpread { foliage_height, .. } => foliage_height.sample(rng),
            FoliagePlacer::Cherry { height, .. } | FoliagePlacer::Poplar { height, .. } => {
                height.sample(rng)
            }
        }
    }

    pub fn foliage_radius(&self, rng: &mut WorldgenRandom, trunk_height: i32) -> i32 {
        let (radius, _) = self.base();
        let radius = radius.sample(rng);
        match &self.0 {
            FoliagePlacer::Pine { .. } => radius + rng.next_i32_bound((trunk_height + 1).max(1)),
            _ => radius,
        }
    }

    pub fn create_foliage<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        attachment: FoliageAttachment,
        foliage_height: i32,
        leaf_radius: i32,
    ) {
        let (_, offset) = self.base();
        let offset = offset.sample(site.rng);
        let trunk_width = attachment.trunk_width;
        let radius_offset = attachment.radius_offset_xz;
        let foliage = FoliageSite {
            pos: attachment.pos,
            offset,
            foliage_height,
            leaf_radius,
            radius_offset,
            trunk_width,
        };

        match &self.0 {
            FoliagePlacer::Blob { .. } => {
                for yo in (offset - foliage_height..=offset).rev() {
                    let current_radius = 0.max(leaf_radius + radius_offset - 1 - yo / 2);
                    self.place_leaves_row(
                        cx,
                        site,
                        attachment.pos,
                        current_radius,
                        yo,
                        trunk_width,
                    );
                }
            }
            FoliagePlacer::Bush { .. } => {
                for yo in (offset - foliage_height..=offset).rev() {
                    let current_radius = leaf_radius + radius_offset - 1 - yo;
                    self.place_leaves_row(
                        cx,
                        site,
                        attachment.pos,
                        current_radius,
                        yo,
                        trunk_width,
                    );
                }
            }
            FoliagePlacer::Fancy { .. } => {
                for yo in (offset - foliage_height..=offset).rev() {
                    let current_radius =
                        leaf_radius + i32::from(yo != offset && yo != offset - foliage_height);
                    self.place_leaves_row(
                        cx,
                        site,
                        attachment.pos,
                        current_radius,
                        yo,
                        trunk_width,
                    );
                }
            }
            FoliagePlacer::Spruce { .. } => {
                self.spruce(cx, site, foliage);
            }
            FoliagePlacer::Pine { .. } => {
                self.pine(cx, site, foliage);
            }
            FoliagePlacer::Acacia { .. } => {
                self.acacia(cx, site, foliage);
            }
            FoliagePlacer::DarkOak { .. } => {
                self.dark_oak(cx, site, foliage);
            }
            FoliagePlacer::MegaJungle { .. } => {
                self.mega_jungle(cx, site, foliage);
            }
            FoliagePlacer::MegaPine { .. } => {
                self.mega_pine(cx, site, foliage);
            }
            FoliagePlacer::RandomSpread {
                leaf_placement_attempts,
                ..
            } => {
                self.random_spread(cx, site, foliage, leaf_placement_attempts.0);
            }
            FoliagePlacer::Cherry {
                hanging_leaves_chance,
                hanging_leaves_extension_chance,
                ..
            } => {
                self.cherry(
                    cx,
                    site,
                    foliage,
                    hanging_leaves_chance.0 as f32,
                    hanging_leaves_extension_chance.0 as f32,
                );
            }
            FoliagePlacer::Poplar {
                side_hole_chance, ..
            } => {
                self.poplar(cx, site, foliage, side_hole_chance);
            }
        }
    }

    fn spruce<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
    ) {
        let mut current_radius = site.rng.next_i32_bound(2);
        let mut max_radius = 1;
        let mut min_radius = 0;
        for yo in (-foliage.foliage_height..=foliage.offset).rev() {
            self.place_leaves_row(
                cx,
                site,
                foliage.pos,
                current_radius,
                yo,
                foliage.trunk_width,
            );
            if current_radius >= max_radius {
                current_radius = min_radius;
                min_radius = 1;
                max_radius = (max_radius + 1).min(foliage.leaf_radius + foliage.radius_offset);
            } else {
                current_radius += 1;
            }
        }
    }

    fn pine<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
    ) {
        let mut current_radius = 0;
        for yo in (foliage.offset - foliage.foliage_height..=foliage.offset).rev() {
            self.place_leaves_row(
                cx,
                site,
                foliage.pos,
                current_radius,
                yo,
                foliage.trunk_width,
            );
            if current_radius >= 1 && yo == foliage.offset - foliage.foliage_height + 1 {
                current_radius -= 1;
            } else if current_radius < foliage.leaf_radius + foliage.radius_offset {
                current_radius += 1;
            }
        }
    }

    fn acacia<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
    ) {
        let foliage_pos = foliage.pos + IVec3::Y * foliage.offset;
        self.place_leaves_row(
            cx,
            site,
            foliage_pos,
            foliage.leaf_radius + foliage.radius_offset,
            -1 - foliage.foliage_height,
            foliage.trunk_width,
        );
        self.place_leaves_row(
            cx,
            site,
            foliage_pos,
            foliage.leaf_radius - 1,
            -foliage.foliage_height,
            foliage.trunk_width,
        );
        self.place_leaves_row(
            cx,
            site,
            foliage_pos,
            foliage.leaf_radius + foliage.radius_offset - 1,
            0,
            foliage.trunk_width,
        );
    }

    fn dark_oak<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
    ) {
        let at = foliage.pos + IVec3::Y * foliage.offset;
        if foliage.trunk_width == TrunkWidth::Double {
            self.place_leaves_row(
                cx,
                site,
                at,
                foliage.leaf_radius + 2,
                -1,
                TrunkWidth::Double,
            );
            self.place_leaves_row(cx, site, at, foliage.leaf_radius + 3, 0, TrunkWidth::Double);
            self.place_leaves_row(cx, site, at, foliage.leaf_radius + 2, 1, TrunkWidth::Double);
            if site.rng.next_bool() {
                self.place_leaves_row(cx, site, at, foliage.leaf_radius, 2, TrunkWidth::Double);
            }
        } else {
            self.place_leaves_row(
                cx,
                site,
                at,
                foliage.leaf_radius + 2,
                -1,
                TrunkWidth::Single,
            );
            self.place_leaves_row(cx, site, at, foliage.leaf_radius + 1, 0, TrunkWidth::Single);
        }
    }

    fn mega_jungle<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
    ) {
        let leaf_height = if foliage.trunk_width == TrunkWidth::Double {
            foliage.foliage_height
        } else {
            1 + site.rng.next_i32_bound(2)
        };
        for yo in (foliage.offset - leaf_height..=foliage.offset).rev() {
            let current_radius = foliage.leaf_radius + foliage.radius_offset + 1 - yo;
            self.place_leaves_row(
                cx,
                site,
                foliage.pos,
                current_radius,
                yo,
                foliage.trunk_width,
            );
        }
    }

    fn mega_pine<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
    ) {
        let foliage_pos = foliage.pos;
        let mut previous_radius = 0;
        for yy in (foliage_pos.y - foliage.foliage_height + foliage.offset)
            ..=(foliage_pos.y + foliage.offset)
        {
            let yo = foliage_pos.y - yy;
            let smooth_radius = foliage.leaf_radius
                + foliage.radius_offset
                + (yo as f32 / foliage.foliage_height as f32 * 3.5).floor() as i32;
            let jagged_radius = if yo > 0 && smooth_radius == previous_radius && (yy & 1) == 0 {
                smooth_radius + 1
            } else {
                smooth_radius
            };
            self.place_leaves_row(
                cx,
                site,
                BlockPos::new(foliage_pos.x, yy, foliage_pos.z),
                jagged_radius,
                0,
                foliage.trunk_width,
            );
            previous_radius = smooth_radius;
        }
    }

    fn random_spread<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
        leaf_placement_attempts: i32,
    ) {
        let origin = foliage.pos;
        for _ in 0..leaf_placement_attempts {
            let at = origin
                + IVec3::new(
                    site.rng.next_i32_bound(foliage.leaf_radius)
                        - site.rng.next_i32_bound(foliage.leaf_radius),
                    site.rng.next_i32_bound(foliage.foliage_height)
                        - site.rng.next_i32_bound(foliage.foliage_height),
                    site.rng.next_i32_bound(foliage.leaf_radius)
                        - site.rng.next_i32_bound(foliage.leaf_radius),
                );
            cx.try_place_leaf(site, at);
        }
    }

    fn cherry<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
        hanging_leaves_chance: f32,
        hanging_leaves_extension_chance: f32,
    ) {
        let foliage_pos = foliage.pos + IVec3::Y * foliage.offset;
        let current_radius = foliage.leaf_radius + foliage.radius_offset - 1;
        self.place_leaves_row(
            cx,
            site,
            foliage_pos,
            current_radius - 2,
            foliage.foliage_height - 3,
            foliage.trunk_width,
        );
        self.place_leaves_row(
            cx,
            site,
            foliage_pos,
            current_radius - 1,
            foliage.foliage_height - 4,
            foliage.trunk_width,
        );
        for y in (0..=foliage.foliage_height - 5).rev() {
            self.place_leaves_row(
                cx,
                site,
                foliage_pos,
                current_radius,
                y,
                foliage.trunk_width,
            );
        }
        self.place_leaves_row_with_hanging_leaves_below(
            cx,
            site,
            foliage,
            current_radius,
            -1,
            hanging_leaves_chance,
            hanging_leaves_extension_chance,
        );
        self.place_leaves_row_with_hanging_leaves_below(
            cx,
            site,
            foliage,
            current_radius - 1,
            -2,
            hanging_leaves_chance,
            hanging_leaves_extension_chance,
        );
    }

    fn poplar<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
        side_hole_chance: &UnitFloat,
    ) {
        let foliage_pos = foliage.pos + IVec3::Y * foliage.offset;
        let current_radius = foliage.leaf_radius + foliage.radius_offset - 1;
        let shape = PoplarShape {
            origin: foliage_pos,
            trunk_width: foliage.trunk_width,
            foliage_height: foliage.foliage_height,
            flip_rhombus_shape: site.rng.next_bool(),
        };
        let rows = [
            (current_radius - 2, foliage.foliage_height - 1),
            (current_radius - 1, foliage.foliage_height - 2),
            (current_radius - 1, foliage.foliage_height - 3),
        ]
        .into_iter()
        .chain(
            (1..=foliage.foliage_height - 4)
                .rev()
                .map(|y| (current_radius, y)),
        );
        for (radius, y) in rows {
            self.poplar_row(cx, site, side_hole_chance, shape, radius, y);
        }
        self.replace_leaves_with_log(cx, site, shape, current_radius, foliage.foliage_height - 4);
        self.poplar_row(cx, site, side_hole_chance, shape, current_radius - 1, 0);
        let radius = (current_radius - 2).clamp(1, 2);
        self.poplar_row(cx, site, side_hole_chance, shape, radius, -1);
    }

    fn place_leaves_row<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        origin: BlockPos,
        current_radius: i32,
        y: i32,
        trunk_width: TrunkWidth,
    ) {
        let offset = trunk_width.offset();
        for dx in -current_radius..=current_radius + offset {
            for dz in -current_radius..=current_radius + offset {
                if !self.should_skip_location_signed(
                    site.rng,
                    dx,
                    y,
                    dz,
                    current_radius,
                    trunk_width,
                ) {
                    cx.try_place_leaf(site, origin + IVec3::new(dx, y, dz));
                }
            }
        }
    }

    #[cfg_attr(
        mcrs_lint,
        expect(
            mcrs::too_many_arguments,
            reason = "independent inputs of one foliage row"
        )
    )]
    fn place_leaves_row_with_hanging_leaves_below<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        foliage: FoliageSite,
        current_radius: i32,
        y: i32,
        hanging_leaves_chance: f32,
        hanging_leaves_extension_chance: f32,
    ) {
        let origin = foliage.pos + IVec3::Y * foliage.offset;
        let trunk_width = foliage.trunk_width;
        self.place_leaves_row(cx, site, origin, current_radius, y, trunk_width);
        let offset = trunk_width.offset();
        let log_pos = origin - IVec3::Y;

        for along_edge in Direction::HORIZONTAL {
            let to_edge = Rotation::Clockwise90.rotate(along_edge);
            let offset_to_edge = if to_edge.is_positive() {
                current_radius + offset
            } else {
                current_radius
            };
            let mut at = origin
                + IVec3::new(0, y - 1, 0)
                + to_edge.normal() * offset_to_edge
                + along_edge.normal() * -current_radius;
            let mut offset_along_edge = -current_radius;

            while offset_along_edge < current_radius + offset {
                if cx.is_leaf_set(at + IVec3::Y)
                    && self.try_place_extension(cx, site, hanging_leaves_chance, log_pos, at)
                {
                    self.try_place_extension(
                        cx,
                        site,
                        hanging_leaves_extension_chance,
                        log_pos,
                        at - IVec3::Y,
                    );
                }
                offset_along_edge += 1;
                at += along_edge.normal();
            }
        }
    }

    fn should_skip_location_signed(
        &self,
        rng: &mut WorldgenRandom,
        dx: i32,
        y: i32,
        dz: i32,
        current_radius: i32,
        trunk_width: TrunkWidth,
    ) -> bool {
        if matches!(self.0, FoliagePlacer::DarkOak { .. })
            && y == 0
            && trunk_width == TrunkWidth::Double
            && !(dx != -current_radius && dx < current_radius)
            && !(dz != -current_radius && dz < current_radius)
        {
            return true;
        }
        let (min_dx, min_dz) = if trunk_width == TrunkWidth::Double {
            (dx.abs().min((dx - 1).abs()), dz.abs().min((dz - 1).abs()))
        } else {
            (dx.abs(), dz.abs())
        };
        self.should_skip_location(rng, min_dx, y, min_dz, current_radius, trunk_width)
    }

    fn should_skip_location(
        &self,
        rng: &mut WorldgenRandom,
        dx: i32,
        y: i32,
        dz: i32,
        current_radius: i32,
        trunk_width: TrunkWidth,
    ) -> bool {
        match &self.0 {
            FoliagePlacer::Blob { .. } => {
                dx == current_radius
                    && dz == current_radius
                    && (rng.next_i32_bound(2) == 0 || y == 0)
            }
            FoliagePlacer::Bush { .. } => {
                dx == current_radius && dz == current_radius && rng.next_i32_bound(2) == 0
            }
            FoliagePlacer::Fancy { .. } => {
                let fx = dx as f32 + 0.5;
                let fz = dz as f32 + 0.5;
                fx * fx + fz * fz > (current_radius * current_radius) as f32
            }
            FoliagePlacer::Spruce { .. } | FoliagePlacer::Pine { .. } => {
                dx == current_radius && dz == current_radius && current_radius > 0
            }
            FoliagePlacer::Acacia { .. } => {
                if y == 0 {
                    (dx > 1 || dz > 1) && dx != 0 && dz != 0
                } else {
                    dx == current_radius && dz == current_radius && current_radius > 0
                }
            }
            FoliagePlacer::DarkOak { .. } => {
                if y == -1 && trunk_width == TrunkWidth::Single {
                    dx == current_radius && dz == current_radius
                } else if y == 1 {
                    dx + dz > current_radius * 2 - 2
                } else {
                    false
                }
            }
            FoliagePlacer::MegaJungle { .. } | FoliagePlacer::MegaPine { .. } => {
                dx + dz >= 7 || dx * dx + dz * dz > current_radius * current_radius
            }
            FoliagePlacer::RandomSpread { .. } => false,
            FoliagePlacer::Cherry {
                wide_bottom_layer_hole_chance,
                corner_hole_chance,
                ..
            } => {
                if y == -1
                    && (dx == current_radius || dz == current_radius)
                    && rng.next_f32() < wide_bottom_layer_hole_chance.0 as f32
                {
                    return true;
                }
                let corner = dx == current_radius && dz == current_radius;
                if current_radius > 2 {
                    corner
                        || dx + dz > current_radius * 2 - 2
                            && rng.next_f32() < corner_hole_chance.0 as f32
                } else {
                    corner && rng.next_f32() < corner_hole_chance.0 as f32
                }
            }
            FoliagePlacer::Poplar { .. } => false,
        }
    }
    fn try_place_extension<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        chance: f32,
        log_pos: BlockPos,
        at: BlockPos,
    ) -> bool {
        if (*at - *log_pos).abs().element_sum() >= 7 {
            return false;
        }
        if site.rng.next_f32() > chance {
            return false;
        }
        cx.try_place_leaf(site, at)
    }

    fn poplar_row<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        side_hole_chance: &UnitFloat,
        shape: PoplarShape,
        current_radius: i32,
        y: i32,
    ) {
        let PoplarShape {
            origin,
            trunk_width,
            foliage_height,
            flip_rhombus_shape,
        } = shape;
        let offset = trunk_width.offset();

        for dx in -current_radius..=current_radius + offset {
            for dz in -current_radius..=current_radius + offset {
                let partial = should_row_be_partial_rhombus_shape(foliage_height, y);
                let corner_blocks = corner_blocks_to_cut_for_rhombus_shape(
                    dx,
                    dz,
                    current_radius,
                    partial,
                    flip_rhombus_shape,
                );
                let abs_dx = dx.abs();
                let abs_dz = dz.abs();
                let rhombus_edge = abs_dx == current_radius || abs_dz == current_radius;
                let skip = if partial && rhombus_edge {
                    true
                } else {
                    let additional = i32::from(site.rng.next_f32() <= side_hole_chance.0 as f32);
                    !is_within_rhombus_shape(
                        current_radius,
                        abs_dx,
                        abs_dz,
                        corner_blocks,
                        additional,
                    )
                };
                if !skip {
                    cx.try_place_leaf(site, origin + IVec3::new(dx, y, dz));
                }
            }
        }
    }

    fn replace_leaves_with_log<W: WorldGenVolume>(
        &self,
        cx: &mut TreeContext<'_>,
        site: &mut Site<'_, W>,
        shape: PoplarShape,
        current_radius: i32,
        y: i32,
    ) {
        let PoplarShape {
            origin,
            trunk_width,
            foliage_height,
            flip_rhombus_shape,
        } = shape;
        let offset = trunk_width.offset();
        let partial = should_row_be_partial_rhombus_shape(foliage_height, y);

        for dx in -current_radius..=current_radius + offset {
            for dz in -current_radius..=current_radius + offset {
                let abs_dz = dz.abs();
                let abs_dx = dx.abs();
                let corner_blocks = corner_blocks_to_cut_for_rhombus_shape(
                    dx,
                    dz,
                    current_radius,
                    partial,
                    flip_rhombus_shape,
                );
                let arm = abs_dz == 0 && current_radius - abs_dx >= 4
                    || abs_dx == 0 && current_radius - abs_dz >= 4;
                if !(is_within_rhombus_shape(current_radius, abs_dx, abs_dz, corner_blocks, 2)
                    && arm)
                {
                    continue;
                }
                let axis = if abs_dz == 0 { Axis::X } else { Axis::Z };
                cx.replace_leaf_with_log(site, origin + IVec3::new(dx, y, dz), axis);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct FoliageSite {
    pos: BlockPos,
    offset: i32,
    foliage_height: i32,
    leaf_radius: i32,
    radius_offset: i32,
    trunk_width: TrunkWidth,
}

#[derive(Clone, Copy)]
struct PoplarShape {
    origin: BlockPos,
    trunk_width: TrunkWidth,
    foliage_height: i32,
    flip_rhombus_shape: bool,
}

fn should_row_be_partial_rhombus_shape(foliage_height: i32, y: i32) -> bool {
    foliage_height - 1 == y || foliage_height - 2 == y
}

fn corner_blocks_to_cut_for_rhombus_shape(
    dx: i32,
    dz: i32,
    current_radius: i32,
    partial: bool,
    flip_rhombus_shape: bool,
) -> i32 {
    let small_corner = if flip_rhombus_shape {
        dx > 0 && dz > 0 || dz < 0 && dx < 0
    } else {
        dx > 0 && dz < 0 || dz > 0 && dx < 0
    };
    if small_corner {
        current_radius - 1
    } else if partial {
        current_radius + 1
    } else {
        current_radius
    }
}

fn is_within_rhombus_shape(
    current_radius: i32,
    abs_dx: i32,
    abs_dz: i32,
    corner_blocks: i32,
    additional_side_removal: i32,
) -> bool {
    abs_dx + abs_dz <= current_radius * 2 - (corner_blocks + additional_side_removal)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trunk::harness::*;
    use mcrs_minecraft_random::worldgen::WorldgenRandom;

    fn foliage(placer: &str, radius: i32, offset: i32, rest: &str) -> Foliage {
        let json = format!(
            r#"{{"type":"minecraft:{placer}_foliage_placer","radius":{radius},"offset":{offset}{rest}}}"#
        );
        Foliage(serde_json::from_str(&json).unwrap())
    }

    fn cases() -> Vec<(&'static str, Foliage, i32, TrunkWidth)> {
        vec![
            (
                "blob",
                foliage("blob", 2, 0, r#","height":3"#),
                5,
                TrunkWidth::Single,
            ),
            (
                "bush",
                foliage("bush", 2, 0, r#","height":3"#),
                5,
                TrunkWidth::Single,
            ),
            (
                "fancy",
                foliage("fancy", 2, 0, r#","height":4"#),
                5,
                TrunkWidth::Single,
            ),
            (
                "spruce",
                foliage(
                    "spruce",
                    2,
                    1,
                    &format!(r#","trunk_height":{}"#, uniform(1, 2)),
                ),
                10,
                TrunkWidth::Single,
            ),
            (
                "pine",
                foliage("pine", 1, 1, &format!(r#","height":{}"#, uniform(3, 4))),
                10,
                TrunkWidth::Single,
            ),
            ("acacia", foliage("acacia", 2, 0, ""), 6, TrunkWidth::Single),
            (
                "dark_oak",
                foliage("dark_oak", 0, 0, ""),
                6,
                TrunkWidth::Double,
            ),
            (
                "mega_jungle",
                foliage("jungle", 2, 0, r#","height":2"#),
                12,
                TrunkWidth::Double,
            ),
            (
                "mega_pine",
                foliage(
                    "mega_pine",
                    0,
                    0,
                    &format!(r#","crown_height":{}"#, uniform(3, 7)),
                ),
                18,
                TrunkWidth::Double,
            ),
            (
                "random_spread",
                foliage(
                    "random_spread",
                    3,
                    0,
                    r#","foliage_height":4,"leaf_placement_attempts":40"#,
                ),
                8,
                TrunkWidth::Single,
            ),
            (
                "cherry",
                foliage(
                    "cherry",
                    4,
                    0,
                    &format!(
                        r#","height":{},"wide_bottom_layer_hole_chance":0.11,"corner_hole_chance":0.25,"hanging_leaves_chance":0.55,"hanging_leaves_extension_chance":0.4"#,
                        uniform(7, 9)
                    ),
                ),
                7,
                TrunkWidth::Single,
            ),
            (
                "poplar",
                foliage(
                    "poplar",
                    4,
                    0,
                    &format!(r#","height":{},"side_hole_chance":0.2"#, uniform(6, 8)),
                ),
                9,
                TrunkWidth::Single,
            ),
        ]
    }

    fn pin_of(placer: &Foliage, tree_height: i32, trunk_width: TrunkWidth) -> Pin {
        run(42, |cx, site| {
            let foliage_height = placer.foliage_height(site.rng, tree_height);
            let leaf_radius = placer.foliage_radius(site.rng, tree_height - foliage_height);
            let attachment = FoliageAttachment::new(BlockPos::new(8, 64, 8), 0, trunk_width);
            placer.create_foliage(cx, site, attachment, foliage_height, leaf_radius);
        })
    }

    #[test]
    fn every_foliage_placer_writes_and_draws_what_it_did() {
        assert_eq!(
            cases().len(),
            FOLIAGE_PINS.len(),
            "a foliage placer has no pin row, and zip would skip it"
        );
        for ((name, placer, tree_height, trunk_width), (pin_name, writes, digest, lo, hi)) in
            cases().iter().zip(FOLIAGE_PINS)
        {
            assert_eq!(name, pin_name);
            assert_eq!(
                pin_of(placer, *tree_height, *trunk_width),
                Pin {
                    writes: *writes,
                    digest: *digest,
                    rng_after: [*lo, *hi],
                },
                "{name}"
            );
        }
    }

    #[test]
    fn the_skip_predicate_draws_on_the_cells_it_skips() {
        let placer = foliage("blob", 1, 0, r#","height":0"#);
        let mut rng = WorldgenRandom::new(5);
        let mut drew = |dx: i32, dz: i32| {
            let before = rng.clone().next_i64();
            let skip =
                placer.should_skip_location_signed(&mut rng, dx, 1, dz, 1, TrunkWidth::Single);
            (skip, before != rng.clone().next_i64())
        };

        let mut skipped = 0;
        for (dx, dz) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
            let (skip, drew_here) = drew(dx, dz);
            assert!(drew_here, "the corner ({dx}, {dz}) must draw");
            skipped += usize::from(skip);
        }
        assert!(skipped > 0, "a corner the predicate skips still drew");

        for (dx, dz) in [(0, 0), (1, 0), (0, -1)] {
            assert!(
                !drew(dx, dz).1,
                "({dx}, {dz}) is not a corner and must not draw"
            );
        }
    }

    #[test]
    fn dark_oak_keeps_its_double_trunk_corners() {
        let placer = foliage("dark_oak", 0, 0, "");
        let mut rng = WorldgenRandom::new(1);
        assert!(placer.should_skip_location_signed(&mut rng, -2, 0, -2, 2, TrunkWidth::Double));
        assert!(placer.should_skip_location_signed(&mut rng, 3, 0, 3, 2, TrunkWidth::Double));
        assert!(!placer.should_skip_location_signed(&mut rng, 0, 0, 0, 2, TrunkWidth::Double));
    }

    const FOLIAGE_PINS: &[(&str, usize, u64, i64, i64)] = &[
        (
            "blob",
            56,
            0xd5ea54b92996290d,
            -3066404184412101200,
            -1441244675890220626,
        ),
        (
            "bush",
            154,
            0x76ba5ca145c5c627,
            -3066404184412101200,
            -1441244675890220626,
        ),
        (
            "fancy",
            73,
            0xf5e63a77d813a3b0,
            -4695948378802814517,
            -7542733517267348717,
        ),
        (
            "spruce",
            90,
            0xa8e0833efcb3f17c,
            -7542733517267348717,
            8419651034261488620,
        ),
        (
            "pine",
            93,
            0x8f2a658dd28347b5,
            -7542733517267348717,
            8419651034261488620,
        ),
        (
            "acacia",
            30,
            0x382cb66bed781e2,
            -4695948378802814517,
            -7542733517267348717,
        ),
        (
            "dark_oak",
            119,
            0x5e07e34e943710a0,
            7341713791472817108,
            4888889476028865537,
        ),
        (
            "mega_jungle",
            208,
            0x17b9d7f337b89b65,
            -4695948378802814517,
            -7542733517267348717,
        ),
        (
            "mega_pine",
            88,
            0x4d16700e160f1ef5,
            7341713791472817108,
            4888889476028865537,
        ),
        (
            "random_spread",
            35,
            0xa81104ad1e83fbc2,
            8416111302920746968,
            -1293537079469493768,
        ),
        (
            "cherry",
            254,
            0xf31098e5996d1eda,
            6337583165278224144,
            -9161065152627103585,
        ),
        (
            "poplar",
            98,
            0x68cddc8b5a8e36ae,
            -6486173809609364591,
            -3077089662192771546,
        ),
    ];
}
