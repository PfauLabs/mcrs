use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_predicate::state_properties::{StatePropertiesPredicate, ValueMatcher};
use mcrs_minecraft_item::component::common::NbtPredicate;
use mcrs_minecraft_item::component::predicate::BlockPredicate;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::shapes::{
    BLOCK_PREDICATE_BLOCKS, BLOCK_PREDICATE_NBT, BLOCK_PREDICATE_STATE,
};
use mcrs_minecraft_item_shape::{EntryKey, EntrySet, Leaf, ShapeError, Typed, ValueRef, ValueView};
use mcrs_minecraft_location_predicate::BakedBlockPredicate;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registries::{IdSet, Registries};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_wire::Decode;
use mcrs_voxel::BlockStateId;

const EXACT_CASE: u32 = 1;
const RANGED_CASE: u32 = 0;
const RANGE_MIN: u8 = 0;
const RANGE_MAX: u8 = 1;

#[derive(Clone, Copy)]
pub(crate) struct CanPlaceOn<'a>(ValueRef<'a>);

impl<'a> Typed<'a> for CanPlaceOn<'a> {
    const TYPE: ComponentType = ComponentType(DataComponentType::CanPlaceOn.id().number());

    fn read(value: ValueRef<'a>) -> Option<Self> {
        Some(Self(value))
    }
}

impl CanPlaceOn<'_> {
    pub(crate) fn allows(
        self,
        registries: &Registries,
        definitions: &BlockDefinitions,
        state: BlockStateId,
        block_entity: impl Fn() -> Option<NbtCompound>,
    ) -> bool {
        let Ok(ValueView::Elements(elements)) = ValueView::of(self.0) else {
            return false;
        };
        for element in elements {
            let Ok(element) = element else {
                continue;
            };
            let Ok(predicate) = read_predicate(element, registries, definitions) else {
                continue;
            };
            let Ok(baked) = BakedBlockPredicate::bake(&predicate, registries, definitions) else {
                continue;
            };
            let data = predicate.nbt.is_some().then(&block_entity).flatten();
            if baked.matches_state(Some(state), data.as_ref()) {
                return true;
            }
        }
        false
    }
}

