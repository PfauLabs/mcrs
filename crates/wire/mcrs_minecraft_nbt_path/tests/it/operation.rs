use mcrs_minecraft_nbt::Compound;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_nbt_path::NbtPathOperationError;

use crate::{list, path, tag};

#[test]
fn loot_mod_050_get_or_create_creates_the_missing_tags() {
    let cases: &[(&str, &str, &str, &str, &str)] = &[
        ("a.b", "{}", "[]", "{a: {b: []}}", "[[]]"),
        ("a.b", "{a: {b: 7}}", "[]", "{a: {b: 7}}", "[7]"),
        ("a[]", "{a: []}", "{}", "{a: [{}]}", "[{}]"),
        ("a[]", "{a: [1, 2]}", "{}", "{a: [1, 2]}", "[1, 2]"),
        ("a[].b", "{}", "1", "{a: [{b: 1}]}", "[1]"),
        ("a[-1]", "{a: [1, 2]}", "{}", "{a: [1, 2]}", "[2]"),
        (
            "l[{x: 9}]",
            "{l: [{x: 1}]}",
            "[]",
            "{l: [{x: 1}, {x: 9}]}",
            "[{x: 9}]",
        ),
        (
            "l[{x: 1}]",
            "{l: [{x: 1, y: 2}]}",
            "[]",
            "{l: [{x: 1, y: 2}]}",
            "[{x: 1, y: 2}]",
        ),
        ("a{k: 1}", "{}", "[]", "{a: {k: 1}}", "[{k: 1}]"),
        ("{}.a", "{}", "5", "{a: 5}", "[5]"),
        ("a[0]", "{}", "{}", "{a: []}", "[]"),
        ("a.b[0]", "{}", "{}", "{a: {b: []}}", "[]"),
        ("a[2]", "{a: [1]}", "{}", "{a: [1]}", "[]"),
        ("a{k: 1}", "{a: {k: 2}}", "{}", "{a: {k: 2}}", "[]"),
        ("a.b", "{a: 5}", "{}", "{a: 5}", "[]"),
        ("a[]", "{a: {}}", "{}", "{a: {}}", "[]"),
        ("arr[]", "{arr: [I; 1, 2]}", "{}", "{arr: [I; 1, 2]}", "[]"),
        ("arr[0]", "{arr: [I; 1, 2]}", "{}", "{arr: [I; 1, 2]}", "[]"),
        ("arr[]", "{arr: [I;]}", "{}", "{arr: [I;]}", "[]"),
        ("arr[].x", "{arr: [I; 1]}", "{}", "{arr: [I; 1]}", "[]"),
    ];
    for (text, root, new_tag, expected_root, expected_tags) in cases {
        let mut root = tag(root);
        let mut tags = Vec::new();
        let result = path(text).get_or_create(&mut root, &tag(new_tag), &mut tags);
        assert_eq!(result, Ok(()), "{text}");
        let tags: Vec<Tag> = tags.into_iter().map(|tag| tag.clone()).collect();
        assert_eq!(tags, list(expected_tags), "{text}");
        assert_eq!(root, tag(expected_root), "{text}");
    }
}

#[test]
fn loot_mod_050_get_or_create_fails_when_a_node_before_the_last_gives_no_tag() {
    let cases: &[(&str, &str, &str)] = &[
        ("x[0].y", "{}", "{x: []}"),
        ("{z: 1}.a", "{}", "{}"),
        ("a.b.c", "{a: 5}", "{a: 5}"),
        ("a{k: 1}.b", "{a: {k: 2}}", "{a: {k: 2}}"),
        ("arr[].x", "{arr: [I;]}", "{arr: [I;]}"),
        ("arr[].x.y", "{arr: [I; 1]}", "{arr: [I; 1]}"),
    ];
    for (text, root, expected_root) in cases {
        let mut root = tag(root);
        let mut tags = Vec::new();
        let result = path(text).get_or_create(&mut root, &tag("{}"), &mut tags);
        assert_eq!(result, Err(NbtPathOperationError::NoTag), "{text}");
        assert_eq!(root, tag(expected_root), "{text}");
    }
}

