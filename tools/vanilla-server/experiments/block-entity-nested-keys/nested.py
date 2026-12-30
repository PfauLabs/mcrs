"""Give a vanilla server block entities with an unknown key at each depth, and print what it holds.

Usage: MINECRAFT_EULA=true VANILLA_PORT=25587 python3 nested.py OUT.jsonl

Each case of CASES is a block and its data. The name of each unknown key holds the word secret.
A case of INVALID is a value that is not valid for its key. A row holds the client data from the
chunk packet, the data of the next save, and for both of them the paths of the unknown keys that are
still there. The last rows come from a save file: the script stops the server, renames known keys of
the region file to unknown keys and starts the server again.
"""
import json
import shutil
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "sign-invalid-side"))
import run as signs

TEXT = '{text:"t",bold:1b,secret:"x"}'
KNOWN = f"""id:"minecraft:apple",count:1,secret:"x",components:{{"minecraft:custom_data":{{secret:"x"}},
"minecraft:custom_name":{TEXT},"minecraft:food":{{nutrition:1,saturation:1.0f,secret:"x"}}"""
STACK = KNOWN + ',"mcrs:secret":{a:1}}'
SPAWN = """{secret:"x",entity:{id:"minecraft:zombie",secret:"x"},
custom_spawn_rules:{block_light_limit:{min_inclusive:0,max_inclusive:5,secret:"x"},secret:"x"},
equipment:{loot_table:"minecraft:empty",slot_drop_chances:0.5f,secret:"x"}}"""
DIALOG = f"""{{type:"minecraft:multi_action",secret:"x",title:{TEXT},
body:[{{type:"minecraft:plain_message",contents:{TEXT},secret:"x"}},
{{type:"minecraft:item",item:{{{KNOWN}}}}},description:{{contents:{TEXT},secret:"x"}},secret:"x"}}],
inputs:[{{type:"minecraft:single_option",key:"a",label:{TEXT},options:[{{id:"b",display:{TEXT},secret:"x"}}],secret:"x"}}],
actions:[{{label:{TEXT},secret:"x",action:{{type:"minecraft:dynamic/custom",id:"a:b",additions:{{secret:"x"}},secret:"x"}}}},
{{label:"c",action:{{type:"minecraft:custom",id:"a:b",payload:{{secret:"x"}},secret:"x"}}}},
{{label:"d",action:{{type:"minecraft:show_dialog",dialog:{{type:"minecraft:notice",title:"n",secret:"x"}},secret:"x"}}}}]}}"""


def dialog_sign(dialog):
    return f'oak_sign{{front_text:{{messages:[{{text:"t",click_event:{{action:"show_dialog",dialog:{dialog}}}}},"","",""]}}}}'


