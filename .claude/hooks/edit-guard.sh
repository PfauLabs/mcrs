#!/bin/sh
py=python3
python3 -c '' >/dev/null 2>&1 || py='py -3'
exec $py -c '
import json, os, re, sys
tool_input = json.load(sys.stdin).get("tool_input", {})
path = tool_input.get("file_path") or tool_input.get("notebook_path") or ""

def deny(reason):
    sys.stderr.write(reason + "\n")
    sys.exit(2)

if os.path.basename(path) in (".lint-expectations", ".korsai-baseline.json"):
    deny("The lint baselines belong to the owner. Remove the new debt; the xtask command lint-baseline records a lower debt.")

if not path.endswith(".rs"):
    sys.exit(0)

if "content" in tool_input:
    try:
        with open(path, encoding="utf-8") as existing:
            pairs = [(existing.read(), tool_input["content"])]
    except OSError:
        pairs = [("", tool_input["content"])]
else:
    edits = tool_input.get("edits") or [tool_input]
    pairs = [(edit.get("old_string", ""), edit.get("new_string", "")) for edit in edits]

suppression = r"#!?\[allow\(|korsai-ignore"
for old, new in pairs:
    if len(re.findall(suppression, new or "")) > len(re.findall(suppression, old or "")):
        deny("Do not add an allow attribute or korsai-ignore. A finding is a design problem: change the design, or report the finding to the owner.")
'
