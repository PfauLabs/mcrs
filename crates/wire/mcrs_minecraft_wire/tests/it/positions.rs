use mcrs_minecraft_wire::{
    BlockStateNumber, Decode, Encode, decode_registry_id, encode_registry_id,
};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use crate::support::{Kind, encoded, every_prefix_is_short, outcome, prefixed, round_trip, whole};

#[test]
fn a_block_pos_packs_x_z_and_y_into_one_long() {
    let cases = [
        (BlockPos::new(0, 0, 0), 0_u64),
        (BlockPos::new(1, -1, 3), 1 << 38 | 3 << 12 | 0xfff),
        (
            BlockPos::new(-33_554_432, -2048, 33_554_431),
            0x8000_001f_ffff_f800,
        ),
        (
            BlockPos::new(33_554_431, 2047, -33_554_432),
            0x7fff_ffe0_0000_07ff,
        ),
    ];
    for (pos, packed) in cases {
        let bytes = packed.to_be_bytes();
        round_trip(&pos, &bytes);
        every_prefix_is_short::<BlockPos>(&bytes);
    }
}

#[test]
fn a_block_pos_encodes_only_within_its_bit_widths() {
    let outside = [
        BlockPos::new(-33_554_433, 0, 0),
        BlockPos::new(33_554_432, 0, 0),
        BlockPos::new(0, -2049, 0),
        BlockPos::new(0, 2048, 0),
        BlockPos::new(0, 0, -33_554_433),
        BlockPos::new(0, 0, 33_554_432),
    ];
    for pos in outside {
        assert!(pos.encode(&mut Vec::new()).is_err(), "{pos}");
    }
}

#[test]
fn a_section_pos_packs_x_z_and_y_into_one_long() {
    let cases = [
        (SectionPos::new(0, 0, 0), 0_u64),
        (SectionPos::new(1, -1, 3), 1 << 42 | 3 << 20 | 0xf_ffff),
        (
            SectionPos::new(-2_097_152, -524_288, 2_097_151),
            0x8000_01ff_fff8_0000,
        ),
        (
            SectionPos::new(2_097_151, 524_287, -2_097_152),
            0x7fff_fe00_0007_ffff,
        ),
    ];
    for (pos, packed) in cases {
        let bytes = packed.to_be_bytes();
        round_trip(&pos, &bytes);
        every_prefix_is_short::<SectionPos>(&bytes);
    }
}

#[test]
fn a_section_pos_encodes_only_within_its_bit_widths() {
    let outside = [
        SectionPos::new(-2_097_153, 0, 0),
        SectionPos::new(2_097_152, 0, 0),
        SectionPos::new(0, -524_289, 0),
        SectionPos::new(0, 524_288, 0),
        SectionPos::new(0, 0, -2_097_153),
        SectionPos::new(0, 0, 2_097_152),
    ];
    for pos in outside {
        assert!(pos.encode(&mut Vec::new()).is_err(), "{pos}");
    }
}

#[test]
fn a_column_pos_is_two_big_endian_ints() {
    let cases = [
        (ColumnPos::new(3, -7), [0, 0, 0, 3, 0xff, 0xff, 0xff, 0xf9]),
        (
            ColumnPos::new(i32::MAX, i32::MIN),
            [0x7f, 0xff, 0xff, 0xff, 0x80, 0, 0, 0],
        ),
    ];
    for (pos, bytes) in cases {
        round_trip(&pos, &bytes);
        every_prefix_is_short::<ColumnPos>(&bytes);
    }
}

#[test]
fn a_block_state_and_a_registry_id_are_var_ints_within_sixteen_bits() {
    let cases: [(u16, &[u8]); 3] = [
        (0, &[0]),
        (128, &[0x80, 1]),
        (u16::MAX, &[0xff, 0xff, 0x03]),
    ];
    for (number, bytes) in cases {
        round_trip(&BlockStateNumber(number), bytes);
        every_prefix_is_short::<BlockStateNumber>(bytes);

        let mut written = Vec::new();
        assert_eq!(outcome(encode_registry_id(number, &mut written)), Ok(()));
        assert_eq!(written, bytes);
        assert_eq!(outcome(decode_registry_id(&mut &bytes[..])), Ok(number));
    }
    for raw in [-1, i32::MIN, 65_536, 65_537, i32::MAX] {
        let bytes = prefixed(raw, &[]);
        assert!(BlockStateNumber::decode(&mut &bytes[..]).is_err(), "{raw}");
        assert!(decode_registry_id(&mut &bytes[..]).is_err(), "{raw}");
    }
    assert_eq!(
        outcome(decode_registry_id(&mut &[0x80][..])),
        Err(Kind::UnexpectedEnd)
    );
    assert_eq!(
        whole::<BlockStateNumber>(&[0xff; 5]),
        Err(Kind::VarIntTooLong)
    );
    assert_eq!(encoded(&BlockStateNumber(1)).as_deref(), Ok(&[1][..]));
}

#[test]
fn a_block_state_number_takes_the_number_of_a_block_state() {
    let id = BlockStateId::checked(300, 301).unwrap();
    assert_eq!(BlockStateNumber::from(id), BlockStateNumber(300));
}