#[test]
fn loot_mod_051_set_writes_the_value_at_the_last_node() {
    use NbtPathOperationError::*;
    let cases: &[(&str, &str, Result<(), NbtPathOperationError>, &str)] = &[
        ("a", "{a: 1}", Ok(()), "{a: 9}"),
        ("a.b", "{}", Ok(()), "{a: {b: 9}}"),
        ("a.b.c", "{}", Ok(()), "{a: {b: {c: 9}}}"),
        ("a.b[]", "{}", Ok(()), "{a: {b: [9]}}"),
        ("a[1]", "{a: [1, 2]}", Ok(()), "{a: [1, 9]}"),
        ("a[-2]", "{a: [1, 2]}", Ok(()), "{a: [9, 2]}"),
        ("a[5]", "{a: [1, 2]}", Ok(()), "{a: [1, 2]}"),
        ("a[]", "{a: [1, 2]}", Ok(()), "{a: [9, 9]}"),
        ("a[]", "{a: []}", Ok(()), "{a: [9]}"),
        (
            "l[{x: 1}]",
            "{l: [{x: 1}, {x: 2}, {x: 1, y: 0}]}",
            Ok(()),
            "{l: [9, {x: 2}, 9]}",
        ),
        ("l[{x: 1}]", "{l: []}", Ok(()), "{l: [9]}"),
        ("l[{x: 1}]", "{l: [{x: 2}]}", Ok(()), "{l: [{x: 2}]}"),
        (
            "l[].x",
            "{l: [{x: 1}, {}]}",
            Ok(()),
            "{l: [{x: 9}, {x: 9}]}",
        ),
        ("a{k: 1}", "{a: {k: 1, m: 2}}", Ok(()), "{a: 9}"),
        ("a{k: 1}", "{a: {k: 2}}", Ok(()), "{a: {k: 2}}"),
        ("a{k: 1}", "{}", Ok(()), "{}"),
        ("{}", "{}", Ok(()), "{}"),
        ("a[0]", "{}", Ok(()), "{a: []}"),
        ("x[0].y", "{}", Err(NoTag), "{x: []}"),
        ("x[0].y.z", "{}", Err(NoTag), "{x: []}"),
        ("{z: 1}.a", "{}", Err(NoTag), "{}"),
        ("arr[]", "{arr: [I; 1, 2]}", Ok(()), "{arr: [I; 9, 9]}"),
        ("arr[]", "{arr: [B;]}", Ok(()), "{arr: [B; 9b]}"),
        ("arr[-1]", "{arr: [L; 1, 2]}", Ok(()), "{arr: [L; 1l, 9l]}"),
        ("arr[1]", "{arr: [I; 1]}", Ok(()), "{arr: [I; 1]}"),
        ("arr[{}]", "{arr: [I; 1]}", Ok(()), "{arr: [I; 1]}"),
        ("arr[].x", "{arr: [I; 1]}", Ok(()), "{arr: [I; 1]}"),
    ];
    for (text, root, expected, expected_root) in cases {
        let mut root = tag(root);
        let result = path(text).set(&mut root, &tag("9"));
        assert_eq!(result, *expected, "{text}");
        assert_eq!(root, tag(expected_root), "{text}");
    }
}

