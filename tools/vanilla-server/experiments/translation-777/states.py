import itertools
import json
import sys

with open(sys.argv[2], "w") as out:
    for block in json.load(open(sys.argv[1]))["blocks"]:
        names = [p["name"] for p in block["properties"]]
        for combo in itertools.product(*[p["values"] for p in block["properties"]]):
            values = ",".join(f"{k}={v}" for k, v in zip(names, combo))
            out.write(block["name"] + (f"[{values}]" if values else "") + "\n")
