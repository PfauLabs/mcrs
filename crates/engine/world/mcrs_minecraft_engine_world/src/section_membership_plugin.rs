use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::{
    Commands, Entity, In, Insert, IntoScheduleConfigs, MessageReader, On, Query, Res, ResMut, With,
    Without,
};
use bevy_ecs::query::Changed;
use bevy_ecs::schedule::common_conditions::{any_with_component, on_message};
use bevy_ecs::system::SystemParam;
use bevy_math::DVec3;
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_entity_motion_state::{MotionId, MotionPass, Movers};
use mcrs_minecraft_engine_mob_attributes::{AttributeEdit, Attributes, attribute_value};
use mcrs_minecraft_engine_section::{
    ChunkSpawnSet, ColumnIndex, ColumnLifecycleSet, ColumnSections, InSection, LargestEntity,
    SectionEntities, SectionMembershipSet, SectionStage, SectionStageChanged,
};
use mcrs_minecraft_engine_tick::TickSet;
use mcrs_minecraft_entity_kind::EntitySize;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_voxel::{ColumnPos, SectionPos};

pub(crate) struct SectionMembershipPlugin;

impl Plugin for SectionMembershipPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Movers>();
        app.init_resource::<LargestEntity>();
        app.add_message::<SectionStageChanged>();
        app.configure_sets(
            FixedUpdate,
            (
                SectionMembershipSet::AfterClientInput
                    .after(TickSet::ClientInput)
                    .before(TickSet::Simulate),
                SectionMembershipSet::AfterPass
                    .in_set(TickSet::Simulate)
                    .after(MotionPass),
            ),
        );
        app.add_observer(follow_insert);
        app.add_observer(grow_on_insert);
        app.add_observer(grow_on_edit);
        app.add_systems(
            FixedUpdate,
            (
                follow_transforms
                    .run_if(any_with_component::<Transform>)
                    .in_set(SectionMembershipSet::AfterClientInput),
                follow_transforms
                    .run_if(any_with_component::<Transform>)
                    .in_set(SectionMembershipSet::AfterPass),
                follow_sections
                    .run_if(on_message::<SectionStageChanged>)
                    .in_set(TickSet::Project)
                    .after(ColumnLifecycleSet)
                    .before(ChunkSpawnSet),
            ),
        );
    }
}

#[derive(SystemParam)]
struct Membership<'w, 's> {
    dimensions: Query<'w, 's, &'static ColumnIndex>,
    columns: Query<'w, 's, &'static ColumnSections>,
    sections: Query<'w, 's, (), With<SectionStage>>,
    links: Query<'w, 's, &'static InSection>,
    commands: Commands<'w, 's>,
}

impl Membership<'_, '_> {
    fn follow(&mut self, entity: Entity, position: DVec3) {
        let Ok(index) = self.dimensions.single() else {
            return;
        };
        let pos = SectionPos::from(position);
        let section = index
            .get(&ColumnPos::from(pos))
            .and_then(|slot| self.columns.get(slot.entity).ok())
            .and_then(|column| column.loaded_between(pos.y, pos.y).next())
            .filter(|&section| self.sections.contains(section));
        if section == self.links.get(entity).ok().map(|&InSection(held)| held) {
            return;
        }
        match section {
            Some(section) => self.commands.entity(entity).try_insert(InSection(section)),
            None => self.commands.entity(entity).try_remove::<InSection>(),
        };
    }
}

fn follow_insert(
    insert: On<Insert<Transform>>,
    transforms: Query<&Transform>,
    mut membership: Membership,
) {
    if let Ok(transform) = transforms.get(insert.entity) {
        membership.follow(insert.entity, transform.translation);
    }
}

fn follow_transforms(
    mut membership: Membership,
    movers: Res<Movers>,
    transforms: Query<&Transform>,
    unlisted: Query<(Entity, &Transform), (Changed<Transform>, Without<MotionId>)>,
) {
    for &entity in movers.entities() {
        if let Ok(transform) = transforms.get(entity) {
            membership.follow(entity, transform.translation);
        }
    }
    for (entity, transform) in &unlisted {
        membership.follow(entity, transform.translation);
    }
}

fn follow_sections(
    mut membership: Membership,
    mut stages: MessageReader<SectionStageChanged>,
    holding: Query<&SectionEntities>,
    transforms: Query<&Transform>,
    unlinked: Query<(Entity, &Transform), Without<InSection>>,
) {
    let mut landed = false;
    for change in stages.read() {
        landed |= change.landed();
        if change.left()
            && let Ok(held) = holding.get(change.section)
        {
            for &entity in held.iter() {
                if let Ok(transform) = transforms.get(entity) {
                    membership.follow(entity, transform.translation);
                }
            }
        }
    }
    if landed {
        for (entity, transform) in &unlinked {
            membership.follow(entity, transform.translation);
        }
    }
}

#[derive(SystemParam)]
struct Sizes<'w, 's> {
    sized: Query<'w, 's, (&'static EntityType, Option<&'static Attributes>)>,
    largest: ResMut<'w, LargestEntity>,
}

impl Sizes<'_, '_> {
    fn grow(&mut self, entity: Entity) {
        let Ok((&kind, attributes)) = self.sized.get(entity) else {
            return;
        };
        let size = EntitySize::of(kind);
        let scale = attribute_value(attributes, Attribute::Scale) as f32;
        self.largest.grow(size.width * scale, size.height * scale);
    }
}

fn grow_on_insert(insert: On<Insert<(EntityType, Attributes)>>, mut sizes: Sizes) {
    sizes.grow(insert.entity);
}

fn grow_on_edit(edit: On<AttributeEdit>, mut commands: Commands) {
    if edit.reaches(Attribute::Scale) {
        commands.run_system_cached_with(grow_edited, edit.target);
    }
}

fn grow_edited(In(entity): In<Entity>, mut sizes: Sizes) {
    sizes.grow(entity);
}
