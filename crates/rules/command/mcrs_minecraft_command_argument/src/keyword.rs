use crate::keyword_error::KeywordError;
use mcrs_command_reader::{Argument, ArgumentType, Reader, StringArgument};
use mcrs_command_syntax::{SuggestionBuilder, SyntaxError};
use mcrs_minecraft_command::text_matches;
use mcrs_minecraft_core::LookAnchor;
use mcrs_minecraft_core::heightmap::HeightmapName;
use mcrs_minecraft_game_mode::GameMode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameModeArgument;

impl GameModeArgument {
    pub fn suggest<T>(builder: &mut SuggestionBuilder<'_, '_, T>) {
        builder.suggest_matching(GameMode::ALL.map(GameMode::name), text_matches);
    }
}

impl ArgumentType for GameModeArgument {
    type Value<'a> = GameMode;
    type Error = KeywordError;
}

impl<S> Argument<S> for GameModeArgument {
    fn parse(&self, reader: &mut Reader<'_>, _: &S) -> Result<GameMode, SyntaxError<KeywordError>> {
        let word = StringArgument::Word.read(reader)?.span;
        word.text(reader.input()).parse().map_err(|_| {
            SyntaxError::argument(KeywordError::GameModeInvalid(word), reader.cursor())
        })
    }
}

pub fn by_name<T: Copy>(table: &[(&str, T)], text: &str) -> Option<T> {
    table
        .iter()
        .find(|(name, _)| *name == text)
        .map(|&(_, value)| value)
}

const ANCHORS: [(&str, LookAnchor); 2] = [("feet", LookAnchor::Feet), ("eyes", LookAnchor::Eyes)];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityAnchorArgument;

impl EntityAnchorArgument {
    pub fn suggest<T>(builder: &mut SuggestionBuilder<'_, '_, T>) {
        builder.suggest_matching(ANCHORS.map(|(name, _)| name), text_matches);
    }
}

impl ArgumentType for EntityAnchorArgument {
    type Value<'a> = LookAnchor;
    type Error = KeywordError;
}

impl<S> Argument<S> for EntityAnchorArgument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<LookAnchor, SyntaxError<KeywordError>> {
        let start = reader.cursor();
        let word = StringArgument::Word.read(reader)?.span;
        let text = word.text(reader.input());
        let Some(anchor) = by_name(&ANCHORS, text) else {
            reader.set_cursor(start);
            return Err(SyntaxError::argument(
                KeywordError::AnchorInvalid(word),
                start,
            ));
        };
        Ok(anchor)
    }
}

const HEIGHTMAPS: [(&str, HeightmapName); 4] = [
    ("world_surface", HeightmapName::WorldSurface),
    ("ocean_floor", HeightmapName::OceanFloor),
    ("motion_blocking", HeightmapName::MotionBlocking),
    (
        "motion_blocking_no_leaves",
        HeightmapName::MotionBlockingNoLeaves,
    ),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeightmapArgument;

impl HeightmapArgument {
    pub fn suggest<T>(builder: &mut SuggestionBuilder<'_, '_, T>) {
        builder.suggest_matching(HEIGHTMAPS.map(|(name, _)| name), text_matches);
    }
}

impl ArgumentType for HeightmapArgument {
    type Value<'a> = HeightmapName;
    type Error = KeywordError;
}

impl<S> Argument<S> for HeightmapArgument {
    fn parse(
        &self,
        reader: &mut Reader<'_>,
        _: &S,
    ) -> Result<HeightmapName, SyntaxError<KeywordError>> {
        let word = StringArgument::Word.read(reader)?.span;
        by_name(&HEIGHTMAPS, word.text(reader.input())).ok_or(SyntaxError::argument(
            KeywordError::EnumInvalid(word),
            reader.cursor(),
        ))
    }
}
