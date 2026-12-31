use std::borrow::Cow;

use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol_clientbound::LightData;

use crate::common::encoded;

#[test]
fn light_data_writes_the_sky_and_block_masks_before_the_two_empty_masks() {
    let data = LightData {
        sky_light_mask: Cow::Owned(vec![1]),
        block_light_mask: Cow::Owned(vec![2]),
        empty_sky_light_mask: Cow::Owned(vec![4]),
        empty_block_light_mask: Cow::Owned(vec![8]),
        ..LightData::default()
    };
    let bytes = [1, 1, 1, 2, 1, 4, 1, 8, 0, 0];
    assert_eq!(encoded(&data), bytes);
    assert_eq!(LightData::decode(&mut &bytes[..]).unwrap(), data);
}
