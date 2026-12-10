#!/usr/bin/env python3
"""Record the fixtures of experiments E32, E33, E37, E38, E39 and E42.

Runs the golden item_plain of tools/vanilla-oracle on each input file of this directory and
writes docs/spec/fixtures/item-component-samples.json and
docs/spec/fixtures/item-component-wire-reads.json from the output, and
docs/spec/fixtures/item-unknown-names.json from the output for unknown-names.json. Every recorded
byte, hash and JSON text comes from the game. The script only chooses the place of a row and writes
each registry key of an error as the identifier of its registry.

Usage: record.py [--keep DIR]
"""

import json
import os
import re
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
ORACLE = os.path.join(ROOT, "tools", "vanilla-oracle")
FIXTURES = os.path.join(ROOT, "docs", "spec", "fixtures")
INPUTS = ["cases", "defaults", "read-samples", "limits", "wire-reads", "unknown-names"]
REGISTRY_KEY = re.compile(r"ResourceKey\[[^/\]]*/ ([^\]]*)\]")


def oracle(path, out):
    os.makedirs(out, exist_ok=True)
    env = dict(os.environ, MINECRAFT_EULA="true")
    return subprocess.run(
        [
            os.path.join(ORACLE, "gradlew"),
            "-p",
            ORACLE,
            "--console=plain",
            "--no-daemon",
            "dumpGolden",
            "-Pgolden=item_plain",
            "-PgoldenIn=" + path,
            "-PgoldenOut=" + out,
        ],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ).returncode


def run_oracle(name, out):
    if oracle(os.path.join(HERE, name + ".json"), out) != 0:
        raise SystemExit("the oracle failed on " + name + ".json")
    with open(os.path.join(out, name + ".json")) as handle:
        return json.load(handle)


def stops_the_run(case, scratch):
    path = os.path.join(scratch, "single.json")
    with open(path, "w") as handle:
        json.dump({"values": [case]}, handle)
    return oracle(path, os.path.join(scratch, "single-out")) != 0


def load(path):
    with open(path) as handle:
        return json.load(handle)


def write(name, value):
    with open(os.path.join(FIXTURES, name), "w") as handle:
        handle.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def is_snbt_string(text):
    value = json.loads(text)
    return isinstance(value, str) and value.lstrip().startswith("{")


def sample(row):
    kind = "minecraft:" + row["kind"]
    if "input" not in row:
        text = row["value"]
        try:
            json.loads(text)
        except ValueError:
            text = json.dumps(text.lower())
        return kind, {"value": text, "wire": row["wire"]}
    entry = {key: row[key] for key in ("input", "json", "nbt", "hash", "wire")}
    if row["kind"] in ("custom_data", "bucket_entity_data") and is_snbt_string(row["input"]):
        entry["saved_source"] = "nbt"
    return kind, entry


def single_predicate(row):
    if row["kind"] != "can_break" or "input" not in row:
        return None
    saved = json.loads(row["json"])
    if isinstance(saved, list):
        if len(saved) != 1:
            return None
        saved = saved[0]
    predicates = saved.get("predicates") if isinstance(saved, dict) else None
    if isinstance(predicates, dict) and len(predicates) == 1:
        return next(iter(predicates))
    return None


def build_samples(out, shapes, scratch):
    samples = {}
    predicates = {}

    def add(row):
        kind, entry = sample(row)
        key = single_predicate(row)
        if key is None:
            samples.setdefault(kind, []).append(entry)
        else:
            predicates.setdefault(key, []).append({"type": kind} | entry)

    for name in ("cases", "defaults"):
        for row in out[name]["values"]:
            add(row)
    read = out["read-samples"]
    for row in read["decodes"]:
        match = next(
            value
            for value in read["values"]
            if value["kind"] == row["kind"] and value["json"] == row["json"]
        )
        kind, entry = sample(match)
        entry["wire"] = row["wire"]
        entry["wire_source"] = "read"
        if row["kind"] == "use_remainder":
            del entry["hash"]
        samples.setdefault(kind, []).append(entry)
    for row in out["limits"]["values"]:
        add(row)

    ordered = {kind: samples[kind] for kind in shapes["types"] if kind in samples}
    ordered_predicates = {
        kind: predicates[kind] for kind in shapes["predicates"] if kind in predicates
    }
    missing = set(samples) - set(ordered)
    missing |= set(predicates) - set(ordered_predicates)
    if missing:
        raise SystemExit("kinds that the shape file lacks: " + ", ".join(sorted(missing)))

    limits = load(os.path.join(HERE, "limits.json"))
    for case in limits["no_wire_form"]:
        if not stops_the_run(case, scratch):
            raise SystemExit("the game wrote a wire form for " + case["kind"])
    return {
        "samples": ordered,
        "predicates": ordered_predicates,
        "refused": [
            {"type": "minecraft:" + row["kind"], "input": row["input"]}
            for name in ("cases", "limits")
            for row in out[name]["errors"]
        ],
        "no_wire_form": [
            {"type": "minecraft:" + row["kind"], "input": row["input"]}
            for row in limits["no_wire_form"]
        ],
    }


def build_wire_reads(out):
    decodes = []
    for row in out["wire-reads"]["decodes"]:
        decodes.append(
            {
                "type": "minecraft:" + row["kind"],
                "wire": row["wire"],
                "expected": "decode_error",
                "json": row["json"],
            }
        )
    for row in out["limits"]["decode_errors"]:
        decodes.append(
            {"type": "minecraft:" + row["kind"], "wire": row["wire"], "expected": "decode_error"}
        )
    return {"decodes": decodes}


def build_unknown_names(out):
    names = {}
    for group, rows in out["unknown-names"].items():
        names[group] = [
            {
                key: REGISTRY_KEY.sub(r"\1", value) if key == "error" else value
                for key, value in row.items()
            }
            for row in rows
        ]
    return names


def main():
    keep = None
    if len(sys.argv) == 3 and sys.argv[1] == "--keep":
        keep = sys.argv[2]
    with tempfile.TemporaryDirectory() as scratch:
        base = keep or scratch
        out = {name: run_oracle(name, os.path.join(base, name)) for name in INPUTS}
        shapes = load(os.path.join(FIXTURES, "item-component-shapes.json"))
        samples = build_samples(out, shapes, base)
    write("item-component-samples.json", samples)
    write("item-component-wire-reads.json", build_wire_reads(out))
    write("item-unknown-names.json", build_unknown_names(out))


if __name__ == "__main__":
    main()
