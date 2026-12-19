use bevy_app::App;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity::Player;
use mcrs_minecraft_engine_mob_attributes::{Attributes, MobAttributesPlugin};

#[test]
fn a_spawned_player_has_the_instances_of_the_type_player() {
    let mut app = App::new();
    app.add_plugins(MobAttributesPlugin);
    let player = app.world_mut().spawn(Player).id();

    let instances = app
        .world()
        .get::<Attributes>(player)
        .expect("a player has its attributes from its spawn")
        .instances();
    assert_eq!(instances.value(Attribute::MaxHealth), Some(20.0));
    assert_eq!(
        instances.value(Attribute::FollowRange),
        None,
        "a player has no follow range"
    );
    assert_eq!(instances.set().instances().count(), 0);
}
