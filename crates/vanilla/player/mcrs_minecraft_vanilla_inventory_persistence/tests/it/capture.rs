use mcrs_minecraft_engine_shared::{CaptureCause, PersistedSnapshot};
use mcrs_minecraft_nbt::Compound;

use crate::fixture::DIRT;
use crate::fixture::STONE;
use crate::fixture::app;
use crate::fixture::by_key;
use crate::fixture::capture;
use crate::fixture::depart;
use crate::fixture::dropped;
use crate::fixture::holders;
use crate::fixture::put;
use crate::fixture::restore;
use crate::fixture::slotted;
use crate::fixture::stacks;

#[test]
fn inv_cls_003_a_leave_folds_the_cursor_and_the_craft_grid_into_the_inventory() {
    for reason in [CaptureCause::Leave, CaptureCause::DimensionChange] {
        let mut app = app();
        let world = app.world_mut();
        let mut inventory = vec![slotted(0, "stone", 60)];
        inventory.extend((1..36).map(|slot| slotted(slot, "dirt", 64)));
        let mut file = PersistedSnapshot::new();
        file.put(&["Inventory"], &inventory).expect("the inventory");
        let player = restore(world, &file);
        let holders = holders(world, player);
        put(world, holders.cursor, 0, STONE, 10);
        put(world, holders.craft_grid, 1, STONE, 1);
        put(world, holders.craft_grid, 2, DIRT, 5);

        depart(world, player, reason);
        let written = capture(world, player, reason);

        let inventory = written
            .get_as::<Vec<Compound>>(&["Inventory"])
            .expect("the inventory decodes")
            .expect("the inventory");
        assert_eq!(
            inventory.first().map(by_key),
            Some(by_key(&slotted(0, "stone", 64))),
            "{reason:?}: the cursor fills the alike stack of the slot 0"
        );
        let keys = written.into_compound();
        assert!(
            keys.get("mcrs:cursor").is_none() && keys.get("mcrs:craft_grid").is_none(),
            "{reason:?}: the close leaves nothing to carry"
        );
        assert_eq!(
            dropped(world),
            [(STONE, 1, 40), (STONE, 6, 40), (DIRT, 5, 40)],
            "{reason:?}: one item entity for the rest of each source stack"
        );
        assert_eq!(
            stacks(world, player).first(),
            Some(&(0, STONE, 64)),
            "{reason:?}: the live inventory holds what the file holds"
        );
        for holder in [holders.cursor, holders.craft_grid] {
            assert!(
                stacks(world, holder).is_empty(),
                "{reason:?}: the close empties it"
            );
        }
    }
}