CASES = {
    "oak_sign": f"""oak_sign{{secret:"x",is_waxed:1b,front_text:{{secret:"x",messages:[{TEXT},
        {{translate:"b",with:[{TEXT}],secret:"x"}},{{text:"c",extra:[{TEXT}],secret:"x"}},
        {{text:"d",click_event:{{action:"custom",id:"a:b",payload:{{secret:"x"}},secret:"x"}},
        hover_event:{{action:"show_text",value:{TEXT},secret:"x"}}}}]}}}}""",
    "spawner": f'spawner{{secret:"x",SpawnData:{SPAWN}}}',
    "beacon": f'beacon{{secret:"x",CustomName:{TEXT}}}',
    "player_head": f"""player_head{{secret:"x",custom_name:{TEXT},profile:{{name:"Nobody",id:[I;1,2,3,4],
        properties:[{{name:"textures",value:"e30=",secret:"x"}}],secret:"x"}}}}""",
    "white_banner": f"""white_banner{{secret:"x",CustomName:{TEXT},
        patterns:[{{pattern:"minecraft:stripe_top",color:"blue",secret:"x"}}],
        components:{{"minecraft:custom_data":{{secret:"x"}},"minecraft:item_name":{TEXT},"mcrs:secret":{{a:1}}}}}}""",
    "campfire": f'campfire{{secret:"x",CookingTotalTimes:[I;600,0,0,0],Items:[{{Slot:0b,{STACK}}}]}}',
    "oak_shelf": f'oak_shelf{{secret:"x",Items:[{{Slot:1b,{STACK}}}]}}',
    "suspicious_sand": f'suspicious_sand{{secret:"x",item:{{{STACK}}}}}',
    "decorated_pot": f"""decorated_pot{{secret:"x",item:{{{STACK}}},
        sherds:{{secret:"x",left:{{id:"minecraft:angler_pottery_sherd",secret:"x"}}}}}}""",
    "trial_spawner": f'trial_spawner{{secret:"x",spawn_data:{SPAWN}}}',
    "vault": f'vault{{secret:"x",shared_data:{{secret:"x",display_item:{{{KNOWN}}}}}}}}}',
    "test_instance_block": f"""test_instance_block{{secret:"x",data:{{size:[I;1,1,1],rotation:"none",
        ignore_entities:0b,status:"cleared",error_message:{TEXT},secret:"x"}},
        errors:[{{pos:[I;0,0,0],text:{TEXT},secret:"x"}}]}}""",
    "command_block": f'command_block{{secret:"x",Command:"a",LastOutput:{TEXT}}}',
    "chest": f"""chest{{secret:"x",Items:[{{Slot:0b,{STACK}}}],
        components:{{"minecraft:custom_data":{{secret:"x"}},"mcrs:secret":{{a:1}}}}}}""",
    "sign with an inline dialog": dialog_sign(DIALOG),
    "chain_command_block with no data": "chain_command_block",
    "chain_command_block with a command": 'chain_command_block{Command:"a"}',
    "repeating_command_block with a command": 'repeating_command_block{Command:"a"}',
}
INVALID = {
    "style field of a name": 'beacon{CustomName:{text:"t",bold:1b,color:"secret"}}',
    "component of a stack": 'suspicious_sand{item:{id:"minecraft:apple",count:1,components:{"minecraft:custom_name":"t","minecraft:max_stack_size":"secret"}}}',
    "sound, profile id and name": 'player_head{note_block_sound:"A B",profile:{name:"Nobody",id:"x",secret:"x"},custom_name:{secret:"x"}}',
    "profile": 'player_head{profile:[{secret:"x"}]}',
    "pattern": 'white_banner{patterns:[{pattern:"mcrs:secret",color:"red"},{pattern:"minecraft:stripe_top",color:"blue"}]}',
    "item of a list": 'oak_shelf{Items:[{Slot:0b,id:"mcrs:secret",count:1},{Slot:1b,id:"minecraft:apple",count:1}]}',
    "item": 'decorated_pot{item:{id:"mcrs:secret",count:1},sherds:{left:{id:"mcrs:secret"},right:"minecraft:brick"}}',
    "component of the display item": f"vault{{shared_data:{{display_item:{{{STACK}}}}}}}",
    "spawn data": 'spawner{SpawnData:{secret:"x"}}',
    "spawn rules": 'spawner{SpawnData:{entity:{id:"minecraft:zombie"},custom_spawn_rules:{block_light_limit:{secret:"x"}},equipment:{secret:"x"}}}',
    "instance data": 'test_instance_block{data:{secret:"x"},errors:[{secret:"x"},{pos:[I;0,0,0],text:"e"}]}',
    "dialog type": dialog_sign('{type:"mcrs:secret",title:"n"}'),
    "optional field of a dialog": dialog_sign('{type:"minecraft:notice",title:"n",pause:"secret"}'),
}
PISTON = {"blockState": {"id": "minecraft:oak_stairs", "properties": {"facing": "east", "secret": "x"}, "secret": "x"}, "secret": "x"}
RENAMED = {
    "sign": 'oak_sign{is_waxed:1b,front_text:{messages:[{text:"t",bold:1b},"","",""],has_glowing_text:1b}}',
    "skull": 'player_head{custom_name:{text:"t",bold:1b}}',
    "shelf": 'oak_shelf{Items:[{Slot:0b,id:"minecraft:apple",count:3}]}',
    "vault": 'vault{shared_data:{connected_particles_range:5.0d}}',
}
UNKNOWN = {"is_waxed": "secret_w", "has_glowing_text": "secret_glow_text", "bold": "bolx", "count": "counx", "connected_particles_range": "secret_particles_range_xx"}
ROW, INVALID_ROW, PISTON_ROW, SAVED_ROW = 2, 4, 6, 10


