use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_item_component_key::component_type::ComponentType;
use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_shape::{Typed, ValueRef, ValueView};
use mcrs_minecraft_location_predicate::{BakedBlockPredicate, BlockForm};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_registries::Registries;
use mcrs_voxel::BlockStateId;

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
            let Ok(baked) =
                BakedBlockPredicate::bake(element, BlockForm::Held, registries, definitions)
            else {
                continue;
            };
            let data = baked.reads_block_entity().then(&block_entity).flatten();
            if baked.matches_state(Some(state), data.as_ref()) {
                return true;
            }
        }
        false
    }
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
