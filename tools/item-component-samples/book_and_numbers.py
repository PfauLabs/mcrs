import json
import sys


def book(pages):
    return json.dumps({"title": "t", "author": "a", "pages": pages}, ensure_ascii=False)


def case(kind, key, text):
    return {"kind": kind, key: text}


values = []
errors = []

for seed in ["1e19", "1.0e19", "10000000000000000000", "1.5e19", "9.3e18", "-1e19", "1e400"]:
    values.append(case("container_loot", "input", '{"loot_table":"minecraft:chests/x","seed":%s}' % seed))
for number in ["3000000000", "3000000000.5", "1e10", "-3e9", "1e400"]:
    values.append(case("map_id", "input", number))

for page in [
    "a" * 32765,
    {"text": "a" * 32765},
    '"' * 16382,
    "\n" * 16382,
    "\u0001" * 5460,
    "<" * 32765,
    "\u007f" * 32765,
    "\u00e9" * 32765,
]:
    values.append(case("written_book_content", "input", book([page])))
for page in [
    "a" * 32766,
    '"' * 16383,
    "\u0001" * 5461,
    "\u2028" * 5461,
    "\u2029" * 5461,
    "\U0001F600" * 16383,
    {"raw": "x", "filtered": "a" * 32766},
]:
    errors.append(case("written_book_content", "input", book([page])))

values.append(case("use_remainder", "input", '{"id":"minecraft:stone","extra":1}'))
values.append(case("pot_decorations", "input", '{"back":"minecraft:brick","extra":1}'))
values.append(case("bucket_entity_data", "input", '"{a:1}"'))
errors.append(case("bucket_entity_data", "input", '"[1,2]"'))
errors.append(case("bucket_entity_data", "input", "1"))

decodes = [
    case("enchantment_glint_override", "wire", "02"),
    case("enchantment_glint_override", "wire", "ff"),
    case("written_book_content", "wire", "0174000161030000"),
    case("written_book_content", "wire", "01740001610001087ffe" + "61" * 32766 + "0000"),
    case("written_book_content", "wire", "0174000161000002"),
    case("written_book_content", "wire", "01740201740161000000"),
]
decode_errors = [
    case("written_book_content", "wire", "0174000161040000"),
    case("written_book_content", "wire", "0174000161ffffffff0f0000"),
]

with open(sys.argv[1], "w", encoding="utf-8") as out:
    json.dump(
        {"values": values, "errors": errors, "decodes": decodes, "decode_errors": decode_errors},
        out,
        indent=1,
        ensure_ascii=False,
    )
