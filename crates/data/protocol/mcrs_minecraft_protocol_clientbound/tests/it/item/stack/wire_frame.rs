use mcrs_minecraft_item_component_key::data_component_type_keys::DataComponentType;
use mcrs_minecraft_item_stack_wire::WireStack;
use mcrs_minecraft_item_stack_wire::WireStackWithLength;
use mcrs_minecraft_protocol::{Decode, Encode, ErrorKind, VarInt};

fn var_int(value: i32) -> Vec<u8> {
    let mut bytes = Vec::new();
    VarInt(value).encode(&mut bytes).unwrap();
    bytes
}

fn stack_with(kind: DataComponentType, value: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0x01, 0x01, 0x01, 0x00];
    bytes.extend(var_int(i32::from(kind.id().number())));
    bytes.extend_from_slice(value);
    bytes.extend_from_slice(&[0xab, 0xcd]);
    bytes
}

#[derive(Clone, Copy)]
enum Form {
    Bare,
    WithLength,
}

#[test]
fn the_frame_refuses_bytes_that_have_no_bounds() {
    let food = var_int(i32::from(DataComponentType::Food.id().number()));
    let rows: [(&str, Form, Vec<u8>, bool); 5] = [
        (
            "truncated value",
            Form::Bare,
            [&[0x01, 0x01, 0x01, 0x00][..], &food, &[0x04, 0x3f]].concat(),
            true,
        ),
        (
            "unknown type id",
            Form::Bare,
            vec![0x01, 0x01, 0x01, 0x00, 0x7a],
            false,
        ),
        (
            "negative entry count",
            Form::Bare,
            [&[0x01, 0x01][..], &var_int(-1), &[0x00]].concat(),
            false,
        ),
        (
            "negative length",
            Form::WithLength,
            [&[0x01, 0x01, 0x01, 0x00][..], &food, &var_int(-1)].concat(),
            false,
        ),
        (
            "length past the end",
            Form::WithLength,
            [&[0x01, 0x01, 0x01, 0x00][..], &food, &[0x06, 0x04]].concat(),
            true,
        ),
    ];
    for (name, form, bytes, end) in rows {
        let error = match form {
            Form::Bare => WireStack::decode(&mut &bytes[..]).map(drop),
            Form::WithLength => WireStackWithLength::decode(&mut &bytes[..]).map(drop),
        }
        .expect_err(name);
        assert_eq!(
            matches!(error.kind(), ErrorKind::UnexpectedEnd),
            end,
            "{name}: {error}"
        );
    }
}

#[derive(Clone, Copy)]
enum Nesting {
    ContainerSlot,
    BundleList,
    BlockPredicate,
}

fn nested_value(nesting: Nesting, kind: &[u8], levels: usize) -> Vec<u8> {
    let mut value = match nesting {
        Nesting::ContainerSlot | Nesting::BundleList => vec![0x01, 0x01, 0x00, 0x00],
        Nesting::BlockPredicate => vec![0x00, 0x00, 0x00, 0x00, 0x00],
    };
    for level in 1..=levels {
        value = match nesting {
            Nesting::ContainerSlot => [&[0x01, 0x01][..], &value].concat(),
            Nesting::BundleList | Nesting::BlockPredicate => [&[0x01][..], &value].concat(),
        };
        if level < levels {
            value = match nesting {
                Nesting::ContainerSlot | Nesting::BundleList => {
                    [&[0x01, 0x01, 0x01, 0x00][..], kind, &value].concat()
                }
                Nesting::BlockPredicate => {
                    [&[0x00, 0x00, 0x00, 0x01][..], kind, &value, &[0x00]].concat()
                }
            };
        }
    }
    value
}

#[test]
fn the_frame_refuses_a_stack_nested_past_the_depth_limit() {
    let rows = [
        (Nesting::ContainerSlot, DataComponentType::Container, 127),
        (Nesting::BundleList, DataComponentType::BundleContents, 170),
        (Nesting::BlockPredicate, DataComponentType::CanPlaceOn, 255),
    ];
    for (nesting, kind, limit) in rows {
        let id = var_int(i32::from(kind.id().number()));
        for (levels, fits) in [(limit, true), (limit + 1, false)] {
            let bytes = stack_with(kind, &nested_value(nesting, &id, levels));
            let mut input = &bytes[..];
            let result = WireStack::decode(&mut input);
            assert_eq!(result.is_ok(), fits, "{kind:?} nested {levels} levels");
            if fits {
                assert_eq!(input, [0xab, 0xcd], "{kind:?} nested {levels} levels");
            }
        }
    }
}
