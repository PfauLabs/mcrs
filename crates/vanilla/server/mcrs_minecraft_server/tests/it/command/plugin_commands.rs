use crate::command::commands::{
    GUEST, OPERATOR, command_host, error_context, red, sent_tree, translated,
};
use crate::host_app::PlayServer;
use crate::support::replies;
use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::lifetimeless::SQuery;
use mcrs_command::Limits;
use mcrs_command_reader::{IntegerArgument, StringArgument, StringValue};
use mcrs_minecraft_command::{CommandLevel, WireArgument};
use mcrs_minecraft_command_argument::PlayerNameArgument;
use mcrs_minecraft_command_context::{CommandResult, CommandSet, Modified, ModifyResult};
use mcrs_minecraft_command_effects::{
    Ask, CommandOutput, CommandTreeBuilder, Custom, CustomArgument, Feedback, Input,
    NodeCall as Call, Refusal, Suggested, SuggestionChoice, Target, Token, TypeNode,
};
use mcrs_minecraft_command_engine::CommandPlugin;
use mcrs_minecraft_command_tree::{CommandNodeKind, SuggestionType};
use mcrs_minecraft_engine_bus::PacketPayload;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_item::{ItemHoverMap, Text};
use mcrs_minecraft_protocol::{Bounded, VarInt};
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundCommandSuggestion;
use mcrs_minecraft_registries::Named;
use mcrs_minecraft_resource::rl;
use mcrs_minecraft_text::IntoText;
use mcrs_minecraft_vanilla_command_set::{VanillaCommands, VanillaNode, VanillaNodesExt};

#[derive(Component)]
struct HomeOf {
    owner: &'static str,
    name: &'static str,
    distance: i32,
}

struct Home<'a> {
    owner: StringValue<'a>,
    home: StringValue<'a>,
}

impl Input for Home<'_> {
    type At<'a> = Home<'a>;
}

fn homes(mut ask: Ask<StringValue>, homes: Query<&HomeOf>) {
    let owner = ask.input;
    for home in homes.iter().filter(|home| owner == home.owner) {
        ask.suggest_with(home.name, || format!("{} blocks away", home.distance));
    }
}

fn go_home(call: Call<Home>, homes: Query<&HomeOf>, mut output: CommandOutput) -> CommandResult {
    let Home { owner, home } = call.input;
    let found = homes
        .iter()
        .filter(|found| owner == found.owner && home == found.name);
    let distance: i32 = found.map(|home| home.distance).sum();
    say(&mut output, call.invocation, format!("walked {distance}"))
}

fn say(
    output: &mut CommandOutput,
    invocation: &mcrs_minecraft_command_context::Invocation,
    text: String,
) -> CommandResult {
    output.success(invocation, text.into_text(), Feedback::Source);
    Ok(1)
}

fn owned(value: StringValue) -> String {
    value.chars().collect()
}

fn land_everyone(
    call: Call<StringValue>,
    mut players: Query<&mut ClientOnGround>,
    mut output: CommandOutput,
) -> CommandResult {
    let landed = players.iter_mut().map(|mut ground| ground.0 = true).count();
    let text = format!("{} {landed}", owned(call.input));
    say(&mut output, call.invocation, text)
}

fn say_who(call: Call<StringValue>, mut output: CommandOutput) -> ModifyResult {
    say(&mut output, call.invocation, owned(call.input))?;
    output.fork(call.invocation.source.clone());
    output.fork(call.invocation.source.clone());
    Ok(Modified::Forked)
}

struct Filter<'a> {
    category: Option<StringValue<'a>>,
    max: Option<i32>,
}

impl Input for Filter<'_> {
    type At<'a> = Filter<'a>;
}

fn stock(mut ask: Ask<Filter>) {
    let items = [
        ("helmet", "armour", 40),
        ("plate", "armour", 90),
        ("bread", "food", 5),
    ];
    let Filter { category, max } = ask.input;
    let shown = items.into_iter().filter(|&(_, kind, price)| {
        category.is_none_or(|category| category == kind) && max.is_none_or(|max| price <= max)
    });
    ask.suggest_all(shown.map(|(name, ..)| name));
}