#[test]
fn loot_mod_051_set_converts_the_value_to_the_element_type_of_an_array() {
    let cases: &[(&str, Tag, &str)] = &[
        ("[B; 0b]", Tag::Int(300), "[B; 44b]"),
        ("[B; 0b]", Tag::Short(-129), "[B; 127b]"),
        ("[B; 0b]", Tag::Double(200.5), "[B; 127b]"),
        ("[B; 0b]", Tag::Float(-1.5), "[B; -2b]"),
        ("[I; 0]", Tag::Long(4_294_967_297), "[I; 1]"),
        ("[I; 0]", Tag::Double(2.7), "[I; 2]"),
        ("[I; 0]", Tag::Float(-2.5), "[I; -3]"),
        ("[I; 0]", Tag::Double(1e10), "[I; 2147483647]"),
        ("[I; 0]", Tag::Double(f64::NAN), "[I; 0]"),
        ("[I; 0]", Tag::Double(f64::NEG_INFINITY), "[I; -2147483648]"),
        ("[L; 0l]", Tag::Byte(-5), "[L; -5l]"),
        ("[L; 0l]", Tag::Double(1e30), "[L; 9223372036854775807l]"),
        ("[L; 0l]", Tag::Double(-1e30), "[L; -9223372036854775808l]"),
        ("[L; 0l]", Tag::Float(-0.5), "[L; -1l]"),
    ];
    for (array, value, expected) in cases {
        let mut root = Tag::from(vec![tag(array)]);
        assert_eq!(
            path("[0][0]").set(&mut root, value),
            Ok(()),
            "{array} {value:?}"
        );
        assert_eq!(root, Tag::from(vec![tag(expected)]), "{array} {value:?}");
    }
}

#[test]
fn loot_mod_051_a_value_that_is_not_numeric_leaves_the_array_unchanged() {
    for (text, array) in [("a[]", "[I; 1, 2]"), ("a[]", "[I;]"), ("a[0]", "[B; 1b]")] {
        for value in ["\"x\"", "{}", "[1]"] {
            let mut root = Tag::Compound(Compound::new());
            if let Tag::Compound(compound) = &mut root {
                compound.insert("a", tag(array));
            }
            let before = root.clone();
            let result = path(text).set(&mut root, &tag(value));
            assert_eq!(result, Ok(()), "{text} {array} {value}");
            assert_eq!(root, before, "{text} {array} {value}");
        }
    }
}

#[test]
fn loot_mod_051_set_fails_before_any_change_when_nodes_plus_level_reach_512() {
    let nested = |level: usize, innermost: Tag| {
        let mut value = innermost;
        for _ in 0..level {
            value = Tag::from(vec![value]);
        }
        value
    };
    let cases: &[(&str, usize, Tag, Result<(), NbtPathOperationError>)] = &[
        ("a", 510, Tag::Int(1), Ok(())),
        ("a", 511, Tag::Int(1), Err(NbtPathOperationError::TooDeep)),
        ("a", 510, Tag::from(vec![1]), Ok(())),
        ("a.b", 509, Tag::Int(1), Ok(())),
        ("a.b", 510, Tag::Int(1), Err(NbtPathOperationError::TooDeep)),
    ];
    for (text, level, innermost, expected) in cases {
        let mut root = tag("{}");
        let result = path(text).set(&mut root, &nested(*level, innermost.clone()));
        assert_eq!(result, *expected, "{text} at level {level}");
        if expected.is_err() {
            assert_eq!(root, tag("{}"), "{text} at level {level}");
        }
    }
}

#[test]
fn a_create_operation_refuses_a_path_that_makes_a_tag_deeper_than_the_nbt_limit() {
    use NbtPathOperationError::TooDeep;
    let chain = |nodes: usize| vec!["a"; nodes].join(".");
    let cases: &[(String, &str, Result<(), NbtPathOperationError>)] = &[
        (chain(512), "1", Ok(())),
        (chain(513), "1", Err(TooDeep)),
        (chain(511), "{}", Ok(())),
        (chain(512), "{}", Err(TooDeep)),
        (format!("{}.b{{c: {{}}}}", chain(509)), "1", Ok(())),
        (format!("{}.b{{c: {{}}}}", chain(511)), "1", Err(TooDeep)),
    ];
    for (text, new_tag, expected) in cases {
        let mut root = tag("{}");
        let result = path(text).get_or_create(&mut root, &tag(new_tag), &mut Vec::new());
        assert_eq!(result, *expected, "{} {new_tag}", text.len());
        if expected.is_err() {
            assert_eq!(root, tag("{}"), "{} {new_tag}", text.len());
        } else {
            assert!(root.levels() <= 512, "{} {new_tag}", text.len());
        }
    }
}