def paths(value, unknown, at=""):
    if isinstance(value, dict):
        for key, child in value.items():
            if unknown(key):
                yield f"{at}.{key}".lstrip(".")
            yield from paths(child, unknown, f"{at}.{key}")
    elif isinstance(value, list):
        for index, child in enumerate(value):
            yield from paths(child, unknown, f"{at}[{index}]")


def row(kind, name, place, client, disk, unknown=lambda key: "secret" in key):
    save = {key: value for key, value in disk[place].items() if key not in ("x", "y", "z", "keepPacked")}
    return {
        "from": kind,
        "case": name,
        "client unknown": list(paths(client[place], unknown)),
        "save unknown": list(paths(save, unknown)),
        "client": client[place],
        "save": save,
    }


def set_block(server, x, z, block):
    server.ask(f"setblock {x} 100 {z} {' '.join(block.split())}", "Changed the block")


def main():
    jar = signs.harness.server_jar(signs.PORT)
    work = Path(tempfile.mkdtemp(prefix="block-entity-nested-keys-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(signs.PROPERTIES)
    out = []
    server = signs.start(jar, work)
    try:
        server.ask("forceload add 0 0 31 15", "force loaded")
        server.ask("setworldspawn 8 100 14", "Set the world spawn")
        server.ask("fill 0 99 0 31 99 15 stone", "Successfully filled")
        server.ask("tick freeze", "frozen")
        for x, block in enumerate(CASES.values()):
            set_block(server, x, ROW, block)
        for x, block in enumerate(INVALID.values()):
            set_block(server, x, INVALID_ROW, block)
        for x, block in enumerate(RENAMED.values()):
            set_block(server, x, SAVED_ROW, block)
        set_block(server, 0, PISTON_ROW, "piston[facing=east]")
        set_block(server, 1, PISTON_ROW, "oak_planks")
        server.run("setblock 0 101 6 redstone_block", "tick step 1")
        time.sleep(1)
        server.ask(f"data merge block 2 100 {PISTON_ROW} {json.dumps(PISTON)}", "Modified block data")
        server.ask(f"data merge block 1 100 {PISTON_ROW} {{blockState:{{id:1}}}}", "Modified block data")
        client = signs.sent(work)
        server.stop()
        disk = signs.saved(work)
        for x, name in enumerate(CASES):
            out.append(row("console", name, (x, 100, ROW), client, disk))
        for x, name in enumerate(INVALID):
            out.append(row("console", f"invalid {name}", (x, 100, INVALID_ROW), client, disk))
        out.append(row("console", "moving_piston", (2, 100, PISTON_ROW), client, disk))
        out.append(row("console", "invalid moved state", (1, 100, PISTON_ROW), client, disk))
        path = signs.region(work)
        data = path.read_bytes()
        for old, new in UNKNOWN.items():
            assert len(old) == len(new)
            old, new = (len(name).to_bytes(2, "big") + name.encode() for name in (old, new))
            assert old in data, old
            data = data.replace(old, new)
        path.write_bytes(data)
        server = signs.start(jar, work)
        client = signs.sent(work)
        server.ask("setblock 0 101 12 stone", "Changed the block")
        server.stop()
        disk = signs.saved(work)
        for x, name in enumerate(RENAMED):
            out.append(row("save file", name, (x, 100, SAVED_ROW), client, disk, set(UNKNOWN.values()).__contains__))
        Path(sys.argv[1]).write_text("".join(json.dumps(line) + "\n" for line in out))
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    main()
