use anyhow::Context;
use mcrs_minecraft_dev_machine::workspace_root;

use glam::{DMat3, DMat4, DVec3};
use mcrs_minecraft_block::block_schema::BlockDefinitionFile;

pub(crate) const DYES: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

const HORIZONTAL: [Facing; 4] = [Facing::North, Facing::South, Facing::West, Facing::East];

#[derive(Clone, Copy)]
enum Facing {
    North,
    South,
    West,
    East,
}

impl Facing {
    fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    fn yaw(self) -> f64 {
        match self {
            Self::South => 0.0,
            Self::West => 90.0,
            Self::North => 180.0,
            Self::East => 270.0,
        }
    }

    fn step(self) -> (f64, f64) {
        match self {
            Self::North => (0.0, -1.0),
            Self::South => (0.0, 1.0),
            Self::East => (1.0, 0.0),
            Self::West => (-1.0, 0.0),
        }
    }

    fn opposite(self) -> Self {
        match self {
            Self::North => Self::South,
            Self::South => Self::North,
            Self::East => Self::West,
            Self::West => Self::East,
        }
    }

    fn clockwise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Literal {
    Text(&'static str),
    Number(u8),
    Boolean(bool),
}

impl Literal {
    pub fn molang(&self) -> String {
        match self {
            Literal::Text(text) => format!("'{text}'"),
            Literal::Number(number) => number.to_string(),
            Literal::Boolean(value) => value.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GeometrySource {
    pub identifier: &'static str,
    pub model: &'static str,
    pub layer: &'static str,
    pub pose: Option<&'static str>,
}

const CHEST: GeometrySource = rest("chest", "minecraft:chest", "main");
const DOUBLE_CHEST_LEFT: GeometrySource =
    rest("double_chest_left", "minecraft:double_chest_left", "main");
const DOUBLE_CHEST_RIGHT: GeometrySource =
    rest("double_chest_right", "minecraft:double_chest_right", "main");
const SHULKER_BOX: GeometrySource = rest("shulker_box", "minecraft:shulker_box", "main");
const STANDING_BANNER: GeometrySource =
    rest("standing_banner", "minecraft:standing_banner", "main");
const STANDING_BANNER_FLAG: GeometrySource = posed(
    "standing_banner.flag",
    "minecraft:standing_banner",
    "flag",
    "banner_flag",
);
const WALL_BANNER: GeometrySource = rest("wall_banner", "minecraft:wall_banner", "main");
const WALL_BANNER_FLAG: GeometrySource = posed(
    "wall_banner.flag",
    "minecraft:wall_banner",
    "flag",
    "banner_flag",
);
const SKELETON_SKULL: GeometrySource = rest("skeleton_skull", "minecraft:skeleton_skull", "main");
const WITHER_SKELETON_SKULL: GeometrySource = rest(
    "wither_skeleton_skull",
    "minecraft:wither_skeleton_skull",
    "main",
);
const ZOMBIE_HEAD: GeometrySource = rest("zombie_head", "minecraft:zombie_head", "main");
const CREEPER_HEAD: GeometrySource = rest("creeper_head", "minecraft:creeper_head", "main");
const PIGLIN_HEAD: GeometrySource = posed(
    "piglin_head",
    "minecraft:piglin_head",
    "main",
    "piglin_head",
);
const DRAGON_SKULL: GeometrySource = posed(
    "dragon_skull",
    "minecraft:dragon_skull",
    "main",
    "dragon_head",
);
const PLAYER_HEAD: GeometrySource = rest("player_head", "minecraft:player_head", "main");
const DECORATED_POT_BASE: GeometrySource =
    rest("decorated_pot_base", "minecraft:decorated_pot_base", "main");
const DECORATED_POT_SIDES: GeometrySource = rest(
    "decorated_pot_sides",
    "minecraft:decorated_pot_sides",
    "main",
);
const ENCHANTING_TABLE_BOOK: GeometrySource = posed(
    "book.enchanting_table_book",
    "minecraft:book",
    "main",
    "enchanting_table_book",
);
const LECTERN_BOOK: GeometrySource = posed(
    "book.lectern_book",
    "minecraft:book",
    "main",
    "lectern_book",
);
const BELL: GeometrySource = rest("bell", "minecraft:bell", "main");

pub const GEOMETRIES: [GeometrySource; 20] = [
    CHEST,
    DOUBLE_CHEST_LEFT,
    DOUBLE_CHEST_RIGHT,
    SHULKER_BOX,
    STANDING_BANNER,
    STANDING_BANNER_FLAG,
    WALL_BANNER,
    WALL_BANNER_FLAG,
    SKELETON_SKULL,
    WITHER_SKELETON_SKULL,
    ZOMBIE_HEAD,
    CREEPER_HEAD,
    PIGLIN_HEAD,
    DRAGON_SKULL,
    PLAYER_HEAD,
    DECORATED_POT_BASE,
    DECORATED_POT_SIDES,
    ENCHANTING_TABLE_BOOK,
    LECTERN_BOOK,
    BELL,
];

const fn rest(name: &'static str, model: &'static str, layer: &'static str) -> GeometrySource {
    GeometrySource {
        identifier: name,
        model,
        layer,
        pose: None,
    }
}

const fn posed(
    name: &'static str,
    model: &'static str,
    layer: &'static str,
    pose: &'static str,
) -> GeometrySource {
    GeometrySource {
        identifier: name,
        model,
        layer,
        pose: Some(pose),
    }
}

impl GeometrySource {
    pub fn identifier(&self) -> String {
        format!("geometry.mcrs.block.{}", self.identifier)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArtefactPlacement {
    pub shape: &'static str,
    pub state: String,
}

#[derive(Clone, Debug)]
pub struct Shape {
    pub geometry: GeometrySource,
    pub texture: String,
    pub tint: Option<u8>,
    pub surface: &'static str,
    pub back_faces: bool,
    pub placement: DMat4,
    pub artefact_placement: Option<ArtefactPlacement>,
}

pub struct Case {
    pub conditions: Vec<(&'static str, Literal)>,
    pub shapes: Vec<Shape>,
}

pub struct BlockShapes {
    pub block: String,
    pub cases: Vec<Case>,
}

impl BlockShapes {
    pub fn path(&self) -> &str {
        self.block.strip_prefix("minecraft:").unwrap_or(&self.block)
    }
}

pub fn block_properties(path: &str) -> anyhow::Result<Vec<(String, Vec<String>)>> {
    let file = workspace_root()
        .context("the working directory lies outside the workspace")?
        .join("assets/mcrs/block_definition")
        .join(format!("{path}.json"));
    let bytes = std::fs::read(&file).with_context(|| file.display().to_string())?;
    let definition: BlockDefinitionFile =
        serde_json::from_slice(&bytes).with_context(|| file.display().to_string())?;
    Ok(definition
        .block
        .description
        .properties
        .0
        .iter()
        .map(|property| {
            let values = property
                .values
                .iter()
                .map(mcrs_minecraft_block::block_schema::PropertyValue::to_text)
                .collect();
            (property.name.to_string(), values)
        })
        .collect())
}

fn translation(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_translation(DVec3::new(x, y, z))
}

fn scale(x: f64, y: f64, z: f64) -> DMat4 {
    DMat4::from_scale(DVec3::new(x, y, z))
}

fn turn_y(degrees: f64) -> DMat4 {
    DMat4::from_rotation_y(degrees.to_radians())
}

fn turn_z(degrees: f64) -> DMat4 {
    DMat4::from_rotation_z(degrees.to_radians())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Faces {
    FrontOnly,
    BothSides,
}

fn shape(
    geometry: GeometrySource,
    texture: String,
    surface: &'static str,
    faces: Faces,
    placement: DMat4,
) -> Shape {
    Shape {
        geometry,
        texture,
        tint: None,
        surface,
        back_faces: faces == Faces::BothSides,
        placement,
        artefact_placement: None,
    }
}

fn from_artefact(mut shape: Shape, name: &'static str, state: &str) -> Shape {
    shape.artefact_placement = Some(ArtefactPlacement {
        shape: name,
        state: state.to_owned(),
    });
    shape
}

fn chests(blocks: &mut Vec<BlockShapes>) -> anyhow::Result<()> {
    let materials = [
        ("chest", "normal"),
        ("trapped_chest", "trapped"),
        ("ender_chest", "ender"),
        ("copper_chest", "copper"),
        ("exposed_copper_chest", "copper_exposed"),
        ("weathered_copper_chest", "copper_weathered"),
        ("oxidized_copper_chest", "copper_oxidized"),
        ("waxed_copper_chest", "copper"),
        ("waxed_exposed_copper_chest", "copper_exposed"),
        ("waxed_weathered_copper_chest", "copper_weathered"),
        ("waxed_oxidized_copper_chest", "copper_oxidized"),
    ];
    for (block, material) in materials {
        let has_type = block_properties(block)?
            .iter()
            .any(|(name, _)| name == "type");
        let types: &[(&str, GeometrySource, &str)] = if has_type {
            &[
                ("single", CHEST, ""),
                ("left", DOUBLE_CHEST_LEFT, "_left"),
                ("right", DOUBLE_CHEST_RIGHT, "_right"),
            ]
        } else {
            &[("single", CHEST, "")]
        };
        let mut cases = Vec::new();
        for facing in HORIZONTAL {
            for &(kind, geometry, suffix) in types {
                let placement = translation(0.5, 0.0, 0.5)
                    * turn_y(-facing.yaw())
                    * translation(-0.5, 0.0, -0.5);
                let texture = format!("minecraft:entity/chest/{material}{suffix}");
                let mut conditions = vec![("facing", Literal::Text(facing.name()))];
                if has_type {
                    conditions.push(("type", Literal::Text(kind)));
                }
                cases.push(Case {
                    conditions,
                    shapes: vec![from_artefact(
                        shape(geometry, texture, "cutout", Faces::FrontOnly, placement),
                        "chest",
                        facing.name(),
                    )],
                });
            }
        }
        blocks.push(BlockShapes {
            block: format!("minecraft:{block}"),
            cases,
        });
    }
    Ok(())
}

fn shulker_boxes(blocks: &mut Vec<BlockShapes>) {
    let rows: [(&str, [[f64; 3]; 3], [f64; 3]); 6] = [
        (
            "down",
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [0.5, -0.4995, 0.5],
        ),
        (
            "up",
            [[1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]],
            [0.5, 1.4995, 0.5],
        ),
        (
            "north",
            [[-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]],
            [0.5, 0.5, -0.4995],
        ),
        (
            "south",
            [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
            [0.5, 0.5, 1.4995],
        ),
        (
            "west",
            [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
            [-0.4995, 0.5, 0.5],
        ),
        (
            "east",
            [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]],
            [1.4995, 0.5, 0.5],
        ),
    ];
    let colours = std::iter::once(None).chain(DYES.iter().map(Some));
    for colour in colours {
        let (block, texture) = match colour {
            None => (
                "shulker_box".to_owned(),
                "minecraft:entity/shulker/shulker".to_owned(),
            ),
            Some(colour) => (
                format!("{colour}_shulker_box"),
                format!("minecraft:entity/shulker/shulker_{colour}"),
            ),
        };
        let cases = rows
            .iter()
            .map(|(facing, matrix, [tx, ty, tz])| {
                let linear = DMat3::from_cols_array_2d(matrix).transpose() * 0.9995;
                let placement = translation(*tx, *ty, *tz) * DMat4::from_mat3(linear);
                Case {
                    conditions: vec![("facing", Literal::Text(facing))],
                    shapes: vec![from_artefact(
                        shape(
                            SHULKER_BOX,
                            texture.clone(),
                            "cutout",
                            Faces::BothSides,
                            placement,
                        ),
                        "shulker_box",
                        facing,
                    )],
                }
            })
            .collect();
        blocks.push(BlockShapes {
            block: format!("minecraft:{block}"),
            cases,
        });
    }
}

fn banner_shapes(
    [pole, flag]: [GeometrySource; 2],
    dye: u8,
    angle: f64,
    artefact: &'static str,
    state: &str,
) -> Vec<Shape> {
    let placement =
        translation(0.5, 0.0, 0.5) * turn_y(-angle) * scale(2.0 / 3.0, -2.0 / 3.0, -2.0 / 3.0);
    let pole = shape(
        pole,
        "minecraft:entity/banner/banner_base".to_owned(),
        "opaque",
        Faces::FrontOnly,
        placement,
    );
    let mut flag = shape(
        flag,
        "minecraft:entity/banner/base".to_owned(),
        "opaque",
        Faces::FrontOnly,
        placement,
    );
    flag.tint = Some(dye);
    vec![
        from_artefact(pole, artefact, state),
        from_artefact(flag, artefact, state),
    ]
}

fn banners(blocks: &mut Vec<BlockShapes>) {
    for (dye, colour) in (0u8..).zip(DYES) {
        let standing = (0u8..16)
            .map(|rotation| Case {
                conditions: vec![("rotation", Literal::Number(rotation))],
                shapes: banner_shapes(
                    [STANDING_BANNER, STANDING_BANNER_FLAG],
                    dye,
                    22.5 * f64::from(rotation),
                    "standing_banner",
                    &rotation.to_string(),
                ),
            })
            .collect();
        blocks.push(BlockShapes {
            block: format!("minecraft:{colour}_banner"),
            cases: standing,
        });
        let wall = HORIZONTAL
            .into_iter()
            .map(|facing| Case {
                conditions: vec![("facing", Literal::Text(facing.name()))],
                shapes: banner_shapes(
                    [WALL_BANNER, WALL_BANNER_FLAG],
                    dye,
                    facing.yaw(),
                    "wall_banner",
                    facing.name(),
                ),
            })
            .collect();
        blocks.push(BlockShapes {
            block: format!("minecraft:{colour}_wall_banner"),
            cases: wall,
        });
    }
}

fn heads(blocks: &mut Vec<BlockShapes>) {
    let kinds = [
        (
            "skeleton_skull",
            "skeleton_wall_skull",
            SKELETON_SKULL,
            "skeleton/skeleton",
        ),
        (
            "wither_skeleton_skull",
            "wither_skeleton_wall_skull",
            WITHER_SKELETON_SKULL,
            "skeleton/wither_skeleton",
        ),
        (
            "zombie_head",
            "zombie_wall_head",
            ZOMBIE_HEAD,
            "zombie/zombie",
        ),
        (
            "creeper_head",
            "creeper_wall_head",
            CREEPER_HEAD,
            "creeper/creeper",
        ),
        (
            "piglin_head",
            "piglin_wall_head",
            PIGLIN_HEAD,
            "piglin/piglin",
        ),
        (
            "dragon_head",
            "dragon_wall_head",
            DRAGON_SKULL,
            "enderdragon/dragon",
        ),
        (
            "player_head",
            "player_wall_head",
            PLAYER_HEAD,
            "player/wide/steve",
        ),
    ];
    for (standing, wall, geometry, texture) in kinds {
        let texture = format!("minecraft:entity/{texture}");
        let head = |placement| {
            shape(
                geometry,
                texture.clone(),
                "blend",
                Faces::BothSides,
                placement,
            )
        };
        let standing_cases = (0u8..16)
            .map(|rotation| {
                let placement = translation(0.5, 0.0, 0.5)
                    * turn_y(-22.5 * f64::from(rotation))
                    * scale(-1.0, -1.0, 1.0);
                Case {
                    conditions: vec![("rotation", Literal::Number(rotation))],
                    shapes: vec![from_artefact(
                        head(placement),
                        "standing_head",
                        &rotation.to_string(),
                    )],
                }
            })
            .collect();
        blocks.push(BlockShapes {
            block: format!("minecraft:{standing}"),
            cases: standing_cases,
        });
        let wall_cases = HORIZONTAL
            .into_iter()
            .map(|facing| {
                let (sx, sz) = facing.step();
                let placement = translation(0.5 - 0.25 * sx, 0.25, 0.5 - 0.25 * sz)
                    * turn_y(-facing.opposite().yaw())
                    * scale(-1.0, -1.0, 1.0);
                Case {
                    conditions: vec![("facing", Literal::Text(facing.name()))],
                    shapes: vec![from_artefact(head(placement), "wall_head", facing.name())],
                }
            })
            .collect();
        blocks.push(BlockShapes {
            block: format!("minecraft:{wall}"),
            cases: wall_cases,
        });
    }
}

fn decorated_pot(blocks: &mut Vec<BlockShapes>) {
    let cases = HORIZONTAL
        .into_iter()
        .map(|facing| {
            let placement = translation(0.5, 0.5, 0.5)
                * turn_y(180.0 - facing.yaw())
                * translation(-0.5, -0.5, -0.5);
            let layer = |geometry: GeometrySource, texture: &str| {
                from_artefact(
                    shape(
                        geometry,
                        format!("minecraft:entity/decorated_pot/{texture}"),
                        "opaque",
                        Faces::FrontOnly,
                        placement,
                    ),
                    "decorated_pot",
                    facing.name(),
                )
            };
            Case {
                conditions: vec![("facing", Literal::Text(facing.name()))],
                shapes: vec![
                    layer(DECORATED_POT_BASE, "decorated_pot_base"),
                    layer(DECORATED_POT_SIDES, "decorated_pot_side"),
                ],
            }
        })
        .collect();
    blocks.push(BlockShapes {
        block: "minecraft:decorated_pot".to_owned(),
        cases,
    });
}

fn books_and_bell(blocks: &mut Vec<BlockShapes>) {
    let book_texture = "minecraft:entity/enchantment/enchanting_table_book";
    blocks.push(BlockShapes {
        block: "minecraft:enchanting_table".to_owned(),
        cases: vec![Case {
            conditions: Vec::new(),
            shapes: vec![shape(
                ENCHANTING_TABLE_BOOK,
                book_texture.to_owned(),
                "opaque",
                Faces::FrontOnly,
                translation(0.5, 0.85, 0.5) * turn_z(80.0),
            )],
        }],
    });
    let lectern = HORIZONTAL
        .into_iter()
        .map(|facing| Case {
            conditions: vec![
                ("facing", Literal::Text(facing.name())),
                ("has_book", Literal::Boolean(true)),
            ],
            shapes: vec![shape(
                LECTERN_BOOK,
                book_texture.to_owned(),
                "opaque",
                Faces::FrontOnly,
                translation(0.5, 1.0625, 0.5)
                    * turn_y(-facing.clockwise().yaw())
                    * turn_z(67.5)
                    * translation(0.0, -0.125, 0.0),
            )],
        })
        .collect();
    blocks.push(BlockShapes {
        block: "minecraft:lectern".to_owned(),
        cases: lectern,
    });
    blocks.push(BlockShapes {
        block: "minecraft:bell".to_owned(),
        cases: vec![Case {
            conditions: Vec::new(),
            shapes: vec![shape(
                BELL,
                "minecraft:entity/bell/bell_body".to_owned(),
                "opaque",
                Faces::FrontOnly,
                DMat4::IDENTITY,
            )],
        }],
    });
}

pub fn all() -> anyhow::Result<Vec<BlockShapes>> {
    let mut blocks = Vec::new();
    chests(&mut blocks)?;
    shulker_boxes(&mut blocks);
    banners(&mut blocks);
    heads(&mut blocks);
    decorated_pot(&mut blocks);
    books_and_bell(&mut blocks);
    Ok(blocks)
}
