use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use mcrs_minecraft_datapack::{DirectoryEntry, PackStorage, ZipPack};
use mcrs_zip::{Directory, ZipTree};
use zip::CompressionMethod::{Deflated, Stored};
use zip::write::SimpleFileOptions;

use crate::META;

const FILES: [(&str, zip::CompressionMethod, &str); 8] = [
    ("tags/block/b.json", Deflated, r#"{"values":[]}"#),
    ("pack.mcmeta", Stored, META),
    ("tags/block.json", Stored, "{}"),
    ("tags/block/a.json", Deflated, ""),
    ("tags/block-set/a.json", Deflated, r#"{"values":["x"]}"#),
    ("recipe/z.json", Deflated, r#"{"type":"z"}"#),
    ("recipe/deep/er/y.json", Stored, r#"{"type":"y"}"#),
    ("structure/house.nbt", Deflated, "\u{1}\u{0}\u{7f}"),
];
const DIRECTORIES: [&str; 8] = [
    "",
    "tags",
    "tags/block",
    "tags/block-set",
    "recipe",
    "recipe/deep",
    "recipe/deep/er",
    "tags/none",
];

#[test]
fn a_zip_and_a_directory_of_the_same_files_are_the_same_pack() {
    let root = std::env::temp_dir().join(format!("mcrs-zip-pack-{}", std::process::id()));
    fs::remove_dir_all(&root).ok();
    let unpacked = root.join("unpacked");
    let archive = root.join("pack.zip");
    fs::create_dir_all(&unpacked).unwrap();
    let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
    zip.start_file("elsewhere/other.json", SimpleFileOptions::default())
        .unwrap();
    for (path, method, text) in FILES {
        let file = unpacked.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        let options = SimpleFileOptions::default().compression_method(method);
        zip.start_file(format!("inside/{path}"), options).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    let directory = PackStorage::Directory(unpacked);
    let zip = zip_pack(&archive);
    for path in DIRECTORIES {
        assert_eq!(listed(&zip, path), listed(&directory, path), "{path}");
    }
    for path in FILES
        .map(|(path, ..)| path)
        .into_iter()
        .chain(["tags", "tags/none.json"])
    {
        assert_eq!(zip.read(path).ok(), directory.read(path).ok(), "{path}");
    }
    fs::remove_dir_all(&root).unwrap();
}

fn zip_pack(archive: &Path) -> PackStorage {
    let directory = Directory::of(&fs::read(archive).unwrap()).unwrap();
    let files = ZipTree::new(&directory, |name| name.strip_prefix("inside/")).unwrap();
    let file = File::open(archive).unwrap();
    PackStorage::Zip(ZipPack::new(file, files))
}

fn listed(pack: &PackStorage, directory: &str) -> Option<Vec<DirectoryEntry>> {
    let mut listed = pack.list(directory).ok()?;
    listed.sort_by(|a, b| a.name.cmp(&b.name));
    Some(listed)
}
