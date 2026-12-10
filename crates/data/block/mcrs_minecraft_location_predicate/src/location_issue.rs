use core::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum LocationIssue {
    UnloadedBlockTags,
    UnloadedFluidTags,
    UnloadedBiomeTags,
    UnloadedStructureTags,
    UnloadedDimensions,
}

impl fmt::Display for LocationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let missing = match self {
            LocationIssue::UnloadedBlockTags => "block tags",
            LocationIssue::UnloadedFluidTags => "fluid tags",
            LocationIssue::UnloadedBiomeTags => "biome tags",
            LocationIssue::UnloadedStructureTags => "structure tags",
            LocationIssue::UnloadedDimensions => "dimension registry",
        };
        write!(f, "the registry set has no {missing}")
    }
}

impl core::error::Error for LocationIssue {}