fn show(call: Call<(StringValue, Filter)>, mut output: CommandOutput) -> CommandResult {
    let (item, Filter { category, max }) = call.input;
    let text = format!("{} {:?} {max:?}", owned(item), category.map(owned));
    say(&mut output, call.invocation, text)
}

fn friends(mut ask: Ask) -> Suggested {
    if ask.typed().is_empty() {
        return Suggested::OfType;
    }
    ask.at(1).matching(|_, _| true).suggest_all(["nna", "da"]);
    Suggested::Done
}

fn add_commands(app: &mut App) {
    app.add_command("home", |mut home| {
        home.literal("list")
            .requires(CommandLevel::Admins)
            .arg("owner", PlayerNameArgument::Online)
            .arg("home", StringArgument::Phrase)
            .suggests_with(homes, |(owner,), _| owner);
    });
    app.add_command("home", |home| {
        home.alias("h")
            .arg("player", PlayerNameArgument::Online)
            .suggests(friends)
            .arg("home", StringArgument::Phrase)
            .suggests_with(homes, |(player,), _| player)
            .runs_with(go_home, |(owner, home), _| Home { owner, home });
    });
    app.add_command("visit", |mut visit| {
        visit
            .arg("times", IntegerArgument::ANY)
            .suggests_strings(["1", "2"])
            .arg("owner", PlayerNameArgument::Online)
            .arg("home", StringArgument::Phrase)
            .suggests_with(homes, |(_, owner), _| owner);
    });
    app.add_command("land", |mut land| {
        land.arg("player", PlayerNameArgument::Online)
            .runs_with(land_everyone, |(player,), _| player);
    });
    app.add_command("twice", |mut twice| {
        let mut who = twice.arg("who", StringArgument::Word);
        who.literal("run")
            .fork(Target::ROOT, say_who, |(who,), _| who);
    });
    app.add_command("shop", |mut shop| {
        let again = shop.target();
        let mut option = shop.literal("category");
        let category = option.arg("category", StringArgument::Word);
        let chosen = category.seen();
        category.redirect(again);
        let mut option = shop.literal("max");
        let price = option.arg("price", IntegerArgument::ANY);
        let max = price.seen();
        price.redirect(again);
        shop.literal("then").redirect(Target::ROOT);
        shop.literal("item")
            .earlier(chosen)
            .earlier(max)
            .arg("item", StringArgument::Word)
            .suggests_with(stock, |(category, max), _| Filter { category, max })
            .runs_with(show, |(category, max, item), _| {
                (item, Filter { category, max })
            });
    });
}

type Shown = (i32, Vec<(String, Option<Text<Named>>)>);

fn ask(server: &mut PlayServer, player: Entity, text: &str) -> Shown {
    let request = ServerboundCommandSuggestion {
        id: VarInt(3),
        text: Bounded(text),
    };
    let packets = server.send(player, &request);
    let reply = packets.iter().find_map(|packet| match packet {
        PacketPayload::CommandSuggestions(reply) => Some(reply),
        _ => None,
    });
    let reply = reply.expect("every request gets a reply");
    let shown = reply.suggestions.iter().map(|suggestion| {
        let tooltip = suggestion.tooltip.as_ref();
        let tooltip = tooltip.map(|text| text.to_text().unwrap().map(&ItemHoverMap).unwrap());
        (suggestion.text.to_string(), tooltip)
    });
    (reply.start.0, shown.collect())
}

fn away(blocks: i32) -> Option<Text<Named>> {
    Some(format!("{blocks} blocks away").into_text())
}

