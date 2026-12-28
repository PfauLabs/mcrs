use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::message::Message;
use bevy_ecs::message::MessageReader;
use bevy_ecs::system::Local;
use bevy_ecs::system::Populated;
use bevy_ecs::system::Res;
use glam::DVec3;
use glam::IVec3;
use mcrs_minecraft_engine_block_update::ChangedBlocks;
use mcrs_minecraft_engine_section::LargestEntity;
use mcrs_minecraft_engine_section::SectionSearch;
use mcrs_minecraft_entity_tick::RestState;
use mcrs_voxel::SectionPos;

use crate::Rest;

pub fn wake_near_changed_blocks<M: Message + ChangedBlocks>(
    mut changes: MessageReader<M>,
    largest: Res<LargestEntity>,
    search: SectionSearch,
    mut rests: Populated<&mut Rest>,
    mut reached: Local<Vec<[i32; 6]>>,
) {
    let half_width = f64::from(largest.width) / 2.0;
    let height = f64::from(largest.height);
    let below = DVec3::new(1.0 + half_width, 1.0 + 2.0 * height, 1.0 + half_width);
    let above = DVec3::new(2.0 + half_width, 3.0 + height, 2.0 + half_width);
    reached.clear();
    reached.extend(
        changes
            .read()
            .filter_map(ChangedBlocks::bounds)
            .map(|(low, high)| {
                let low = SectionPos::from(low.as_dvec3() - below);
                let high = SectionPos::from(high.as_dvec3() + above);
                [low.x, low.z, high.x, high.z, low.y, high.y]
            }),
    );
    reached.sort_unstable();
    reached.dedup_by(|next, kept| {
        let merges = next[..4] == kept[..4] && next[4] <= kept[5] + 1;
        if merges {
            kept[5] = kept[5].max(next[5]);
        }
        merges
    });
    let corner = |x, y, z| (IVec3::new(x, y, z) * 16).as_dvec3();
    for &[low_x, low_z, high_x, high_z, low_y, high_y] in reached.iter() {
        search.entities_of_sections_in(
            corner(low_x, low_y, low_z),
            corner(high_x, high_y, high_z),
            |entity| {
                if let Ok(mut rest) = rests.get_mut(entity) {
                    *rest.bypass_change_detection().step() = RestState::Awake;
                }
            },
        );
    }
}
