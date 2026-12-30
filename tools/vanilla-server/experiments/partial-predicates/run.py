"""Ask one release which form each partial predicate of a lock has, and which stack each form accepts.

Usage: VANILLA_RELEASE=1.21.4 MINECRAFT_EULA=true VANILLA_PORT=25585 python3 run.py cases.json OUT.jsonl
"""
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import harness

CHEST = "0 300 0"
RELEASE = os.environ["VANILLA_RELEASE"]
PORT = int(os.environ.get("VANILLA_PORT", "25585"))
PROPERTIES = f"""online-mode=false
server-ip=127.0.0.1
server-port={PORT}
level-type=minecraft\\:flat
generate-structures=false
"""


def answers(server, *commands):
    start = len(server.lines)
    mark = f"mark-{start}"
    server.run(*commands, f"say {mark}")
    server.wait(mark, 60, start)
    lines = [line.split("]: ", 1)[-1] for line in server.lines[start:] if mark not in line]
    return " ".join(lines)


def main():
    cases = json.loads(Path(sys.argv[1]).read_text())
    jar = harness.server_jar(PORT)
    work = Path(tempfile.mkdtemp(prefix="partial-predicates-"))
    (work / "eula.txt").write_text("eula=true\n")
    (work / "server.properties").write_text(PROPERTIES)
    server = harness.Server(jar, work)
    try:
        server.wait(r"Done \(", 300)
        answers(server, "forceload add 0 0")
        server.ask(f"setblock {CHEST} chest", "Changed the block")
        with open(sys.argv[2], "w") as out:
            for case in cases:
                if RELEASE not in case.get("releases", [RELEASE]):
                    continue
                row = {"name": case["name"], "test": case["test"]}
                lock = answers(
                    server,
                    f"item replace block {CHEST} container.0 with air",
                    f"item replace block {CHEST} container.0 with stone[lock={{predicates:{case['test']}}}]",
                    f"data get block {CHEST} Items[{{Slot:0b}}].components.\"minecraft:lock\"",
                )
                row["lock"] = lock
                if "item" in case:
                    item = case["item"]
                    item = item if isinstance(item, str) else item[RELEASE]
                    row["item"] = item
                    row["match"] = answers(
                        server,
                        f"item replace block {CHEST} container.1 with air",
                        f"item replace block {CHEST} container.1 with {item}",
                        f"execute if items block {CHEST} container.1 *[{case['match']}]",
                    )
                out.write(json.dumps(row) + "\n")
    finally:
        server.stop()
        shutil.rmtree(work, ignore_errors=True)


main()