#[test]
fn a_plugin_command_suggests_from_live_data_and_runs() {
    let mut app = command_host(Limits::default());
    add_commands(&mut app);
    let dimensions = [("minecraft:overworld", "minecraft:overworld")];
    let mut server = PlayServer::start_in(app, &dimensions, &[(OPERATOR, 2)], 0);
    let (op, _) = server.join(OPERATOR, "Op");
    server.join(GUEST, "Ada");
    let homes = [
        ("Ada", "mine", 7),
        ("Ada", "my big one", 9),
        ("Op", "base", 1),
    ];
    for (owner, name, distance) in homes {
        server.world().spawn(HomeOf {
            owner,
            name,
            distance,
        });
    }

    let suggested: [(&str, i32, &[(&str, Option<Text<Named>>)]); 13] = [
        (
            "/home Ada m",
            10,
            &[("\"my big one\"", away(9)), ("mine", away(7))],
        ),
        ("/home Ada \"my", 10, &[("\"my big one\"", away(9))]),
        ("/home Ada mine", 14, &[]),
        ("/h Ada mi", 7, &[("mine", away(7))]),
        ("/visit 1 Op ", 12, &[("base", away(1))]),
        ("/visit ", 7, &[("1", None), ("2", None)]),
        ("/home ", 6, &[("Ada", None), ("Op", None)]),
        ("/home A", 7, &[("da", None), ("nna", None)]),
        ("/home list Ada m", 16, &[]),
        (
            "/shop item ",
            11,
            &[("bread", None), ("helmet", None), ("plate", None)],
        ),
        (
            "/shop category armour max 50 item ",
            34,
            &[("helmet", None)],
        ),
        (
            "/shop category armour category food item ",
            41,
            &[("bread", None)],
        ),
        (
            "/shop category armour then shop max 50 item ",
            44,
            &[("bread", None), ("helmet", None)],
        ),
    ];
    for (text, start, expected) in suggested {
        let expected = expected
            .iter()
            .map(|(text, tooltip)| ((*text).to_owned(), tooltip.clone()));
        assert_eq!(
            ask(&mut server, op, text),
            (start, expected.collect()),
            "{text}"
        );
    }
    server.world().spawn(HomeOf {
        owner: "Op",
        name: "beach",
        distance: 3,
    });
    let bases = [("base", 1), ("beach", 3)].map(|(name, blocks)| (name.to_owned(), away(blocks)));
    assert_eq!(ask(&mut server, op, "/home Op b"), (9, bases.to_vec()));

    let ran: [(&str, &[&str]); 7] = [
        ("home Ada \"my big one\"", &["walked 9"]),
        ("h Ada mine", &["walked 7"]),
        ("land Ada", &["Ada 2"]),
        (
            "twice Ada run home Ada mine",
            &["Ada", "walked 7", "walked 7"],
        ),
        ("shop item bread", &["bread None None"]),
        (
            "shop category food max 3 category armour item plate",
            &["plate Some(\"armour\") Some(3)"],
        ),
        (
            "shop category food then shop max 2 item bread",
            &["bread None Some(2)"],
        ),
    ];
    for (line, expected) in ran {
        let expected: Vec<Text<Named>> = expected.iter().map(|&text| text.into_text()).collect();
        assert_eq!(replies(&mut server, op, line), expected, "{line}");
    }
}

fn add_wrong_commands(app: &mut App) {
    app.add_command("home", |mut home| {
        home.arg("player", PlayerNameArgument::Online)
            .suggests_strings(["Ada", "not a name"])
            .suggests(friends);
        home.arg("player", StringArgument::Word);
        home.literal("two words");
        home.requires(CommandLevel::Admins).alias("shop");
    });
    app.add_command("home", |home| {
        home.requires(CommandLevel::Owners);
    });
    app.add_command("shop", |mut shop| {
        let mut item = shop.arg("item", StringArgument::Greedy);
        let seen = item.seen();
        item.literal("after");
        let target = item.target();
        shop.literal("again").redirect(target);
        shop.literal("other").earlier(seen);
    });
}

#[test]
fn every_error_of_the_tree_is_listed_and_stops_the_start() {
    let mut app = App::new();
    add_wrong_commands(&mut app);
    let tree = app
        .world_mut()
        .remove_resource::<CommandTreeBuilder<VanillaCommands>>()
        .unwrap();
    let errors = tree.freeze().err().expect("the tree has errors");
    let first = errors.iter().map(|error| error.caller.line()).min();
    let listed: Vec<_> = errors
        .iter()
        .map(|error| (error.path.as_str(), error.caller.line() - first.unwrap()))
        .collect();
    assert_eq!(
        listed,
        [
            ("/home <player>", 0),
            ("/home <player>", 1),
            ("/home <player>", 2),
            ("/home", 7),
            ("/shop", 4),
            ("/shop other", 15),
            ("/home two words", 3),
            ("/shop <item>", 12),
            ("/shop again", 14),
        ]
    );
    let shown = errors.last().unwrap().to_string();
    assert!(shown.contains(file!()) && shown.contains("the argument is `/shop <item>`"));

    let mut app = App::new();
    add_wrong_commands(&mut app);
    app.add_plugins(CommandPlugin::<VanillaCommands>::new());
    assert_eq!(app.should_exit(), None);
    app.finish();
    assert_eq!(app.should_exit(), Some(bevy_app::AppExit::error()));
}

