use mcrs_minecraft_nbt::{Budget, Index, Tag};

fn fields<const N: usize>(entries: [(&str, Tag); N]) -> Tag {
    Tag::Compound(entries.into_iter().collect())
}

fn read(tag: &Tag) -> Tag {
    let mut bytes = Vec::new();
    tag.write(&mut bytes).unwrap();
    Tag::read(
        &mut &*bytes,
        &mut Budget::unlimited(),
        &mut Index::default(),
    )
    .unwrap()
}

#[test]
fn a_container_with_many_containers_for_each_entry_has_no_table() {
    let empty = |count| Tag::List(vec![fields([]); count].into());
    for (count, table) in [(300, 4 * 8), (2000, 0)] {
        let around = |inner| fields([("a", 1_i8.into()), ("b", 1_i8.into()), ("c", inner)]);
        let mut tree = empty(count);
        let mut expected = read(&fields([("c", tree.clone())])).heap_bytes();
        for _ in 0..3 {
            tree = around(tree);
            assert_eq!(read(&tree).heap_bytes(), expected + 10 + table, "{count}");
            expected += 15 + 8 + table;
        }
    }
}
