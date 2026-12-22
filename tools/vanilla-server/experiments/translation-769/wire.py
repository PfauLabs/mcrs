"""A strict reader of the PLAY clientbound packets of protocols 769 and 770.

usage: python3 -I wire.py PROTOCOL SESSION_CAP [PACKET_NAME ...]

The reader reads each packet to its last byte. Without a name it prints one line for each packet
type: the number of the bodies, and the number of the bodies that the reader refuses. With names it
prints the value of each body of these packets. SECTIONS is the number of the sections of a chunk (default: 24). It reads the tables of
assets/mcrs/protocol_translation/PROTOCOL.
"""
import collections
import importlib.util
import json
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("decode", os.path.join(HERE, "..", "translation-776", "decode.py"))
decode = importlib.util.module_from_spec(spec)
spec.loader.exec_module(decode)
ROOT = os.path.join(HERE, "..", "..", "..", "..", "assets", "mcrs", "protocol_translation")

FLAGGED = {"enchantments", "stored_enchantments", "can_place_on", "can_break", "attribute_modifiers", "dyed_color",
           "trim", "jukebox_playable"}
SERIALIZERS = {
    769: "i8 vi vl f s text opttext item bool rotations pos optpos vi optuuid vi vi nbt particle particles villager vi vi"
         " vi wolf vi optglobal painting vi vi vector3 quaternion".split(),
    770: "i8 vi vl f s text opttext item bool rotations pos optpos vi optuuid vi vi nbt particle particles villager vi vi"
         " vi vi vi vi vi vi vi optglobal painting vi vi vector3 quaternion".split(),
}