#[derive(Clone, PartialEq)]
struct Arena {
    names: Vec<&'static str>,
}

impl CustomArgument for Arena {
    type Native = StringArgument;
    type Value<'a> = StringValue<'a>;
    type Param = ();

    fn native(&self) -> StringArgument {
        StringArgument::Phrase
    }

    fn read<'a>(
        &self,
        token: Token<'a, StringArgument>,
        (): (),
    ) -> Result<StringValue<'a>, Refusal> {
        if self.names.iter().any(|&name| token.value == name) {
            return Ok(token.value);
        }
        Err(Refusal::at(0, format!("no arena '{}'", token.text())))
    }

    fn suggest(&self, node: TypeNode) -> SuggestionChoice {
        node.suggests_strings(&self.names)
    }
}

#[derive(Clone, PartialEq)]
struct Duration;

impl CustomArgument for Duration {
    type Native = StringArgument;
    type Value<'a> = i32;
    type Param = ();

    fn native(&self) -> StringArgument {
        StringArgument::Word
    }

    fn read<'a>(&self, token: Token<'a, StringArgument>, (): ()) -> Result<i32, Refusal> {
        token.parse(|reader| {
            let mut seconds = 0;
            while reader.peek().is_some() {
                let start = reader.cursor();
                let count = IntegerArgument::read(reader)?;
                let unit = reader.read_while(|c| c.is_ascii_alphabetic());
                seconds += count
                    * match unit.text(reader.input()) {
                        "m" => 60,
                        "h" => 3600,
                        unit => return Err(Refusal::at(start, format!("no unit '{unit}'"))),
                    };
            }
            Ok(seconds)
        })
    }

    fn suggest(&self, node: TypeNode) -> SuggestionChoice {
        node.suggests(|mut ask: Ask| ask.suggest_all(["5m", "1h"]))
    }
}

#[derive(Clone, PartialEq)]
struct Neighbour;

impl CustomArgument for Neighbour {
    type Native = PlayerNameArgument;
    type Value<'a> = Entity;
    type Param = SQuery<(Entity, &'static HomeOf)>;

    fn native(&self) -> PlayerNameArgument {
        PlayerNameArgument::Online
    }

    fn read<'a>(
        &self,
        token: Token<'a, PlayerNameArgument>,
        homes: Query<(Entity, &HomeOf)>,
    ) -> Result<Entity, Refusal> {
        let found = homes.iter().find(|(_, home)| token.value == home.owner);
        let (home, _) = found.ok_or_else(|| format!("{} has no home", token.text()))?;
        Ok(home)
    }

    fn suggest(&self, node: TypeNode) -> SuggestionChoice {
        node.suggests(friends)
    }
}

struct Neighbours(Entity);

impl Input for Neighbours {
    type At<'a> = Neighbours;
}

type Booking<'a> = (Option<StringValue<'a>>, Option<i32>);

fn book(call: Call<Booking>, mut output: CommandOutput) -> CommandResult {
    let (arena, seconds) = call.input;
    let text = format!("{:?} {seconds:?}", arena.map(owned));
    say(&mut output, call.invocation, text)
}

fn times_of_the_pit(mut ask: Ask<StringValue>) -> Suggested {
    if ask.input == "old pit" {
        ask.suggest("9m");
        return Suggested::Done;
    }
    Suggested::OfType
}

fn visit(
    call: Call<Neighbours>,
    mut homes: Query<&mut HomeOf>,
    mut output: CommandOutput,
) -> CommandResult {
    let mut distance = 0;
    if let Ok(mut home) = homes.get_mut(call.input.0) {
        home.distance += 1;
        distance = home.distance;
    }
    say(&mut output, call.invocation, format!("walked {distance}"))
}

