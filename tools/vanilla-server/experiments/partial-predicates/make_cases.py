"""Write cases.json: each partial predicate type, and each value in it whose form can differ."""
import json
from pathlib import Path

BOTH = ("1.21.4", "1.21.5")
cases = []


def case(name, kind, value, item=None):
    row = {"name": name, "test": f'{{"minecraft:{kind}":{value}}}'}
    if item:
        row["item"] = item if isinstance(item, str) else dict(zip(BOTH, item))
        row["match"] = f"minecraft:{kind}~{value}"
    cases.append(row)


def inside(name, components, item=None):
    """The exact components of an item test of a container test, against a chest with that item."""
    chest = None
    if item:
        chest = [f"chest[container=[{{slot:0,item:{{id:'minecraft:stone',count:1,components:{x}}}}}]]" for x in item]
    case(name, "container", f"{{items:{{contains:[{{components:{components}}}]}}}}", chest)


case("damage", "damage", "{durability:{min:1},damage:3}", "diamond_sword[damage=3]")
case("enchantments, list", "enchantments", '[{enchantments:["minecraft:sharpness"],levels:{min:2}}]',
     ["diamond_sword[enchantments={levels:{sharpness:3}}]", "diamond_sword[enchantments={sharpness:3}]"])
case("enchantments, one key", "enchantments", '[{enchantments:"minecraft:sharpness",levels:3}]',
     ["diamond_sword[enchantments={levels:{sharpness:3}}]", "diamond_sword[enchantments={sharpness:3}]"])
case("enchantments, tag", "enchantments", '[{enchantments:"#minecraft:curse"}]')
case("enchantments, one compound", "enchantments", '{enchantments:"minecraft:sharpness",levels:3}')
case("stored_enchantments", "stored_enchantments", '[{enchantments:"minecraft:sharpness",levels:{min:1,max:4}}]',
     ["enchanted_book[stored_enchantments={levels:{sharpness:3}}]", "enchanted_book[stored_enchantments={sharpness:3}]"])
case("potion_contents, key", "potion_contents", '"minecraft:swiftness"', "potion[potion_contents=swiftness]")
case("potion_contents, list", "potion_contents", '["minecraft:swiftness","minecraft:healing"]', "potion[potion_contents=swiftness]")
case("custom_data, compound", "custom_data", "{a:1b,b:{c:'d'}}", "stone[custom_data={a:1b,b:{c:'d'},e:1}]")
case("custom_data, String", "custom_data", "'{a:1b}'", "stone[custom_data={a:1b}]")
case("custom_data, String with a digit key", "custom_data", "'{1a:1b}'")
case("custom_data, String with a dash key", "custom_data", "'{-a:1b}'")
case("custom_data, String with a dot key", "custom_data", "'{.a:1b}'")
case("custom_data, keys", "custom_data", "{\"1a\":1b,\"-a\":1b,\".a\":1b,\"a.b\":1b,\"a b\":1b,\"true\":1b,\"minecraft:a\":1b,\"é\":1b}")
case("custom_data, String with a word value", "custom_data", "'{a:-word}'")
case("custom_data, String with mixed list", "custom_data", "'{a:[1,\"b\"]}'")
case("custom_data, String with a list of one kind", "custom_data", "'{a:[1,2],b:[I;1,2],c:[L;1L],d:[B;1b]}'")
case("custom_data, String with a hexadecimal number", "custom_data", "'{a:0x1F}'")
case("custom_data, numbers", "custom_data", "{a:1s,b:2L,c:1.5f,d:1.5d,e:1.0E10d,f:1.0E-5f,g:-0.0d}")
case("custom_data, quotes", "custom_data", "{a:'\"',b:\"'\",c:'\\\\',d:'\"\\''}")
cases.append({"name": "custom_data, line break", "releases": ["1.21.5"], "test": '{"minecraft:custom_data":{a:"x\\ny\\tz\\u0001"}}'})
case("custom_data, String with an escape", "custom_data", "'{a:\"x\\\\ny\"}'")
case("container, items", "container", "{items:{contains:[{items:'minecraft:stone',count:1}],count:[{test:{items:'minecraft:stone'},count:1}],size:1}}",
     "chest[container=[{slot:0,item:{id:'minecraft:stone',count:1}}]]")
case("bundle_contents", "bundle_contents", "{items:{contains:[{items:['minecraft:stone','minecraft:dirt']}],size:{min:1}}}",
     "bundle[bundle_contents=[{id:'minecraft:stone',count:1}]]")
case("bundle_contents, tag", "bundle_contents", "{items:{contains:[{items:'#minecraft:planks'}]}}",
     "bundle[bundle_contents=[{id:'minecraft:oak_planks',count:1}]]")
case("firework_explosion", "firework_explosion", "{shape:'star',has_twinkle:true,has_trail:false}",
     "firework_star[firework_explosion={shape:'star',has_twinkle:true}]")
