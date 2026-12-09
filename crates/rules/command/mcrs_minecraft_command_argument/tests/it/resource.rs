use mcrs_command_reader::{Argument, Reader};
use mcrs_minecraft_command::{CommandLevel, Lookup, NoLookup, Source};
use mcrs_minecraft_command_argument::{ResourceArgument, ResourceOrTagArgument};
use mcrs_minecraft_resource::ResourceLocation;

struct Unsynced;

impl Lookup for Unsynced {
    fn entries(&self, _: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        core::iter::empty()
    }

    fn tags(&self, _: ResourceLocation<'static>) -> impl Iterator<Item = &str> {
        core::iter::empty()
    }

    fn skips_existence_check(&self, _: ResourceLocation<'static>) -> bool {
        true
    }

    fn tag_contains(
        &self,
        _: ResourceLocation<'static>,
        _: ResourceLocation<'_>,
        _: ResourceLocation<'static>,
    ) -> bool {
        false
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

fn accepts<L: Lookup, A: for<'a> Argument<Source<'a, L>>>(
    argument: &A,
    lookup: &L,
    input: &str,
) -> bool {
    let source = Source::new(CommandLevel::Gamemasters, lookup);
    argument.parse(&mut Reader::at(input, 0), &source).is_ok()
}

#[test]
fn only_a_lookup_that_lacks_the_registry_skips_the_existence_check() {
    const STRUCTURE: ResourceLocation<'static> =
        mcrs_minecraft_resource::rl!("minecraft:worldgen/structure");
    let resource = ResourceArgument {
        registry: STRUCTURE,
    };
    let resource_or_tag = ResourceOrTagArgument {
        registry: STRUCTURE,
    };
    for input in ["minecraft:nope", "#minecraft:nope"] {
        assert!(accepts(&resource_or_tag, &Unsynced, input), "{input}");
        assert!(!accepts(&resource_or_tag, &NoLookup, input), "{input}");
    }
    assert!(accepts(&resource, &Unsynced, "minecraft:nope"));
    assert!(!accepts(&resource, &NoLookup, "minecraft:nope"));
}