fn evict(call: Call<Neighbours>, mut homes: Query<&mut HomeOf>) -> ModifyResult {
    if let Ok(mut home) = homes.get_mut(call.input.0) {
        home.owner = "";
    }
    Ok(Modified::One(call.invocation.source.clone()))
}

fn arenas() -> Arena {
    Arena {
        names: vec!["spire", "old pit"],
    }
}

fn add_time(mut arena: VanillaNode<(Custom<Arena>,)>) {
    arena
        .arg("time", Duration)
        .suggests_with(times_of_the_pit, |(arena,), _| arena)
        .optional()
        .runs_with(book, |(arena, seconds), _| (Some(arena), seconds));
}

fn add_typed_commands(app: &mut App) {
    app.add_command("arena", |mut arena| {
        arena
            .arg("arena", arenas())
            .absent::<Custom<Duration>>()
            .runs_with(book, |(arena, seconds), _| (Some(arena), seconds));
    });
    app.add_command("arena", |mut arena| {
        let again = arena.target();
        let mut name = arena.arg("arena", arenas());
        let seen = name.seen();
        name.literal("and").redirect(again);
        add_time(name.literal("for"));
        arena
            .literal("last")
            .earlier(seen)
            .runs_with(book, |(arena,), _| (arena, None));
    });
    app.add_command("wait", |mut wait| {
        wait.arg("time", Duration)
            .runs_with(book, |(seconds,), _| (None, Some(seconds)));
    });
    app.add_command("call", |mut call| {
        call.arg("host", Neighbour)
            .runs_with(visit, |(host,), _| Neighbours(host));
    });
    app.add_command("evict", |mut evicted| {
        evicted
            .arg("host", Neighbour)
            .literal("run")
            .modify(Target::ROOT, evict, |(host,), _| Neighbours(host));
    });
}

#[derive(Clone, PartialEq)]
struct Broken;

impl CustomArgument for Broken {
    type Native = StringArgument;
    type Value<'a> = StringValue<'a>;
    type Param = Commands<'static, 'static>;

    fn native(&self) -> StringArgument {
        StringArgument::Word
    }

    fn read<'a>(
        &self,
        token: Token<'a, StringArgument>,
        _: Commands,
    ) -> Result<StringValue<'a>, Refusal> {
        Ok(token.value)
    }

    fn suggest(&self, node: TypeNode) -> SuggestionChoice {
        node.suggests_native()
    }
}

#[derive(Clone, PartialEq)]
struct Unwritable;

impl CustomArgument for Unwritable {
    type Native = StringArgument;
    type Value<'a> = StringValue<'a>;
    type Param = ();

    fn native(&self) -> StringArgument {
        StringArgument::Word
    }

    fn read<'a>(
        &self,
        token: Token<'a, StringArgument>,
        (): (),
    ) -> Result<StringValue<'a>, Refusal> {
        Ok(token.value)
    }

    fn suggest(&self, node: TypeNode) -> SuggestionChoice {
        node.suggests_strings(["fine", "not a word"])
    }
}