case("fireworks", "fireworks", "{explosions:{contains:[{shape:'star'}],count:[{test:{shape:'star'},count:1}],size:1},flight_duration:{min:1}}",
     "firework_rocket[fireworks={flight_duration:2b,explosions:[{shape:'star'}]}]")
case("writable_book_content", "writable_book_content", "{pages:{contains:['a'],count:[{test:'a',count:1}],size:1}}",
     "writable_book[writable_book_content={pages:['a']}]")
case("attribute_modifiers", "attribute_modifiers",
     "{modifiers:{contains:[{attribute:'minecraft:armor',id:'a:b',amount:{min:1.0},operation:'add_value',slot:'body'}],size:1}}",
     ["stone[attribute_modifiers={modifiers:[{type:armor,id:'a:b',amount:2,operation:add_value,slot:body}]}]",
      "stone[attribute_modifiers=[{type:armor,id:'a:b',amount:2,operation:add_value,slot:body}]]"])
case("attribute_modifiers, list of attributes", "attribute_modifiers", "{modifiers:{contains:[{attribute:['minecraft:armor','minecraft:luck']}]}}")
case("attribute_modifiers, slot saddle", "attribute_modifiers", "{modifiers:{contains:[{slot:'saddle'}]}}")
case("trim, keys", "trim", "{material:'minecraft:gold',pattern:['minecraft:eye']}",
     "iron_helmet[trim={material:gold,pattern:eye}]")
case("jukebox_playable, key", "jukebox_playable", "{song:'minecraft:cat'}", "music_disc_cat")
case("jukebox_playable, list", "jukebox_playable", "{song:['minecraft:cat']}", "music_disc_cat")
case("jukebox_playable, empty", "jukebox_playable", "{}", "music_disc_cat")

def book(pages):
    return f"written_book[written_book_content={{title:'t',author:'a',pages:{pages}}}]"


JSON_PLAIN, NBT_PLAIN = "['\"a\"']", "['a']"
JSON_CLICK = "['{\"text\":\"a\",\"clickEvent\":{\"action\":\"change_page\",\"value\":\"2\"}}']"
NBT_CLICK = "[{text:'a',click_event:{action:'change_page',page:2}}]"
JSON_HOVER = "['{\"text\":\"a\",\"hoverEvent\":{\"action\":\"show_text\",\"contents\":\"h\"}}']"
NBT_HOVER = "[{text:'a',hover_event:{action:'show_text',value:'h'}}]"
PLAIN, CLICK, HOVER = map(lambda pair: [book(x) for x in pair], (
    (JSON_PLAIN, NBT_PLAIN), (JSON_CLICK, NBT_CLICK), (JSON_HOVER, NBT_HOVER)))
page = lambda text: f"{{pages:{{contains:[{text}]}}}}"
OLD_CLICK = "{text:'a',clickEvent:{action:'change_page',value:'2'}}"
NEW_CLICK = "{text:'a',click_event:{action:'change_page',page:2}}"
OLD_HOVER = "{text:'a',hoverEvent:{action:'show_text',contents:'h'}}"
NEW_HOVER = "{text:'a',hover_event:{action:'show_text',value:'h'}}"
case("written_book_content, fields", "written_book_content",
     "{pages:{contains:['a'],count:[{test:'a',count:1}],size:1},author:'a',title:'t',generation:0,resolved:false}", PLAIN)
case("page, literal String", "written_book_content", page("'a'"), PLAIN)
case("page, JSON text", "written_book_content", page("'\"a\"'"), PLAIN)
case("page, old click, book with the event", "written_book_content", page(OLD_CLICK), CLICK)
case("page, old click, book with no event", "written_book_content", page(OLD_CLICK), PLAIN)
case("page, new click, book with the event", "written_book_content", page(NEW_CLICK), CLICK)
case("page, new click, book with no event", "written_book_content", page(NEW_CLICK), PLAIN)
case("page, old hover, book with the event", "written_book_content", page(OLD_HOVER), HOVER)
case("page, old hover, book with no event", "written_book_content", page(OLD_HOVER), PLAIN)
case("page, new hover, book with the event", "written_book_content", page(NEW_HOVER), HOVER)
case("page, new hover, book with no event", "written_book_content", page(NEW_HOVER), PLAIN)
case("page, old item hover", "written_book_content",
     page("{text:'a',hoverEvent:{action:'show_item',contents:{id:'minecraft:stone',count:1,components:{'minecraft:custom_name':'\"n\"','minecraft:dyed_color':{rgb:7,show_in_tooltip:0b}}}}}"))
case("page, new item hover", "written_book_content",
     page("{text:'a',hover_event:{action:'show_item',id:'minecraft:stone',count:1,components:{'minecraft:custom_name':'n','minecraft:dyed_color':7}}}"))
case("page, old entity hover", "written_book_content",
     page("{text:'a',hoverEvent:{action:'show_entity',contents:{type:'minecraft:pig',id:[I;1,2,3,4],name:'n'}}}"))
