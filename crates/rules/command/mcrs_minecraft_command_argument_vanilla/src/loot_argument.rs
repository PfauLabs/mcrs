use core::fmt;
use mcrs_command_reader::{Argument, ArgumentType, Reader};
use mcrs_command_syntax::{Span, SuggestionBuilder, SyntaxError};
use mcrs_minecraft_command::{
    Lookup, LootCheck, LootDefinition, LootFault, LootKind, ResourceError, Source,
    SpannedIdentifier, identifier_matches, read_identifier,
};
use mcrs_minecraft_loot::context_key_set_keys::ContextKeySet;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_resource::ResourceLocation;
use mcrs_minecraft_snbt::{SnbtError, read_tag};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LootArgument {
    pub kind: LootKind,
    pub key_set: ContextKeySet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LootText<'a> {
    input: &'a str,
    start: usize,
}

impl LootText<'_> {
    pub fn read(&self) -> Result<NbtTag, SnbtError> {
        read_tag(self.input, self.start).map(|(tag, _)| tag)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LootValue<'a> {
    Named(ResourceLocation<'a>),
    Inline(LootText<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LootError {
    NoSuchElement {
        span: Span,
        registry: ResourceLocation<'static>,
    },
    FailedToParse(&'static str),
    ValidationFailed,
    Snbt(SnbtError),
}

impl fmt::Display for LootError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LootError::NoSuchElement { .. } => f.write_str("unknown registry entry"),
            LootError::FailedToParse(cause) => write!(f, "failed to parse: {cause}"),
            LootError::ValidationFailed => f.write_str("validation failed"),
            LootError::Snbt(error) => fmt::Display::fmt(error, f),
        }
    }
}

impl core::error::Error for LootError {}

impl LootArgument {
    pub fn suggest<'t, L: Lookup, T>(
        &self,
        source: &'t Source<'_, L>,
        builder: &mut SuggestionBuilder<'t, '_, T>,
    ) {
        builder.suggest_matching(
            source.lookup.entries(self.kind.registry()),
            identifier_matches,
        );
    }

    fn check<L: Lookup>(
        &self,
        source: &Source<'_, L>,
        definition: LootDefinition<'_>,
        position: usize,
    ) -> Result<(), SyntaxError<LootError>> {
        let check = LootCheck {
            kind: self.kind,
            key_set: self.key_set,
        };
        source
            .lookup
            .check_loot(check, definition)
            .map_err(|fault| {
                let error = match fault {
                    LootFault::Unresolved(cause) => LootError::FailedToParse(cause),
                    _ => LootError::ValidationFailed,
                };
                SyntaxError::argument(error, position)
            })
    }
}

impl ArgumentType for LootArgument {
    type Value<'a> = LootValue<'a>;
    type Error = LootError;
}

impl<L: Lookup> Argument<Source<'_, L>> for LootArgument {
    fn parse<'a>(
        &self,
        reader: &mut Reader<'a>,
        source: &Source<'_, L>,
    ) -> Result<LootValue<'a>, SyntaxError<LootError>> {
        reader.skip_whitespace();
        let start = reader.cursor();
        let named: Result<SpannedIdentifier<'a>, SyntaxError<ResourceError>> =
            read_identifier(reader);
        if let Ok(SpannedIdentifier { identifier, span }) = named
            && !span.is_empty()
        {
            let registry = self.kind.registry();
            let lookup = source.lookup;
            if lookup.has_registry(registry) && !lookup.has_entry(registry, identifier) {
                return Err(SyntaxError::argument(
                    LootError::NoSuchElement { span, registry },
                    reader.cursor(),
                ));
            }
            self.check(source, LootDefinition::Named(identifier), reader.cursor())?;
            return Ok(LootValue::Named(identifier));
        }
        let (tag, end) = read_tag(reader.input(), start)
            .map_err(|error| SyntaxError::argument(LootError::Snbt(error), error.position))?;
        reader.set_cursor(end);
        self.check(source, LootDefinition::Inline(&tag), end)?;
        Ok(LootValue::Inline(LootText {
            input: reader.input(),
            start,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_command_syntax::ErrorKind;
    use mcrs_minecraft_command::CommandLevel;

    struct Host {
        fault: Option<LootFault>,
    }

    impl Lookup for Host {
        fn entries(&self, registry: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
            (registry == LootKind::Predicate.registry())
                .then_some("minecraft:known")
                .into_iter()
        }

        fn tags(&self, _: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
            core::iter::empty()
        }

        fn tag_contains(
            &self,
            _: ResourceLocation<'static>,
            _: ResourceLocation<'_>,
            _: ResourceLocation<'static>,
        ) -> bool {
            false
        }

        fn check_loot(&self, _: LootCheck, _: LootDefinition<'_>) -> Result<(), LootFault> {
            self.fault.map_or(Ok(()), Err)
        }

        fn player_names(&self) -> impl Iterator<Item = &str> {
            core::iter::empty()
        }

        fn dimensions(&self) -> impl Iterator<Item = &str> {
            core::iter::empty()
        }

        fn tag_entries(
            &self,
            _: ResourceLocation<'static>,
            _: ResourceLocation<'_>,
        ) -> impl Iterator<Item = &str> {
            core::iter::empty()
        }
    }

    const ARGUMENT: LootArgument = LootArgument {
        kind: LootKind::Predicate,
        key_set: ContextKeySet::CommandPredicate,
    };

    fn parse(
        input: &str,
        fault: Option<LootFault>,
    ) -> Result<(bool, usize), SyntaxError<LootError>> {
        let host = Host { fault };
        let source = Source::new(CommandLevel::default(), &host);
        let mut reader = Reader::at(input, 0);
        let value = ARGUMENT.parse(&mut reader, &source)?;
        Ok((matches!(value, LootValue::Named(_)), reader.cursor()))
    }

    fn error(input: &str, fault: Option<LootFault>) -> (Option<LootError>, usize) {
        let error = parse(input, fault).unwrap_err();
        let position = error.position.expect("a loot error has a position");
        match error.kind {
            ErrorKind::Argument(kind) => (Some(kind), position),
            ErrorKind::Library(_) => (None, position),
        }
    }

    #[test]
    fn an_identifier_text_is_a_name_and_the_rest_is_an_inline_definition() {
        for (input, named, end) in [
            ("minecraft:known rest", true, 15),
            ("{type:\"x\"} rest", false, 10),
            ("Foo", false, 3),
        ] {
            assert_eq!(parse(input, None).unwrap(), (named, end), "{input}");
        }
    }

    #[test]
    fn a_name_outside_the_registry_fails_after_the_identifier() {
        let (error, position) = error("true", None);
        assert!(matches!(
            error,
            Some(LootError::NoSuchElement { registry, .. }) if registry == LootKind::Predicate.registry()
        ));
        assert_eq!(position, 4);
    }

    #[test]
    fn a_text_that_is_not_snbt_fails_with_the_snbt_error() {
        let (error, position) = error("#foo", None);
        assert!(matches!(error, Some(LootError::Snbt(_))));
        assert_eq!(position, 0);
    }

    #[test]
    fn a_fault_of_the_host_ends_after_the_value() {
        let unresolved = Some(LootFault::Unresolved("cause"));
        assert_eq!(
            error("{} x", unresolved),
            (Some(LootError::FailedToParse("cause")), 2)
        );
        assert_eq!(
            error("minecraft:known", Some(LootFault::NotAllowed)),
            (Some(LootError::ValidationFailed), 15)
        );
    }
}
