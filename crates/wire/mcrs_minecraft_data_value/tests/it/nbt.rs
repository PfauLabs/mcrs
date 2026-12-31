use std::fmt::Debug;

use mcrs_minecraft_data_value::DataValue;
use mcrs_minecraft_nbt::Budget;
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_nbt_serde::{Error, encode_wire, from_network};
use serde::Deserialize;
use serde::de::DeserializeOwned;

#[derive(Debug, Deserialize)]
struct Field<T> {
    value: T,
}

fn read<'de, T: Deserialize<'de>>(mut bytes: &'de [u8]) -> Result<T, Error> {
    from_network(&mut bytes, &mut Budget::default())
}

#[track_caller]
fn check<T: DeserializeOwned + Debug>(tag: &NbtTag, bytes: &[u8]) {
    let direct = read::<Field<T>>(bytes).map(|field| field.value);
    let held = read::<Field<DataValue>>(bytes).and_then(|field| field.value.read::<T, _>());
    let kind = std::any::type_name::<T>();
    assert_eq!(
        format!("{:?}", held.ok()),
        format!("{:?}", direct.ok()),
        "{tag:?} as {kind}"
    );
}

#[test]
fn a_held_number_tag_reads_as_the_stream_reads_it() {
    let tags = [
        NbtTag::Byte(-1),
        NbtTag::Byte(0),
        NbtTag::Short(300),
        NbtTag::Int(70_000),
        NbtTag::Int(i32::MIN),
        NbtTag::Long((1 << 32) + 5),
        NbtTag::Long(i64::MAX),
        NbtTag::Float(-0.5),
        NbtTag::Float(f32::NAN),
        NbtTag::Double(2.9),
        NbtTag::Double(1e300),
        NbtTag::String("1".into()),
    ];
    for tag in &tags {
        let compound: NbtCompound = [("value".to_owned(), tag.clone())].into_iter().collect();
        let mut bytes = Vec::new();
        encode_wire(&compound, &mut bytes).unwrap();
        check::<bool>(tag, &bytes);
        check::<i8>(tag, &bytes);
        check::<i16>(tag, &bytes);
        check::<i32>(tag, &bytes);
        check::<i64>(tag, &bytes);
        check::<u8>(tag, &bytes);
        check::<u16>(tag, &bytes);
        check::<u32>(tag, &bytes);
        check::<u64>(tag, &bytes);
        check::<f32>(tag, &bytes);
        check::<f64>(tag, &bytes);
    }
}