case("page, new entity hover", "written_book_content",
     page("{text:'a',hover_event:{action:'show_entity',id:'minecraft:pig',uuid:[I;1,2,3,4],name:'n'}}"))
case("page count, old click", "written_book_content", f"{{pages:{{count:[{{test:{OLD_CLICK},count:1}}]}}}}", CLICK)

NAME = ["{'minecraft:custom_name':'\"Key\"'}", "{'minecraft:custom_name':'Key'}"]
QUOTED = ["{'minecraft:custom_name':'\"\\\\\"Key\\\\\"\"'}", "{'minecraft:custom_name':'\"Key\"'}"]
inside("custom_name, JSON text", NAME[0], NAME)
inside("custom_name, JSON text, name with quotes", NAME[0], QUOTED)
inside("custom_name, text", NAME[1], NAME)
inside("custom_name, compound", "{'minecraft:custom_name':{text:'Key'}}", NAME)
inside("item_name, JSON text", "{'minecraft:item_name':'\"Key\"'}")
inside("item_name, text", "{'minecraft:item_name':'Key'}")
inside("lore, JSON texts", "{'minecraft:lore':['\"a\"']}", ["{'minecraft:lore':['\"a\"']}", "{'minecraft:lore':['a']}"])
inside("lore, texts", "{'minecraft:lore':[{text:'a',color:'red'}]}")
inside("name with old click in JSON", "{'minecraft:custom_name':'{\"text\":\"a\",\"clickEvent\":{\"action\":\"open_url\",\"value\":\"https://a.b\"}}'}")
inside("name with new click", "{'minecraft:custom_name':{text:'a',click_event:{action:'open_url',url:'https://a.b'}}}")
inside("book, JSON pages", "{'minecraft:written_book_content':{title:'t',author:'a',pages:['\"a\"']}}")
inside("book, NBT pages", "{'minecraft:written_book_content':{title:'t',author:'a',pages:[{raw:{text:'a',bold:true}}]}}")
for name, old, new in (
    ("unbreakable", "{show_in_tooltip:0b}", "{}"),
    ("enchantments", "{levels:{'minecraft:sharpness':1}}", "{'minecraft:sharpness':1}"),
    ("stored_enchantments", "{levels:{'minecraft:sharpness':1}}", "{'minecraft:sharpness':1}"),
    ("attribute_modifiers", "{modifiers:[{type:'minecraft:armor',id:'a:b',amount:1.0d,operation:'add_value'}]}",
     "[{type:'minecraft:armor',id:'a:b',amount:1.0d,operation:'add_value'}]"),
    ("can_break", "{predicates:[{blocks:'minecraft:stone'}]}", "[{blocks:'minecraft:stone'}]"),
    ("can_place_on", "{predicates:[{blocks:'minecraft:stone'}],show_in_tooltip:0b}", "{blocks:'minecraft:stone'}"),
    ("dyed_color", "{rgb:7}", "7"),
    ("trim", "{material:'minecraft:gold',pattern:'minecraft:eye',show_in_tooltip:0b}", "{material:'minecraft:gold',pattern:'minecraft:eye'}"),
    ("jukebox_playable", "{song:'minecraft:cat'}", "'minecraft:cat'"),
):
    items = [f"{{'minecraft:{name}':{old}}}", f"{{'minecraft:{name}':{new}}}"]
    inside(f"{name}, 1.21.4 form", items[0], items)
    inside(f"{name}, 1.21.5 form", items[1], items)
inside("enchantments, empty 1.21.5 form", "{'minecraft:enchantments':{}}")
inside("hide_tooltip", "{'minecraft:hide_tooltip':{}}")
inside("tooltip_display", "{'minecraft:tooltip_display':{hide_tooltip:1b}}")
inside("weapon", "{'minecraft:weapon':{}}")
inside("nested lock, 1.21.4 form", "{'minecraft:lock':{components:{'minecraft:custom_name':'\"Key\"','minecraft:dyed_color':{rgb:7}}}}")
inside("nested lock, 1.21.5 form", "{'minecraft:lock':{components:{'minecraft:custom_name':'Key','minecraft:dyed_color':7}}}")
inside("nested lock, partial", f"{{'minecraft:lock':{{predicates:{{'minecraft:written_book_content':{page(OLD_CLICK)}}}}}}}")
case("nested partial", "container", f"{{items:{{contains:[{{predicates:{{'minecraft:written_book_content':{page(OLD_CLICK)}}}}}]}}}}")
case("nested count test", "bundle_contents", "{items:{count:[{test:{components:{'minecraft:custom_name':'\"Key\"'}},count:1}]}}",
     [f"bundle[bundle_contents=[{{id:'minecraft:stone',count:1,components:{x}}}]]" for x in NAME])
case("unknown type", "custom_name", "{}")
Path(__file__).with_name("cases.json").write_text("[\n" + ",\n".join(json.dumps(row, ensure_ascii=False) for row in cases) + "\n]\n")