fn present(value: ValueRef<'_>) -> Result<Option<ValueRef<'_>>, ShapeError> {
    match ValueView::of(value)? {
        ValueView::Optional(inner) => Ok(inner),
        _ => Err(ShapeError::Malformed),
    }
}

fn read_predicate(
    element: ValueRef<'_>,
    registries: &Registries,
    definitions: &BlockDefinitions,
) -> Result<BlockPredicate, ShapeError> {
    let ValueView::Record(record) = ValueView::of(element)? else {
        return Err(ShapeError::Malformed);
    };
    let blocks = present(record.field(BLOCK_PREDICATE_BLOCKS)?)?
        .map(|set| block_set(set, registries, definitions))
        .transpose()?;
    let state = present(record.field(BLOCK_PREDICATE_STATE)?)?
        .map(state_properties)
        .transpose()?;
    let nbt = present(record.field(BLOCK_PREDICATE_NBT)?)?
        .map(nbt_predicate)
        .transpose()?;
    Ok(BlockPredicate {
        blocks,
        state,
        nbt,
        ..BlockPredicate::default()
    })
}

fn block_set(
    value: ValueRef<'_>,
    registries: &Registries,
    definitions: &BlockDefinitions,
) -> Result<IdSet<Block>, ShapeError> {
    match ValueView::of(value)? {
        ValueView::EntrySet(EntrySet::Tag(number)) => {
            let tags = registries.tags::<Block>().ok_or(ShapeError::Malformed)?;
            tags.iter()
                .find_map(|(tag, _)| (i32::try_from(tag.index()) == Ok(number)).then_some(tag))
                .map(IdSet::Tag)
                .ok_or(ShapeError::Malformed)
        }
        ValueView::EntrySet(EntrySet::Ids(ids)) => {
            let count = definitions.blocks().len();
            let mut list = Vec::new();
            for id in ids {
                let id = u16::try_from(id?)
                    .ok()
                    .and_then(|id| Id::checked(id, count))
                    .ok_or(ShapeError::Malformed)?;
                list.push(id);
            }
            Ok(IdSet::List(list.into()))
        }
        _ => Err(ShapeError::Malformed),
    }
}

fn state_properties(value: ValueRef<'_>) -> Result<StatePropertiesPredicate, ShapeError> {
    let ValueView::Entries(entries) = ValueView::of(value)? else {
        return Err(ShapeError::Malformed);
    };
    let mut properties = Vec::new();
    for entry in entries {
        let (EntryKey::Value(name), matcher) = entry? else {
            return Err(ShapeError::Malformed);
        };
        let ValueView::Leaf(Leaf::String(name)) = ValueView::of(name)? else {
            return Err(ShapeError::Malformed);
        };
        properties.push((name.to_owned(), value_matcher(matcher)?));
    }
    Ok(StatePropertiesPredicate(properties))
}

fn value_matcher(value: ValueRef<'_>) -> Result<ValueMatcher, ShapeError> {
    let ValueView::Case { index, value } = ValueView::of(value)? else {
        return Err(ShapeError::Malformed);
    };
    match (index, ValueView::of(value)?) {
        (EXACT_CASE, ValueView::Leaf(Leaf::String(text))) => {
            Ok(ValueMatcher::Exact(text.to_owned()))
        }
        (RANGED_CASE, ValueView::Record(record)) => Ok(ValueMatcher::Ranged {
            min: bound(record.field(RANGE_MIN)?)?,
            max: bound(record.field(RANGE_MAX)?)?,
        }),
        _ => Err(ShapeError::Malformed),
    }
}

fn bound(value: ValueRef<'_>) -> Result<Option<String>, ShapeError> {
    let Some(value) = present(value)? else {
        return Ok(None);
    };
    match ValueView::of(value)? {
        ValueView::Leaf(Leaf::String(text)) => Ok(Some(text.to_owned())),
        _ => Err(ShapeError::Malformed),
    }
}

fn nbt_predicate(value: ValueRef<'_>) -> Result<NbtPredicate, ShapeError> {
    let ValueView::Nbt(mut bytes) = ValueView::of(value)? else {
        return Err(ShapeError::Malformed);
    };
    NbtPredicate::decode(&mut bytes).map_err(|_| ShapeError::Malformed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_item_registries::registry_names::RegistryNames;
    use mcrs_minecraft_item_shape::shapes::SHAPES;
    use mcrs_minecraft_item_stack_saved::read_saved_bytes;
    use mcrs_minecraft_item_table::ItemTable;
    use mcrs_minecraft_registry_fixtures::{test_corpus, test_registries};

    fn bytes(snbt: &str) -> Vec<u8> {
        let items = ItemTable::leak([]);
        let names = RegistryNames::new(test_registries(), &items);
        let tag =
            mcrs_minecraft_snbt::parse_tag(snbt).unwrap_or_else(|error| panic!("{snbt}: {error}"));
        let mut out = Vec::new();
        read_saved_bytes(CanPlaceOn::TYPE, &tag, &names, &mut out)
            .unwrap_or_else(|error| panic!("{snbt}: {error:?}"))
            .unwrap_or_else(|| panic!("{snbt}: no shape"));
        out
    }

    fn state(name: &str, values: &[(&str, &str)]) -> BlockStateId {
        let entry = test_corpus()
            .0
            .block(&format!("minecraft:{name}"))
            .unwrap_or_else(|| panic!("{name}"));
        values
            .iter()
            .fold(entry.default_state_id, |state, (property, value)| {
                entry
                    .with_text(state, property, value)
                    .unwrap_or_else(|| panic!("{name} {property} {value}"))
            })
    }

    fn compound(snbt: &str) -> NbtCompound {
        mcrs_minecraft_snbt::parse_compound(snbt).unwrap_or_else(|error| panic!("{snbt}: {error}"))
    }

    fn allows(component: &str, clicked: BlockStateId, entity: Option<&str>) -> bool {
        let data = bytes(component);
        let value =
            ValueRef::new(&SHAPES, CanPlaceOn::TYPE, &data).expect("the component has a shape");
        let entity = entity.map(compound);
        CanPlaceOn(value).allows(test_registries(), &test_corpus().0, clicked, || {
            entity.clone()
        })
    }

    struct Case {
        rule: &'static str,
        component: &'static str,
        block: &'static str,
        properties: &'static [(&'static str, &'static str)],
        entity: Option<&'static str>,
        passes: bool,
    }

    const BANNER: &str = r#"{id: "minecraft:banner", x: 1, y: 2, z: 3}"#;

    const fn case(
        rule: &'static str,
        component: &'static str,
        block: &'static str,
        entity: Option<&'static str>,
        passes: bool,
    ) -> Case {
        Case {
            rule,
            component,
            block,
            properties: &[],
            entity,
            passes,
        }
    }

    const fn with(mut case: Case, properties: &'static [(&'static str, &'static str)]) -> Case {
        case.properties = properties;
        case
    }

    const CASES: [Case; 16] = [
        case(
            "PLC-INV-003",
            r#"[{blocks: "minecraft:stone"}]"#,
            "stone",
            None,
            true,
        ),
        case(
            "PLC-INV-003",
            r#"[{blocks: "minecraft:dirt"}]"#,
            "stone",
            None,
            false,
        ),
        case(
            "PLC-INV-003",
            r##"[{blocks: "#minecraft:logs"}]"##,
            "oak_log",
            None,
            true,
        ),
        case(
            "PLC-INV-003",
            r##"[{blocks: "#minecraft:logs"}]"##,
            "stone",
            None,
            false,
        ),
        case(
            "PLC-INV-011",
            r#"[{blocks: "minecraft:short_grass"}]"#,
            "short_grass",
            None,
            true,
        ),
        case(
            "PLC-INV-011",
            r#"[{blocks: "minecraft:dirt"}]"#,
            "short_grass",
            None,
            false,
        ),
        case(
            "PLC-INV-012",
            r#"[{blocks: "minecraft:stone", state: {foo: "bar"}}]"#,
            "stone",
            None,
            false,
        ),
        case(
            "PLC-INV-012",
            r#"[{blocks: "minecraft:oak_log", state: {axis: "w"}}]"#,
            "oak_log",
            None,
            false,
        ),
        with(
            case(
                "PLC-INV-012",
                r#"[{blocks: "minecraft:oak_log", state: {axis: "x"}}]"#,
                "oak_log",
                None,
                true,
            ),
            &[("axis", "x")],
        ),
        with(
            case("PLC-INV-012", RANGE, "wheat", None, true),
            &[("age", "5")],
        ),
        with(
            case("PLC-INV-012", RANGE, "wheat", None, false),
            &[("age", "1")],
        ),
        case(
            "PLC-INV-012",
            r#"[{blocks: "minecraft:stone", state: {foo: "bar"}}, {blocks: "minecraft:stone"}]"#,
            "stone",
            None,
            true,
        ),
        case(
            "PLC-INV-012",
            r#"[{blocks: "minecraft:white_banner", components: {"minecraft:custom_name": "x"}}]"#,
            "white_banner",
            None,
            true,
        ),
        case(
            "PLC-INV-014",
            r#"[{blocks: "minecraft:stone", nbt: "{}"}]"#,
            "stone",
            None,
            false,
        ),
        case(
            "PLC-INV-014",
            r#"[{blocks: "minecraft:white_banner", nbt: "{id:\"minecraft:banner\"}"}]"#,
            "white_banner",
            Some(BANNER),
            true,
        ),
        case(
            "PLC-INV-014",
            r#"[{blocks: "minecraft:white_banner", nbt: "{id:\"minecraft:chest\"}"}]"#,
            "white_banner",
            Some(BANNER),
            false,
        ),
    ];

    const RANGE: &str = r#"[{blocks: "minecraft:wheat", state: {age: {min: "3", max: "6"}}}]"#;

    #[test]
    fn the_component_passes_for_the_clicked_block_plc_inv_003_011_012_013_014() {
        for case in CASES {
            assert_eq!(
                allows(
                    case.component,
                    state(case.block, case.properties),
                    case.entity
                ),
                case.passes,
                "{} {} {}",
                case.rule,
                case.block,
                case.component
            );
        }
    }
}
