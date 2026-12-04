const FOLDERS: [&str; 8] = [
    "equipment",
    "blockstates",
    "models",
    "textures",
    "items",
    "atlases",
    "font",
    "lang",
];

#[must_use]
pub fn is_resource(path: &str) -> bool {
    let mut segments = path.split('/');
    let (Some(namespace), Some(folder), Some(_)) =
        (segments.next(), segments.next(), segments.next())
    else {
        return false;
    };
    !namespace.is_empty() && FOLDERS.contains(&folder) && !path.ends_with('/')
}
