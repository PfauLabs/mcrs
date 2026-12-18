use mcrs_minecraft_protocol::ConnectionState;
use mcrs_minecraft_protocol::PacketSide;
use mcrs_minecraft_protocol_translation_core::Domain;
use mcrs_minecraft_protocol_translation_core::Plan;
use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::Schema;
use mcrs_test_alloc::allocations;

use crate::reports;

#[test]
fn a_plan_and_its_lookups_do_not_allocate() {
    let native = Schema::native();
    let oldest = reports::oldest();
    let newest = Schema::all().next_back().unwrap();
    let off_star = if newest == native {
        Schema::all().nth_back(1).unwrap()
    } else {
        newest
    };
    let before = allocations();
    let mut sum = 0u64;
    for _ in 0..64 {
        let plan = Plan::new(
            oldest,
            native,
            ConnectionState::Game,
            PacketSide::Clientbound,
        )
        .unwrap();
        sum += u64::from(plan.renumber(0).is_ok());
        for (from, to) in [(native, oldest), (oldest, off_star), (native, native)] {
            let remap = Remap::new(from, to, Domain::BlockState).unwrap();
            for id in 0..256 {
                sum += u64::from(remap.get(id).unwrap_or(0));
            }
        }
    }
    assert_eq!(allocations() - before, 0, "lookup sum {sum}");
}
