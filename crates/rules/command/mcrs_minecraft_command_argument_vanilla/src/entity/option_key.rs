#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Name,
    Distance,
    Level,
    X,
    Y,
    Z,
    Dx,
    Dy,
    Dz,
    XRotation,
    YRotation,
    Limit,
    Sort,
    GameMode,
    Team,
    Type,
    Tag,
    Nbt,
    Scores,
    Advancements,
    Predicate,
}

pub(crate) struct KeyEntry {
    pub(crate) name: &'static str,
    pub(crate) key: Key,
    pub(crate) tooltip: &'static str,
}

const fn entry(key: Key, name: &'static str, tooltip: &'static str) -> KeyEntry {
    KeyEntry { name, key, tooltip }
}

pub(crate) const KEYS: [KeyEntry; 21] = [
    entry(
        Key::Name,
        "name",
        "argument.entity.options.name.description",
    ),
    entry(
        Key::Distance,
        "distance",
        "argument.entity.options.distance.description",
    ),
    entry(
        Key::Level,
        "level",
        "argument.entity.options.level.description",
    ),
    entry(Key::X, "x", "argument.entity.options.x.description"),
    entry(Key::Y, "y", "argument.entity.options.y.description"),
    entry(Key::Z, "z", "argument.entity.options.z.description"),
    entry(Key::Dx, "dx", "argument.entity.options.dx.description"),
    entry(Key::Dy, "dy", "argument.entity.options.dy.description"),
    entry(Key::Dz, "dz", "argument.entity.options.dz.description"),
    entry(
        Key::XRotation,
        "x_rotation",
        "argument.entity.options.x_rotation.description",
    ),
    entry(
        Key::YRotation,
        "y_rotation",
        "argument.entity.options.y_rotation.description",
    ),
    entry(
        Key::Limit,
        "limit",
        "argument.entity.options.limit.description",
    ),
    entry(
        Key::Sort,
        "sort",
        "argument.entity.options.sort.description",
    ),
    entry(
        Key::GameMode,
        "gamemode",
        "argument.entity.options.gamemode.description",
    ),
    entry(
        Key::Team,
        "team",
        "argument.entity.options.team.description",
    ),
    entry(
        Key::Type,
        "type",
        "argument.entity.options.type.description",
    ),
    entry(Key::Tag, "tag", "argument.entity.options.tag.description"),
    entry(Key::Nbt, "nbt", "argument.entity.options.nbt.description"),
    entry(
        Key::Scores,
        "scores",
        "argument.entity.options.scores.description",
    ),
    entry(
        Key::Advancements,
        "advancements",
        "argument.entity.options.advancements.description",
    ),
    entry(
        Key::Predicate,
        "predicate",
        "argument.entity.options.predicate.description",
    ),
];