#[test]
fn a_plugin_type_reads_live_data_refuses_and_suggests() {
    let mut app = command_host(Limits::default());
    add_typed_commands(&mut app);
    let dimensions = [("minecraft:overworld", "minecraft:overworld")];
    let mut server = PlayServer::start_in(app, &dimensions, &[(OPERATOR, 2)], 0);
    let (op, joined) = server.join(OPERATOR, "Op");
    server.join(GUEST, "Ada");
    server.world().spawn(HomeOf {
        owner: "Ada",
        name: "mine",
        distance: 7,
    });

    type NativeArgument = <VanillaCommands as CommandSet>::Argument;
    let names = ["spire", "\"old pit\""].map(Into::into).to_vec();
    let phrase = NativeArgument::from(StringArgument::Phrase);
    let name = NativeArgument::from(PlayerNameArgument::Online);
    let tree = sent_tree(&joined);
    for (shown, native, expected) in [
        ("arena", phrase, SuggestionType::Literal(names)),
        (
            "host",
            name,
            SuggestionType::Key(rl!("minecraft:ask_server")),
        ),
    ] {
        let sent = tree.nodes.iter().find_map(|node| match &node.kind {
            CommandNodeKind::Argument {
                name,
                parser,
                suggestions,
            } if name == shown => Some((parser, suggestions)),
            _ => None,
        });
        let expected = (&native.wire().unwrap(), &Some(expected));
        assert_eq!(sent, Some(expected), "{shown}");
    }

    let suggested: [(&str, i32, &[&str]); 7] = [
        ("/arena ", 7, &["\"old pit\"", "last", "spire"]),
        ("/arena \"o", 7, &["\"old pit\""]),
        ("/arena spire for ", 17, &["1h", "5m"]),
        ("/arena \"old pit\" for ", 21, &["9m"]),
        ("/wait 5", 6, &["5m"]),
        ("/call ", 6, &["Ada", "Op"]),
        ("/call A", 7, &["da", "nna"]),
    ];
    for (text, start, expected) in suggested {
        let expected = expected.iter().map(|&text| (text.to_owned(), None));
        let expected = (start, expected.collect());
        assert_eq!(ask(&mut server, op, text), expected, "{text}");
    }

    let refused = |message: Text<Named>, before: &str, rest: &str| {
        vec![
            red(message),
            error_context(before, rest, &format!("{before}{rest}")),
        ]
    };
    let ran = [
        ("arena spire", vec!["Some(\"spire\") None".into_text()]),
        (
            "arena \"old pit\" for 1h5m",
            vec!["Some(\"old pit\") Some(3900)".into_text()],
        ),
        (
            "arena \"old pit\" and spire and last",
            vec!["Some(\"spire\") None".into_text()],
        ),
        (
            "arena pit",
            refused("no arena 'pit'".into_text(), "arena ", "pit"),
        ),
        (
            "arena \"pit\"",
            refused("no arena 'pit'".into_text(), "arena \"", "pit\""),
        ),
        (
            "arena \"pit",
            refused(
                translated("parsing.quote.expected.end", &[]),
                "arena \"pit",
                "",
            ),
        ),
        (
            "wait 5m3x",
            refused("no unit 'x'".into_text(), "wait 5m", "3x"),
        ),
        (
            "wait 5m-",
            refused(translated("parsing.int.invalid", &["-"]), "wait 5m", "-"),
        ),
        (
            "call Bo",
            refused("Bo has no home".into_text(), "call ", "Bo"),
        ),
        ("call Ada", vec!["walked 8".into_text()]),
        (
            "evict Ada run call Ada",
            vec![red("Ada has no home".into_text())],
        ),
        (
            "call Ada",
            refused("Ada has no home".into_text(), "call ", "Ada"),
        ),
    ];
    for (line, expected) in ran {
        assert_eq!(replies(&mut server, op, line), expected, "{line}");
    }

    let mut app = App::new();
    app.add_command("book", |mut book| {
        book.arg("arena", arenas());
        book.arg("arena", Arena { names: vec![] });
        book.arg("arena", Duration);
        book.arg("arena", StringArgument::Phrase);
        book.literal("a").arg("broken", Broken);
        book.literal("b").arg("unwritable", Unwritable);
    });
    let tree = app
        .world_mut()
        .remove_resource::<CommandTreeBuilder<VanillaCommands>>()
        .unwrap();
    let errors = tree.freeze().err().expect("the tree has errors");
    let listed: Vec<_> = errors
        .iter()
        .map(|error| (error.path.as_str(), error.fault.to_string()))
        .collect();
    let clash = "node NodeId(1) has a child NodeId(2) of that name with other fields";
    let broken = std::any::type_name::<Broken>();
    let broken = format!("the parameter of the argument type {broken} writes to the world");
    let unwritable = "the argument cannot read its suggestion \"not a word\"";
    assert_eq!(
        listed,
        [
            ("/book <arena>", clash.to_owned()),
            ("/book <arena>", clash.to_owned()),
            ("/book <arena>", clash.to_owned()),
            ("/book a <broken>", broken),
            ("/book b <unwritable>", unwritable.to_owned()),
        ]
    );
}
