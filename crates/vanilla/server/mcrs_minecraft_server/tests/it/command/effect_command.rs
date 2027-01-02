use bevy_ecs::entity::Entity;
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Command, Commands, Res};
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_dimension::AddDimensionPlugins;
use mcrs_minecraft_engine_mob_effect::{
    EffectAction, EffectEdit, EffectEditReview, MobEffectPlugin,
};
use mcrs_minecraft_mob_effect::{Effect, EffectDuration, EffectFlags};
use mcrs_minecraft_mob_effect_key::mob_effect_keys::MobEffect;
use mcrs_minecraft_nbt::Tag;
use mcrs_minecraft_protocol::uuid::Uuid;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundRemoveMobEffect, ClientboundUpdateMobEffect,
};
use mcrs_minecraft_text::{TextContent, TranslateArg};
use mcrs_minecraft_vanilla_command::VanillaCommandsPlugin;
use mcrs_minecraft_vanilla_command_set::VanillaCommands;

use crate::host_app::{self, PlayServer};
use crate::support::{replies, unwrapped};

const OPERATOR: Uuid = Uuid::from_u128(1);

fn start() -> PlayServer {
    let mut app = host_app::make_host_app();
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    app.add_plugins(VanillaCommandsPlugin);
    app.add_dimension_plugin(MobEffectPlugin);
    PlayServer::start(app, &[(OPERATOR, 4)], 0)
}

fn answer(server: &mut PlayServer, operator: Entity, line: &str) -> (String, Vec<i32>) {
    let replies = replies(server, operator, line);
    server.ticks(operator, 2);
    let reply = replies
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("{line} gets an answer"));
    let TextContent::Translate {
        translate, with, ..
    } = &unwrapped(&reply).content
    else {
        panic!("{line}: a translated answer: {reply:?}");
    };
    let numbers = with
        .iter()
        .filter_map(|argument| match argument {
            TranslateArg::Number(Tag::Int(number)) => Some(*number),
            _ => None,
        })
        .collect();
    (translate.to_string(), numbers)
}

#[test]
fn effect_give_and_clear_report_what_each_edit_changed() {
    let mut server = start();
    let (operator, _) = server.join(OPERATOR, "op");
    server.ticks(operator, 2);
    let cases: [(&str, &str, &[i32]); 11] = [
        (
            "effect give @s minecraft:speed",
            "commands.effect.give.success.single",
            &[1],
        ),
        (
            "effect give @s minecraft:speed 1",
            "commands.effect.give.failed.single",
            &[1],
        ),
        (
            "effect give @s minecraft:jump_boost infinite",
            "commands.effect.give.success.single",
            &[1],
        ),
        (
            "effect give @s minecraft:jump_boost 1000000",
            "commands.effect.give.failed.single",
            &[1],
        ),
        (
            "effect give @s minecraft:jump_boost infinite 0 true",
            "commands.effect.give.success.single",
            &[1],
        ),
        (
            "effect clear @s minecraft:haste",
            "commands.effect.clear.specific.failed.single",
            &[],
        ),
        (
            "effect clear @s minecraft:speed",
            "commands.effect.clear.specific.success.single",
            &[1],
        ),
        (
            "effect clear @a",
            "commands.effect.clear.everything.success.single",
            &[],
        ),
        (
            "effect clear",
            "commands.effect.clear.everything.failed",
            &[],
        ),
        (
            "effect give @s #minecraft:nope",
            "argument.resource_tag.not_found",
            &[],
        ),
        (
            "effect give @s minecraft:speed 0",
            "argument.integer.low",
            &[],
        ),
    ];
    for (line, key, numbers) in cases {
        let (translate, found) = answer(&mut server, operator, line);
        assert_eq!(translate, key, "{line}");
        if !numbers.is_empty() {
            assert_eq!(found, numbers, "{line}");
        }
    }
}

enum Answer {
    Queue(EffectAction),
    ChangeTo(EffectAction),
}

#[derive(Resource)]
struct ReviewAnswer {
    of: EffectAction,
    answer: Answer,
}

fn answer_review(
    mut review: On<EffectEditReview>,
    answer: Option<Res<ReviewAnswer>>,
    mut commands: Commands,
) {
    let Some(answer) = answer.filter(|answer| answer.of == review.action) else {
        return;
    };
    match &answer.answer {
        Answer::Queue(action) => commands.queue(EffectEdit {
            target: review.target,
            action: action.clone(),
        }),
        Answer::ChangeTo(action) => review.action = action.clone(),
    }
}

#[derive(Debug, PartialEq)]
enum Told {
    Update(MobEffect, i32),
    Remove(MobEffect),
}

fn told(packet: &PacketPayload) -> Option<Told> {
    let packet = std::slice::from_ref(packet);
    let update = host_app::own_decoded::<ClientboundUpdateMobEffect>(packet)
        .map(|update| Told::Update(update.effect, update.amplifier.0));
    let remove = host_app::own_decoded::<ClientboundRemoveMobEffect>(packet)
        .map(|remove| Told::Remove(remove.effect));
    update.chain(remove).next()
}

struct ReviewCase {
    name: &'static str,
    held: Option<EffectAction>,
    edit: EffectAction,
    answer: Answer,
    told: Vec<Told>,
}

#[test]
fn the_owner_learns_the_edits_in_the_order_in_which_they_applied() {
    let add = |kind, amplifier| {
        EffectAction::Add(Effect::new(
            kind,
            amplifier,
            EffectDuration::Infinite,
            EffectFlags::default(),
        ))
    };
    for case in [
        ReviewCase {
            name: "the review of a clear queues an effect",
            held: Some(add(MobEffect::NightVision, 0)),
            edit: EffectAction::Clear,
            answer: Answer::Queue(add(MobEffect::NightVision, 0)),
            told: vec![
                Told::Remove(MobEffect::NightVision),
                Told::Update(MobEffect::NightVision, 0),
            ],
        },
        ReviewCase {
            name: "the review of the first effect queues a stronger one",
            held: None,
            edit: add(MobEffect::Speed, 0),
            answer: Answer::Queue(add(MobEffect::Speed, 3)),
            told: vec![
                Told::Update(MobEffect::Speed, 0),
                Told::Update(MobEffect::Speed, 3),
            ],
        },
        ReviewCase {
            name: "the review changes the action",
            held: None,
            edit: add(MobEffect::Speed, 0),
            answer: Answer::ChangeTo(add(MobEffect::Haste, 1)),
            told: vec![Told::Update(MobEffect::Haste, 1)],
        },
    ] {
        let mut server = start();
        let (anchor, _) = server.join(OPERATOR, "op");
        let target = server.seen(anchor).entity;
        server.at_tick_start(move |world| {
            world.add_observer(answer_review);
            if let Some(action) = case.held {
                EffectEdit { target, action }.apply(world);
            }
        });
        server.ticks(anchor, 2);

        let review = ReviewAnswer {
            of: case.edit.clone(),
            answer: case.answer,
        };
        let edit = EffectEdit {
            target,
            action: case.edit.clone(),
        };
        server.at_tick_start(move |world| {
            world.insert_resource(review);
            edit.apply(world);
            world.flush();
        });
        let packets = server.ticks(anchor, 2);

        let told: Vec<_> = packets.iter().filter_map(told).collect();
        assert_eq!(told, case.told, "{}", case.name);
    }
}
