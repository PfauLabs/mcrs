use mcrs_minecraft_nbt::{Budget, Compound, Index, Kind, Tag, WriteError};
use mcrs_test_alloc::{allocations, process_totals};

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

fn compound(tag: &mut Tag) -> &mut Compound {
    tag.as_compound_mut().unwrap()
}

fn bytes(count: usize) -> Tag {
    Tag::ByteArray(vec![1; count].into())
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

#[test]
fn a_value_taken_out_of_a_read_tree_keeps_its_levels() {
    type Take = fn(&mut Compound) -> Option<Tag>;
    let cases: [(&str, Take); 4] = [
        ("a number of the same size", |tag| tag.insert("k", 1_i64)),
        ("a text", |tag| tag.insert("k", "text")),
        ("an owned value", |tag| tag.insert("k", Compound::new())),
        ("remove", |tag| tag.remove("k")),
    ];
    for (name, take) in cases {
        let list = Tag::List([0_i8, 1, 2].map(Tag::from).into_iter().collect());
        let mut tag = read(&fields([("k", list), ("room", bytes(600))]));
        let mut taken = take(compound(&mut tag)).unwrap();
        for _ in 0..511 {
            taken = fields([("k", taken)]);
        }
        assert_eq!(taken.write(&mut Vec::new()), Ok(()), "{name}");
        let tag = fields([("k", taken)]);
        let written = tag.write(&mut Vec::new());
        assert_eq!(written, Err(WriteError::TooDeep), "{name}");
    }
}

#[test]
fn many_inserts_copy_the_block_a_few_times() {
    let cases = [
        ("a small block", 0, "text"),
        ("a large block", 1 << 20, "text"),
    ];
    for (name, held, text) in cases {
        for value in [Tag::from(text), Tag::Int(1)] {
            let mut tag = read(&fields([("held", bytes(held))]));
            let before = process_totals().bytes;
            for key in 0..5000 {
                compound(&mut tag).insert(key.to_string().as_str(), value.clone());
            }
            let copied = (process_totals().bytes - before) as usize;
            assert!(copied < 4 << 20, "{name}: {copied}");
        }
    }
}

#[test]
fn a_remove_moves_no_large_payload() {
    for (after, moves) in [(1 << 10, true), (1 << 20, false)] {
        let mut tag = read(&fields([
            ("a", 1_i8.into()),
            ("b", 1_i8.into()),
            ("held", bytes(after)),
        ]));
        let before = allocations();
        assert_eq!(compound(&mut tag).remove("a"), Some(1_i8.into()));
        assert_eq!(allocations() == before, moves, "{after}");
        assert_eq!(tag, fields([("b", 1_i8.into()), ("held", bytes(after))]));
    }
}

#[test]
fn a_child_does_not_keep_the_large_block_of_its_parents() {
    let empty = Tag::List(vec![fields([]); 400].into());
    let mut tree = fields([("v", bytes(300))]);
    for size in [100, 1 << 10, 1 << 14, 1 << 18] {
        tree = fields([("held", bytes(size)), ("lists", empty.clone()), ("c", tree)]);
        let mut tag = read(&tree);
        let mut child = &mut tag;
        while child.as_compound().unwrap().contains_key("c") {
            child = compound(child).get_mut("c").unwrap();
        }
        assert!(compound(child).insert("k", "text").is_none());
        let held = child.heap_bytes();
        assert!(held < 2 << 10, "{size}: {held}");
    }
}

#[test]
fn an_index_keeps_no_large_block_after_a_small_read() {
    let held = |sizes: &[usize]| {
        let mut index = Index::default();
        for size in sizes {
            let tag = fields([("a", fields([])), ("held", bytes(*size))]);
            let mut input = Vec::new();
            tag.write(&mut input).unwrap();
            Tag::read(&mut &*input, &mut Budget::unlimited(), &mut index).unwrap();
        }
        let mut input = Vec::new();
        fields([("a", fields([])), ("held", bytes(1 << 19))])
            .write(&mut input)
            .unwrap();
        let before = allocations();
        Tag::read(&mut &*input, &mut Budget::unlimited(), &mut index).unwrap();
        allocations() - before
    };
    let large = 1 << 19;
    assert_eq!(held(&[large, large]) + 1, held(&[large, large, 8]));
}

#[test]
fn a_list_with_many_edits_copies_no_more_elements() {
    let list = Tag::List(vec![fields([("a", 1_i8.into())]); 100].into());
    for reverse in [false, true] {
        let mut tag = read(&list);
        let list = tag.as_list_mut().unwrap();
        let mut edit = |at: usize| {
            let at = if reverse { 99 - at } else { at };
            list.get_mut(at).map(|tag| tag.kind())
        };
        for at in 0..33 {
            assert_eq!(edit(at), Some(Kind::Compound));
        }
        let before = allocations();
        for at in 33..100 {
            assert_eq!(edit(at), Some(Kind::Compound));
        }
        assert_eq!(allocations(), before, "reverse: {reverse}");
    }
}
