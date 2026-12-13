use mcrs_command_reader::StringValue;
use mcrs_command_syntax::Span;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Copy, Debug)]
pub(crate) enum ListOption<'a> {
    Name {
        name: StringValue<'a>,
        negated: bool,
    },
    GameMode {
        mode: GameMode,
        negated: bool,
    },
    Team {
        team: &'a str,
        negated: bool,
    },
    Type {
        entity_type: EntityType,
        negated: bool,
    },
    TypeTag {
        tag: ResourceLocation<'a>,
        negated: bool,
    },
    Tag {
        tag: &'a str,
        negated: bool,
    },
    Nbt {
        negated: bool,
    },
    Scores {
        empty: bool,
    },
    Advancements {
        empty: bool,
    },
    Predicate {
        id: ResourceLocation<'a>,
        span: Span,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct TypeTag<'a> {
    pub(crate) tag: ResourceLocation<'a>,
    pub(crate) start: usize,
}