class Reader:
    def __init__(self, protocol, data):
        self.p, self.data, self.at = protocol, data, 0
        self.registry = REGISTRIES[protocol]

    def take(self, fmt):
        value = struct.unpack_from(">" + fmt, self.data, self.at)[0]
        self.at += struct.calcsize(">" + fmt)
        return value

    def i8(self): return self.take("b")
    def u8(self): return self.take("B")
    def i16(self): return self.take("h")
    def i32(self): return self.take("i")
    def i64(self): return self.take("q")
    def f(self): return round(self.take("f"), 6)
    def d(self): return self.take("d")
    def f3(self): return [self.f() for _ in range(3)]
    def d3(self): return [self.d() for _ in range(3)]
    vector3 = rotations = f3
    def quaternion(self): return [self.f() for _ in range(4)]

    def bool(self):
        value = self.u8()
        if value > 1:
            raise ValueError("boolean %d" % value)
        return value == 1

    def vi(self):
        value, self.at = decode.varint(self.data, self.at)
        return value

    def vl(self):
        value = shift = 0
        while True:
            byte = self.u8()
            value |= (byte & 127) << shift
            shift += 7
            if byte < 128:
                return value

    def raw(self, count):
        if count < 0 or self.at + count > len(self.data):
            raise ValueError("length %d" % count)
        value = self.data[self.at:self.at + count]
        self.at += count
        return value.hex()

    def bytes(self): return self.raw(self.vi())
    def uuid(self): return self.raw(16)
    def s(self): return bytes.fromhex(self.raw(self.vi())).decode()

    def pos(self):
        value = self.i64()
        signed = lambda bits, size: bits - (1 << size) if bits >> size - 1 & 1 else bits
        return [value >> 38, signed(value & 0xFFF, 12), signed(value >> 12 & 0x3FFFFFF, 26)]

    def nbt(self):
        value, self.at = decode.nbt(self.data, self.at)
        return value

    text = nbt
    def opt(self, read): return read() if self.bool() else None

    def lst(self, read):
        count = self.vi()
        if count < 0 or count > len(self.data):
            raise ValueError("count %d" % count)
        return [read() for _ in range(count)]

    def opttext(self): return self.opt(self.text)
    def optpos(self): return self.opt(self.pos)
    def optuuid(self): return self.opt(self.uuid)
    def globalpos(self): return [self.s(), self.pos()]
    def optglobal(self): return self.opt(self.globalpos)
    def villager(self): return [self.vi(), self.vi(), self.vi()]
    def particles(self): return self.lst(self.particle)

    def holder(self, direct):
        value = self.vi()
        return direct() if value == 0 else value - 1

    def idset(self):
        count = self.vi()
        return "#" + self.s() if count == 0 else [self.vi() for _ in range(count - 1)]

    def either(self, direct):
        return self.holder(direct) if self.bool() else self.s()

    def key(self, registry, value):
        key = self.registry["minecraft:" + registry][value]
        return key if registry == "command_argument_type" else key[10:]

    def sound(self): return self.holder(lambda: {"sound": self.s(), "range": self.opt(self.f)})
    def painting(self): return self.holder(lambda: [self.vi(), self.vi(), self.s(), self.opttext(), self.opttext()])

    def wolf(self):
        return self.holder(lambda: [self.s(), self.s(), self.s(), self.idset()])

    def particle(self):
        kind = self.key("particle_type", self.vi())
        if kind in ("block", "block_marker", "falling_dust", "dust_pillar", "block_crumble", "shriek"):
            return [kind, self.vi()]
        if kind in ("entity_effect", "tinted_leaves"):
            return [kind, self.i32()]
        if kind == "dust":
            return [kind, self.i32(), self.f()]
        if kind == "dust_color_transition":
            return [kind, self.i32(), self.i32(), self.f()]
        if kind == "item":
            return [kind, self.item()]
        if kind == "sculk_charge":
            return [kind, self.f()]
        if kind == "vibration":
            return [kind, [self.vi(), self.f()] if self.vi() else self.pos(), self.vi()]
        if kind == "trail":
            return [kind, self.d3(), self.i32(), self.vi()]
        return [kind]

    def item(self):
        count = self.vi()
        if count <= 0:
            return None
        return [count] + self.stack()

    def stack(self):
        item = self.key("item", self.vi())
        added, removed = self.vi(), self.vi()
        return [item, {name: self.component(name) for name in (self.component_type() for _ in range(added))},
                [self.component_type() for _ in range(removed)]]

    def component_type(self): return self.key("data_component_type", self.vi())

    def effect(self): return [self.vi(), self.details()]
    def details(self): return [self.vi(), self.vi(), self.bool(), self.bool(), self.bool(), self.opt(self.details)]
    def explosion(self): return [self.vi(), self.lst(self.i32), self.lst(self.i32), self.bool(), self.bool()]
    def page(self, read): return [read(), self.opt(read)]

    def predicate(self):
        value = [self.opt(self.idset), self.opt(lambda: self.lst(lambda: [self.s(), self.s() if self.bool() else [self.opt(self.s), self.opt(self.s)]])), self.opt(self.nbt)]
        if self.p == 770:
            value.append(self.lst(lambda: self.named(self.component_type())))
            value.append(self.lst(lambda: [self.key("data_component_predicate_type", self.vi()), self.nbt()]))
        return value

    def named(self, name): return [name, self.component(name)]

    def consume_effect(self):
        kind = self.vi()
        return [kind, [lambda: [self.lst(self.effect), self.f()], self.idset, lambda: None, self.f, self.sound][kind]()]

    def material(self):
        if self.p == 769:
            return [self.s(), self.vi(), self.lst(lambda: [self.s(), self.s()]), self.text()]
        return [self.s(), self.lst(lambda: [self.s(), self.s()]), self.text()]

    def pattern(self):
        if self.p == 769:
            return [self.s(), self.vi(), self.text(), self.bool()]
        return [self.s(), self.text(), self.bool()]

    def instrument(self): return [self.sound(), self.f(), self.f(), self.text()]
    def song(self): return [self.sound(), self.text(), self.f(), self.vi()]

    def component(self, name):
        old = self.p == 769
        value = self.component_body(name, old)
        return [value, {"show": self.bool()}] if old and name in FLAGGED else value

    def component_body(self, name, old):
        vi, f, b, s, lst, opt = self.vi, self.f, self.bool, self.s, self.lst, self.opt
        if name in ("custom_data", "intangible_projectile", "map_decorations", "debug_stick_state", "entity_data",
                    "bucket_entity_data", "block_entity_data", "recipes", "lock", "container_loot", "custom_name", "item_name"):
            return self.nbt()
        if name in ("hide_additional_tooltip", "hide_tooltip", "creative_slot_lock", "glider"):
            return {}
        if name == "unbreakable":
            return {"show": b()} if old else {}
        if name in ("max_stack_size", "max_damage", "damage", "rarity", "repair_cost", "enchantable", "map_id",
                    "map_post_processing", "ominous_bottle_amplifier", "base_color") or "/" in name and name not in ("chicken/variant", "painting/variant"):
            return vi()
        if name in ("item_model", "tooltip_style", "note_block_sound", "provides_banner_patterns", "damage_resistant"):
            return s()
        if name == "enchantment_glint_override":
            return b()
        if name in ("dyed_color", "map_color"):
            return self.i32()
        if name == "potion_duration_scale":
            return f()
        if name == "lore":
            return lst(self.text)
        if name in ("enchantments", "stored_enchantments"):
            return lst(lambda: [vi(), vi()])
        if name in ("can_place_on", "can_break"):
            return lst(self.predicate)
        if name == "attribute_modifiers":
            return lst(lambda: [vi(), s(), self.d(), vi(), vi()])
        if name == "custom_model_data":
            return [lst(f), lst(b), lst(s), lst(self.i32)]
        if name == "tooltip_display":
            return [b(), lst(self.component_type)]
        if name == "food":
            return [vi(), f(), b()]
        if name == "consumable":
            return [f(), vi(), self.sound(), b(), lst(self.consume_effect)]
        if name == "use_remainder":
            return self.item()
        if name == "use_cooldown":
            return [f(), opt(s)]
        if name == "tool":
            value = [lst(lambda: [self.idset(), opt(f), opt(b)]), f(), vi()]
            return value if old else value + [b()]
        if name == "weapon":
            return [vi(), f()]
        if name == "equippable":
            value = [vi(), self.sound(), opt(s), opt(s), opt(self.idset), b(), b(), b()]
            return value if old else value + [b()]
        if name == "repairable":
            return self.idset()
        if name == "death_protection":
            return lst(self.consume_effect)
        if name == "blocks_attacks":
            return [f(), f(), lst(lambda: [f(), opt(self.idset), f(), f()]), [f(), f(), f()], opt(s), opt(self.sound), opt(self.sound)]
        if name in ("charged_projectiles", "bundle_contents", "container"):
            return lst(self.item)
        if name == "potion_contents":
            return [opt(vi), opt(self.i32), lst(self.effect), opt(s)]
        if name == "suspicious_stew_effects":
            return lst(lambda: [vi(), vi()])
        if name == "writable_book_content":
            return lst(lambda: self.page(s))
        if name == "written_book_content":
            return [self.page(s), s(), vi(), lst(lambda: self.page(self.text)), b()]
        if name == "trim":
            return [self.holder(self.material), self.holder(self.pattern)]
        if name == "instrument":
            return self.holder(self.instrument) if old else self.either(self.instrument)
        if name == "provides_trim_material":
            return self.either(self.material)
        if name == "jukebox_playable":
            return self.either(self.song)
        if name == "lodestone_tracker":
            return [self.optglobal(), b()]
        if name == "firework_explosion":
            return self.explosion()
        if name == "fireworks":
            return [vi(), lst(self.explosion)]
        if name == "profile":
            return [opt(s), opt(self.uuid), lst(lambda: [s(), s(), opt(s)])]
        if name == "banner_patterns":
            return lst(lambda: [self.holder(lambda: [s(), s()]), vi()])
        if name == "pot_decorations":
            return lst(vi)
        if name == "block_state":
            return lst(lambda: [s(), s()])
        if name == "bees":
            return lst(lambda: [self.nbt(), vi(), vi()])
        if name == "break_sound":
            return self.sound()
        if name == "chicken/variant":
            return vi() if b() else s()
        if name == "painting/variant":
            return self.painting()
        raise ValueError("no form for " + name)

    def display(self):
        kind = self.key("slot_display", self.vi())
        if kind in ("empty", "any_fuel"):
            return kind
        read = {"item": self.vi, "item_stack": self.item, "tag": self.s,
                "with_remainder": lambda: [self.display(), self.display()],
                "smithing_trim": lambda: [self.display(), self.display(), self.display() if self.p == 769 else self.holder(self.pattern)],
                "composite": lambda: self.lst(self.display)}[kind]
        return [kind, read()]

    def recipe(self):
        kind = self.key("recipe_display", self.vi())
        one, many = self.display, lambda: self.lst(self.display)
        if kind == "crafting_shapeless":
            return [kind, many(), one(), one()]
        if kind == "crafting_shaped":
            return [kind, self.vi(), self.vi(), many(), one(), one()]
        if kind == "furnace":
            return [kind, one(), one(), one(), one(), self.vi(), self.f()]
        if kind == "stonecutter":
            return [kind, one(), one(), one()]
        return [kind] + [one() for _ in range(5)]

    def cost(self):
        return [self.vi(), self.vi(), self.lst(lambda: self.named(self.component_type()))]

    def spawn(self):
        return [self.vi(), self.s(), self.i64(), self.u8(), self.i8(), self.bool(), self.bool(), self.optglobal(), self.vi(), self.vi()]

    def container(self, small, direct):
        bits = self.u8()
        palette = [self.vi()] if bits == 0 else self.lst(self.vi) if bits <= small else None
        if bits and bits <= small:
            width = max(4, bits) if small == 8 else bits
        else:
            width = 0 if bits == 0 else direct
        size = 4096 if small == 8 else 64
        longs = 0 if width == 0 else -(-size // (64 // width))
        if self.p == 769:
            count = self.vi()
            if count != longs:
                raise ValueError("%d longs, %d expected" % (count, longs))
        self.raw(8 * longs)
        return [bits, palette]

    def light(self):
        masks = [self.lst(self.i64) for _ in range(4)]
        return masks + [len(self.lst(self.bytes)), len(self.lst(self.bytes))]

    def number_format(self): return [self.vi(), None][0]

    def chat_type(self):
        deco = lambda: [self.s(), self.lst(self.vi), self.nbt()]
        return self.holder(lambda: [deco(), deco()])


def heightmaps(r):
    if r.p == 769:
        return {k: len(v) for k, v in r.nbt().items()}
    return r.lst(lambda: [r.vi(), len(r.lst(r.i64))])


def chunk(r):
    head = [r.i32(), r.i32(), heightmaps(r)]
    size = r.vi()
    end = r.at + size
    sections = []
    while len(sections) < SECTIONS and r.at < end:
        sections.append([r.i16(), r.container(8, 15), r.container(3, 7)])
    spare = r.raw(end - r.at)
    if spare.strip("0") or spare and r.p == 769:
        raise ValueError("sections")
    return head + [sections, len(spare) // 2, r.lst(lambda: [r.u8(), r.i16(), r.key("block_entity_type", r.vi()), r.nbt()]), r.light()]


def entity_data(r):
    entity, out = r.vi(), []
    while True:
        index = r.u8()
        if index == 255:
            return [entity, out]
        kind = r.vi()
        out.append([index, kind, getattr(r, SERIALIZERS[r.p][kind])()])


def equipment(r):
    entity, out = r.vi(), []
    while True:
        slot = r.u8()
        out.append([slot & 127, r.item()])
        if slot < 128:
            return [entity, out]


def team(r):
    name, method = r.s(), r.i8()
    out = [name, method]
    if method in (0, 2):
        enum = r.s if r.p == 769 else r.vi
        out += [r.text(), r.i8(), enum(), enum(), r.vi(), r.text(), r.text()]
    if method in (0, 3, 4):
        out.append(r.lst(r.s))
    return out


def boss(r):
    out = [r.uuid(), r.vi()]
    return out + [lambda: [r.text(), r.f(), r.vi(), r.vi(), r.u8()], lambda: [], r_f(r), lambda: [r.text()], lambda: [r.vi(), r.vi()], lambda: [r.u8()]][out[1]]()


def r_f(r): return lambda: [r.f()]


def objective(r):
    out = [r.s(), r.i8()]
    return out + ([r.text(), r.vi(), r.opt(lambda: numbers(r))] if out[1] != 1 else [])


def numbers(r):
    kind = r.vi()
    return [kind] + ([] if kind == 0 else [r.nbt()])


def advancements(r):
    def display():
        out = [r.text(), r.text(), r.item(), r.vi()]
        flags = r.i32()
        return out + [flags, r.s() if flags & 1 else None, r.f(), r.f()]
    value = [r.bool(), r.lst(lambda: [r.s(), r.opt(r.s), r.opt(display), r.lst(lambda: r.lst(r.s)), r.bool()]),
             r.lst(r.s), r.lst(lambda: [r.s(), r.lst(lambda: [r.s(), r.opt(r.i64)])])]
    return value + [r.bool()] if r.p == 770 else value


def player_chat(r):
    head = [r.vi()] if r.p == 770 else []
    head += [r.uuid(), r.vi(), r.opt(lambda: r.raw(256)), r.s(), r.i64(), r.i64()]
    head.append(r.lst(lambda: r.holder(lambda: r.raw(256))))
    head.append(r.opt(r.text))
    kind = r.vi()
    if kind == 2:
        r.lst(r.i64)
    return head + [kind, r.chat_type(), r.text(), r.opt(r.text)]


def info(r):
    actions = r.u8()
    reads = [lambda: [r.s(), r.lst(lambda: [r.s(), r.s(), r.opt(r.s)])], lambda: r.opt(lambda: [r.uuid(), r.i64(), r.bytes(), r.bytes()]),
             r.vi, r.bool, r.vi, lambda: r.opt(r.text), r.vi, r.bool]
    return [actions, r.lst(lambda: [r.uuid()] + [read() for i, read in enumerate(reads) if actions >> i & 1])]


def map_data(r):
    out = [r.vi(), r.i8(), r.bool(), r.opt(lambda: r.lst(lambda: [r.vi(), r.i8(), r.i8(), r.i8(), r.opt(r.text)]))]
    columns = r.u8()
    return out + ([columns, r.u8(), r.u8(), r.u8(), len(r.bytes())] if columns else [0])


def stop_sound(r):
    flags = r.i8()
    return [flags, r.vi() if flags & 1 else None, r.s() if flags & 2 else None]


def columns(form):
    names = form.split()
    return lambda r: [getattr(r, name)() if "[" not in name else r.lst(lambda: [getattr(r, n)() for n in name[1:-1].split(",")]) for name in names]


PACKETS = {
    "add_entity": columns("vi uuid vi d3 i8 i8 i8 vi i16 i16 i16"), "add_experience_orb": columns("vi d3 i16"),
    "animate": columns("vi u8"), "award_stats": columns("[vi,vi,vi]"), "block_changed_ack": columns("vi"),
    "block_destruction": columns("vi pos i8"), "block_entity_data": columns("pos vi nbt"), "block_event": columns("pos u8 u8 vi"),
    "block_update": columns("pos vi"), "boss_event": boss, "bundle_delimiter": columns(""), "change_difficulty": columns("u8 bool"),
    "chunk_batch_finished": columns("vi"), "chunk_batch_start": columns(""), "chunks_biomes": lambda r: biomes(r),
    "clear_titles": columns("bool"), "command_suggestions": columns("vi vi vi [s,opttext]"), "container_close": columns("vi"),
    "container_set_content": columns("vi vi [item] item"), "container_set_data": columns("vi i16 i16"),
    "container_set_slot": columns("vi vi i16 item"), "cooldown": columns("s vi"), "custom_chat_completions": columns("vi [s]"),
    "damage_event": lambda r: [r.vi(), r.vi(), r.vi(), r.vi(), r.opt(r.d3)], "debug_sample": columns("[i64] vi"),
    "delete_chat": lambda r: r.holder(lambda: r.raw(256)), "disconnect": columns("text"),
    "disguised_chat": columns("text chat_type text opttext"), "entity_event": columns("i32 i8"),
    "entity_position_sync": columns("vi d3 d3 f f bool"), "explode": lambda r: [r.d3(), r.opt(r.d3), r.particle(), r.sound()],
    "forget_level_chunk": columns("i32 i32"), "game_event": columns("u8 f"), "horse_screen_open": columns("vi vi i32"),
    "hurt_animation": columns("vi f"), "initialize_border": columns("d d d d vl vi vi vi"), "keep_alive": columns("i64"),
    "level_chunk_with_light": chunk, "level_event": columns("i32 pos i32 bool"),
    "level_particles": columns("bool bool d3 f3 f i32 particle"), "light_update": columns("vi vi light"),
    "login": columns("i32 bool [s] vi vi vi bool bool bool spawn bool"), "map_item_data": map_data,
    "merchant_offers": lambda r: [r.vi(), r.lst(lambda: [r.cost(), r.item(), r.opt(r.cost), r.bool(), r.i32(), r.i32(), r.i32(), r.i32(), r.f(), r.i32()]), r.vi(), r.vi(), r.bool(), r.bool()],
    "move_entity_pos": columns("vi i16 i16 i16 bool"), "move_entity_pos_rot": columns("vi i16 i16 i16 i8 i8 bool"),
    "move_entity_rot": columns("vi i8 i8 bool"), "move_minecart_along_track": columns("vi [d3,d3,i8,i8,f]"),
    "move_vehicle": columns("d3 f f"), "open_book": columns("vi"), "open_screen": columns("vi vi text"),
    "open_sign_editor": columns("pos bool"), "ping": columns("i32"), "place_ghost_recipe": columns("vi recipe"),
    "player_abilities": columns("i8 f f"), "player_chat": player_chat, "player_combat_end": columns("vi"),
    "player_combat_enter": columns(""), "player_combat_kill": columns("vi text"), "player_info_remove": columns("[uuid]"),
    "player_info_update": info, "player_look_at": lambda r: [r.vi(), r.d3(), r.opt(lambda: [r.vi(), r.vi()])],
    "player_position": columns("vi d3 d3 f f i32"), "player_rotation": columns("f f"),
    "recipe_book_add": lambda r: [r.lst(lambda: [r.vi(), r.recipe(), r.vi(), r.vi(), r.opt(lambda: r.lst(r.idset)), r.u8()]), r.bool()],
    "recipe_book_remove": columns("[vi]"), "recipe_book_settings": columns("bool bool bool bool bool bool bool bool"),
    "remove_entities": columns("[vi]"), "remove_mob_effect": columns("vi vi"), "reset_score": lambda r: [r.s(), r.opt(r.s)],
    "respawn": columns("spawn u8"), "rotate_head": columns("vi i8"), "section_blocks_update": columns("i64 [vl]"),
    "select_advancements_tab": lambda r: r.opt(r.s), "server_data": lambda r: [r.text(), r.opt(r.bytes)],
    "set_action_bar_text": columns("text"), "set_border_center": columns("d d"), "set_border_lerp_size": columns("d d vl"),
    "set_border_size": columns("d"), "set_border_warning_delay": columns("vi"), "set_border_warning_distance": columns("vi"),
    "set_camera": columns("vi"), "set_chunk_cache_center": columns("vi vi"), "set_chunk_cache_radius": columns("vi"),
    "set_cursor_item": columns("item"), "set_default_spawn_position": columns("pos f"), "set_display_objective": columns("vi s"),
    "set_entity_data": entity_data, "set_entity_link": columns("i32 i32"), "set_entity_motion": columns("vi i16 i16 i16"),
    "set_equipment": equipment, "set_experience": columns("f vi vi"), "set_health": columns("f vi f"),
    "set_held_slot": columns("vi"), "set_objective": objective, "set_passengers": columns("vi [vi]"),
    "set_player_inventory": columns("vi item"), "set_player_team": team,
    "set_score": lambda r: [r.s(), r.s(), r.vi(), r.opt(r.text), r.opt(lambda: numbers(r))],
    "set_simulation_distance": columns("vi"), "set_subtitle_text": columns("text"), "set_time": columns("i64 i64 bool"),
    "set_title_text": columns("text"), "set_titles_animation": columns("i32 i32 i32"),
    "sound": columns("sound vi i32 i32 i32 f f i64"), "sound_entity": columns("sound vi vi f f i64"),
    "start_configuration": columns(""), "stop_sound": stop_sound, "commands": lambda r: commands(r), "transfer": columns("s vi"), "pong_response": columns("i64"),
    "cookie_request": columns("s"), "store_cookie": columns("s bytes"), "bundle_delimiter": columns(""),
    "resource_pack_push": columns("uuid s s bool opttext"), "resource_pack_pop": columns("optuuid"),
    "custom_payload": lambda r: [r.s(), r.raw(len(r.data) - r.at)], "custom_report_details": columns("[s,s]"),
    "server_links": lambda r: r.lst(lambda: [r.vi() if r.bool() else r.text(), r.s()]),
    "test_instance_block_status": lambda r: [r.text(), r.opt(lambda: [r.vi(), r.vi(), r.vi()])], "system_chat": columns("text bool"),
    "tab_list": columns("text text"), "tag_query": columns("vi nbt"), "take_item_entity": columns("vi vi vi"),
    "teleport_entity": columns("vi d3 d3 f f i32 bool"), "ticking_state": columns("f bool"), "ticking_step": columns("vi"),
    "update_advancements": advancements, "update_attributes": columns("vi [vi,d,modifiers]"),
    "update_mob_effect": columns("vi vi vi vi i8"),
    "update_recipes": lambda r: [r.lst(lambda: [r.s(), r.lst(r.vi)]), r.lst(lambda: [r.idset(), r.display()])],
    "projectile_power": columns("vi d"), "update_tags": lambda r: r.lst(lambda: [r.s(), r.lst(lambda: [r.s(), r.lst(r.vi)])]),
}
Reader.modifiers = lambda r: r.lst(lambda: [r.s(), r.d(), r.i8()])


def commands(r):
    def number(read):
        flags = r.i8()
        return [flags] + [read() for bit in (1, 2) if flags & bit]

    def node():
        flags = r.i8()
        out = [flags, r.lst(r.vi), r.vi() if flags & 8 else None]
        if flags & 3:
            out.append(r.s())
        if flags & 3 == 2:
            parser = r.key("command_argument_type", r.vi())
            out.append(parser)
            if parser in ("brigadier:float", "brigadier:double", "brigadier:integer", "brigadier:long"):
                out.append(number({"float": r.f, "double": r.d, "integer": r.i32, "long": r.i64}[parser[10:]]))
            elif parser == "brigadier:string":
                out.append(r.vi())
            elif parser in ("minecraft:entity", "minecraft:score_holder"):
                out.append(r.i8())
            elif parser == "minecraft:time":
                out.append(r.i32())
            elif parser.startswith("minecraft:resource"):
                if parser != "minecraft:resource_location":
                    out.append(r.s())
        if flags & 16:
            out.append(r.s())
        return out
    return [r.lst(node), r.vi()]


def biomes(r):
    def one():
        head = [r.i32(), r.i32()]
        end = r.vi() + r.at
        sections = []
        while r.at < end:
            sections.append(r.container(3, 7))
        return head + [sections]
    return r.lst(one)


REGISTRIES = {}
SECTIONS = int(os.environ.get("SECTIONS", "24"))


def load(protocol):
    REGISTRIES[protocol] = json.load(open(os.path.join(ROOT, str(protocol), "registries.json")))


def read(protocol, name, body):
    reader = Reader(protocol, body)
    value = PACKETS[name](reader)
    if reader.at != len(body):
        raise ValueError("%d bytes stay" % (len(body) - reader.at))
    return value


def main():
    protocol = int(sys.argv[1])
    load(protocol)
    wanted = sys.argv[3:]
    counts = collections.defaultdict(lambda: [0, 0, ""])
    for time, state, direction, name, body in decode.packets(protocol, os.path.join(ROOT, str(protocol), "packets.json"), sys.argv[2]):
        if state != "play" or not direction or wanted and name not in wanted:
            continue
        row = counts[name]
        row[0] += 1
        try:
            value = read(protocol, name, body)
            if wanted:
                print("%.3f %s %s" % (time, name, json.dumps(value)))
        except Exception as error:
            row[1] += 1
            row[2] = "%s %s %s" % (type(error).__name__, error, body[:60].hex())
    if not wanted or any(r[1] for r in counts.values()):
        for name, (count, bad, error) in sorted(counts.items()):
            print("%-28s %5d %5d %s" % (name, count, bad, error))


if __name__ == "__main__":
    main()
