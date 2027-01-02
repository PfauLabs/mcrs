use mcrs_minecraft_resource::{ResourceLocation, rl};

pub const NETHER_FOSSIL: &[ResourceLocation<'static>] = &[
    rl!("minecraft:nether_fossils/fossil_1"),
    rl!("minecraft:nether_fossils/fossil_2"),
    rl!("minecraft:nether_fossils/fossil_3"),
    rl!("minecraft:nether_fossils/fossil_4"),
    rl!("minecraft:nether_fossils/fossil_5"),
    rl!("minecraft:nether_fossils/fossil_6"),
    rl!("minecraft:nether_fossils/fossil_7"),
    rl!("minecraft:nether_fossils/fossil_8"),
    rl!("minecraft:nether_fossils/fossil_9"),
    rl!("minecraft:nether_fossils/fossil_10"),
    rl!("minecraft:nether_fossils/fossil_11"),
    rl!("minecraft:nether_fossils/fossil_12"),
    rl!("minecraft:nether_fossils/fossil_13"),
    rl!("minecraft:nether_fossils/fossil_14"),
];

pub(crate) const OCEAN_RUIN_WARM: [ResourceLocation<'static>; 8] = [
    rl!("minecraft:underwater_ruin/warm_1"),
    rl!("minecraft:underwater_ruin/warm_2"),
    rl!("minecraft:underwater_ruin/warm_3"),
    rl!("minecraft:underwater_ruin/warm_4"),
    rl!("minecraft:underwater_ruin/warm_5"),
    rl!("minecraft:underwater_ruin/warm_6"),
    rl!("minecraft:underwater_ruin/warm_7"),
    rl!("minecraft:underwater_ruin/warm_8"),
];

pub(crate) const OCEAN_RUIN_BRICK: [ResourceLocation<'static>; 8] = [
    rl!("minecraft:underwater_ruin/brick_1"),
    rl!("minecraft:underwater_ruin/brick_2"),
    rl!("minecraft:underwater_ruin/brick_3"),
    rl!("minecraft:underwater_ruin/brick_4"),
    rl!("minecraft:underwater_ruin/brick_5"),
    rl!("minecraft:underwater_ruin/brick_6"),
    rl!("minecraft:underwater_ruin/brick_7"),
    rl!("minecraft:underwater_ruin/brick_8"),
];

pub(crate) const OCEAN_RUIN_CRACKED: [ResourceLocation<'static>; 8] = [
    rl!("minecraft:underwater_ruin/cracked_1"),
    rl!("minecraft:underwater_ruin/cracked_2"),
    rl!("minecraft:underwater_ruin/cracked_3"),
    rl!("minecraft:underwater_ruin/cracked_4"),
    rl!("minecraft:underwater_ruin/cracked_5"),
    rl!("minecraft:underwater_ruin/cracked_6"),
    rl!("minecraft:underwater_ruin/cracked_7"),
    rl!("minecraft:underwater_ruin/cracked_8"),
];

pub(crate) const OCEAN_RUIN_MOSSY: [ResourceLocation<'static>; 8] = [
    rl!("minecraft:underwater_ruin/mossy_1"),
    rl!("minecraft:underwater_ruin/mossy_2"),
    rl!("minecraft:underwater_ruin/mossy_3"),
    rl!("minecraft:underwater_ruin/mossy_4"),
    rl!("minecraft:underwater_ruin/mossy_5"),
    rl!("minecraft:underwater_ruin/mossy_6"),
    rl!("minecraft:underwater_ruin/mossy_7"),
    rl!("minecraft:underwater_ruin/mossy_8"),
];

pub(crate) const OCEAN_RUIN_BIG_BRICK: [ResourceLocation<'static>; 4] = [
    rl!("minecraft:underwater_ruin/big_brick_1"),
    rl!("minecraft:underwater_ruin/big_brick_2"),
    rl!("minecraft:underwater_ruin/big_brick_3"),
    rl!("minecraft:underwater_ruin/big_brick_8"),
];

pub(crate) const OCEAN_RUIN_BIG_MOSSY: [ResourceLocation<'static>; 4] = [
    rl!("minecraft:underwater_ruin/big_mossy_1"),
    rl!("minecraft:underwater_ruin/big_mossy_2"),
    rl!("minecraft:underwater_ruin/big_mossy_3"),
    rl!("minecraft:underwater_ruin/big_mossy_8"),
];

pub(crate) const OCEAN_RUIN_BIG_CRACKED: [ResourceLocation<'static>; 4] = [
    rl!("minecraft:underwater_ruin/big_cracked_1"),
    rl!("minecraft:underwater_ruin/big_cracked_2"),
    rl!("minecraft:underwater_ruin/big_cracked_3"),
    rl!("minecraft:underwater_ruin/big_cracked_8"),
];

pub(crate) const OCEAN_RUIN_BIG_WARM: [ResourceLocation<'static>; 4] = [
    rl!("minecraft:underwater_ruin/big_warm_4"),
    rl!("minecraft:underwater_ruin/big_warm_5"),
    rl!("minecraft:underwater_ruin/big_warm_6"),
    rl!("minecraft:underwater_ruin/big_warm_7"),
];

const OCEAN_RUIN_ROWS: &[[ResourceLocation<'static>; 8]] = &[
    OCEAN_RUIN_WARM,
    OCEAN_RUIN_BRICK,
    OCEAN_RUIN_CRACKED,
    OCEAN_RUIN_MOSSY,
    halves(OCEAN_RUIN_BIG_BRICK, OCEAN_RUIN_BIG_MOSSY),
    halves(OCEAN_RUIN_BIG_CRACKED, OCEAN_RUIN_BIG_WARM),
];

pub(crate) const OCEAN_RUIN: &[ResourceLocation<'static>] = OCEAN_RUIN_ROWS.as_flattened();

const fn halves(
    first: [ResourceLocation<'static>; 4],
    second: [ResourceLocation<'static>; 4],
) -> [ResourceLocation<'static>; 8] {
    let [first_1, first_2, first_3, first_4] = first;
    let [second_1, second_2, second_3, second_4] = second;
    [
        first_1, first_2, first_3, first_4, second_1, second_2, second_3, second_4,
    ]
}

const PORTAL: [ResourceLocation<'static>; 10] = [
    rl!("minecraft:ruined_portal/portal_1"),
    rl!("minecraft:ruined_portal/portal_2"),
    rl!("minecraft:ruined_portal/portal_3"),
    rl!("minecraft:ruined_portal/portal_4"),
    rl!("minecraft:ruined_portal/portal_5"),
    rl!("minecraft:ruined_portal/portal_6"),
    rl!("minecraft:ruined_portal/portal_7"),
    rl!("minecraft:ruined_portal/portal_8"),
    rl!("minecraft:ruined_portal/portal_9"),
    rl!("minecraft:ruined_portal/portal_10"),
];

const GIANT_PORTAL: [ResourceLocation<'static>; 3] = [
    rl!("minecraft:ruined_portal/giant_portal_1"),
    rl!("minecraft:ruined_portal/giant_portal_2"),
    rl!("minecraft:ruined_portal/giant_portal_3"),
];

pub const PORTALS: &[ResourceLocation<'static>] = &PORTAL;

pub const GIANT_PORTALS: &[ResourceLocation<'static>] = &GIANT_PORTAL;

pub(crate) const RUINED_PORTAL: &[ResourceLocation<'static>] = &all_portals(PORTAL, GIANT_PORTAL);

const fn all_portals(
    portals: [ResourceLocation<'static>; 10],
    giant: [ResourceLocation<'static>; 3],
) -> [ResourceLocation<'static>; 13] {
    let [p1, p2, p3, p4, p5, p6, p7, p8, p9, p10] = portals;
    let [g1, g2, g3] = giant;
    [p1, p2, p3, p4, p5, p6, p7, p8, p9, p10, g1, g2, g3]
}

pub(crate) const WOODLAND_MANSION: &[ResourceLocation<'static>] = &[
    rl!("minecraft:woodland_mansion/1x1_a1"),
    rl!("minecraft:woodland_mansion/1x1_a2"),
    rl!("minecraft:woodland_mansion/1x1_a3"),
    rl!("minecraft:woodland_mansion/1x1_a4"),
    rl!("minecraft:woodland_mansion/1x1_a5"),
    rl!("minecraft:woodland_mansion/1x1_as1"),
    rl!("minecraft:woodland_mansion/1x1_as2"),
    rl!("minecraft:woodland_mansion/1x1_as3"),
    rl!("minecraft:woodland_mansion/1x1_as4"),
    rl!("minecraft:woodland_mansion/1x1_b1"),
    rl!("minecraft:woodland_mansion/1x1_b2"),
    rl!("minecraft:woodland_mansion/1x1_b3"),
    rl!("minecraft:woodland_mansion/1x1_b4"),
    rl!("minecraft:woodland_mansion/1x1_b5"),
    rl!("minecraft:woodland_mansion/1x2_a1"),
    rl!("minecraft:woodland_mansion/1x2_a2"),
    rl!("minecraft:woodland_mansion/1x2_a3"),
    rl!("minecraft:woodland_mansion/1x2_a4"),
    rl!("minecraft:woodland_mansion/1x2_a5"),
    rl!("minecraft:woodland_mansion/1x2_a6"),
    rl!("minecraft:woodland_mansion/1x2_a7"),
    rl!("minecraft:woodland_mansion/1x2_a8"),
    rl!("minecraft:woodland_mansion/1x2_a9"),
    rl!("minecraft:woodland_mansion/1x2_b1"),
    rl!("minecraft:woodland_mansion/1x2_b2"),
    rl!("minecraft:woodland_mansion/1x2_b3"),
    rl!("minecraft:woodland_mansion/1x2_b4"),
    rl!("minecraft:woodland_mansion/1x2_b5"),
    rl!("minecraft:woodland_mansion/1x2_c_stairs"),
    rl!("minecraft:woodland_mansion/1x2_c1"),
    rl!("minecraft:woodland_mansion/1x2_c2"),
    rl!("minecraft:woodland_mansion/1x2_c3"),
    rl!("minecraft:woodland_mansion/1x2_c4"),
    rl!("minecraft:woodland_mansion/1x2_d_stairs"),
    rl!("minecraft:woodland_mansion/1x2_d1"),
    rl!("minecraft:woodland_mansion/1x2_d2"),
    rl!("minecraft:woodland_mansion/1x2_d3"),
    rl!("minecraft:woodland_mansion/1x2_d4"),
    rl!("minecraft:woodland_mansion/1x2_d5"),
    rl!("minecraft:woodland_mansion/1x2_s1"),
    rl!("minecraft:woodland_mansion/1x2_s2"),
    rl!("minecraft:woodland_mansion/1x2_se1"),
    rl!("minecraft:woodland_mansion/2x2_a1"),
    rl!("minecraft:woodland_mansion/2x2_a2"),
    rl!("minecraft:woodland_mansion/2x2_a3"),
    rl!("minecraft:woodland_mansion/2x2_a4"),
    rl!("minecraft:woodland_mansion/2x2_b1"),
    rl!("minecraft:woodland_mansion/2x2_b2"),
    rl!("minecraft:woodland_mansion/2x2_b3"),
    rl!("minecraft:woodland_mansion/2x2_b4"),
    rl!("minecraft:woodland_mansion/2x2_b5"),
    rl!("minecraft:woodland_mansion/2x2_s1"),
    rl!("minecraft:woodland_mansion/carpet_east"),
    rl!("minecraft:woodland_mansion/carpet_north"),
    rl!("minecraft:woodland_mansion/carpet_south_1"),
    rl!("minecraft:woodland_mansion/carpet_south_2"),
    rl!("minecraft:woodland_mansion/carpet_west_1"),
    rl!("minecraft:woodland_mansion/carpet_west_2"),
    rl!("minecraft:woodland_mansion/corridor_floor"),
    rl!("minecraft:woodland_mansion/entrance"),
    rl!("minecraft:woodland_mansion/indoors_door_1"),
    rl!("minecraft:woodland_mansion/indoors_door_2"),
    rl!("minecraft:woodland_mansion/indoors_wall_1"),
    rl!("minecraft:woodland_mansion/indoors_wall_2"),
    rl!("minecraft:woodland_mansion/roof"),
    rl!("minecraft:woodland_mansion/roof_corner"),
    rl!("minecraft:woodland_mansion/roof_front"),
    rl!("minecraft:woodland_mansion/roof_inner_corner"),
    rl!("minecraft:woodland_mansion/small_wall"),
    rl!("minecraft:woodland_mansion/small_wall_corner"),
    rl!("minecraft:woodland_mansion/wall_corner"),
    rl!("minecraft:woodland_mansion/wall_flat"),
    rl!("minecraft:woodland_mansion/wall_window"),
];

pub const SHIPWRECK_BEACHED: &[ResourceLocation<'static>] = &[
    rl!("minecraft:shipwreck/with_mast"),
    rl!("minecraft:shipwreck/sideways_full"),
    rl!("minecraft:shipwreck/sideways_fronthalf"),
    rl!("minecraft:shipwreck/sideways_backhalf"),
    rl!("minecraft:shipwreck/rightsideup_full"),
    rl!("minecraft:shipwreck/rightsideup_fronthalf"),
    rl!("minecraft:shipwreck/rightsideup_backhalf"),
    rl!("minecraft:shipwreck/with_mast_degraded"),
    rl!("minecraft:shipwreck/rightsideup_full_degraded"),
    rl!("minecraft:shipwreck/rightsideup_fronthalf_degraded"),
    rl!("minecraft:shipwreck/rightsideup_backhalf_degraded"),
];

pub const SHIPWRECK_OCEAN: &[ResourceLocation<'static>] = &[
    rl!("minecraft:shipwreck/with_mast"),
    rl!("minecraft:shipwreck/upsidedown_full"),
    rl!("minecraft:shipwreck/upsidedown_fronthalf"),
    rl!("minecraft:shipwreck/upsidedown_backhalf"),
    rl!("minecraft:shipwreck/sideways_full"),
    rl!("minecraft:shipwreck/sideways_fronthalf"),
    rl!("minecraft:shipwreck/sideways_backhalf"),
    rl!("minecraft:shipwreck/rightsideup_full"),
    rl!("minecraft:shipwreck/rightsideup_fronthalf"),
    rl!("minecraft:shipwreck/rightsideup_backhalf"),
    rl!("minecraft:shipwreck/with_mast_degraded"),
    rl!("minecraft:shipwreck/upsidedown_full_degraded"),
    rl!("minecraft:shipwreck/upsidedown_fronthalf_degraded"),
    rl!("minecraft:shipwreck/upsidedown_backhalf_degraded"),
    rl!("minecraft:shipwreck/sideways_full_degraded"),
    rl!("minecraft:shipwreck/sideways_fronthalf_degraded"),
    rl!("minecraft:shipwreck/sideways_backhalf_degraded"),
    rl!("minecraft:shipwreck/rightsideup_full_degraded"),
    rl!("minecraft:shipwreck/rightsideup_fronthalf_degraded"),
    rl!("minecraft:shipwreck/rightsideup_backhalf_degraded"),
];
